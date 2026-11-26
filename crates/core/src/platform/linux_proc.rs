//! Linux: which app every process belongs to, and how much CPU each app uses.
//!
//! GNOME starts every app in its own systemd scope, a cgroup named after the
//! app's desktop ID, such as `app-gnome-org.gnome.Ptyxis-4242.scope` or
//! `app-flatpak-org.mozilla.firefox-1234.scope`, and helper processes stay in
//! their app's scope. So the scope names a process's app, and the scope's
//! `cpu.stat` counts the CPU of all its processes, including ones that have
//! already exited, such as short compiler runs.
//!
//! Units that do not name an app are attributed through the process tree: a
//! terminal tab's shell runs in its own `vte-spawn-*.scope`, but its parent is
//! the terminal, so a `cargo build` in that tab lands on the terminal.
//! Services with no app ancestor, such as PipeWire or the file indexer, are
//! ignored.
//!
//! Apps started by D-Bus activation, such as Ptyxis, get no scope of their
//! own: they run inside the session bus's `dbus.service` next to unrelated
//! services. They are recognized by the processes that own focused windows
//! ([`Attributor::learn_window`]), which the process-tree walk falls back to
//! when no cgroup names an app. Their own processes' CPU cannot be told apart
//! from the bus's, but the work they start in their own units, such as a
//! terminal tab's `ptyxis-spawn-*.scope`, is counted.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::PlatformError;
use crate::model::AppId;

const CGROUP_ROOT: &str = "/sys/fs/cgroup";
const PROC_ROOT: &str = "/proc";
/// How far up the process tree to look for an app.
const MAX_ANCESTORS: usize = 32;
/// How long a missing desktop file is remembered before looking again, so an
/// app installed while the tracker runs is picked up.
const DESKTOP_RECHECK: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnitKind {
    Scope,
    Service,
    Slice,
}

/// What a systemd unit name says about its app.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    id: String,
    /// Who started it, such as `gnome` or `flatpak`; absent when the app
    /// created its own scope, as Chromium-based apps do.
    launcher: Option<String>,
    /// The random part of a scope name, usually the launched process ID.
    launch: Option<String>,
    /// Flatpak and Snap scope names carry a verified app ID.
    sandboxed: bool,
}

/// Parses unit names following systemd's desktop-environment convention,
/// `app[-<launcher>]-<ApplicationID>-<RANDOM>.scope` and
/// `app[-<launcher>]-<ApplicationID>[@<RANDOM>].service`, where dashes inside
/// a part are escaped as `\x2d`. Also understands the slices D-Bus-activated
/// apps run in and Snap's `snap.<snap>.<app>-<uuid>.scope`.
fn parse_unit(name: &str) -> Option<Unit> {
    if let Some(snap) = name
        .strip_prefix("snap.")
        .and_then(|n| n.strip_suffix(".scope"))
    {
        return parse_snap(snap);
    }
    let (stem, kind) = if let Some(stem) = name.strip_suffix(".scope") {
        (stem, UnitKind::Scope)
    } else if let Some(stem) = name.strip_suffix(".service") {
        (
            stem.split_once('@').map_or(stem, |(s, _)| s),
            UnitKind::Service,
        )
    } else {
        (name.strip_suffix(".slice")?, UnitKind::Slice)
    };
    let parts: Vec<&str> = stem.strip_prefix("app-")?.split('-').collect();
    let (launcher, id, launch) = match (kind, parts.as_slice()) {
        (UnitKind::Scope, [launcher, id, launch]) => (Some(*launcher), *id, Some(*launch)),
        (UnitKind::Scope, [id, launch]) => (None, *id, Some(*launch)),
        (UnitKind::Service | UnitKind::Slice, [launcher, id]) => (Some(*launcher), *id, None),
        (UnitKind::Service | UnitKind::Slice, [id]) => (None, *id, None),
        _ => return None,
    };
    let id = unescape(id);
    // D-Bus-activated apps: `app-dbus\x2d:1.2\x2dorg.gnome.Nautilus.slice`.
    let id = match id.strip_prefix("dbus-:") {
        Some(rest) => rest.split_once('-')?.1.to_owned(),
        None => id,
    };
    valid_id(&id).then(|| Unit {
        id,
        launcher: launcher.map(unescape),
        launch: launch.map(str::to_owned),
        sandboxed: launcher == Some("flatpak"),
    })
}

