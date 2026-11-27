//! App icons on Windows: the icon inside an app's exe, read at a size that
//! stays sharp on high-DPI screens and encoded as PNG for the webview.

use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::PCWSTR;

use super::png;
use super::windows::wide;

/// Icon edge in pixels: twice the size the UI shows icons at.
const ICON_SIZE: u32 = 64;

/// The icon of the exe at `path` as a PNG, or `None` when the path is not an
/// exe or it has no icon. Only exe icons are read, never other files.
pub fn exe_icon_png(path: &str) -> Option<Vec<u8>> {
    let is_exe = path
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"));
    if !is_exe || !std::path::Path::new(path).is_absolute() {
        return None;
    }
    let file = wide(path);
    let mut icon = HICON::default();
    // SAFETY: `file` and `icon` outlive the call; the icon is destroyed
    // below.
    let hr = unsafe {
        SHDefExtractIconW(
            PCWSTR(file.as_ptr()),
            0,
            0,
            Some(&mut icon),
            None,
            ICON_SIZE,
        )
    };
    if hr != S_OK || icon.is_invalid() {
        return None;
    }
    let pixels = icon_rgba(icon);
    // SAFETY: the icon came from SHDefExtractIconW and is destroyed once.
    unsafe {
        let _ = DestroyIcon(icon);
    }
    let (width, height, rgba) = pixels?;
    Some(png::encode_rgba(width, height, &rgba))
}

/// A bitmap handle deleted when dropped.
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the bitmap came from GetIconInfo and is deleted once.
            unsafe {
                let _ = DeleteObject(HGDIOBJ::from(self.0));
            }
        }
    }
}

/// The pixels of a 32-bit DIB section of `bitmap`, top row first, as BGRA.
fn bitmap_bgra(bitmap: HBITMAP, width: i32, height: i32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: rows from the top down.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: the buffer holds `height` rows of `width` 32-bit pixels, as
    // the header asks for; the DC is deleted below.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        (rows == height).then_some(pixels)
    }
}

/// The icon's size and RGBA pixels.
fn icon_rgba(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    let mut info = ICONINFO::default();
    // SAFETY: `info` outlives the call; both bitmaps it returns are owned by
    // the guards below.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let color = Bitmap(info.hbmColor);
    let mask = Bitmap(info.hbmMask);
    // Monochrome icons have no color bitmap.
    if color.0.is_invalid() {
        return None;
    }

    let mut bitmap = BITMAP::default();
    // SAFETY: `bitmap` is a BITMAP of the size given.
    let read = unsafe {
        GetObjectW(
            HGDIOBJ::from(color.0),
            size_of::<BITMAP>() as i32,
            Some((&mut bitmap as *mut BITMAP).cast()),
        )
    };
    let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
    if read == 0 || width <= 0 || height <= 0 || width > 256 || height > 256 {
        return None;
    }

    let mut pixels = bitmap_bgra(color.0, width, height)?;
    // Old icons have no alpha channel and mark transparency in the mask,
    // where a set pixel means transparent.
    let (bgra, _) = pixels.as_chunks_mut::<4>();
    if bgra.iter().all(|p| p[3] == 0) {
        match bitmap_bgra(mask.0, width, height) {
            Some(mask) => {
                for (pixel, mask) in bgra.iter_mut().zip(mask.as_chunks::<4>().0) {
                    pixel[3] = if mask[0] == 0 { 255 } else { 0 };
                }
            }
            None => bgra.iter_mut().for_each(|p| p[3] = 255),
        }
    }
    for pixel in bgra {
        pixel.swap(0, 2);
    }
    Some((width as u32, height as u32, pixels))
}
