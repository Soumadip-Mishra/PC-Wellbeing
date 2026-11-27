//! A minimal PNG encoder for app icons read from Windows executables.
//!
//! Icons are at most a few kilobytes of pixels, so the image data is stored
//! without compression (deflate "stored" blocks). That keeps the encoder to
//! a few lines with no dependency, and the webview decodes it like any PNG.

/// Encodes `rgba` (8 bits per channel, rows top to bottom) as a PNG.
///
/// # Panics
///
/// If `rgba` is not `width * height * 4` bytes long.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    assert_eq!(rgba.len(), row * height as usize, "RGBA buffer size");

    // Every scanline starts with its filter type; 0 means no filter.
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row.max(1)).take(height as usize) {
        raw.push(0);
        raw.extend_from_slice(line);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // Bit depth 8, color type 6 (RGBA), deflate, adaptive filtering, no
    // interlace.
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let len = u32::try_from(data.len()).expect("PNG chunk too large");
    png.extend_from_slice(&len.to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let crc = crc32(&png[start..]);
    png.extend_from_slice(&crc.to_be_bytes());
}

/// A zlib stream of uncompressed deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 0xFFFF;
    // CMF: deflate with a 32 KiB window; FLG: no dictionary, fastest level,
    // with check bits that make CMF * 256 + FLG a multiple of 31.
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(MAX_BLOCK).peekable();
    if blocks.peek().is_none() {
        // An empty final block.
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        let last = u8::from(blocks.peek().is_none());
        let len = block.len() as u16;
        out.push(last);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits a PNG into its chunks, checking every CRC.
    fn chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let mut rest = &png[8..];
        let mut out = Vec::new();
        while !rest.is_empty() {
            let len = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
            let body = &rest[4..8 + len];
            let crc = u32::from_be_bytes(rest[8 + len..12 + len].try_into().unwrap());
            assert_eq!(crc32(body), crc, "chunk CRC");
            out.push((body[..4].try_into().unwrap(), body[4..].to_vec()));
            rest = &rest[12 + len..];
        }
        out
    }

    /// Reads back a zlib stream of stored blocks, checking the Adler-32.
    fn unstore(zlib: &[u8]) -> Vec<u8> {
        assert_eq!((u32::from(zlib[0]) * 256 + u32::from(zlib[1])) % 31, 0);
        let mut pos = 2;
        let mut out = Vec::new();
        loop {
            let last = zlib[pos] & 1 == 1;
            let len = u16::from_le_bytes([zlib[pos + 1], zlib[pos + 2]]);
            let nlen = u16::from_le_bytes([zlib[pos + 3], zlib[pos + 4]]);
            assert_eq!(len, !nlen);
            pos += 5;
            out.extend_from_slice(&zlib[pos..pos + len as usize]);
            pos += len as usize;
            if last {
                break;
            }
        }
        let adler = u32::from_be_bytes(zlib[pos..pos + 4].try_into().unwrap());
        assert_eq!(adler32(&out), adler);
        assert_eq!(pos + 4, zlib.len());
        out
    }

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn encodes_a_readable_image() {
        // 2 x 2: red, green / blue, transparent.
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, //
            0, 0, 255, 255, 0, 0, 0, 0,
        ];
        let png = encode_rgba(2, 2, &rgba);
        let chunks = chunks(&png);
        let kinds: Vec<_> = chunks.iter().map(|(k, _)| k).collect();
        assert_eq!(kinds, [b"IHDR", b"IDAT", b"IEND"]);
        assert_eq!(chunks[0].1, [0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0, 0, 0]);

        let raw = unstore(&chunks[1].1);
        let mut expected = vec![0];
        expected.extend_from_slice(&rgba[..8]);
        expected.push(0);
        expected.extend_from_slice(&rgba[8..]);
        assert_eq!(raw, expected);
    }

    #[test]
    fn splits_large_images_into_several_blocks() {
        let rgba = vec![7u8; 256 * 256 * 4];
        let png = encode_rgba(256, 256, &rgba);
        let raw = unstore(&chunks(&png)[1].1);
        assert_eq!(raw.len(), 256 * (256 * 4 + 1));
        assert!(raw.chunks(256 * 4 + 1).all(|line| line[0] == 0));
    }
}
