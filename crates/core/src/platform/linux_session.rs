//! What the GNOME session offers PC Wellbeing: the bundled Shell extension,
//! an autostart entry, and a tray.
//!
//! GNOME Shell scans for extensions only when the session starts, so an
//! extension installed during a session cannot be turned on until the user
//! logs out and back in (on Wayland the Shell cannot restart in place).
//! [`ShellExtension::request`] then adds it to the enabled list, so it starts
//! with the next session, and reports [`PermissionStatus::NeedsRelogin`].

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use zbus::{Connection, OwnedVariant};

use super::gnome::EXTENSION_UUID;
use crate::paths;
use crate::permissions::{
    AUTOSTART_FLAG, Permission, PermissionError, PermissionId, PermissionStatus,
};

const SHELL_BUS: &str = "org.gnome.Shell";
const SHELL_PATH: &str = "/org/gnome/Shell";
const EXTENSIONS_IFACE: &str = "org.gnome.Shell.Extensions";
/// `ExtensionState.ACTIVE`, called `ENABLED` before GNOME 45.
const STATE_ACTIVE: f64 = 1.0;
const SHELL_SCHEMA: &str = "org.gnome.shell";

const WATCHER_BUS: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";

/// The app ID, used as the autostart entry's file name.
pub const DESKTOP_ID: &str = "io.github.soumadipmishra.PCWellbeing";

pub(super) fn session() -> Result<Connection, PermissionError> {
    zbus::block_on(Connection::session())
        .map_err(|e| PermissionError(format!("the session bus is unreachable: {e}")))
}

/// Calls a method with one string argument.
pub(super) fn call_with<R>(
    conn: &Connection,
    (dest, path, iface): (&str, &str, &str),
    method: &str,
    arg: &str,
) -> Result<R, String>
where
    R: for<'d> zbus::wire::DynamicDeserialize<'d>,
{
    zbus::block_on(async {
        let reply = conn
            .call_method(Some(dest), path, Some(iface), method, &(arg,))
            .await?;
        reply.body().deserialize::<R>()
    })
    .map_err(|e| format!("{dest}.{method}: {e}"))
}

fn property_bool(
    conn: &Connection,
    (dest, path, iface): (&str, &str, &str),
    name: &str,
) -> Option<bool> {
    zbus::block_on(async {
        let reply = conn
            .call_method(
                Some(dest),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(iface, name),
            )
            .await?;
        reply.body().deserialize::<OwnedVariant>()
    })
    .ok()
    .and_then(|v| bool::try_from(&v).ok())
}

/// What GNOME Shell knows about the extension.
#[derive(Clone, Debug, PartialEq)]
enum ShellView {
    /// No GNOME Shell on the session bus.
    Unreachable,
    /// The Shell has not loaded it, because it was installed after login or
    /// not at all.
    Unknown,
    Known {
        active: bool,
        /// Where the Shell loaded it from.
        path: Option<PathBuf>,
    },
}

fn shell_view(conn: &Connection) -> ShellView {
    let info: HashMap<String, OwnedVariant> = match call_with(
        conn,
        (SHELL_BUS, SHELL_PATH, EXTENSIONS_IFACE),
        "GetExtensionInfo",
        EXTENSION_UUID,
    ) {
        Ok(info) => info,
        Err(_) => return ShellView::Unreachable,
    };
    if info.is_empty() {
        return ShellView::Unknown;
    }
    let state = info.get("state").and_then(|v| f64::try_from(v).ok());
    // Older Shells have no "enabled" key; their state says it all.
    let enabled = info
        .get("enabled")
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(true);
    let path = info
        .get("path")
        .and_then(|v| String::try_from(v.clone()).ok())
        .map(PathBuf::from);
    ShellView::Known {
        active: enabled && state == Some(STATE_ACTIVE),
        path,
    }
}

/// `~/.local/share/gnome-shell/extensions`.
fn user_extensions_dir() -> io::Result<PathBuf> {
    Ok(paths::data_home()?.join("gnome-shell/extensions"))
}

