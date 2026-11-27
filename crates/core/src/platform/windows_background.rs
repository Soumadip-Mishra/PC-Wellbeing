//! The Windows background source: CPU per app from process times, audio
//! from WASAPI, both attributed to apps by
//! [`windows_apps::attribute`](super::windows_apps::attribute).
//!
//! Unlike a cgroup on Linux, Windows keeps no running total for a process
//! tree, so CPU is summed over the processes alive at each sample. A process
//! that starts and exits between two samples (5 s apart) is missed; one that
//! starts between them counts in full at the next sample.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use windows::Win32::Foundation::{FILETIME, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::GetProcessTimes;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, IsWindowVisible,
    WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use super::windows::{
    FRAME_CLASS, OwnedHandle, frame_content_pid, from_wide, open_process, process_path,
    window_class, window_pid,
};
use super::windows_apps::{Process, attribute};
use super::windows_audio::AudioSessions;
use super::{BackgroundHealth, BackgroundReading, BackgroundSource, PlatformError, Window};
use crate::background::Activity;
use crate::model::AppId;

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// The current time in the 100 ns units of process times.
fn now_ticks() -> u64 {
    // SAFETY: plain call.
    ticks(unsafe { GetSystemTimeAsFileTime() })
}

/// Creation time and total CPU time (kernel plus user) of a process.
fn process_times(process: &OwnedHandle) -> Option<(u64, u64)> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: all four out-parameters outlive the call.
    unsafe { GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user) }
        .ok()?;
    Some((ticks(created), ticks(kernel) + ticks(user)))
}

/// A process seen in the process list, with an open handle when the OS
/// allows one. Holding the handle also stops Windows from reusing the PID.
struct Tracked {
    handle: Option<OwnedHandle>,
    /// Creation time, or 0 when unknown.
    created: u64,
    path: Option<String>,
    /// CPU time at the last sample, `None` before the first.
    cpu_at_sample: Option<u64>,
}

impl Tracked {
    fn open(pid: u32) -> Self {
        let handle = open_process(pid);
        let created = handle
            .as_ref()
            .and_then(process_times)
            .map_or(0, |(created, _)| created);
        let path = handle.as_ref().and_then(process_path);
        Self {
            handle,
            created,
            path,
            cpu_at_sample: None,
        }
    }
}

/// `(pid, parent pid, exe file name)` of every running process.
fn list_processes() -> Result<Vec<(u32, u32, String)>, PlatformError> {
    // SAFETY: the snapshot handle is closed by OwnedHandle, and `entry` is
    // initialized with its size as the API requires.
    unsafe {
        let snapshot = OwnedHandle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        Process32FirstW(snapshot.0, &mut entry)?;
        let mut list = Vec::new();
        loop {
            list.push((
                entry.th32ProcessID,
                entry.th32ParentProcessID,
                from_wide(&entry.szExeFile),
            ));
            if Process32NextW(snapshot.0, &mut entry).is_err() {
                break;
            }
        }
        Ok(list)
    }
}

/// Processes that own a visible top-level app window, including the apps
/// inside Store app frames.
fn window_owners() -> HashSet<u32> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam points at the set below for the whole call.
        let owners = unsafe { &mut *(lparam.0 as *mut HashSet<u32>) };
        // SAFETY: plain calls on a window handle from the enumeration.
        let is_app_window = unsafe {
            IsWindowVisible(hwnd).as_bool()
                && GetWindow(hwnd, GW_OWNER).is_err()
                && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
        };
        if is_app_window {
            owners.insert(window_pid(hwnd));
            if window_class(hwnd) == FRAME_CLASS
                && let Some(content) = frame_content_pid(hwnd)
            {
                owners.insert(content);
            }
        }
        BOOL(1)
    }
    let mut owners = HashSet::new();
    // SAFETY: `owners` outlives the enumeration, which is synchronous.
    unsafe {
        let _ = EnumWindows(
            Some(visit),
            LPARAM(&mut owners as *mut HashSet<u32> as isize),
        );
    }
    owners.remove(&0);
    owners
}

