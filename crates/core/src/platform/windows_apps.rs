//! Windows rules that need no Win32 calls, kept apart so they are tested on
//! every OS: which windows belong to the shell, how apps are named, and which
//! app a process is attributed to.
//!
//! On Windows an app's identity is the full path of its exe, so foreground
//! and background time land on the same row.

use std::collections::{HashMap, HashSet};

use crate::model::AppId;

/// The file name of a Windows path, such as `chrome.exe`.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// What a focused window stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    App,
    /// Shell UI: the taskbar, Start, search, Task View, the desktop. Counts
    /// toward screen time as the gray System row.
    System,
    /// The lock screen.
    Lock,
}

/// Processes that only host shell UI.
const SHELL_HOSTS: &[&str] = &[
    "StartMenuExperienceHost.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "SearchUI.exe",
    "ShellExperienceHost.exe",
    "ShellHost.exe",
    "TextInputHost.exe",
];

/// Window classes of `explorer.exe` that are shell UI rather than File
/// Explorer windows.
const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "TaskSwitcherWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
];

/// The role of a window with class `class`, owned by the exe at `exe_path`.
pub fn window_role(exe_path: &str, class: &str) -> Role {
    let exe = file_name(exe_path);
    let is = |name: &str| exe.eq_ignore_ascii_case(name);
    if is("LockApp.exe") {
        Role::Lock
    } else if SHELL_HOSTS.iter().any(|host| is(host))
        || (is("explorer.exe") && SHELL_CLASSES.contains(&class))
    {
        Role::System
    } else {
        Role::App
    }
}

/// Names for programs whose own description is unclear.
const KNOWN_NAMES: &[(&str, &str)] = &[
    ("explorer.exe", "File Explorer"),
    ("ApplicationFrameHost.exe", "Windows app"),
];

/// The name to show for the exe at `exe_path`, given the `FileDescription`
/// from its version resource, if it has one.
pub fn app_name(exe_path: &str, description: Option<&str>) -> String {
    let exe = file_name(exe_path);
    if let Some((_, name)) = KNOWN_NAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(exe))
    {
        return (*name).to_owned();
    }
    if let Some(description) = description.map(str::trim).filter(|d| !d.is_empty()) {
        return description.to_owned();
    }
    let stem = exe.rsplit_once('.').map_or(exe, |(stem, _)| stem).trim();
    if stem.is_empty() {
        "Unknown app".to_owned()
    } else {
        stem.to_owned()
    }
}

/// One running process, as the attribution needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Creation time in 100 ns units, or 0 when unknown (a protected
    /// process). A parent must be older than its child, which guards against
    /// a reused parent PID.
    pub created: u64,
    /// The exe file name from the process list, such as `svchost.exe`.
    pub exe_name: String,
    /// The full exe path, when the process could be opened.
    pub path: Option<String>,
}

/// Processes that start other programs without being their app: services,
/// shell infrastructure and app hosts. Attribution never walks past them.
///
/// A process below one of these with no window of its own is a system
/// service and is ignored, except below [`LAUNCHERS`].
const SYSTEM_ROOTS: &[&str] = &[
    "System",
    "Registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "taskhostw.exe",
    "sihost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "dllhost.exe",
    "RuntimeBroker.exe",
    "WmiPrvSE.exe",
    "ApplicationFrameHost.exe",
    "ctfmon.exe",
    "LockApp.exe",
];

/// Where the user starts apps from: a process below one of these is an app
/// in its own right even without a window, such as a music player hidden in
/// the tray.
const LAUNCHERS: &[&str] = &["explorer.exe", "userinit.exe"];

/// Never walk further up than this, in case of a cycle in stale data.
const MAX_DEPTH: usize = 64;

fn listed(list: &[&str], exe_name: &str) -> bool {
    list.iter().any(|name| name.eq_ignore_ascii_case(exe_name))
}