/// Whether the extension's files are anywhere the Shell looks at login.
fn installed() -> bool {
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let mut dirs: Vec<PathBuf> = system
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join("gnome-shell/extensions"))
        .collect();
    dirs.extend(user_extensions_dir().ok());
    dirs.iter()
        .any(|d| d.join(EXTENSION_UUID).join("metadata.json").is_file())
}

fn gsettings(args: &[&str]) -> Result<String, PermissionError> {
    let output = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| PermissionError(format!("could not run gsettings: {e}")))?;
    if !output.status.success() {
        return Err(PermissionError(format!(
            "gsettings {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn shell_list(key: &str) -> Result<Vec<String>, PermissionError> {
    Ok(parse_strv(&gsettings(&["get", SHELL_SCHEMA, key])?))
}

/// Parses a GVariant string array as gsettings prints it, such as
/// `['a@b', 'c@d']` or `@as []`. Extension UUIDs never contain quotes or
/// commas.
fn parse_strv(text: &str) -> Vec<String> {
    let text = text.trim();
    let text = text.strip_prefix("@as").unwrap_or(text).trim();
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or("");
    inner
        .split(',')
        .map(|item| item.trim().trim_matches(|c| c == '\'' || c == '"'))
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn format_strv(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("'{i}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// Adds the extension to `enabled-extensions` and takes it off
/// `disabled-extensions`, as GNOME's own enable does, so the Shell turns it
/// on at the next login.
fn enable_at_next_login() -> Result<(), PermissionError> {
    let mut enabled = shell_list("enabled-extensions")?;
    if !enabled.iter().any(|u| u == EXTENSION_UUID) {
        enabled.push(EXTENSION_UUID.to_owned());
        gsettings(&[
            "set",
            SHELL_SCHEMA,
            "enabled-extensions",
            &format_strv(&enabled),
        ])?;
    }
    let disabled = shell_list("disabled-extensions")?;
    if disabled.iter().any(|u| u == EXTENSION_UUID) {
        let kept: Vec<String> = disabled
            .into_iter()
            .filter(|u| u != EXTENSION_UUID)
            .collect();
        gsettings(&[
            "set",
            SHELL_SCHEMA,
            "disabled-extensions",
            &format_strv(&kept),
        ])?;
    }
    Ok(())
}

/// Whether every file under `src` exists with the same bytes under `dst`.
fn same_tree(src: &Path, dst: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if !target.is_dir() || !same_tree(&entry.path(), &target)? {
                return Ok(false);
            }
        } else if !target.is_file() || fs::read(entry.path())? != fs::read(&target)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Installs the folder `src` as `dir/name`, replacing an older copy, for
/// the Shell extension and the KWin script. Returns whether anything
/// changed. Temporary copies are kept outside `dir`, where the Shell or
/// KWin would mistake them for extensions or scripts.
pub(super) fn install(src: &Path, dir: &Path, name: &str) -> io::Result<bool> {
    let dest = dir.join(name);
    if dest.is_dir() && same_tree(src, &dest)? {
        return Ok(false);
    }
    fs::create_dir_all(dir)?;
    let staging = dir.parent().unwrap_or(dir);
    let pid = std::process::id();
    let new = staging.join(format!(".{name}.new-{pid}"));
    let old = staging.join(format!(".{name}.old-{pid}"));
    for leftover in [&new, &old] {
        if leftover.exists() {
            fs::remove_dir_all(leftover)?;
        }
    }
    copy_tree(src, &new)?;
    if dest.exists() {
        fs::rename(&dest, &old)?;
        fs::rename(&new, &dest)?;
        fs::remove_dir_all(&old)?;
    } else {
        fs::rename(&new, &dest)?;
    }
    Ok(true)
}

/// The bundled GNOME Shell extension that reports the focused app.
pub struct ShellExtension {
    source: Option<PathBuf>,
}

impl ShellExtension {
    /// `source` is the extension folder shipped with the app.
    pub fn new(source: Option<PathBuf>) -> Self {
        Self { source }
    }

    fn status_with(&self, conn: &Connection) -> PermissionStatus {
        match shell_view(conn) {
            ShellView::Known { active: true, .. } => PermissionStatus::Granted,
            ShellView::Unknown
                if installed()
                    && shell_list("enabled-extensions")
                        .is_ok_and(|list| list.iter().any(|u| u == EXTENSION_UUID)) =>
            {
                PermissionStatus::NeedsRelogin
            }
            _ => PermissionStatus::Missing,
        }
    }
}

impl Permission for ShellExtension {
    fn id(&self) -> PermissionId {
        PermissionId::ShellExtension
    }

    fn status(&self) -> PermissionStatus {
        session().map_or(PermissionStatus::Missing, |conn| self.status_with(&conn))
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        let conn = session()?;
        let view = shell_view(&conn);
        if view == ShellView::Unreachable {
            return Err(PermissionError(
                "GNOME Shell is not running. PC Wellbeing needs GNOME to see which app is focused."
                    .into(),
            ));
        }

        let user_dir = user_extensions_dir()?;
        // A copy installed for all users (by a package) is left alone.
        let system_copy =
            matches!(&view, ShellView::Known { path: Some(p), .. } if !p.starts_with(&user_dir));
        let mut changed = false;
        if !system_copy {
            match &self.source {
                Some(src) => changed = install(src, &user_dir, EXTENSION_UUID)?,
                None if !installed() => {
                    return Err(PermissionError(
                        "this build of PC Wellbeing does not include the GNOME extension".into(),
                    ));
                }
                None => {}
            }
        }

        if gsettings(&["get", SHELL_SCHEMA, "disable-user-extensions"])? == "true" {
            gsettings(&["set", SHELL_SCHEMA, "disable-user-extensions", "false"])?;
        }

        let ShellView::Known { active, .. } = view else {
            enable_at_next_login()?;
            return Ok(PermissionStatus::NeedsRelogin);
        };
        if changed && !active {
            // Load the new files in place of a broken or outdated copy.
            let _: Result<(), String> = call_with(
                &conn,
                (SHELL_BUS, SHELL_PATH, EXTENSIONS_IFACE),
                "ReloadExtension",
                EXTENSION_UUID,
            );
        }
        let enabled: bool = call_with(
            &conn,
            (SHELL_BUS, SHELL_PATH, EXTENSIONS_IFACE),
            "EnableExtension",
            EXTENSION_UUID,
        )
        .map_err(PermissionError)?;
        if !enabled {
            enable_at_next_login()?;
            return Ok(PermissionStatus::NeedsRelogin);
        }
        // The Shell turns it on asynchronously.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let status = self.status_with(&conn);
            if status == PermissionStatus::Granted || Instant::now() >= deadline {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Starting at login through an entry in `~/.config/autostart`.
pub struct Autostart {
    executable: PathBuf,
}

impl Autostart {
    pub fn new(executable: PathBuf) -> Self {
        Self { executable }
    }

    fn entry_path() -> io::Result<PathBuf> {
        Ok(paths::config_home()?
            .join("autostart")
            .join(format!("{DESKTOP_ID}.desktop")))
    }
}

/// The autostart entry that starts `executable` hidden in the tray.
fn autostart_entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=PC Wellbeing\n\
         Comment=Tracks screen time in the background\n\
         Exec={} {AUTOSTART_FLAG}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        quote_exec_arg(&executable.to_string_lossy())
    )
}

/// Quotes one argument of a desktop entry's `Exec` key: inside double
/// quotes, `"`, `` ` ``, `$` and `\` are escaped with a backslash, `%` is
/// doubled, and the string escaping of the file then doubles backslashes.
fn quote_exec_arg(arg: &str) -> String {
    let mut out = String::from("\"");
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Escapes a string value of a desktop entry.
fn escape_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\n', "\\n")
}

/// Undoes the escaping of a string value of a desktop entry.
fn unescape_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The raw value of `key` in the `[Desktop Entry]` group.
fn main_group_value<'a>(contents: &'a str, key: &str) -> Option<&'a str> {
    let mut in_main = false;
    for line in contents.lines().map(str::trim) {
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim());
        }
    }
    None
}

/// The program an entry's `Exec` key starts: its first argument, unquoted
/// as [`quote_exec_arg`] quotes it.
fn exec_program(contents: &str) -> Option<PathBuf> {
    let exec = unescape_string(main_group_value(contents, "Exec")?);
    let exec = exec.trim_start();
    let mut program = String::new();
    if let Some(quoted) = exec.strip_prefix('"') {
        let mut chars = quoted.chars();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => program.push(chars.next()?),
                c => program.push(c),
            }
        }
    } else {
        program.extend(exec.chars().take_while(|c| !c.is_whitespace()));
    }
    let program = program.replace("%%", "%");
    (!program.is_empty()).then(|| PathBuf::from(program))
}

/// Whether an autostart entry is turned on: GNOME skips entries that are
/// hidden or have `X-GNOME-Autostart-enabled=false`.
fn entry_enabled(contents: &str) -> bool {
    main_group_value(contents, "Hidden") != Some("true")
        && main_group_value(contents, "X-GNOME-Autostart-enabled") != Some("false")
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Whether an autostart entry is turned on and its program is still there,
/// which it is not once an AppImage is moved or deleted. A program given
/// without a path is looked up in `PATH` at login and is not checked.
fn entry_starts_app(contents: &str) -> bool {
    entry_enabled(contents)
        && exec_program(contents).is_some_and(|p| !p.is_absolute() || is_executable(&p))
}

impl Permission for Autostart {
    fn id(&self) -> PermissionId {
        PermissionId::Autostart
    }

    fn status(&self) -> PermissionStatus {
        match Self::entry_path().and_then(fs::read_to_string) {
            Ok(contents) if entry_starts_app(&contents) => PermissionStatus::Granted,
            _ => PermissionStatus::Missing,
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        let path = Self::entry_path()?;
        let dir = path
            .parent()
            .ok_or_else(|| PermissionError("invalid autostart folder".into()))?;
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{DESKTOP_ID}.desktop.tmp"));
        fs::write(&tmp, autostart_entry(&self.executable))?;
        fs::rename(&tmp, &path)?;
        Ok(self.status())
    }

    fn revoke(&self) -> Result<(), PermissionError> {
        match fs::remove_file(Self::entry_path()?) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// The window class GNOME matches the app's windows to its menu entry by:
/// the app's program name, as in the menu entry of the `.deb`.
const WM_CLASS: &str = "pc-wellbeing";

/// The app-menu entry for an AppImage, which installs none itself.
/// `TryExec` hides the entry once the AppImage is moved or deleted.
fn menu_entry(appimage: &Path, icon: &Path) -> String {
    let appimage_text = appimage.to_string_lossy();
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=PC Wellbeing\n\
         Comment=A calm, local-first digital wellbeing app\n\
         Exec={}\n\
         TryExec={}\n\
         Icon={}\n\
         StartupWMClass={WM_CLASS}\n\
         Categories=Utility;\n\
         Terminal=false\n",
        quote_exec_arg(&appimage_text),
        escape_string(&appimage_text),
        escape_string(&icon.to_string_lossy()),
    )
}

/// Writes `contents` to `path` through a temporary file, unless it already
/// holds them. Returns whether it changed.
fn write_if_changed(path: &Path, contents: &[u8]) -> io::Result<bool> {
    if fs::read(path).is_ok_and(|current| current == contents) {
        return Ok(false);
    }
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no folder"))?;
    fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)?;
    Ok(true)
}

fn install_menu_entry_in(data_home: &Path, appimage: &Path, icon_png: &[u8]) -> io::Result<bool> {
    let icon = data_home
        .join("icons/hicolor/256x256/apps")
        .join(format!("{DESKTOP_ID}.png"));
    let entry = data_home
        .join("applications")
        .join(format!("{DESKTOP_ID}.desktop"));
    // The icon first, so the entry never points at a missing one.
    let icon_changed = write_if_changed(&icon, icon_png)?;
    let entry_changed = write_if_changed(&entry, menu_entry(appimage, &icon).as_bytes())?;
    Ok(icon_changed || entry_changed)
}

/// Adds the running AppImage to the app menu, or points the entry at it
/// again after it was moved. `icon_png` is the 256x256 app icon. Returns
/// whether anything changed.
pub fn install_menu_entry(appimage: &Path, icon_png: &[u8]) -> io::Result<bool> {
    install_menu_entry_in(&paths::data_home()?, appimage, icon_png)
}

/// Whether a tray host is running: on GNOME, the AppIndicator extension
/// that Ubuntu ships. Stock GNOME (Fedora, Arch) has none.
pub fn has_tray() -> bool {
    let Ok(conn) = session() else {
        return true;
    };
    let owned: Result<bool, String> = call_with(
        &conn,
        (
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        ),
        "NameHasOwner",
        WATCHER_BUS,
    );
    match owned {
        Ok(false) => false,
        // A watcher with no host registered shows nothing.
        Ok(true) => property_bool(
            &conn,
            (WATCHER_BUS, WATCHER_PATH, WATCHER_BUS),
            "IsStatusNotifierHostRegistered",
        )
        .unwrap_or(true),
        // Unsure: keep the normal tray behavior.
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_gsettings_lists() {
        assert_eq!(
            parse_strv("['ding@rastersoft.com', 'pc-wellbeing@local']"),
            ["ding@rastersoft.com", "pc-wellbeing@local"]
        );
        assert!(parse_strv("@as []").is_empty());
        assert!(parse_strv("[]").is_empty());
        let list = vec!["a@b".to_owned(), "pc-wellbeing@local".to_owned()];
        assert_eq!(format_strv(&list), "['a@b', 'pc-wellbeing@local']");
        assert_eq!(parse_strv(&format_strv(&list)), list);
    }

    #[test]
    fn autostart_entry_quotes_the_program_and_starts_hidden() {
        let entry = autostart_entry(Path::new("/opt/PC Wellbeing/pc-wellbeing"));
        assert!(entry.contains("Exec=\"/opt/PC Wellbeing/pc-wellbeing\" --autostart\n"));
        assert!(entry_enabled(&entry));
        assert_eq!(quote_exec_arg("/a/$b`c\"d"), r#""/a/\\$b\\`c\\"d""#);
        assert_eq!(quote_exec_arg(r"C:\x 100%"), r#""C:\\\\x 100%%""#);
    }

    #[test]
    fn disabled_autostart_entries_are_recognized() {
        assert!(!entry_enabled("[Desktop Entry]\nHidden=true\n"));
        assert!(!entry_enabled(
            "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"
        ));
        assert!(entry_enabled(
            "[Desktop Entry]\nExec=x\n[Desktop Action a]\nHidden=true\n"
        ));
    }

    #[test]
    fn reads_back_the_program_of_an_entry() {
        for program in [
            "/opt/PC Wellbeing/pc-wellbeing",
            "/home/a/Apps/PC_Wellbeing_0.1.0_amd64.AppImage",
            "/a/$b`c\"d\\e 100%",
        ] {
            let entry = autostart_entry(Path::new(program));
            assert_eq!(exec_program(&entry), Some(PathBuf::from(program)));
        }
        assert_eq!(
            exec_program("[Desktop Entry]\nExec=pc-wellbeing --autostart\n"),
            Some(PathBuf::from("pc-wellbeing"))
        );
        // `\s` is a space, which separates arguments outside quotes.
        assert_eq!(
            exec_program("[Desktop Entry]\nExec=/usr/bin/a\\sb %U\n"),
            Some(PathBuf::from("/usr/bin/a"))
        );
        assert_eq!(
            exec_program("[Desktop Entry]\nExec=\"/unterminated\n"),
            None
        );
        assert_eq!(exec_program("[Desktop Entry]\nName=x\n"), None);
        assert_eq!(
            exec_program("[Desktop Entry]\nName=x\n[Desktop Action a]\nExec=/b\n"),
            None
        );
    }

    #[test]
    fn an_entry_whose_program_is_gone_does_not_start_the_app() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("stale");
        let program = root.join("PC Wellbeing.AppImage");
        let entry = autostart_entry(&program);
        assert!(!entry_starts_app(&entry), "missing program");

        fs::write(&program, "").unwrap();
        assert!(!entry_starts_app(&entry), "not executable");

        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(entry_starts_app(&entry));
        assert!(!entry_starts_app(&entry.replace("=true", "=false")));

        // A program found through PATH is not checked.
        assert!(entry_starts_app("[Desktop Entry]\nExec=pc-wellbeing\n"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_menu_entry_runs_the_appimage_and_hides_once_it_is_gone() {
        let entry = menu_entry(
            Path::new("/home/a/My Apps/PCW.AppImage"),
            Path::new("/home/a/.local/share/icons/x.png"),
        );
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("Exec=\"/home/a/My Apps/PCW.AppImage\"\n"));
        assert!(entry.contains("TryExec=/home/a/My Apps/PCW.AppImage\n"));
        assert!(entry.contains("Icon=/home/a/.local/share/icons/x.png\n"));
        assert!(entry.contains(&format!("StartupWMClass={WM_CLASS}\n")));
        assert_eq!(
            exec_program(&entry),
            Some(PathBuf::from("/home/a/My Apps/PCW.AppImage"))
        );
        assert_eq!(escape_string("a\\b\nc"), "a\\\\b\\nc");
    }

    #[test]
    fn installs_and_moves_the_menu_entry() {
        let data = scratch("menu");
        let entry_path = data.join(format!("applications/{DESKTOP_ID}.desktop"));
        let icon_path = data.join(format!("icons/hicolor/256x256/apps/{DESKTOP_ID}.png"));

        assert!(install_menu_entry_in(&data, Path::new("/a/PCW.AppImage"), b"png").unwrap());
        assert_eq!(fs::read(&icon_path).unwrap(), b"png");
        let entry = fs::read_to_string(&entry_path).unwrap();
        assert_eq!(exec_program(&entry), Some(PathBuf::from("/a/PCW.AppImage")));
        assert!(entry.contains(&format!("Icon={}\n", icon_path.display())));
        assert!(
            !install_menu_entry_in(&data, Path::new("/a/PCW.AppImage"), b"png").unwrap(),
            "unchanged files are left alone"
        );

        assert!(install_menu_entry_in(&data, Path::new("/b/PCW.AppImage"), b"png").unwrap());
        let entry = fs::read_to_string(&entry_path).unwrap();
        assert_eq!(exec_program(&entry), Some(PathBuf::from("/b/PCW.AppImage")));
        // No temporary files are left next to the entry.
        let names: Vec<_> = fs::read_dir(entry_path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
        fs::remove_dir_all(&data).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pcw-session-{name}-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn installs_and_updates_the_extension_files() {
        let root = scratch("install");
        let src = root.join("bundle");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("metadata.json"), "{}").unwrap();
        fs::write(src.join("extension.js"), "v1").unwrap();
        let extensions = root.join("gnome-shell/extensions");

        assert!(install(&src, &extensions, EXTENSION_UUID).unwrap());
        let dest = extensions.join(EXTENSION_UUID);
        assert_eq!(fs::read_to_string(dest.join("extension.js")).unwrap(), "v1");
        assert!(
            !install(&src, &extensions, EXTENSION_UUID).unwrap(),
            "unchanged files are left alone"
        );

        fs::write(src.join("extension.js"), "v2").unwrap();
        assert!(install(&src, &extensions, EXTENSION_UUID).unwrap());
        assert_eq!(fs::read_to_string(dest.join("extension.js")).unwrap(), "v2");
        // Nothing but the extension itself is left in the extensions folder.
        let names: Vec<_> = fs::read_dir(&extensions)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [EXTENSION_UUID]);
        fs::remove_dir_all(&root).unwrap();
    }
}
