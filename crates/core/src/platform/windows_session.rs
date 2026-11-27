//! Windows permissions: starting at login through the per-user Run key, and
//! notifications, which the user can turn off for all apps or for PC
//! Wellbeing alone in Settings > System > Notifications.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

use super::windows::wide;
use crate::permissions::{
    AUTOSTART_FLAG, Permission, PermissionError, PermissionId, PermissionStatus,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager's Startup apps page records entries the user turned
/// off.
const STARTUP_APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_VALUE: &str = "PC Wellbeing";

/// The app's notification ID, which is its Tauri bundle identifier.
const APP_USER_MODEL_ID: &str = "io.github.soumadip_mishra.PCWellbeing";
const PUSH_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";

fn check(status: WIN32_ERROR, what: &str) -> Result<(), PermissionError> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(PermissionError(format!(
            "{what}: {}",
            windows::core::Error::from(status.to_hresult()).message()
        )))
    }
}

/// A `REG_SZ` value under HKEY_CURRENT_USER, or `None` if it is missing.
fn read_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut bytes = 0u32;
    // SAFETY: the first call asks for the size, the second fills a buffer of
    // exactly that size; both buffers outlive the calls.
    unsafe {
        let size = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        );
        if size != ERROR_SUCCESS || bytes == 0 {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        let read = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
        (read == ERROR_SUCCESS).then(|| super::windows::from_wide(&buf))
    }
}

/// A `REG_DWORD` value under HKEY_CURRENT_USER, or `None` if it is missing.
fn read_dword(key: &str, value: &str) -> Option<u32> {
    let (key, value) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: `data` is a DWORD-sized buffer that outlives the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

/// The first byte of a `REG_BINARY` value under HKEY_CURRENT_USER.
fn read_first_byte(key: &str, value: &str) -> Option<u8> {
    let (key, value) = (wide(key), wide(value));
    let mut data = [0u8; 12];
    let mut bytes = data.len() as u32;
    // SAFETY: `data` holds `bytes` bytes and outlives the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS && bytes > 0).then_some(data[0])
}

fn delete_value(key: &str, value: &str) -> Result<(), PermissionError> {
    let (key_w, value_w) = (wide(key), wide(value));
    // SAFETY: both strings outlive the call.
    let status = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(status, &format!("removing {value}"))
}

/// The Run key command that starts `executable` hidden in the tray.
fn run_command(executable: &Path) -> String {
    format!("\"{}\" {AUTOSTART_FLAG}", executable.display())
}

/// Whether Task Manager's Startup apps page has the entry turned off. Its
/// value starts with an even byte while on (2 or 6) and an odd one while
/// off (3 or 7); no value means on.
fn disabled_in_task_manager(first_byte: Option<u8>) -> bool {
    first_byte.is_some_and(|b| b & 1 == 1)
}

/// Starting at login through `HKCU\...\CurrentVersion\Run`.
pub struct Autostart {
    executable: PathBuf,
}

impl Autostart {
    pub fn new(executable: PathBuf) -> Self {
        Self { executable }
    }
}

impl Permission for Autostart {
    fn id(&self) -> PermissionId {
        PermissionId::Autostart
    }

    fn status(&self) -> PermissionStatus {
        let current = read_string(RUN_KEY, RUN_VALUE);
        let enabled = !disabled_in_task_manager(read_first_byte(STARTUP_APPROVED_KEY, RUN_VALUE));
        // An entry for another copy of the app, such as an old install
        // folder, would start the wrong program.
        if enabled && current.as_deref() == Some(run_command(&self.executable).as_str()) {
            PermissionStatus::Granted
        } else {
            PermissionStatus::Missing
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        let data = wide(&run_command(&self.executable));
        let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
        // SAFETY: the data is a NUL-terminated UTF-16 string of the size
        // given, and all buffers outlive the call.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(value.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * size_of::<u16>()) as u32,
            )
        };
        check(status, "adding the login entry")?;
        // Clears an "off" switch left in Task Manager, so Grant really turns
        // it on.
        delete_value(STARTUP_APPROVED_KEY, RUN_VALUE)?;
        Ok(self.status())
    }

    fn revoke(&self) -> Result<(), PermissionError> {
        delete_value(RUN_KEY, RUN_VALUE)?;
        delete_value(STARTUP_APPROVED_KEY, RUN_VALUE)
    }
}

/// Notifications for break reminders. On by default; Grant opens the
/// Notifications page of Windows Settings, where the user turns them on.
pub struct Notifications;

impl Permission for Notifications {
    fn id(&self) -> PermissionId {
        PermissionId::Notifications
    }

    fn status(&self) -> PermissionStatus {
        let all_on = read_dword(PUSH_KEY, "ToastEnabled") != Some(0);
        let app_on = read_dword(
            &format!(
                r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{APP_USER_MODEL_ID}"
            ),
            "Enabled",
        ) != Some(0);
        if all_on && app_on {
            PermissionStatus::Granted
        } else {
            PermissionStatus::Missing
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        if self.status() == PermissionStatus::Granted {
            return Ok(PermissionStatus::Granted);
        }
        let (verb, page) = (wide("open"), wide("ms-settings:notifications"));
        // SAFETY: both strings outlive the call.
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(page.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW reports success with a value above 32.
        if result.0 as usize <= 32 {
            return Err(PermissionError("could not open Windows Settings".into()));
        }
        Ok(self.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_quotes_the_path() {
        assert_eq!(
            run_command(Path::new(
                r"C:\Users\me\AppData\Local\PC Wellbeing\pc-wellbeing.exe"
            )),
            r#""C:\Users\me\AppData\Local\PC Wellbeing\pc-wellbeing.exe" --autostart"#
        );
    }

    #[test]
    fn reads_task_manager_switch() {
        assert!(!disabled_in_task_manager(None));
        assert!(!disabled_in_task_manager(Some(2)));
        assert!(!disabled_in_task_manager(Some(6)));
        assert!(disabled_in_task_manager(Some(3)));
        assert!(disabled_in_task_manager(Some(7)));
    }
}
