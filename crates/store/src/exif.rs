//! What a bill photo says about itself: its size, and what the camera wrote in
//! it (Exif in a JPEG, PNG or WebP): time, camera, place. Pure code, no extra
//! crate. The bytes come from outside: every read is checked, nothing recurses,
//! and a bad or short file gives `None` fields, never a panic.
//! The place is for the user's eyes only: it is kept in the vault (`photo_fact`),
//! never logged or sent on.

use serde::Serialize;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct PhotoInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// "YYYY-MM-DD HH:MM:SS" as the camera wrote it (local time).
    pub taken: Option<String>,
    /// The zone of `taken`, "+05:30".
    pub zone: Option<String>,
    /// The last change of the picture by a program, when it is another time.
    pub changed: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub software: Option<String>,
    /// "1/50"; "2" for two seconds.
    pub exposure: Option<String>,
    /// f/1.8 is 1.8.
    pub aperture: Option<f64>,
    pub iso: Option<u32>,
    /// Millimetres, as on a 35 mm camera when the photo says it.
    pub focal: Option<f64>,
    pub flash: Option<bool>,
    pub place: Option<Place>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    /// Metres above the sea.
    pub altitude: Option<f64>,
    /// Metres: the phone was not surer than this.
    pub within: Option<f64>,
}

/// A text of a camera is a name, not a book.
const TEXT_MAX: usize = 80;

/// The bytes of a TIFF block, in its own byte order.
struct Tiff<'a> {
    b: &'a [u8],
    le: bool,
}

/// One entry of a directory: its tag, type, count and the place of its 4 value bytes.
#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    kind: u16,
    n: usize,
    at: usize,
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(usize::from(s[0]) << 8 | usize::from(s[1]))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    let s: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(s))
}
fn le32(b: &[u8], at: usize) -> Option<u32> {
    be32(b, at).map(u32::swap_bytes)
}

impl<'a> Tiff<'a> {
    fn new(b: &'a [u8]) -> Option<Self> {
        let le = match b.get(0..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        Some(Self { b, le })
    }
    fn u16(&self, at: usize) -> Option<u16> {
        let s: [u8; 2] = self.b.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.le {
            u16::from_le_bytes(s)
        } else {
            u16::from_be_bytes(s)
        })
    }
    fn u32(&self, at: usize) -> Option<u32> {
        if self.le {
            le32(self.b, at)
        } else {
            be32(self.b, at)
        }
    }
    /// The entries of the directory at `off`; 200 are more than any camera writes.
    fn entries(&self, off: usize) -> Vec<Entry> {
        let n = usize::from(self.u16(off).unwrap_or(0)).min(200);
        (0..n)
            .map_while(|i| {
                let e = off.checked_add(2 + i * 12)?;
                Some(Entry {
                    tag: self.u16(e)?,
                    kind: self.u16(e + 2)?,
                    n: self.u32(e + 4)? as usize,
                    at: e + 8,
                })
            })
            .collect()
    }
    /// The bytes of a value: in the entry itself when they fit, else where it points.
    fn raw(&self, e: Entry, size: usize) -> Option<(usize, usize)> {
        let len = e.n.checked_mul(size)?;
        let at = if len <= 4 {
            e.at
        } else {
            self.u32(e.at)? as usize
        };
        self.b.get(at..at.checked_add(len)?)?;
        Some((at, len))
    }
    fn text(&self, e: Entry) -> Option<String> {
        if e.kind != 2 {
            return None;
        }
        let (at, len) = self.raw(e, 1)?;
        let s: String = self.b[at..at + len]
            .iter()
            .take_while(|&&c| c != 0)
            .take(TEXT_MAX)
            .map(|&c| char::from(c))
            .filter(|c| !c.is_control())
            .collect();
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    }
    /// A whole number (1, 2 or 4 bytes).
    fn int(&self, e: Entry) -> Option<u32> {
        match e.kind {
            1 => self.b.get(e.at).map(|&v| u32::from(v)),
            3 => self.u16(e.at).map(u32::from),
            4 => self.u32(e.at),
            _ => None,
        }
    }
    /// The fraction at place `i` of a value of fractions.
    fn part(&self, e: Entry, i: usize) -> Option<(u32, u32)> {
        if e.kind != 5 || i >= e.n {
            return None;
        }
        let (at, _) = self.raw(e, 8)?;
        let (a, b) = (self.u32(at + i * 8)?, self.u32(at + i * 8 + 4)?);
        (b != 0).then_some((a, b))
    }
    fn ratio(&self, e: Entry, i: usize) -> Option<f64> {
        self.part(e, i).map(|(a, b)| f64::from(a) / f64::from(b))
    }
    /// A number above zero: a camera writes 0 for "not known".
    fn more(&self, e: Entry) -> Option<f64> {
        self.ratio(e, 0).filter(|v| *v > 0.0 && *v < 1e6)
    }
}