/// `firefox.firefox-<uuid>` (after `snap.`) is desktop ID `firefox_firefox`.
fn parse_snap(rest: &str) -> Option<Unit> {
    let (snap, app_and_uuid) = rest.split_once('.')?;
    let app = app_and_uuid.match_indices('-').find_map(|(i, _)| {
        let uuid = &app_and_uuid[i + 1..];
        let random = uuid.len() >= 8 && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        random.then(|| &app_and_uuid[..i])
    })?;
    let id = format!("{snap}_{app}");
    valid_id(&id).then(|| Unit {
        id,
        launcher: Some("snap".to_owned()),
        launch: None,
        sandboxed: true,
    })
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\']) && id != "." && id != ".."
}

/// Undoes systemd's `\xNN` escaping.
fn unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && bytes.get(i + 1) == Some(&b'x')
            && let Some(byte) = s
                .get(i + 2..i + 4)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(byte);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Looks up installed desktop files, so units that are not apps, such as
/// `app-gnome\x2dsession\x2dmanager.slice`, are not mistaken for one, and
/// hidden aliases resolve to the app they stand for.
#[derive(Debug)]
struct DesktopIds {
    dirs: Vec<PathBuf>,
    /// The resolved app ID per desktop ID, `None` for no desktop file.
    cache: HashMap<String, (Option<String>, Instant)>,
}

/// The `[Desktop Entry]` keys that tie an entry to its windows.
#[derive(Debug, Default, PartialEq, Eq)]
struct DesktopEntry {
    no_display: bool,
    startup_wm_class: Option<String>,
}

impl DesktopEntry {
    fn parse(text: &str) -> Self {
        let mut entry = Self::default();
        let mut in_main_group = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_main_group = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_main_group) else {
                continue;
            };
            match key.trim() {
                "NoDisplay" => entry.no_display = value.trim() == "true",
                "StartupWMClass" => entry.startup_wm_class = Some(value.trim().to_owned()),
                _ => {}
            }
        }
        entry
    }
}

impl DesktopIds {
    /// The `applications` directories from the XDG base directory spec.
    fn from_env() -> Self {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
        let data_home = var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/share")));
        let data_dirs =
            var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let dirs = data_home
            .into_iter()
            .chain(std::env::split_paths(&data_dirs))
            .map(|dir| dir.join("applications"))
            .collect();
        Self::new(dirs)
    }

    fn new(dirs: Vec<PathBuf>) -> Self {
        Self {
            dirs,
            cache: HashMap::new(),
        }
    }

    /// The app ID desktop ID `id` stands for, or `None` if no desktop file
    /// has that ID. Usually `id` itself; but a hidden entry whose window
    /// class matches one visible entry resolves to that entry, the one GNOME
    /// reports for the windows. Chrome ships such an alias,
    /// `com.google.Chrome`, and names its own scope after it.
    fn resolve(&mut self, id: &str) -> Option<String> {
        if let Some((resolved, checked)) = self.cache.get(id)
            && (resolved.is_some() || checked.elapsed() < DESKTOP_RECHECK)
        {
            return resolved.clone();
        }
        let resolved = self.entry(id).map(|entry| {
            self.visible_match(id, &entry)
                .unwrap_or_else(|| id.to_owned())
        });
        self.cache
            .insert(id.to_owned(), (resolved.clone(), Instant::now()));
        resolved
    }

    /// The entry with desktop ID `id`, from the first directory that has it.
    fn entry(&self, id: &str) -> Option<DesktopEntry> {
        let file = format!("{id}.desktop");
        let path = self
            .dirs
            .iter()
            .map(|dir| dir.join(&file))
            .find(|path| path.is_file())?;
        Some(DesktopEntry::parse(
            &fs::read_to_string(path).unwrap_or_default(),
        ))
    }

    /// For a hidden entry, the visible entry with the same window class: the
    /// one named after the class, or else the only one.
    fn visible_match(&self, id: &str, entry: &DesktopEntry) -> Option<String> {
        let class = entry
            .startup_wm_class
            .as_deref()
            .filter(|_| entry.no_display)?;
        let mut seen = std::collections::HashSet::new();
        let mut matches = Vec::new();
        for dir in &self.dirs {
            let Ok(files) = fs::read_dir(dir) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name();
                let Some(other) = name.to_str().and_then(|n| n.strip_suffix(".desktop")) else {
                    continue;
                };
                // An earlier directory's file overrides a later one's.
                if !seen.insert(other.to_owned()) || other == id {
                    continue;
                }
                let text = fs::read_to_string(file.path()).unwrap_or_default();
                let candidate = DesktopEntry::parse(&text);
                if !candidate.no_display && candidate.startup_wm_class.as_deref() == Some(class) {
                    matches.push(other.to_owned());
                }
            }
        }
        if let Some(named) = matches.iter().find(|m| *m == class) {
            return Some(named.clone());
        }
        match matches.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }
}

