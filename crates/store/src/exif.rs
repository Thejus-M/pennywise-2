//! What a bill photo says about itself: size, and for a JPEG the camera and
//! the time it was taken. Pure code, no extra crate. A bad or short file gives
//! `None` fields, never a panic.

use serde::Serialize;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct PhotoInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// "YYYY-MM-DD HH:MM:SS" as the camera wrote it (local time, no zone).
    pub taken: Option<String>,
    pub camera: Option<String>,
}

fn u16_at(b: &[u8], at: usize, le: bool) -> Option<u16> {
    let s: [u8; 2] = b.get(at..at + 2)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(s)
    } else {
        u16::from_be_bytes(s)
    })
}

fn u32_at(b: &[u8], at: usize, le: bool) -> Option<u32> {
    let s: [u8; 4] = b.get(at..at + 4)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(s)
    } else {
        u32::from_be_bytes(s)
    })
}

/// An ASCII tag value (type 2) of the entry at `e`.
fn ascii(t: &[u8], e: usize, le: bool) -> Option<String> {
    if u16_at(t, e + 2, le)? != 2 {
        return None;
    }
    let n = u32_at(t, e + 4, le)? as usize;
    let raw = if n <= 4 {
        t.get(e + 8..e + 8 + n)?
    } else {
        let off = u32_at(t, e + 8, le)? as usize;
        t.get(off..off.checked_add(n)?)?
    };
    let s: String = raw
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| char::from(c))
        .collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Entries of the IFD at `off`: (tag, entry offset).
fn entries(t: &[u8], off: usize, le: bool) -> Vec<(u16, usize)> {
    let Some(n) = u16_at(t, off, le) else {
        return vec![];
    };
    (0..usize::from(n).min(200))
        .filter_map(|i| {
            let e = off + 2 + i * 12;
            Some((u16_at(t, e, le)?, e))
        })
        .collect()
}

fn read_tiff(t: &[u8], out: &mut PhotoInfo) -> Option<()> {
    let le = match t.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let ifd0 = u32_at(t, 4, le)? as usize;
    let (mut make, mut model, mut sub) = (None, None, None);
    for (tag, e) in entries(t, ifd0, le) {
        match tag {
            0x010F => make = ascii(t, e, le),
            0x0110 => model = ascii(t, e, le),
            0x8769 => sub = u32_at(t, e + 8, le).map(|v| v as usize),
            _ => {}
        }
    }
    out.camera = match (make, model) {
        (Some(a), Some(b)) if b.starts_with(&a) => Some(b),
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (None, Some(b)) => Some(b),
        (Some(a), None) => Some(a),
        _ => None,
    };
    if let Some(sub) = sub {
        for (tag, e) in entries(t, sub, le) {
            if tag == 0x9003 || (tag == 0x0132 && out.taken.is_none()) {
                out.taken = ascii(t, e, le).map(|s| {
                    // "2026:12:22 19:51:34" -> "2026-12-22 19:51:34"
                    let mut c: Vec<char> = s.chars().collect();
                    for i in [4, 7] {
                        if c.get(i) == Some(&':') {
                            c[i] = '-';
                        }
                    }
                    c.into_iter().collect()
                });
            }
        }
    }
    Some(())
}

fn jpeg(b: &[u8], out: &mut PhotoInfo) {
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        let Some(len) = u16_at(b, i + 2, false).map(usize::from) else {
            return;
        };
        let body = b.get(i + 4..i + 2 + len).unwrap_or(&[]);
        if m == 0xE1 && body.starts_with(b"Exif\0\0") {
            let _ = read_tiff(&body[6..], out);
        }
        // Start of frame: height then width.
        if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) && body.len() >= 5 {
            out.height = u16_at(body, 1, false).map(u32::from);
            out.width = u16_at(body, 3, false).map(u32::from);
        }
        if m == 0xDA {
            return;
        }
        i += 2 + len;
    }
}

pub fn photo_info(bytes: &[u8]) -> PhotoInfo {
    let mut out = PhotoInfo::default();
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes, &mut out);
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        out.width = u32_at(bytes, 16, false);
        out.height = u32_at(bytes, 20, false);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny JPEG: SOI, an Exif APP1 (Make "Acme", Model "Acme X1", taken
    /// 2026:12:22 19:51:34), a SOF0 of 30 x 20.
    fn sample() -> Vec<u8> {
        let mut t: Vec<u8> = b"II*\0".to_vec();
        t.extend(8u32.to_le_bytes()); // IFD0 at 8
        // IFD0: 3 entries (Make, Model, ExifIFD)
        t.extend(3u16.to_le_bytes());
        let ifd0_end = 8 + 2 + 3 * 12 + 4;
        let make_off = ifd0_end as u32;
        let model_off = make_off + 5;
        let sub_off = model_off + 8;
        let ent = |tag: u16, ty: u16, n: u32, v: u32| {
            let mut e = tag.to_le_bytes().to_vec();
            e.extend(ty.to_le_bytes());
            e.extend(n.to_le_bytes());
            e.extend(v.to_le_bytes());
            e
        };
        t.extend(ent(0x010F, 2, 5, make_off));
        t.extend(ent(0x0110, 2, 8, model_off));
        t.extend(ent(0x8769, 4, 1, sub_off));
        t.extend(0u32.to_le_bytes());
        t.extend(b"Acme\0");
        t.extend(b"Acme X1\0");
        // ExifIFD: 1 entry (DateTimeOriginal)
        t.extend(1u16.to_le_bytes());
        let date_off = sub_off + 2 + 12 + 4;
        t.extend(ent(0x9003, 2, 20, date_off));
        t.extend(0u32.to_le_bytes());
        t.extend(b"2026:12:22 19:51:34\0");
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(&t);
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
        j.extend(((app1.len() + 2) as u16).to_be_bytes());
        j.extend(&app1);
        j.extend([0xFF, 0xC0, 0x00, 0x0B, 8, 0, 20, 0, 30, 1, 1, 0x11, 0]);
        j.extend([0xFF, 0xDA]);
        j
    }

    #[test]
    fn reads_camera_time_and_size() {
        let i = photo_info(&sample());
        assert_eq!(i.camera.as_deref(), Some("Acme X1"));
        assert_eq!(i.taken.as_deref(), Some("2026-12-22 19:51:34"));
        assert_eq!((i.width, i.height), (Some(30), Some(20)));
    }

    #[test]
    fn junk_gives_nothing() {
        assert_eq!(photo_info(b""), PhotoInfo::default());
        assert_eq!(
            photo_info(&[0xFF, 0xD8, 0xFF, 0xE1, 0xFF]),
            PhotoInfo::default()
        );
        assert_eq!(photo_info(&sample()[..40]).taken, None);
    }
}