/// "2026:12:22 19:51:34" as "2026-12-22 19:51:34". An empty clock ("0000:00:00 …", blanks) is no time.
fn stamp(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let num = |a: usize, z: usize| {
        let t = b.get(a..z)?;
        t.iter()
            .all(u8::is_ascii_digit)
            .then(|| t.iter().fold(0u32, |n, c| n * 10 + u32::from(c - b'0')))
    };
    let marks = [4, 7]
        .iter()
        .all(|&i| matches!(b.get(i), Some(b':' | b'-')))
        && matches!(b.get(10), Some(b' ' | b'T'))
        && [13, 16].iter().all(|&i| b.get(i) == Some(&b':'));
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, s) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let real = marks
        && y >= 1980
        && (1..=12).contains(&mo)
        && (1..=31).contains(&d)
        && h < 24
        && mi < 60
        && s < 61;
    real.then(|| format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"))
}

fn zone(s: String) -> Option<String> {
    let b = s.as_bytes();
    (b.len() == 6
        && matches!(b[0], b'+' | b'-')
        && b[3] == b':'
        && [1, 2, 4, 5].iter().all(|&i| b[i].is_ascii_digit()))
    .then_some(s)
}

/// "1/50" of a second; whole and half seconds as they are.
fn exposure((a, b): (u32, u32)) -> Option<String> {
    let s = f64::from(a) / f64::from(b);
    if a == 0 || s > 3600.0 {
        None
    } else if s < 0.4 {
        Some(format!("1/{:.0}", 1.0 / s))
    } else {
        Some(format!("{}", (s * 10.0).round() / 10.0))
    }
}

fn place(t: &Tiff, off: usize) -> Option<Place> {
    let all = t.entries(off);
    let get = |tag: u16| all.iter().copied().find(|e| e.tag == tag);
    let side = |tag: u16| get(tag).and_then(|e| t.text(e));
    // Degrees, minutes, seconds. A phone may write only the first ones.
    let angle = |tag: u16, most: f64| {
        let e = get(tag)?;
        let v = t.ratio(e, 0)?
            + t.ratio(e, 1).unwrap_or(0.0) / 60.0
            + t.ratio(e, 2).unwrap_or(0.0) / 3600.0;
        (v <= most).then_some(v)
    };
    let sign = |s: Option<String>, minus: &str| match s {
        Some(s) if s.eq_ignore_ascii_case(minus) => -1.0,
        _ => 1.0,
    };
    let lat = angle(2, 90.0)? * sign(side(1), "S");
    let lon = angle(4, 180.0)? * sign(side(3), "W");
    // A phone with no fix writes zeros: that is a point in the sea.
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    let round = |v: f64, n: f64| (v * n).round() / n;
    let below = get(5).and_then(|e| t.int(e)) == Some(1);
    Some(Place {
        lat: round(lat, 1e6),
        lon: round(lon, 1e6),
        altitude: get(6)
            .and_then(|e| t.ratio(e, 0))
            .filter(|v| *v < 10_000.0)
            .map(|v| round(if below { -v } else { v }, 1.0)),
        within: get(0x1F).and_then(|e| t.more(e)).map(|v| round(v, 1.0)),
    })
}

