//! Serves app icons to the UI through the `appicon` URI scheme:
//! `appicon://localhost/<app id>` on Linux and macOS, and
//! `http://appicon.localhost/<app id>` on Windows. The UI builds these URLs
//! with `convertFileSrc(appId, "appicon")`.
//!
//! Only icon files found for an app ID are served, never arbitrary paths.
//! On Windows the app ID is an exe path, and only the icon inside that exe
//! is served, encoded as PNG. On macOS the app ID is a bundle ID, and only
//! the icon of the app installed under it is served, also as PNG.

use std::borrow::Cow;
use std::sync::Mutex;

use pcw_core::model::AppId;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext};

pub const SCHEME: &str = "appicon";

/// Icon files are small; anything larger is not an icon.
#[cfg(target_os = "linux")]
const MAX_ICON_BYTES: u64 = 2 * 1024 * 1024;

/// Finds icons, caching the ones it has found.
pub struct Icons {
    #[cfg(target_os = "linux")]
    finder: Mutex<pcw_core::platform::linux_desktop::IconFinder>,
    /// Encoded icons by app ID, including the apps that have none.
    #[cfg(any(windows, target_os = "macos"))]
    cache: Mutex<std::collections::HashMap<AppId, Option<Vec<u8>>>>,
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    _finder: Mutex<()>,
}

impl Icons {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            finder: Mutex::new(pcw_core::platform::linux_desktop::IconFinder::from_env()),
            #[cfg(any(windows, target_os = "macos"))]
            cache: Mutex::new(std::collections::HashMap::new()),
            #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
            _finder: Mutex::new(()),
        }
    }

    /// The icon file's bytes and content type.
    #[cfg(target_os = "linux")]
    fn load(&self, app_id: &AppId) -> Option<(Vec<u8>, &'static str)> {
        let path = crate::lock(&self.finder).find(app_id)?;
        let content_type = match path.extension()?.to_str()? {
            "svg" => "image/svg+xml",
            "png" => "image/png",
            _ => return None,
        };
        if std::fs::metadata(&path).ok()?.len() > MAX_ICON_BYTES {
            return None;
        }
        Some((std::fs::read(&path).ok()?, content_type))
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn load(&self, app_id: &AppId) -> Option<(Vec<u8>, &'static str)> {
        if let Some(cached) = crate::lock(&self.cache).get(app_id) {
            return cached.clone().map(|png| (png, "image/png"));
        }
        // Read without holding the lock: icon extraction touches the disk.
        #[cfg(windows)]
        let png = pcw_core::platform::windows_icons::exe_icon_png(app_id.as_str());
        #[cfg(target_os = "macos")]
        let png = pcw_core::platform::macos_icons::app_icon_png(app_id.as_str());
        crate::lock(&self.cache).insert(app_id.clone(), png.clone());
        png.map(|png| (png, "image/png"))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn load(&self, _app_id: &AppId) -> Option<(Vec<u8>, &'static str)> {
        None
    }
}

/// The protocol handler registered for [`SCHEME`].
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let app_id = percent_decode(request.uri().path().trim_start_matches('/'));
    let icon = app_id
        .filter(|id| !id.is_empty())
        .and_then(|id| ctx.app_handle().state::<Icons>().load(&AppId::new(id)));
    let response = match icon {
        Some((bytes, content_type)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CACHE_CONTROL, "max-age=3600")
            .body(Cow::Owned(bytes)),
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(&[][..])),
    };
    response.unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

/// Decodes `%XX` escapes as written by `encodeURIComponent`. `None` for a
/// malformed escape or text that is not UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(
            percent_decode("org.gnome.Ptyxis").as_deref(),
            Some("org.gnome.Ptyxis")
        );
        assert_eq!(percent_decode("my%20app").as_deref(), Some("my app"));
        assert_eq!(percent_decode("caf%C3%A9").as_deref(), Some("café"));
        assert_eq!(percent_decode("%2F..%2Fetc").as_deref(), Some("/../etc"));
        assert_eq!(percent_decode("bad%2"), None);
        assert_eq!(percent_decode("bad%zz"), None);
        assert_eq!(percent_decode("%FF"), None);
    }
}
