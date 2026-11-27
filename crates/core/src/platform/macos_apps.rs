//! macOS rules that need no system calls, kept apart so they are tested on
//! every OS: which apps belong to the system UI, how apps are named, and
//! which app a process is attributed to.
//!
//! On macOS an app's identity is its bundle ID, such as `com.apple.Safari`,
//! so foreground and background time land on the same row. A helper process
//! lives inside its app's bundle (for example Chrome's renderers in
//! `Google Chrome.app/Contents/Frameworks/...`), so it counts for the
//! outermost `.app` in its path.

use std::collections::HashMap;

/// What a frontmost app stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    App,
    /// System UI: the Dock, Mission Control, Spotlight, Control Center,
    /// Notification Center. Counts toward screen time as the gray System row.
    System,
    /// The login window and the screen saver, frontmost while the screen is
    /// locked or the screen saver runs. Not screen time.
    Lock,
}

/// Bundle IDs of system UI that can become the frontmost app.
const SYSTEM_UI: &[&str] = &[
    "com.apple.dock",
    "com.apple.controlcenter",
    "com.apple.notificationcenterui",
    "com.apple.Spotlight",
    "com.apple.systemuiserver",
    "com.apple.WindowManager",
    "com.apple.wallpaper.agent",
];

/// Bundle IDs that are frontmost while the user is away.
const LOCK_UI: &[&str] = &["com.apple.loginwindow", "com.apple.ScreenSaver.Engine"];

fn listed(list: &[&str], bundle_id: &str) -> bool {
    list.iter().any(|id| id.eq_ignore_ascii_case(bundle_id))
}

/// The role of the frontmost app with `bundle_id`.
pub fn role(bundle_id: Option<&str>) -> Role {
    match bundle_id {
        Some(id) if listed(LOCK_UI, id) => Role::Lock,
        Some(id) if listed(SYSTEM_UI, id) => Role::System,
        _ => Role::App,
    }
}

/// The last component of a path, such as `Safari.app` or `cargo`.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

/// The outermost app bundle that contains `path`, such as
/// `/Applications/Google Chrome.app` for a Chrome helper deep inside it.
/// `None` for programs outside any bundle, such as `/bin/zsh`.
pub fn bundle_path(path: &str) -> Option<&str> {
    let mut end = 0;
    for component in path.split('/') {
        end += component.len();
        if component.len() > ".app".len() && component.ends_with(".app") {
            return Some(&path[..end]);
        }
        end += 1;
    }
    None
}

/// The name to show for an app: the name the app gives itself, else its
/// bundle's folder name without `.app`, else the program's file name.
pub fn app_name(localized: Option<&str>, path: Option<&str>) -> String {
    if let Some(name) = localized.map(str::trim).filter(|n| !n.is_empty()) {
        return name.to_owned();
    }
    let from_path = path.map(|p| {
        let name = file_name(bundle_path(p).unwrap_or(p));
        name.strip_suffix(".app").unwrap_or(name).trim()
    });
    match from_path.filter(|n| !n.is_empty()) {
        Some(name) => name.to_owned(),
        None => "Unknown app".to_owned(),
    }
}

/// System bundles that are apps people use, though they live with the OS.
const USER_FACING_SYSTEM_BUNDLES: &[&str] = &["Finder.app"];

/// Whether the bundle at `bundle` is part of the OS rather than an app:
/// everything under `/System/Library` (the Dock, the login window, Spotlight
/// and many agents), except Finder. Apple's own apps such as Safari, Music
/// or Terminal live in `/Applications` or `/System/Applications` and count.
pub fn is_system_bundle(bundle: &str) -> bool {
    bundle.starts_with("/System/Library/")
        && !USER_FACING_SYSTEM_BUNDLES.contains(&file_name(bundle))
}

/// One running process, as the attribution needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Start time in microseconds since the Unix epoch, or 0 when unknown.
    /// A parent must be older than its child, which guards against a reused
    /// parent PID.
    pub started: u64,
    /// The full path of the program, when it could be read.
    pub path: Option<String>,
}

/// Never walk further up than this, in case of a cycle in stale data.
const MAX_DEPTH: usize = 64;

/// launchd, the parent of every app started from the Dock, Finder or at
/// login. Attribution never walks into it.
const LAUNCHD: u32 = 1;

/// Whether `parent` started before `child`, assuming so when either start
/// time is unknown.
fn older(parent: &Process, child: &Process) -> bool {
    parent.started == 0 || child.started == 0 || parent.started <= child.started
}

