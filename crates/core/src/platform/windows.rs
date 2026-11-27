//! Windows 10 and 11: focus, idle time and lock state from Win32, plus the
//! small Win32 helpers the other Windows modules share.
//!
//! An app's identity is the full path of the exe that owns the focused
//! window. Store apps run inside an `ApplicationFrameHost.exe` frame, so for
//! those the app is the process behind the frame's content window. Every
//! call is a short blocking call, so the backend can be polled from a plain
//! thread like the GNOME one.

use std::collections::HashMap;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSActive,
    WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};
use windows::core::{BOOL, PCWSTR, PWSTR};

use super::windows_apps::{self, Role};
use super::{Platform, PlatformError, Window};
use crate::model::{AppId, Focus};

impl From<windows::core::Error> for PlatformError {
    fn from(e: windows::core::Error) -> Self {
        Self(e.message())
    }
}

/// A process or snapshot handle, closed when dropped.
pub(crate) struct OwnedHandle(pub(crate) HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful open and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// `s` as a NUL-terminated UTF-16 string.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text of a UTF-16 buffer up to its first NUL.
pub(crate) fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Opens `pid` with the least access that still reads its exe path and
/// times. This works for elevated processes too, but not for protected
/// ones such as antivirus services.
pub(crate) fn open_process(pid: u32) -> Option<OwnedHandle> {
    // SAFETY: plain call; the returned handle is owned by OwnedHandle.
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .ok()
        .map(OwnedHandle)
}

/// The full exe path of an open process.
pub(crate) fn process_path(process: &OwnedHandle) -> Option<String> {
    // Long paths can exceed MAX_PATH; 32 767 characters is the NTFS limit.
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` holds `len` characters and outlives the call.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    (!path.is_empty()).then_some(path)
}

/// The exe path of process `pid`.
pub(crate) fn pid_path(pid: u32) -> Option<String> {
    process_path(&open_process(pid)?)
}

/// The `FileDescription` from an exe's version resource, such as
/// "Google Chrome" for `chrome.exe`.
pub(crate) fn file_description(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: every buffer passed below is sized as the API reports and
    // outlives the calls; VerQueryValueW returns pointers into `data`.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;

        // The first language and code page the resource lists.
        let mut translations = std::ptr::null_mut();
        let mut len = 0u32;
        let query = wide(r"\VarFileInfo\Translation");
        if !VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(query.as_ptr()),
            &mut translations,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let pair = translations.cast::<[u16; 2]>().read_unaligned();
        let query = wide(&format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            pair[0], pair[1]
        ));
        let mut text = std::ptr::null_mut();
        if !VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(query.as_ptr()),
            &mut text,
            &mut len,
        )
        .as_bool()
            || len == 0
        {
            return None;
        }
        let chars = std::slice::from_raw_parts(text.cast::<u16>(), len as usize);
        Some(from_wide(chars))
    }
}

/// The process that owns `hwnd`, or 0 if the window is gone.
pub(crate) fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` outlives the call.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub(crate) fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer outlives the call, which writes at most its length.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: as for `window_class`.
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// The window class of a Store app's frame.
pub(crate) const FRAME_CLASS: &str = "ApplicationFrameWindow";

/// The process behind a Store app frame: the owner of a child window that
/// belongs to another process than the frame. `None` while the app is still
/// starting or suspended.
pub(crate) fn frame_content_pid(frame: HWND) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: u32,
    }
    unsafe extern "system" fn visit(child: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam points at the Search below for the whole call.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = window_pid(child);
        if pid != 0 && pid != search.frame_pid {
            search.found = pid;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        frame_pid: window_pid(frame),
        found: 0,
    };
    // SAFETY: `search` outlives the enumeration, which is synchronous.
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(visit),
            LPARAM(&mut search as *mut Search as isize),
        );
    }
    (search.found != 0).then_some(search.found)
}

/// The foreground window and the exe behind it.
struct Foreground {
    hwnd: HWND,
    pid: u32,
    path: Option<String>,
    class: String,
    /// A Store app frame whose app process was not found.
    empty_frame: bool,
}

fn foreground() -> Option<Foreground> {
    // SAFETY: plain call.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let class = window_class(hwnd);
    let mut pid = window_pid(hwnd);
    if pid == 0 {
        return None;
    }
    let mut empty_frame = false;
    if class == FRAME_CLASS {
        match frame_content_pid(hwnd) {
            Some(content) => pid = content,
            None => empty_frame = true,
        }
    }
    Some(Foreground {
        hwnd,
        pid,
        path: pid_path(pid),
        class,
        empty_frame,
    })
}

/// The Win32 focus, idle and lock sources.
pub struct Windows {
    /// Display names by exe path; reading a version resource is not free.
    names: HashMap<String, String>,
}