/// Maps processes and cgroups of the current user to apps.
#[derive(Debug)]
pub struct Attributor {
    cgroup_root: PathBuf,
    proc_root: PathBuf,
    /// The user's systemd manager cgroup, such as
    /// `/user.slice/user-1000.slice/user@1000.service`.
    manager: String,
    desktop: DesktopIds,
    /// Processes that own a window, with their start time (so a reused PID
    /// is not mistaken for the window's process) and the window's app.
    windows: HashMap<u32, (u64, AppId)>,
}

impl Attributor {
    pub fn new() -> Result<Self, PlatformError> {
        let uid = fs::metadata(Path::new(PROC_ROOT).join("self"))
            .map_err(|e| PlatformError(format!("reading {PROC_ROOT}/self: {e}")))?
            .uid();
        Self::with_roots(
            CGROUP_ROOT.into(),
            PROC_ROOT.into(),
            format!("/user.slice/user-{uid}.slice/user@{uid}.service"),
            DesktopIds::from_env(),
        )
    }

    fn with_roots(
        cgroup_root: PathBuf,
        proc_root: PathBuf,
        manager: String,
        desktop: DesktopIds,
    ) -> Result<Self, PlatformError> {
        if !cgroup_root.join("cgroup.controllers").is_file() {
            return Err(PlatformError(format!(
                "cgroup v2 is not mounted at {}",
                cgroup_root.display()
            )));
        }
        let attributor = Self {
            cgroup_root,
            proc_root,
            manager,
            desktop,
            windows: HashMap::new(),
        };
        if !attributor.manager_dir().is_dir() {
            return Err(PlatformError(format!(
                "no systemd user manager cgroup at {}",
                attributor.manager_dir().display()
            )));
        }
        Ok(attributor)
    }

    fn manager_dir(&self) -> PathBuf {
        self.cgroup_dir(&self.manager)
    }

    fn cgroup_dir(&self, path: &str) -> PathBuf {
        self.cgroup_root.join(path.trim_start_matches('/'))
    }

    /// The app a cgroup path such as
    /// `/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-firefox-42.scope`
    /// belongs to, judged by its unit names alone.
    pub fn app_for_cgroup(&mut self, path: &str) -> Option<AppId> {
        let rest = path.strip_prefix(&self.manager)?;
        let mut dir = self.manager_dir();
        for name in rest.split('/').filter(|n| !n.is_empty()) {
            if let Some(app) = self.app_for_unit(&dir, name) {
                return Some(app);
            }
            dir.push(name);
        }
        None
    }

    /// The app a process belongs to: its own cgroup's app, or the app of
    /// the window it owns, or else the nearest ancestor process's.
    pub fn app_for_pid(&mut self, pid: u32) -> Option<AppId> {
        let init = format!("{}/init.scope", self.manager);
        let mut pid = pid;
        for _ in 0..MAX_ANCESTORS {
            let cgroup = self.cgroup_of(pid)?;
            if cgroup == init || !cgroup.starts_with(&self.manager) {
                return None;
            }
            // Scopes come first: a browser's main process owns the windows of
            // its web apps too, and must stay the browser.
            if let Some(app) = self.app_for_cgroup(&cgroup) {
                return Some(app);
            }
            if let Some(app) = self.window_app(pid) {
                return Some(app);
            }
            pid = self.parent_of(pid).filter(|&ppid| ppid > 1)?;
        }
        None
    }

    /// Remembers that process `pid` owns a focused window of `app`.
    pub fn learn_window(&mut self, pid: u32, app: &AppId) {
        if self
            .windows
            .get(&pid)
            .is_some_and(|(_, known)| known == app)
        {
            return;
        }
        if let Some(start) = self.start_time(pid) {
            self.windows.insert(pid, (start, app.clone()));
        }
    }

    /// Drops window processes that have exited.
    pub fn forget_exited_windows(&mut self) {
        let alive: Vec<u32> = self
            .windows
            .iter()
            .filter(|(pid, (start, _))| self.start_time(**pid) == Some(*start))
            .map(|(pid, _)| *pid)
            .collect();
        self.windows.retain(|pid, _| alive.contains(pid));
    }