fn read_tiff(b: &[u8], out: &mut PhotoInfo) -> Option<()> {
    let t = Tiff::new(b)?;
    let (mut make, mut model, mut changed) = (None, None, None);
    let (mut sub, mut gps) = (None, None);
    for e in t.entries(t.u32(4)? as usize) {
        match e.tag {
            0x010F => make = t.text(e),
            0x0110 => model = t.text(e),
            0x0131 => out.software = t.text(e),
            0x0132 => changed = t.text(e).and_then(|s| stamp(&s)),
            0x8769 => sub = t.int(e),
            0x8825 => gps = t.int(e),
            _ => {}
        }
    }
    out.camera = match (make, model) {
        (Some(a), Some(b)) if b.starts_with(&a) => Some(b),
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => b.or(a),
    };
    let mut focal = None;
    for e in sub.map(|s| t.entries(s as usize)).unwrap_or_default() {
        match e.tag {
            0x9003 => out.taken = t.text(e).and_then(|s| stamp(&s)),
            // A few cameras write the time only here.
            0x0132 if changed.is_none() => changed = t.text(e).and_then(|s| stamp(&s)),
            0x9011 => out.zone = t.text(e).and_then(zone),
            0x829A => out.exposure = t.part(e, 0).and_then(exposure),
            0x829D => out.aperture = t.more(e).map(|v| (v * 10.0).round() / 10.0),
            0x8827 => out.iso = t.int(e).filter(|v| *v > 0),
            0x9209 => out.flash = t.int(e).map(|v| v & 1 == 1),
            0x920A => focal = t.more(e).map(|v| (v * 10.0).round() / 10.0),
            0xA405 => out.focal = t.int(e).filter(|v| *v > 0).map(f64::from),
            0xA434 => out.lens = t.text(e),
            _ => {}
        }
    }
    out.focal = out.focal.or(focal);
    if out.taken.is_none() {
        out.zone = None;
    }
    out.changed = changed.filter(|c| Some(c) != out.taken.as_ref());
    out.place = gps.and_then(|g| place(&t, g as usize));
    Some(())
}

fn jpeg(b: &[u8], out: &mut PhotoInfo) {
    let (mut i, mut seen) = (2, false);
    while i + 4 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        let Some(len) = be16(b, i + 2) else {
            return;
        };
        let body = b.get(i + 4..i + 2 + len).unwrap_or(&[]);
        if m == 0xE1 && !seen && body.starts_with(b"Exif\0\0") {
            seen = true;
            let _ = read_tiff(&body[6..], out);
        }
        // Start of frame: height then width.
        if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) && body.len() >= 5 {
            out.height = be16(body, 1).map(|v| v as u32);
            out.width = be16(body, 3).map(|v| v as u32);
        }
        if m == 0xDA {
            return;
        }
        i += 2 + len;
    }
}

fn png(b: &[u8], out: &mut PhotoInfo) {
    out.width = be32(b, 16);
    out.height = be32(b, 20);
    let mut i = 8;
    while let (Some(len), Some(name)) = (be32(b, i), b.get(i + 4..i + 8)) {
        if name == b"eXIf" {
            let body = b.get(i + 8..i + 8 + len as usize).unwrap_or(&[]);
            let _ = read_tiff(body, out);
            return;
        }
        i += 12 + len as usize;
    }
}

fn webp(b: &[u8], out: &mut PhotoInfo) {
    let mut i = 12;
    while let (Some(name), Some(len)) = (b.get(i..i + 4), le32(b, i + 4)) {
        let len = len as usize;
        let body = b.get(i + 8..i + 8 + len).unwrap_or(&[]);
        let three = |at: usize| {
            let s = body.get(at..at + 3)?;
            Some((u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16) + 1)
        };
        match name {
            b"VP8X" => (out.width, out.height) = (three(4), three(7)),
            b"VP8 " if out.width.is_none() => {
                let side = |at: usize| {
                    let s = body.get(at..at + 2)?;
                    Some((u32::from(s[0]) | u32::from(s[1]) << 8) & 0x3FFF)
                };
                (out.width, out.height) = (side(6), side(8));
            }
            b"VP8L" if out.width.is_none() => {
                if let Some(v) = le32(body, 1) {
                    out.width = Some((v & 0x3FFF) + 1);
                    out.height = Some((v >> 14 & 0x3FFF) + 1);
                }
            }
            b"EXIF" => {
                let _ = read_tiff(body.strip_prefix(b"Exif\0\0").unwrap_or(body), out);
                return;
            }
            _ => {}
        }
        i += 8 + len + len % 2;
    }
}