impl Windows {
    pub fn new() -> Self {
        Self {
            names: HashMap::new(),
        }
    }

    fn name(&mut self, path: &str) -> String {
        self.names
            .entry(path.to_owned())
            .or_insert_with(|| windows_apps::app_name(path, file_description(path).as_deref()))
            .clone()
    }
}

impl Default for Windows {
    fn default() -> Self {
        Self::new()
    }
}

impl Platform for Windows {
    fn focused_window(&mut self) -> Result<Option<Window>, PlatformError> {
        // No foreground window happens briefly while switching windows.
        let Some(fg) = foreground() else {
            return Ok(None);
        };
        // A protected process, or a Store app frame whose app has not
        // started yet: focus exists, but not which app has it.
        let Some(path) = fg.path.filter(|_| !fg.empty_frame) else {
            return Ok(Some(Window {
                pid: Some(fg.pid),
                ..Window::unknown()
            }));
        };
        match windows_apps::window_role(&path, &fg.class) {
            Role::Lock => Ok(None),
            Role::System => Ok(Some(Window {
                focus: Focus::app(AppId::system()),
                name: "System".to_owned(),
                pid: Some(fg.pid),
            })),
            Role::App => {
                let title = window_title(fg.hwnd);
                Ok(Some(Window {
                    name: self.name(&path),
                    focus: Focus {
                        app_id: AppId::new(path),
                        title: (!title.is_empty()).then_some(title),
                    },
                    pid: Some(fg.pid),
                }))
            }
        }
    }

    fn idle_time(&mut self) -> Result<Duration, PlatformError> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is initialized with its size and outlives the call.
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return Err(PlatformError("GetLastInputInfo failed".into()));
        }
        // SAFETY: plain call.
        let now = unsafe { GetTickCount() };
        Ok(Duration::from_millis(u64::from(idle_millis(
            now,
            info.dwTime,
        ))))
    }

    fn locked(&mut self) -> Result<bool, PlatformError> {
        // The lock screen app in front also means locked, should the session
        // state lag behind.
        let lock_app_in_front = foreground()
            .and_then(|fg| fg.path)
            .is_some_and(|path| windows_apps::window_role(&path, "") == Role::Lock);
        Ok(lock_app_in_front || session_locked()?)
    }

    /// Windows reports display requests (videos, presentations) only for
    /// the whole system, not per app, so a background app could keep the
    /// focused one counting forever. Audio already credits videos with
    /// sound through [`super::BackgroundSource::playing`], so this reports
    /// nothing rather than risk inflating screen time.
    fn keeps_awake(&mut self, _window: &Window) -> Result<bool, PlatformError> {
        Ok(false)
    }
}

/// Milliseconds between the last input at tick `last_input` and tick `now`.
/// The tick count wraps every 49.7 days, and input injected by other
/// programs can carry a tick slightly in the future, which reads as 0.
fn idle_millis(now: u32, last_input: u32) -> u32 {
    let elapsed = now.wrapping_sub(last_input);
    if elapsed > u32::MAX / 2 { 0 } else { elapsed }
}

/// Whether this session is locked, or switched away from with fast user
/// switching. The lock flags are reversed on Windows 7, which PC Wellbeing
/// does not support.
fn session_locked() -> Result<bool, PlatformError> {
    let mut buf = PWSTR::null();
    let mut bytes = 0u32;
    // SAFETY: on success `buf` points at a WTSINFOEXW that is freed below
    // with WTSFreeMemory and not used afterwards.
    unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buf,
            &mut bytes,
        )?;
        let result = if buf.is_null() || (bytes as usize) < size_of::<WTSINFOEXW>() {
            Err(PlatformError("WTSSessionInfoEx returned no data".into()))
        } else {
            let info = buf.0.cast::<WTSINFOEXW>().read_unaligned();
            if info.Level == 1 {
                let level1 = info.Data.WTSInfoExLevel1;
                Ok(level1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
                    || level1.SessionState != WTSActive)
            } else {
                Err(PlatformError(format!(
                    "WTSSessionInfoEx returned level {}",
                    info.Level
                )))
            }
        };
        WTSFreeMemory(buf.0.cast());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_time_survives_tick_wraparound() {
        assert_eq!(idle_millis(5_000, 2_000), 3_000);
        assert_eq!(idle_millis(1_000, u32::MAX - 999), 2_000);
        assert_eq!(idle_millis(1_000, 1_500), 0, "input from the future");
    }

    #[test]
    fn wide_strings_round_trip() {
        let w = wide("C:\\Program Files\\café.exe");
        assert_eq!(w.last(), Some(&0));
        assert_eq!(from_wide(&w), "C:\\Program Files\\café.exe");
    }
}
