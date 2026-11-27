//! App icons on macOS: the icon Finder shows for an app bundle, rendered at
//! a fixed size and encoded as PNG for the UI.

use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

use super::macos::url_path;

/// The rendered size in pixels: sharp at the UI's 32 px on Retina screens.
const ICON_PIXELS: f64 = 64.0;

/// Where the app with `app_id` lives: the ID itself when it is a path (an
/// app without a bundle ID), otherwise the bundle LaunchServices knows for
/// that bundle ID.
fn app_path(app_id: &str) -> Option<String> {
    if app_id.starts_with('/') {
        return Some(app_id.to_owned());
    }
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(app_id))?;
    url_path(&url)
}

/// The PNG icon of the app with `app_id`, or `None` when the app is not
/// installed.
pub fn app_icon_png(app_id: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let path = app_path(app_id)?;
        if !std::path::Path::new(&path).exists() {
            return None;
        }
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&path));
        let mut rect = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(ICON_PIXELS, ICON_PIXELS),
        );
        // SAFETY: `rect` outlives the call; no context or hints are passed.
        let cg_image =
            unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg_image);
        // SAFETY: an empty properties dictionary is valid for PNG.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(png.to_vec())
    })
}