pub fn photo_info(bytes: &[u8]) -> PhotoInfo {
    let mut out = PhotoInfo::default();
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes, &mut out);
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes, &mut out);
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Type, count and bytes of a made-up value.
    type Val = (u16, u32, Vec<u8>);

    /// A made-up Exif block, in either byte order: a phone at a round place in the sea off Goa.
    fn tiff(le: bool) -> Vec<u8> {
        let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() }.to_vec();
        let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() }.to_vec();
        let text = |s: &str| (2u16, s.len() as u32 + 1, [s.as_bytes(), b"\0"].concat());
        let frac = |v: &[(u32, u32)]| {
            let b = v.iter().flat_map(|(a, b)| [w32(*a), w32(*b)].concat());
            (5u16, v.len() as u32, b.collect::<Vec<u8>>())
        };
        let short = |v: u16| (3u16, 1u32, w16(v));
        // The directories come one after the other, each with its long values behind it.
        let dir = |at: usize, all: Vec<(u16, Val)>| {
            let mut head = w16(all.len() as u16);
            let mut tail = Vec::new();
            let end = at + 2 + all.len() * 12 + 4;
            for (tag, (kind, n, mut v)) in all {
                head.extend([w16(tag), w16(kind), w32(n)].concat());
                if v.len() <= 4 {
                    v.resize(4, 0);
                    head.extend(v);
                } else {
                    head.extend(w32((end + tail.len()) as u32));
                    tail.extend(v);
                }
            }
            [head, w32(0), tail].concat()
        };
        let main = |sub: u32, gps: u32| {
            dir(
                8,
                vec![
                    (0x010F, text("Acme")),
                    (0x0110, text("Acme X1")),
                    (0x0131, text("AcmeOS 3")),
                    (0x0132, text("2026:12:23 08:00:00")),
                    (0x8769, (4, 1, w32(sub))),
                    (0x8825, (4, 1, w32(gps))),
                ],
            )
        };
        let sub_at = 8 + main(0, 0).len();
        let sub = dir(
            sub_at,
            vec![
                (0x829A, frac(&[(20, 1000)])),
                (0x829D, frac(&[(18, 10)])),
                (0x8827, short(125)),
                (0x9003, text("2026:12:22 19:51:34")),
                (0x9011, text("+05:30")),
                (0x9209, short(0x10)),
                (0x920A, frac(&[(43, 10)])),
                (0xA405, short(26)),
                (0xA434, text("Acme main camera")),
            ],
        );
        let gps_at = sub_at + sub.len();
        let gps = dir(
            gps_at,
            vec![
                (1, text("N")),
                (2, frac(&[(15, 1), (30, 1), (0, 1)])),
                (3, text("W")),
                (4, frac(&[(73, 1), (0, 1), (3600, 100)])),
                (5, (1, 1, vec![0])),
                (6, frac(&[(125, 10)])),
                (0x1F, frac(&[(48, 10)])),
            ],
        );
        let magic: &[u8] = if le { b"II*\0" } else { b"MM\0*" };
        [
            magic.to_vec(),
            w32(8),
            main(sub_at as u32, gps_at as u32),
            sub,
            gps,
        ]
        .concat()
    }
    fn jpeg_of(tiff: &[u8]) -> Vec<u8> {
        let app1 = [b"Exif\0\0", tiff].concat();
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
        j.extend(((app1.len() + 2) as u16).to_be_bytes());
        j.extend(&app1);
        j.extend([0xFF, 0xC0, 0x00, 0x0B, 8, 0, 20, 0, 30, 1, 1, 0x11, 0]);
        j.extend([0xFF, 0xDA]);
        j
    }
    fn png_of(tiff: &[u8]) -> Vec<u8> {
        let chunk = |name: &[u8], body: &[u8]| {
            [&(body.len() as u32).to_be_bytes(), name, body, &[0; 4]].concat()
        };
        let size = [
            &30u32.to_be_bytes()[..],
            &20u32.to_be_bytes(),
            &[8, 2, 0, 0, 0],
        ]
        .concat();
        [
            b"\x89PNG\r\n\x1a\n".to_vec(),
            chunk(b"IHDR", &size),
            chunk(b"eXIf", tiff),
        ]
        .concat()
    }
    fn webp_of(tiff: &[u8]) -> Vec<u8> {
        let chunk = |name: &[u8], body: &[u8]| {
            let pad = vec![0; body.len() % 2];
            [name, &(body.len() as u32).to_le_bytes(), body, &pad].concat()
        };
        let size = chunk(b"VP8X", &[8, 0, 0, 0, 29, 0, 0, 19, 0, 0]);
        [b"RIFF\0\0\0\0WEBP".to_vec(), size, chunk(b"EXIF", tiff)].concat()
    }

    #[test]
    fn reads_all_facts_from_each_kind_of_file_and_byte_order() {
        let want = PhotoInfo {
            width: Some(30),
            height: Some(20),
            taken: Some("2026-12-22 19:51:34".into()),
            zone: Some("+05:30".into()),
            changed: Some("2026-12-23 08:00:00".into()),
            camera: Some("Acme X1".into()),
            lens: Some("Acme main camera".into()),
            software: Some("AcmeOS 3".into()),
            exposure: Some("1/50".into()),
            aperture: Some(1.8),
            iso: Some(125),
            focal: Some(26.0),
            flash: Some(false),
            place: Some(Place {
                lat: 15.5,
                lon: -73.01,
                altitude: Some(13.0),
                within: Some(5.0),
            }),
        };
        for le in [true, false] {
            let t = tiff(le);
            for file in [jpeg_of(&t), png_of(&t), webp_of(&t)] {
                assert_eq!(photo_info(&file), want);
            }
        }
    }

    #[test]
    fn an_empty_clock_and_a_missing_fix_are_nothing() {
        for bad in [
            "0000:00:00 00:00:00",
            "    :  :     :  :  ",
            "2026:13:01 10:00:00",
            "2026:12:22",
            "hello world, a text",
            "",
            "२०२६:१२:२२ १०:००",
        ] {
            assert_eq!(stamp(bad), None, "{bad}");
        }
        // The same block with the seconds, minutes and degrees at zero, or with "0/0".
        let t = tiff(true);
        for (a, b) in [([15u32, 1], [0u32, 1]), ([15, 1], [15, 0])] {
            let find = [a[0].to_le_bytes(), a[1].to_le_bytes()].concat();
            let at = t.windows(8).position(|w| w == find).unwrap();
            let mut t = t.clone();
            t[at..at + 8].copy_from_slice(&[b[0].to_le_bytes(), b[1].to_le_bytes()].concat());
            let p = photo_info(&jpeg_of(&t)).place;
            assert!(b[1] == 0 && p.is_none() || p.is_some_and(|p| p.lat == 0.5));
        }
    }

    /// A photo from outside can be cut or changed anywhere: no panic, no endless loop.
    #[test]
    fn broken_files_give_no_panic() {
        assert_eq!(photo_info(b""), PhotoInfo::default());
        assert_eq!(
            photo_info(&[0xFF, 0xD8, 0xFF, 0xE1, 0xFF]),
            PhotoInfo::default()
        );
        for le in [true, false] {
            let t = tiff(le);
            for file in [jpeg_of(&t), png_of(&t), webp_of(&t)] {
                for n in 0..file.len() {
                    photo_info(&file[..n]);
                    for v in [0, 1, 0x7F, 0xFF] {
                        let mut f = file.clone();
                        f[n] = v;
                        photo_info(&f);
                        let end = (n + 4).min(f.len());
                        f[n..end].fill(v);
                        photo_info(&f);
                    }
                }
            }
        }
    }
}
