//! What KDE Plasma needs for PC Wellbeing: the bundled KWin script that
//! reports the focused app.
//!
//! Unlike a GNOME Shell extension, a KWin script can be turned on during the
//! session: the script is installed to `~/.local/share/kwin/scripts`, enabled
//! in `kwinrc` the way System Settings does it, so KWin loads it at every
//! login, and loaded into the running KWin over D-Bus. It shows in System
//! Settings > Window Management > KWin Scripts, where the user can also turn
//! it off.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use zbus::Connection;

use super::kde::{KWIN_BUS, SCRIPT_ID};
use super::linux_session::{call_with, install, session};
use crate::paths;
use crate::permissions::{Permission, PermissionError, PermissionId, PermissionStatus};

const SCRIPTING: (&str, &str, &str) = (KWIN_BUS, "/Scripting", "org.kde.kwin.Scripting");

/// How long KWin may take to load or unload the script.
const LOAD_TIMEOUT: Duration = Duration::from_secs(3);

/// `~/.local/share/kwin/scripts`.
fn user_scripts_dir() -> io::Result<PathBuf> {
    Ok(paths::data_home()?.join("kwin/scripts"))
}

/// Whether KWin is running the script. Fails when KWin is unreachable.
fn script_loaded(conn: &Connection) -> Result<bool, String> {
    call_with(conn, SCRIPTING, "isScriptLoaded", SCRIPT_ID)
}

/// Waits until KWin reports the script loaded (or unloaded).
fn wait_until_loaded(conn: &Connection, loaded: bool) -> bool {
    let deadline = Instant::now() + LOAD_TIMEOUT;
    loop {
        if script_loaded(conn) == Ok(loaded) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Turns the script on in `kwinrc`, as the KWin Scripts settings page does.
fn enable_in_config() -> Result<(), PermissionError> {
    let key = format!("{SCRIPT_ID}Enabled");
    let args = [
        "--file", "kwinrc", "--group", "Plugins", "--key", &key, "true",
    ];
    let output = Command::new("kwriteconfig6")
        .args(args)
        .output()
        .map_err(|e| PermissionError(format!("could not run kwriteconfig6: {e}")))?;
    if !output.status.success() {
        return Err(PermissionError(format!(
            "kwriteconfig6 failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

/// Loads the installed script and runs it.
///
/// KWin's own `start` finds enabled scripts through KPackage, which keeps
/// its package list for the first 20 seconds after KWin starts, so a script
/// installed then is not found until the next login. Loading the file by
/// path works at any time; KWin ignores the call while the script is already
/// loaded, and `start` then runs every loaded script that is not running.
fn load_and_run(conn: &Connection, main_js: &Path) -> Result<(), PermissionError> {
    let (dest, path, iface) = SCRIPTING;
    let main_js = main_js.to_string_lossy();
    zbus::block_on(async {
        let _: i32 = conn
            .call_method(
                Some(dest),
                path,
                Some(iface),
                "loadScript",
                &(main_js.as_ref(), SCRIPT_ID),
            )
            .await?
            .body()
            .deserialize()?;
        conn.call_method(Some(dest), path, Some(iface), "start", &())
            .await
            .map(drop)
    })
    .map_err(|e: zbus::Error| PermissionError(format!("{dest}: could not load the script: {e}")))
}

/// The bundled KWin script that reports the focused app.
pub struct KwinScript {
    source: Option<PathBuf>,
}

impl KwinScript {
    /// `source` is the script package folder shipped with the app.
    pub fn new(source: Option<PathBuf>) -> Self {
        Self { source }
    }
}

impl Permission for KwinScript {
    fn id(&self) -> PermissionId {
        PermissionId::KwinScript
    }

    fn status(&self) -> PermissionStatus {
        match session().map(|conn| script_loaded(&conn)) {
            Ok(Ok(true)) => PermissionStatus::Granted,
            _ => PermissionStatus::Missing,
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        let conn = session()?;
        let loaded = script_loaded(&conn).map_err(|_| {
            PermissionError(
                "KWin is not running. PC Wellbeing needs KDE Plasma's KWin to see which app is focused."
                    .into(),
            )
        })?;

        let user_dir = user_scripts_dir()?;
        let changed = match &self.source {
            Some(src) => install(src, &user_dir, SCRIPT_ID)?,
            None if user_dir.join(SCRIPT_ID).join("metadata.json").is_file() => false,
            None => {
                return Err(PermissionError(
                    "this build of PC Wellbeing does not include the KWin script".into(),
                ));
            }
        };
        enable_in_config()?;

        // A running copy keeps its old code until it is loaded again.
        if changed && loaded {
            let _: Result<bool, String> = call_with(&conn, SCRIPTING, "unloadScript", SCRIPT_ID);
            wait_until_loaded(&conn, false);
        }
        let main_js = user_dir.join(SCRIPT_ID).join("contents/code/main.js");
        load_and_run(&conn, &main_js)?;
        if wait_until_loaded(&conn, true) {
            Ok(PermissionStatus::Granted)
        } else {
            Err(PermissionError(
                "KWin did not start the script. Check that PC Wellbeing is turned on in System Settings > Window Management > KWin Scripts."
                    .into(),
            ))
        }
    }
}