    fn window_app(&mut self, pid: u32) -> Option<AppId> {
        let (start, app) = self.windows.get(&pid)?;
        if self.start_time(pid) == Some(*start) {
            return Some(app.clone());
        }
        self.windows.remove(&pid);
        None
    }

    /// The app unit `name` inside cgroup directory `parent` names, if any.
    fn app_for_unit(&mut self, parent: &Path, name: &str) -> Option<AppId> {
        let unit = parse_unit(name)?;
        // Chromium-based apps move their main process into a scope of their
        // own, `app-com.google.Chrome-<pid>.scope`, next to the launcher's
        // `app-gnome-google\x2dchrome-<pid>.scope`. The launcher's name is
        // the desktop ID the focused window reports, so it wins.
        let unit = match (&unit.launcher, &unit.launch) {
            (None, Some(launch)) => launcher_sibling(parent, launch).unwrap_or(unit),
            _ => unit,
        };
        if unit.sandboxed {
            return Some(AppId::new(unit.id));
        }
        self.desktop.resolve(&unit.id).map(AppId::new)
    }

    /// The app of a unit that does not name one, such as a terminal tab's
    /// `vte-spawn-*.scope`, from one of its processes: the window it owns, or
    /// else its parent's app.
    fn owner_of_unit(&mut self, path: &str) -> Option<AppId> {
        let procs = fs::read_to_string(self.cgroup_dir(path).join("cgroup.procs")).ok()?;
        let pid: u32 = procs.lines().find_map(|line| line.trim().parse().ok())?;
        if let Some(app) = self.window_app(pid) {
            return Some(app);
        }
        let ppid = self.parent_of(pid).filter(|&ppid| ppid > 1)?;
        self.app_for_pid(ppid)
    }

    fn cgroup_of(&self, pid: u32) -> Option<String> {
        let text = fs::read_to_string(self.proc_root.join(pid.to_string()).join("cgroup")).ok()?;
        text.lines()
            .find_map(|line| line.strip_prefix("0::"))
            .map(|path| path.trim().to_owned())
    }

    fn parent_of(&self, pid: u32) -> Option<u32> {
        self.stat_field(pid, 1)
    }

    /// When the process started, in clock ticks since boot.
    fn start_time(&self, pid: u32) -> Option<u64> {
        self.stat_field(pid, 19)
    }

    /// Field `index` of `/proc/<pid>/stat`, counting the state field as 0.
    fn stat_field<T: std::str::FromStr>(&self, pid: u32, index: usize) -> Option<T> {
        let stat = fs::read_to_string(self.proc_root.join(pid.to_string()).join("stat")).ok()?;
        // The command name may contain spaces and parentheses, so fields are
        // counted from the last ')'.
        let (_, fields) = stat.rsplit_once(')')?;
        fields.split_whitespace().nth(index)?.parse().ok()
    }
}

/// A launcher-made scope in `dir` for the same launch, if one exists.
fn launcher_sibling(dir: &Path, launch: &str) -> Option<Unit> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| parse_unit(entry.ok()?.file_name().to_str()?))
        .find(|unit| unit.launcher.is_some() && unit.launch.as_deref() == Some(launch))
}

fn read_usage_usec(dir: &Path) -> Option<u64> {
    let stat = fs::read_to_string(dir.join("cpu.stat")).ok()?;
    stat.lines()
        .find_map(|line| line.strip_prefix("usage_usec "))
        .and_then(|value| value.trim().parse().ok())
}

/// Measures CPU per app from cgroup counters between calls.
#[derive(Debug, Default)]
pub struct CpuMeter {
    /// `usage_usec` of every unit at the last sample.
    previous: HashMap<String, u64>,
    /// Apps of units that do not name one, kept once found. Units with no
    /// app yet are asked again each sample, since the window that explains
    /// them may be focused later.
    owners: HashMap<String, AppId>,
    last: Option<Instant>,
}

impl CpuMeter {
    pub fn new() -> Self {
        Self::default()
    }

    /// CPU per app since the previous call, in percent of one core, with an
    /// entry for every running app, idle ones included. The first call only
    /// takes a baseline and returns nothing.
    pub fn sample(
        &mut self,
        attributor: &mut Attributor,
    ) -> Result<BTreeMap<AppId, f64>, PlatformError> {
        self.sample_at(attributor, Instant::now())
    }