/// Whether `exe_name` is one of the shell hosts or system roots that are
/// never attributed to an app of their own.
pub fn is_system_process(exe_name: &str) -> bool {
    listed(SYSTEM_ROOTS, exe_name) || listed(LAUNCHERS, exe_name) || listed(SHELL_HOSTS, exe_name)
}

/// Whether `parent` started before `child`, assuming so when either
/// creation time is unknown.
fn older(parent: &Process, child: &Process) -> bool {
    parent.created == 0 || child.created == 0 || parent.created <= child.created
}

/// The app process `pid` belongs to, following the attribution rules:
///
/// - Walk up through the parents until a launcher, a system root or a parent
///   that no longer exists.
/// - The nearest process on that path that owns a window is the app: a
///   browser for its renderers, a terminal for the compiler run inside it,
///   a game for the launcher that started it.
/// - With no window on the path, the topmost process is the app when the
///   path started at a launcher or its parent is gone; below a system root
///   it is a service and is ignored.
///
/// `window_owners` are the processes that own a visible top-level window.
pub fn attribute(
    processes: &HashMap<u32, Process>,
    window_owners: &HashSet<u32>,
    pid: u32,
) -> Option<AppId> {
    let mut path = Vec::new();
    let mut current = processes.get(&pid)?;
    let mut below_system_root = false;
    loop {
        if listed(SYSTEM_ROOTS, &current.exe_name) || listed(SHELL_HOSTS, &current.exe_name) {
            below_system_root = true;
            break;
        }
        if listed(LAUNCHERS, &current.exe_name) || path.len() >= MAX_DEPTH {
            break;
        }
        path.push(current);
        match processes.get(&current.parent) {
            Some(parent) if parent.pid != current.pid && older(parent, current) => {
                current = parent;
            }
            _ => break,
        }
    }

    let app = match path.iter().find(|p| window_owners.contains(&p.pid)) {
        Some(owner) => owner,
        None if below_system_root => return None,
        None => path.last()?,
    };
    app.path.as_deref().map(AppId::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_paths() {
        assert_eq!(
            file_name(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            "firefox.exe"
        );
        assert_eq!(file_name("firefox.exe"), "firefox.exe");
        assert_eq!(
            app_name(r"C:\Windows\explorer.exe", Some("Windows Explorer")),
            "File Explorer"
        );
        assert_eq!(
            app_name(r"C:\x\Code.exe", Some("Visual Studio Code ")),
            "Visual Studio Code"
        );
        assert_eq!(app_name(r"C:\x\tool.exe", Some("  ")), "tool");
        assert_eq!(app_name(r"C:\x\tool.exe", None), "tool");
        assert_eq!(app_name(r"C:\x\.exe", None), "Unknown app");
    }

    #[test]
    fn shell_windows_are_system() {
        let explorer = r"C:\Windows\explorer.exe";
        assert_eq!(window_role(explorer, "Shell_TrayWnd"), Role::System);
        assert_eq!(window_role(explorer, "Progman"), Role::System);
        assert_eq!(window_role(explorer, "CabinetWClass"), Role::App);
        assert_eq!(
            window_role(
                r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe",
                "Windows.UI.Core.CoreWindow"
            ),
            Role::System
        );
        assert_eq!(
            window_role(
                r"C:\Windows\SystemApps\x\LockApp.exe",
                "Windows.UI.Core.CoreWindow"
            ),
            Role::Lock
        );
        assert_eq!(
            window_role(r"C:\Program Files\App\app.exe", "Shell_TrayWnd"),
            Role::App,
            "shell classes only count for explorer.exe"
        );
    }

    /// A process tree: `(pid, parent, exe name)`, created in list order.
    fn tree(list: &[(u32, u32, &str)]) -> HashMap<u32, Process> {
        list.iter()
            .enumerate()
            .map(|(i, &(pid, parent, exe))| {
                (
                    pid,
                    Process {
                        pid,
                        parent,
                        created: i as u64,
                        exe_name: exe.to_owned(),
                        path: Some(format!(r"C:\Apps\{exe}")),
                    },
                )
            })
            .collect()
    }

    fn app(exe: &str) -> Option<AppId> {
        Some(AppId::new(format!(r"C:\Apps\{exe}")))
    }

    fn sample_tree() -> HashMap<u32, Process> {
        tree(&[
            (4, 0, "System"),
            (500, 4, "services.exe"),
            (600, 500, "svchost.exe"),
            (700, 600, "SearchIndexer.exe"),
            (1000, 999, "explorer.exe"),
            (1100, 1000, "chrome.exe"),
            (1101, 1100, "chrome.exe"),
            (1200, 600, "WindowsTerminal.exe"),
            (1201, 1200, "pwsh.exe"),
            (1202, 1201, "cargo.exe"),
            (1203, 1202, "rustc.exe"),
            (1300, 1000, "Spotify.exe"),
            (1301, 1300, "Spotify.exe"),
            (1400, 1000, "steam.exe"),
            (1401, 1400, "game.exe"),
            (1500, 1499, "Discord.exe"),
            (1600, 600, "Calculator.exe"),
        ])
    }

    #[test]
    fn helpers_land_on_the_app_with_the_window() {
        let procs = sample_tree();
        let windows = HashSet::from([1100, 1200, 1401]);
        assert_eq!(attribute(&procs, &windows, 1101), app("chrome.exe"));
        assert_eq!(
            attribute(&procs, &windows, 1203),
            app("WindowsTerminal.exe"),
            "a compiler in a terminal counts for the terminal"
        );
        assert_eq!(
            attribute(&procs, &windows, 1401),
            app("game.exe"),
            "a game keeps its own time, not its launcher's"
        );
    }

    #[test]
    fn windowless_apps_count_from_the_launcher_down() {
        let procs = sample_tree();
        let windows = HashSet::new();
        assert_eq!(
            attribute(&procs, &windows, 1301),
            app("Spotify.exe"),
            "a player hidden in the tray"
        );
        assert_eq!(
            attribute(&procs, &windows, 1401),
            app("steam.exe"),
            "without a window the topmost process is the app"
        );
        assert_eq!(
            attribute(&procs, &windows, 1500),
            app("Discord.exe"),
            "an app whose launcher has exited"
        );
    }

    #[test]
    fn services_and_the_shell_are_ignored() {
        let procs = sample_tree();
        let windows = HashSet::from([1000, 1600]);
        assert_eq!(attribute(&procs, &windows, 700), None, "a service");
        assert_eq!(attribute(&procs, &windows, 600), None, "svchost itself");
        assert_eq!(attribute(&procs, &windows, 1000), None, "explorer itself");
        assert_eq!(attribute(&procs, &windows, 4), None);
        assert_eq!(
            attribute(&procs, &windows, 1600),
            app("Calculator.exe"),
            "a store app started by a service counts while it has a window"
        );
        assert_eq!(attribute(&procs, &HashSet::new(), 1600), None);
        assert_eq!(attribute(&procs, &windows, 4242), None, "unknown PID");
    }

    #[test]
    fn a_reused_parent_pid_is_not_followed() {
        let mut procs = sample_tree();
        // Chrome's browser process exited and PID 1100 now belongs to a newer
        // program with a window; the renderer still names 1100 as parent.
        let reused = procs.get_mut(&1100).unwrap();
        reused.created = 100;
        reused.exe_name = "other.exe".into();
        reused.path = Some(r"C:\Apps\other.exe".into());
        let windows = HashSet::from([1100]);
        assert_eq!(attribute(&procs, &windows, 1101), app("chrome.exe"));
    }

    #[test]
    fn unreadable_paths_attribute_nothing() {
        let mut procs = sample_tree();
        procs.get_mut(&1300).unwrap().path = None;
        assert_eq!(attribute(&procs, &HashSet::new(), 1301), None);
    }
}