pub struct WindowsBackground {
    tracked: HashMap<u32, Tracked>,
    /// The process tree as of the last refresh, for attribution.
    table: HashMap<u32, Process>,
    owners: HashSet<u32>,
    /// When CPU was last sampled, in 100 ns units.
    last_sample: Option<u64>,
    audio: Result<AudioSessions, PlatformError>,
}

impl WindowsBackground {
    /// Starts the source on this thread. Audio that cannot start is
    /// reported in every reading's health instead of failing the source.
    pub fn start() -> Result<Self, PlatformError> {
        let mut source = Self {
            tracked: HashMap::new(),
            table: HashMap::new(),
            owners: HashSet::new(),
            last_sample: None,
            audio: AudioSessions::new(),
        };
        source.refresh()?;
        Ok(source)
    }

    /// Reads the process list and window owners again, opening new
    /// processes and closing the handles of exited ones.
    fn refresh(&mut self) -> Result<(), PlatformError> {
        let list = list_processes()?;
        let alive: HashSet<u32> = list.iter().map(|(pid, _, _)| *pid).collect();
        self.tracked.retain(|pid, _| alive.contains(pid));
        self.table = list
            .into_iter()
            .map(|(pid, parent, exe_name)| {
                let tracked = self
                    .tracked
                    .entry(pid)
                    .or_insert_with(|| Tracked::open(pid));
                let process = Process {
                    pid,
                    parent,
                    created: tracked.created,
                    exe_name,
                    path: tracked.path.clone(),
                };
                (pid, process)
            })
            .collect();
        self.owners = window_owners();
        Ok(())
    }

    /// CPU per app since the previous sample, in percent of one core.
    fn sample_cpu(&mut self) -> Result<BTreeMap<AppId, f64>, PlatformError> {
        self.refresh()?;
        let now = now_ticks();
        let last = self.last_sample.replace(now);
        let mut busy = Vec::new();
        for (pid, tracked) in &mut self.tracked {
            let Some((_, cpu)) = tracked.handle.as_ref().and_then(process_times) else {
                continue;
            };
            let used = match (tracked.cpu_at_sample.replace(cpu), last) {
                (Some(before), Some(_)) => cpu.saturating_sub(before),
                // Started since the last sample: all its CPU time is new.
                (None, Some(last)) if tracked.created >= last => cpu,
                _ => 0,
            };
            if used > 0 {
                busy.push((*pid, used));
            }
        }

        let mut per_app = BTreeMap::new();
        let Some(elapsed) = last.map(|last| now.saturating_sub(last)).filter(|e| *e > 0) else {
            return Ok(per_app);
        };
        for (pid, used) in busy {
            if let Some(app) = attribute(&self.table, &self.owners, pid) {
                *per_app.entry(app).or_insert(0.0) += used as f64 / elapsed as f64 * 100.0;
            }
        }
        Ok(per_app)
    }
}

impl BackgroundSource for WindowsBackground {
    fn sample(&mut self) -> BackgroundReading {
        let mut health = BackgroundHealth::default();
        let cpu = self.sample_cpu().unwrap_or_else(|e| {
            health.cpu = Some(e);
            BTreeMap::new()
        });
        let audio = self.playing().unwrap_or_else(|e| {
            health.audio = Some(e);
            BTreeSet::new()
        });
        BackgroundReading {
            activity: Activity { cpu, audio },
            health,
        }
    }

    fn playing(&mut self) -> Result<BTreeSet<AppId>, PlatformError> {
        let pids = match &self.audio {
            Ok(audio) => audio.playing_pids()?,
            Err(e) => return Err(e.clone()),
        };
        // A player started since the last refresh is not in the tree yet.
        if pids.iter().any(|pid| !self.table.contains_key(pid)) {
            self.refresh()?;
        }
        Ok(pids
            .into_iter()
            .filter_map(|pid| attribute(&self.table, &self.owners, pid))
            .collect())
    }

    /// Nothing to learn: every visible app window is found at each refresh,
    /// so the focused app is always known as an app.
    fn window_focused(&mut self, _window: &Window) {}
}
