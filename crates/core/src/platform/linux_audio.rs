//! Linux: which processes are playing audio, from PipeWire.
//!
//! `pw-dump --monitor` prints the whole PipeWire graph as a JSON array, then
//! another array whenever objects change: each changed object in full, or
//! `"info": null` when an object is removed. [`AudioMonitor`] keeps one
//! `pw-dump` running on a background thread and folds its output into an
//! [`AudioGraph`], so asking who plays audio costs nothing and needs no
//! native PipeWire library.
//!
//! A stream plays when it is an output audio stream (`Stream/Output/Audio`)
//! in state `running`; a paused stream goes `idle` and stops counting.

use std::collections::{BTreeSet, HashMap};
use std::io::BufReader;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;

use super::PlatformError;
use crate::model::AppId;

/// How long to wait before restarting `pw-dump` after it exits.
const RESTART_DELAY: Duration = Duration::from_secs(10);

/// Who owns a playing stream.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioOwner {
    /// A host process, to be attributed through its cgroup.
    Pid(u32),
    /// A sandboxed app whose ID PipeWire verified through the portal.
    App(AppId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ClientInfo {
    pid: Option<u32>,
    /// Flatpak app ID set by PipeWire's access control.
    sandbox_app: Option<String>,
    /// The client runs in a sandbox, so a process ID it reports is in the
    /// sandbox's own PID namespace and must not be looked up on the host.
    sandboxed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NodeInfo {
    client: Option<u64>,
    pid: Option<u32>,
    playing: bool,
}

/// The parts of the PipeWire graph that matter for audio playback.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioGraph {
    clients: HashMap<u64, ClientInfo>,
    nodes: HashMap<u64, NodeInfo>,
}

impl AudioGraph {
    /// Folds one `pw-dump` JSON array into the graph.
    pub fn apply(&mut self, batch: &Value) {
        for object in batch.as_array().into_iter().flatten() {
            let Some(id) = object.get("id").and_then(Value::as_u64) else {
                continue;
            };
            // Ids are reused, so every update replaces what was there.
            self.clients.remove(&id);
            self.nodes.remove(&id);
            let Some(info) = object.get("info").filter(|info| !info.is_null()) else {
                continue;
            };
            let props = &info["props"];
            match object.get("type").and_then(Value::as_str) {
                Some("PipeWire:Interface:Client") => {
                    let access = props["pipewire.access"].as_str().unwrap_or_default();
                    let sandbox_app = props["pipewire.access.portal.app_id"]
                        .as_str()
                        .filter(|app| !app.is_empty())
                        .map(str::to_owned);
                    self.clients.insert(
                        id,
                        ClientInfo {
                            pid: number(&props["application.process.id"]),
                            sandboxed: sandbox_app.is_some()
                                || matches!(access, "flatpak" | "portal"),
                            sandbox_app,
                        },
                    );
                }
                Some("PipeWire:Interface:Node")
                    if props["media.class"].as_str() == Some("Stream/Output/Audio") =>
                {
                    self.nodes.insert(
                        id,
                        NodeInfo {
                            client: number(&props["client.id"]),
                            pid: number(&props["application.process.id"]),
                            playing: info["state"].as_str() == Some("running"),
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// Owners of every stream playing right now.
    pub fn playing(&self) -> BTreeSet<AudioOwner> {
        self.nodes
            .values()
            .filter(|node| node.playing)
            .filter_map(|node| {
                let client = node.client.and_then(|id| self.clients.get(&id));
                match client {
                    Some(c) if c.sandboxed => c
                        .sandbox_app
                        .clone()
                        .map(|app| AudioOwner::App(AppId::new(app))),
                    Some(c) => c.pid.or(node.pid).map(AudioOwner::Pid),
                    None => node.pid.map(AudioOwner::Pid),
                }
            })
            .collect()
    }
}

/// PipeWire properties hold numbers either as JSON numbers or as strings.
fn number<T: TryFrom<u64>>(value: &Value) -> Option<T> {
    let n = match value {
        Value::Number(n) => n.as_u64()?,
        Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    T::try_from(n).ok()
}

#[derive(Debug, Default)]
struct Shared {
    graph: AudioGraph,
    error: Option<String>,
}

/// Keeps a `pw-dump --monitor` process running and its graph current.
#[derive(Debug)]
pub struct AudioMonitor {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Child>>>,
    /// Dropping this tells the thread to stop.
    _stop: mpsc::Sender<()>,
}

impl AudioMonitor {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let child = Arc::new(Mutex::new(None));
        let (stop_tx, stop_rx) = mpsc::channel();
        let thread_shared = Arc::clone(&shared);
        let thread_child = Arc::clone(&child);
        let spawned = std::thread::Builder::new()
            .name("pcw-audio".into())
            .spawn(move || run(&thread_shared, &thread_child, &stop_rx));
        if let Err(e) = spawned {
            lock(&shared).error = Some(format!("cannot start the audio thread: {e}"));
        }
        Self {
            shared,
            child,
            _stop: stop_tx,
        }
    }

    /// Owners of every stream playing right now.
    pub fn playing(&self) -> Result<BTreeSet<AudioOwner>, PlatformError> {
        let shared = lock(&self.shared);
        match &shared.error {
            Some(e) => Err(PlatformError(e.clone())),
            None => Ok(shared.graph.playing()),
        }
    }
}

impl Drop for AudioMonitor {
    fn drop(&mut self) {
        // Killing pw-dump ends the thread's read; the closed channel then
        // stops it from restarting.
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn run(shared: &Mutex<Shared>, child_slot: &Mutex<Option<Child>>, stop: &mpsc::Receiver<()>) {
    loop {
        let error = match Command::new("pw-dump")
            .args(["--monitor", "--no-colors"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Err(e) => format!("cannot run pw-dump (is PipeWire installed?): {e}"),
            Ok(mut child) => {
                let stdout = child.stdout.take();
                *lock(child_slot) = Some(child);
                if matches!(stop.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
                    stop_child(child_slot);
                    return;
                }
                let error = match stdout {
                    Some(out) => read_batches(shared, out),
                    None => "pw-dump has no output pipe".to_owned(),
                };
                stop_child(child_slot);
                error
            }
        };
        {
            let mut shared = lock(shared);
            shared.graph = AudioGraph::default();
            shared.error = Some(error);
        }
        match stop.recv_timeout(RESTART_DELAY) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Applies batches until the stream ends; returns why it ended.
fn read_batches(shared: &Mutex<Shared>, out: std::process::ChildStdout) -> String {
    let batches = serde_json::Deserializer::from_reader(BufReader::new(out)).into_iter::<Value>();
    let mut first = true;
    for batch in batches {
        match batch {
            Ok(batch) => {
                let mut shared = lock(shared);
                if first {
                    shared.graph = AudioGraph::default();
                    first = false;
                }
                shared.graph.apply(&batch);
                shared.error = None;
            }
            Err(e) => return format!("unreadable pw-dump output: {e}"),
        }
    }
    "pw-dump exited".to_owned()
}

fn stop_child(child_slot: &Mutex<Option<Child>>) {
    if let Some(mut child) = lock(child_slot).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn client(id: u64, pid: u64, extra: Value) -> Value {
        let mut props = json!({
            "application.name": "App",
            "application.process.id": pid,
            "pipewire.access": "unrestricted",
            "pipewire.sec.pid": 358427,
        });
        props
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!({"id": id, "type": "PipeWire:Interface:Client", "info": {"props": props}})
    }

    fn node(id: u64, client: u64, class: &str, state: &str) -> Value {
        json!({
            "id": id,
            "type": "PipeWire:Interface:Node",
            "info": {
                "state": state,
                "props": {"media.class": class, "client.id": client},
            },
        })
    }

    fn pids(graph: &AudioGraph) -> Vec<AudioOwner> {
        graph.playing().into_iter().collect()
    }

    #[test]
    fn running_output_streams_play() {
        let mut g = AudioGraph::default();
        g.apply(&json!([
            client(88, 361703, json!({})),
            client(94, 372340, json!({})),
            client(101, 358421, json!({})),
            node(89, 88, "Stream/Output/Audio", "idle"),
            node(97, 94, "Stream/Output/Audio", "running"),
            node(98, 88, "Stream/Input/Audio", "running"),
            node(104, 101, "Stream/Output/Audio/Internal", "running"),
            {"id": 5, "type": "PipeWire:Interface:Port", "info": {"props": {}}},
        ]));
        assert_eq!(pids(&g), [AudioOwner::Pid(372340)]);
    }

    #[test]
    fn updates_and_removals_change_the_answer() {
        let mut g = AudioGraph::default();
        g.apply(&json!([
            client(88, 361703, json!({})),
            node(89, 88, "Stream/Output/Audio", "suspended"),
        ]));
        assert!(g.playing().is_empty());
        g.apply(&json!([node(89, 88, "Stream/Output/Audio", "running")]));
        assert_eq!(pids(&g), [AudioOwner::Pid(361703)]);
        g.apply(&json!([{"id": 89, "info": null}]));
        assert!(g.playing().is_empty());
        // The id comes back as a different kind of object.
        g.apply(&json!([{"id": 88, "type": "PipeWire:Interface:Port", "info": {"props": {}}}]));
        assert_eq!(g, AudioGraph::default());
    }

    #[test]
    fn sandboxed_clients_use_the_portal_app_id_never_their_pid() {
        let mut g = AudioGraph::default();
        g.apply(&json!([
            client(
                10,
                2,
                json!({
                    "pipewire.access": "flatpak",
                    "pipewire.access.portal.app_id": "org.mozilla.firefox",
                })
            ),
            client(11, 3, json!({"pipewire.access": "flatpak"})),
            node(20, 10, "Stream/Output/Audio", "running"),
            node(21, 11, "Stream/Output/Audio", "running"),
        ]));
        assert_eq!(
            pids(&g),
            [AudioOwner::App(AppId::new("org.mozilla.firefox"))]
        );
    }

    #[test]
    fn numbers_may_be_strings_and_node_pid_is_a_fallback() {
        let mut g = AudioGraph::default();
        g.apply(&json!([{
            "id": 30,
            "type": "PipeWire:Interface:Node",
            "info": {
                "state": "running",
                "props": {"media.class": "Stream/Output/Audio", "application.process.id": "4242"},
            },
        }]));
        assert_eq!(pids(&g), [AudioOwner::Pid(4242)]);
    }

    #[test]
    fn reads_a_stream_of_batches() {
        let text = format!(
            "{}\n{}\n",
            json!([
                client(1, 50, json!({})),
                node(2, 1, "Stream/Output/Audio", "idle")
            ]),
            json!([node(2, 1, "Stream/Output/Audio", "running")]),
        );
        let mut g = AudioGraph::default();
        for batch in serde_json::Deserializer::from_str(&text).into_iter::<Value>() {
            g.apply(&batch.unwrap());
        }
        assert_eq!(pids(&g), [AudioOwner::Pid(50)]);
    }
}