/// The app bundle `pid` belongs to, following the attribution rules:
///
/// - A process inside an app bundle belongs to the outermost bundle: a
///   browser for its helpers, an app for its XPC services.
/// - Otherwise walk up through the parents, so a compiler started in a
///   terminal counts for the terminal app, until launchd or a parent that no
///   longer exists.
/// - Processes in system bundles (the Dock, the login window) and those with
///   no app on their path (system daemons) belong to no app.
pub fn attribute(processes: &HashMap<u32, Process>, pid: u32) -> Option<&str> {
    let mut current = processes.get(&pid)?;
    for _ in 0..MAX_DEPTH {
        if current.pid == LAUNCHD || current.pid == 0 {
            return None;
        }
        if let Some(bundle) = current.path.as_deref().and_then(bundle_path) {
            return (!is_system_bundle(bundle)).then_some(bundle);
        }
        match processes.get(&current.parent) {
            Some(parent) if parent.pid != current.pid && older(parent, current) => {
                current = parent;
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_of_system_apps() {
        assert_eq!(role(Some("com.apple.dock")), Role::System);
        assert_eq!(role(Some("com.apple.Spotlight")), Role::System);
        assert_eq!(role(Some("com.apple.loginwindow")), Role::Lock);
        assert_eq!(role(Some("com.apple.screensaver.engine")), Role::Lock);
        assert_eq!(role(Some("com.apple.finder")), Role::App);
        assert_eq!(role(Some("com.google.Chrome")), Role::App);
        assert_eq!(role(None), Role::App);
    }

    #[test]
    fn finds_the_outermost_bundle() {
        assert_eq!(
            bundle_path(
                "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework\
                 /Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)"
            ),
            Some("/Applications/Google Chrome.app")
        );
        assert_eq!(
            bundle_path("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal"),
            Some("/System/Applications/Utilities/Terminal.app")
        );
        assert_eq!(
            bundle_path("/Applications/Foo.app"),
            Some("/Applications/Foo.app")
        );
        assert_eq!(bundle_path("/bin/zsh"), None);
        assert_eq!(
            bundle_path("/Users/me/.app/tool"),
            None,
            "a bare .app is no bundle"
        );
        assert_eq!(bundle_path("/Users/me/myapp/run"), None);
    }

    #[test]
    fn names() {
        assert_eq!(app_name(Some("Safari "), None), "Safari");
        assert_eq!(
            app_name(
                None,
                Some("/Applications/Visual Studio Code.app/Contents/MacOS/Electron")
            ),
            "Visual Studio Code"
        );
        assert_eq!(app_name(Some(""), Some("/usr/local/bin/tool")), "tool");
        assert_eq!(app_name(None, None), "Unknown app");
        assert_eq!(file_name("/Applications/Safari.app/"), "Safari.app");
    }

    #[test]
    fn system_bundles() {
        assert!(is_system_bundle("/System/Library/CoreServices/Dock.app"));
        assert!(is_system_bundle(
            "/System/Library/CoreServices/loginwindow.app"
        ));
        assert!(!is_system_bundle("/System/Library/CoreServices/Finder.app"));
        assert!(!is_system_bundle("/System/Applications/Music.app"));
        assert!(!is_system_bundle("/Applications/Safari.app"));
    }

    /// A process tree: `(pid, parent, path)`, started in list order.
    fn tree(list: &[(u32, u32, &str)]) -> HashMap<u32, Process> {
        list.iter()
            .enumerate()
            .map(|(i, &(pid, parent, path))| {
                (
                    pid,
                    Process {
                        pid,
                        parent,
                        started: i as u64 + 1,
                        path: Some(path.to_owned()),
                    },
                )
            })
            .collect()
    }

    const CHROME: &str = "/Applications/Google Chrome.app";
    const TERMINAL: &str = "/System/Applications/Utilities/Terminal.app";

    fn sample_tree() -> HashMap<u32, Process> {
        tree(&[
            (1, 0, "/sbin/launchd"),
            (100, 1, "/usr/libexec/logd"),
            (
                200,
                1,
                "/System/Library/CoreServices/Dock.app/Contents/MacOS/Dock",
            ),
            (
                201,
                200,
                "/System/Library/CoreServices/Dock.app/Contents/XPCServices/x.xpc/x",
            ),
            (
                300,
                1,
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            ),
            (
                301,
                300,
                "/Applications/Google Chrome.app/Contents/Frameworks/F.framework/Helpers/\
                 Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)",
            ),
            (
                400,
                1,
                "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal",
            ),
            (401, 400, "/usr/bin/login"),
            (402, 401, "/bin/zsh"),
            (403, 402, "/Users/me/.cargo/bin/cargo"),
            (404, 403, "/Users/me/.rustup/toolchains/stable/bin/rustc"),
            (
                500,
                1,
                "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder",
            ),
            (600, 1, "/opt/homebrew/bin/postgres"),
        ])
    }

    #[test]
    fn helpers_and_children_land_on_their_app() {
        let procs = sample_tree();
        assert_eq!(attribute(&procs, 300), Some(CHROME));
        assert_eq!(
            attribute(&procs, 301),
            Some(CHROME),
            "a renderer counts for Chrome"
        );
        assert_eq!(
            attribute(&procs, 404),
            Some(TERMINAL),
            "a compiler in a terminal counts for the terminal"
        );
        assert_eq!(
            attribute(&procs, 500),
            Some("/System/Library/CoreServices/Finder.app")
        );
    }

    #[test]
    fn system_processes_belong_to_no_app() {
        let procs = sample_tree();
        assert_eq!(attribute(&procs, 1), None, "launchd");
        assert_eq!(attribute(&procs, 100), None, "a system daemon");
        assert_eq!(attribute(&procs, 200), None, "the Dock");
        assert_eq!(attribute(&procs, 201), None, "a Dock service");
        assert_eq!(attribute(&procs, 600), None, "a service started by launchd");
        assert_eq!(attribute(&procs, 4242), None, "unknown PID");
    }

    #[test]
    fn a_reused_parent_pid_is_not_followed() {
        let mut procs = sample_tree();
        // Terminal quit and PID 400 now belongs to a newer app; the orphaned
        // shell still names 400 as its parent.
        let reused = procs.get_mut(&400).unwrap();
        reused.started = 1_000;
        reused.path = Some("/Applications/Other.app/Contents/MacOS/Other".into());
        assert_eq!(attribute(&procs, 404), None);
    }

    #[test]
    fn unreadable_paths_walk_up() {
        let mut procs = sample_tree();
        procs.get_mut(&403).unwrap().path = None;
        assert_eq!(attribute(&procs, 403), Some(TERMINAL));
    }
}