    fn sample_at(
        &mut self,
        attributor: &mut Attributor,
        now: Instant,
    ) -> Result<BTreeMap<AppId, f64>, PlatformError> {
        let root = attributor.manager_dir();
        let entries = fs::read_dir(&root)
            .map_err(|e| PlatformError(format!("reading {}: {e}", root.display())))?;
        let mut units = Vec::new();
        let manager = attributor.manager.clone();
        self.collect(attributor, &root, &manager, entries, &mut units);

        let elapsed = self.last.replace(now).map(|last| now.duration_since(last));
        let mut current = HashMap::with_capacity(units.len());
        let mut cpu = BTreeMap::new();
        for (path, owner) in units {
            let Some(usage) = read_usage_usec(&attributor.cgroup_dir(&path)) else {
                continue;
            };
            // A unit seen for the first time only sets its baseline.
            if let (Some(elapsed), Some(app), Some(&before)) =
                (elapsed, owner, self.previous.get(&path))
            {
                let delta = usage.saturating_sub(before) as f64;
                let percent = delta / elapsed.as_micros().max(1) as f64 * 100.0;
                *cpu.entry(app).or_insert(0.0) += percent;
            }
            current.insert(path, usage);
        }
        self.previous = current;
        self.owners
            .retain(|path, _| self.previous.contains_key(path));
        Ok(cpu)
    }

    /// Finds every app unit and every leaf unit below `dir`.
    fn collect(
        &mut self,
        attributor: &mut Attributor,
        dir: &Path,
        dir_path: &str,
        entries: fs::ReadDir,
        units: &mut Vec<(String, Option<AppId>)>,
    ) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let path = format!("{dir_path}/{name}");
            if name == "init.scope" {
                continue;
            }
            if let Some(app) = attributor.app_for_unit(dir, &name) {
                units.push((path, Some(app)));
            } else if name.ends_with(".scope") || name.ends_with(".service") {
                let owner = match self.owners.get(&path) {
                    Some(owner) => Some(owner.clone()),
                    None => {
                        let owner = attributor.owner_of_unit(&path);
                        if let Some(app) = &owner {
                            self.owners.insert(path.clone(), app.clone());
                        }
                        owner
                    }
                };
                units.push((path, owner));
            } else if let Ok(children) = fs::read_dir(entry.path()) {
                self.collect(attributor, &entry.path(), &path, children, units);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(id: &str, launcher: Option<&str>, launch: Option<&str>, sandboxed: bool) -> Unit {
        Unit {
            id: id.into(),
            launcher: launcher.map(Into::into),
            launch: launch.map(Into::into),
            sandboxed,
        }
    }

    #[test]
    fn parses_unit_names() {
        let cases = [
            (
                r"app-gnome-google\x2dchrome-360737.scope",
                unit("google-chrome", Some("gnome"), Some("360737"), false),
            ),
            (
                "app-com.google.Chrome-360737.scope",
                unit("com.google.Chrome", None, Some("360737"), false),
            ),
            (
                "app-flatpak-com.mattjakeman.ExtensionManager-2105375649.scope",
                unit(
                    "com.mattjakeman.ExtensionManager",
                    Some("flatpak"),
                    Some("2105375649"),
                    true,
                ),
            ),
            (
                "app-org.gnome.Terminal.slice",
                unit("org.gnome.Terminal", None, None, false),
            ),
            (
                r"app-dbus\x2d:1.2\x2dorg.gnome.Nautilus.slice",
                unit("org.gnome.Nautilus", None, None, false),
            ),
            (
                "app-gnome-org.gnome.Foo@12.service",
                unit("org.gnome.Foo", Some("gnome"), None, false),
            ),
            (
                "snap.code-insiders.code-insiders-0b6e2c1d-8f3a-4c55-9d0e-1a2b3c4d5e6f.scope",
                unit("code-insiders_code-insiders", Some("snap"), None, true),
            ),
        ];
        for (name, expected) in cases {
            assert_eq!(parse_unit(name), Some(expected), "{name}");
        }
        for name in [
            "app.slice",
            "pipewire.service",
            "vte-spawn-7c1f.scope",
            "init.scope",
            "snap.snapd-desktop-integration.snapd-desktop-integration.service",
            "app-gnome-a-b-c-d.scope",
            "app-gnome-..-1.scope",
        ] {
            assert_eq!(parse_unit(name), None, "{name}");
        }
    }

    #[test]
    fn unescapes_systemd_names() {
        assert_eq!(unescape(r"google\x2dchrome"), "google-chrome");
        assert_eq!(unescape(r"bad\x2"), r"bad\x2");
        assert_eq!(unescape(r"a\xzzb"), r"a\xzzb");
    }

    /// A fake `/sys/fs/cgroup`, `/proc` and `applications` directory.
    struct Fixture {
        root: PathBuf,
    }

    const MANAGER: &str = "/user.slice/user-1000.slice/user@1000.service";
    const APPS: &str = "/user.slice/user-1000.slice/user@1000.service/app.slice";

    impl Fixture {
        fn new() -> Self {
            let nanos = jiff::Timestamp::now().as_nanosecond();
            let root =
                std::env::temp_dir().join(format!("pcw-proc-{}-{nanos}", std::process::id()));
            fs::create_dir_all(root.join("cgroup")).unwrap();
            fs::write(root.join("cgroup/cgroup.controllers"), "cpu memory\n").unwrap();
            fs::create_dir_all(root.join("applications")).unwrap();
            // Chrome ships a visible entry and a hidden alias for the same
            // windows, as installed by its Debian package.
            let desktop_files = [
                (
                    "google-chrome",
                    "[Desktop Entry]\nName=Google Chrome\nStartupWMClass=google-chrome\n",
                ),
                (
                    "com.google.Chrome",
                    "[Desktop Entry]\nName=Google Chrome\nStartupWMClass=google-chrome\n\
                     NoDisplay=true\n\n[Desktop Action new-window]\nName=New Window\n",
                ),
                ("org.gnome.Ptyxis", ""),
            ];
            for (id, text) in desktop_files {
                fs::write(root.join(format!("applications/{id}.desktop")), text).unwrap();
            }
            let fixture = Self { root };
            fixture.process(1000, 1, &format!("{MANAGER}/init.scope"));
            fixture
        }

        fn unit(&self, path: &str, pids: &[u32]) {
            let dir = self.root.join("cgroup").join(path.trim_start_matches('/'));
            fs::create_dir_all(&dir).unwrap();
            let procs: String = pids.iter().map(|p| format!("{p}\n")).collect();
            fs::write(dir.join("cgroup.procs"), procs).unwrap();
            self.usage(path, 0);
        }

        fn usage(&self, path: &str, usec: u64) {
            let dir = self.root.join("cgroup").join(path.trim_start_matches('/'));
            fs::write(
                dir.join("cpu.stat"),
                format!("usage_usec {usec}\nuser_usec {usec}\nsystem_usec 0\n"),
            )
            .unwrap();
        }

        fn process(&self, pid: u32, ppid: u32, cgroup: &str) {
            self.process_started(pid, ppid, cgroup, 5000);
        }

        fn process_started(&self, pid: u32, ppid: u32, cgroup: &str, start: u64) {
            let dir = self.root.join("proc").join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("stat"),
                format!(
                    "{pid} (odd (name) x) S {ppid} {pid} {pid} 0 -1 4194304 \
                     0 0 0 0 0 0 0 0 20 0 1 0 {start} 0 0\n"
                ),
            )
            .unwrap();
            fs::write(dir.join("cgroup"), format!("0::{cgroup}\n")).unwrap();
        }

        fn attributor(&self) -> Attributor {
            Attributor::with_roots(
                self.root.join("cgroup"),
                self.root.join("proc"),
                MANAGER.into(),
                DesktopIds::new(vec![self.root.join("applications")]),
            )
            .unwrap()
        }

        /// The attribution table from the plan, as a fake process tree.
        fn desktop() -> Self {
            let f = Self::new();
            let chrome_gnome = format!(r"{APPS}/app-gnome-google\x2dchrome-100.scope");
            let chrome_own = format!("{APPS}/app-com.google.Chrome-100.scope");
            let terminal = format!("{APPS}/app-gnome-org.gnome.Ptyxis-200.scope");
            let tab = format!("{APPS}/vte-spawn-3f2a.scope");
            let flatpak = format!("{APPS}/app-flatpak-org.mozilla.firefox-12345.scope");
            let pipewire = format!("{APPS}/pipewire.service");
            let session = format!(
                r"{APPS}/app-gnome\x2dsession\x2dmanager.slice/gnome-session-manager@ubuntu.service"
            );
            let indexer = format!("{MANAGER}/background.slice/localsearch-3.service");

            f.unit(&chrome_gnome, &[101]);
            f.unit(&chrome_own, &[100, 102]);
            f.unit(&terminal, &[200]);
            f.unit(&tab, &[300, 301]);
            f.unit(&flatpak, &[400]);
            f.unit(&pipewire, &[500]);
            f.unit(&session, &[600]);
            f.unit(&indexer, &[700]);

            f.process(100, 1000, &chrome_own);
            f.process(101, 100, &chrome_gnome);
            f.process(102, 100, &chrome_own);
            f.process(200, 1000, &terminal);
            f.process(300, 200, &tab);
            f.process(301, 300, &tab);
            f.process(400, 1000, &flatpak);
            f.process(500, 1000, &pipewire);
            f.process(600, 1000, &session);
            f.process(700, 1000, &indexer);
            f.process(900, 1, "/system.slice/cron.service");
            f
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn attributes_processes_like_the_plan_table() {
        let f = Fixture::desktop();
        let mut a = f.attributor();
        let app = |id: &str| Some(AppId::new(id));
        // Browser helpers, and Chrome's self-made scope, land on the browser.
        assert_eq!(a.app_for_pid(101), app("google-chrome"));
        assert_eq!(a.app_for_pid(102), app("google-chrome"));
        // `cargo` in a terminal tab lands on the terminal.
        assert_eq!(a.app_for_pid(301), app("org.gnome.Ptyxis"));
        // A Flatpak app on its ID, with no desktop file needed.
        assert_eq!(a.app_for_pid(400), app("org.mozilla.firefox"));
        // Services with no app ancestor, the user manager and other users'
        // or system processes land nowhere.
        for pid in [500, 600, 700, 1000, 900, 4242] {
            assert_eq!(a.app_for_pid(pid), None, "pid {pid}");
        }
    }

    #[test]
    fn cpu_is_summed_per_app_across_its_units() {
        let f = Fixture::desktop();
        let mut a = f.attributor();
        let mut meter = CpuMeter::new();
        let t0 = Instant::now();
        assert!(meter.sample_at(&mut a, t0).unwrap().is_empty());

        // Over 5 s: Chrome's two scopes use 0.1 s and 0.15 s, the terminal
        // tab's compiler 4 s, PipeWire 1 s.
        f.usage(
            &format!(r"{APPS}/app-gnome-google\x2dchrome-100.scope"),
            100_000,
        );
        f.usage(&format!("{APPS}/app-com.google.Chrome-100.scope"), 150_000);
        f.usage(&format!("{APPS}/vte-spawn-3f2a.scope"), 4_000_000);
        f.usage(&format!("{APPS}/pipewire.service"), 1_000_000);
        // A unit that appears between samples only sets its baseline.
        let late = format!("{APPS}/app-gnome-org.gnome.Ptyxis-201.scope");
        f.unit(&late, &[]);
        f.usage(&late, 9_000_000);

        let cpu = meter
            .sample_at(&mut a, t0 + Duration::from_secs(5))
            .unwrap();
        let expected: BTreeMap<AppId, f64> = [
            (AppId::new("google-chrome"), 5.0),
            (AppId::new("org.gnome.Ptyxis"), 80.0),
            (AppId::new("org.mozilla.firefox"), 0.0),
        ]
        .into();
        assert_eq!(
            cpu.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>()
        );
        for (app, percent) in &expected {
            assert!((cpu[app] - percent).abs() < 1e-9, "{app}: {}", cpu[app]);
        }
    }

    #[test]
    fn hidden_alias_scope_lands_on_the_visible_app() {
        // Chrome moved its main process into its own scope and systemd
        // removed the emptied launcher scope, so no sibling names the app.
        // The scope's hidden desktop entry shares its window class with the
        // visible one, which is the ID GNOME reports for Chrome's windows.
        let f = Fixture::new();
        let chrome = format!("{APPS}/app-com.google.Chrome-7199.scope");
        f.unit(&chrome, &[7199, 7206]);
        f.process(7199, 1000, &chrome);
        f.process(7206, 7199, &chrome);
        let mut a = f.attributor();
        assert_eq!(a.app_for_pid(7206), Some(AppId::new("google-chrome")));

        let mut meter = CpuMeter::new();
        let t0 = Instant::now();
        meter.sample_at(&mut a, t0).unwrap();
        f.usage(&chrome, 500_000);
        let cpu = meter
            .sample_at(&mut a, t0 + Duration::from_secs(5))
            .unwrap();
        assert_eq!(cpu, [(AppId::new("google-chrome"), 10.0)].into());
    }

    #[test]
    fn desktop_aliases_need_a_hidden_entry_and_one_visible_match() {
        let f = Fixture::new();
        let apps = f.root.join("applications");
        let write = |id: &str, text: &str| fs::write(apps.join(format!("{id}.desktop")), text);
        // A visible entry is its own app even when it shares a class.
        write(
            "chrome-beta",
            "[Desktop Entry]\nStartupWMClass=google-chrome\n",
        )
        .unwrap();
        // Two visible matches with none named after the class: ambiguous.
        write(
            "hidden",
            "[Desktop Entry]\nNoDisplay=true\nStartupWMClass=Tool\n",
        )
        .unwrap();
        write("tool-a", "[Desktop Entry]\nStartupWMClass=Tool\n").unwrap();
        write("tool-b", "[Desktop Entry]\nStartupWMClass=Tool\n").unwrap();
        // A class set only in another group does not count.
        write(
            "action-only",
            "[Desktop Entry]\nNoDisplay=true\n[Desktop Action x]\nStartupWMClass=tool-a\n",
        )
        .unwrap();
        // A user's entry overrides the system one of the same name.
        let user = f.root.join("user-applications");
        fs::create_dir_all(&user).unwrap();
        fs::write(
            user.join("tool-b.desktop"),
            "[Desktop Entry]\nNoDisplay=true\n",
        )
        .unwrap();

        let mut ids = DesktopIds::new(vec![apps.clone()]);
        assert_eq!(
            ids.resolve("com.google.Chrome").as_deref(),
            Some("google-chrome")
        );
        assert_eq!(ids.resolve("chrome-beta").as_deref(), Some("chrome-beta"));
        assert_eq!(ids.resolve("hidden").as_deref(), Some("hidden"));
        assert_eq!(ids.resolve("action-only").as_deref(), Some("action-only"));
        assert_eq!(ids.resolve("missing"), None);

        let mut ids = DesktopIds::new(vec![user, apps]);
        assert_eq!(ids.resolve("hidden").as_deref(), Some("tool-a"));
    }

    #[test]
    fn dbus_activated_terminal_is_found_through_its_window() {
        // Ptyxis started by D-Bus activation: the terminal and its agent run
        // in the bus's service next to the bus itself, and each tab gets a
        // `ptyxis-spawn-*.scope`.
        let f = Fixture::new();
        let bus = format!("{MANAGER}/session.slice/dbus.service");
        let tab = format!("{APPS}/ptyxis-spawn-b1b34f8c.scope");
        f.unit(&bus, &[799, 800, 801]);
        f.unit(&tab, &[802, 803]);
        f.process(799, 1000, &bus);
        f.process(800, 1000, &bus);
        f.process(801, 800, &bus);
        f.process(802, 801, &tab);
        f.process(803, 802, &tab);
        let ptyxis = AppId::new("org.gnome.Ptyxis");
        let mut a = f.attributor();
        let mut meter = CpuMeter::new();
        let t0 = Instant::now();
        meter.sample_at(&mut a, t0).unwrap();
        f.usage(&tab, 1_000_000);
        f.usage(&bus, 1_000_000);

        // Before its window is focused, nothing can be said.
        assert_eq!(a.app_for_pid(803), None);
        let cpu = meter
            .sample_at(&mut a, t0 + Duration::from_secs(5))
            .unwrap();
        assert!(cpu.is_empty(), "{cpu:?}");

        a.learn_window(800, &ptyxis);
        assert_eq!(a.app_for_pid(803), Some(ptyxis.clone()));
        assert_eq!(a.app_for_pid(799), None, "the bus itself is no app");
        f.usage(&tab, 3_000_000);
        f.usage(&bus, 9_000_000);
        let cpu = meter
            .sample_at(&mut a, t0 + Duration::from_secs(10))
            .unwrap();
        assert_eq!(cpu.len(), 1, "the shared bus service stays unattributed");
        assert!((cpu[&ptyxis] - 40.0).abs() < 1e-9, "{cpu:?}");

        // The terminal exits and its PID is reused by another process.
        f.process_started(800, 1000, &bus, 9999);
        a.forget_exited_windows();
        assert_eq!(a.app_for_pid(801), None);
    }

    #[test]
    fn missing_cgroup_v2_is_reported() {
        let f = Fixture::new();
        fs::remove_file(f.root.join("cgroup/cgroup.controllers")).unwrap();
        let err = Attributor::with_roots(
            f.root.join("cgroup"),
            f.root.join("proc"),
            MANAGER.into(),
            DesktopIds::new(Vec::new()),
        )
        .unwrap_err();
        assert!(err.0.contains("cgroup v2"), "{err}");
    }
}
