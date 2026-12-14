//! The pieces every office file written by the app shares: the `.xlsx`
//! of the extraction matrix (`qn_core::sheet`) and the `.docx` of the
//! thesis (`qn_tese::docx`) are both zips of small XML files.
//!
//! - [`crc32`]: the checksum the zip (and the PNG of `qn_qr`) asks for;
//! - [`zip_stored`]: the zip itself, its files stored as they are;
//! - [`escape`] and [`escape_markup`]: text made safe inside XML (and
//!   HTML, for the citations of `qn_cite`);
//! - [`read_stored`]: the zip read back, checked, for the tests of the
//!   writers.
//!
//! Analogy: the writers are different forms (a spreadsheet, a thesis), and
//! this crate is the envelope and the ink they are all sent in.

/// The CRC-32 of zip and PNG (polynomial 0xEDB88320), bit by bit. The
/// files are small, so a 1 KB table would not pay for itself.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A zip of `files`, each stored as it is (method 0), dated 1 January 1980
/// (the earliest date a zip holds, so the same input always makes the same
/// file). Sizes fit in 32 bits: what the app writes is far below 4 GB.
pub fn zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    // Version 2.0, no flags, stored, time 00:00, date 1980-01-01.
    const COMMON: [u16; 5] = [20, 0, 0, 0, 0x21];
    let u16s = |out: &mut Vec<u8>, v: &[u16]| v.iter().for_each(|x| out.extend(x.to_le_bytes()));
    let u32s = |out: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|x| out.extend(x.to_le_bytes()));
    let len32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = len32(out.len());
        let crc = crc32(data);
        let size = len32(data.len());
        let name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);
        // Local header.
        u32s(&mut out, &[0x0403_4b50]);
        u16s(&mut out, &COMMON);
        u32s(&mut out, &[crc, size, size]);
        u16s(&mut out, &[name_len, 0]);
        out.extend(name.as_bytes());
        out.extend(*data);
        // Its entry in the central directory.
        u32s(&mut central, &[0x0201_4b50]);
        u16s(&mut central, &[20]);
        u16s(&mut central, &COMMON);
        u32s(&mut central, &[crc, size, size]);
        u16s(&mut central, &[name_len, 0, 0, 0, 0]);
        u32s(&mut central, &[0, offset]);
        central.extend(name.as_bytes());
    }
    let at = len32(out.len());
    let count = u16::try_from(files.len()).unwrap_or(u16::MAX);
    out.extend(&central);
    // End of central directory.
    u32s(&mut out, &[0x0605_4b50]);
    u16s(&mut out, &[0, 0, count, count]);
    u32s(&mut out, &[len32(central.len()), at]);
    u16s(&mut out, &[0]);
    out
}

/// `s` safe inside XML text or an attribute: the control characters XML
/// 1.0 refuses are left out (a tab and line breaks stay), and the five
/// characters special to XML are escaped by [`escape_markup`].
pub fn escape(s: &str) -> String {
    let allowed: String = s
        .chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r')
                || !(c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        })
        .collect();
    let mut out = String::with_capacity(allowed.len());
    escape_markup(&mut out, &allowed);
    out
}

/// Writes text with the five HTML and XML special characters escaped (the
/// apostrophe as `&#39;`, which both read), so it is safe inside HTML text
/// or a quoted attribute. Control characters pass unchanged: an XML writer
/// calls [`escape`], which leaves out first those XML 1.0 forbids.
pub fn escape_markup(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

/// A zip written by [`zip_stored`] read back: each file's name and bytes,
/// in order. `None` when anything does not add up: a signature, a size, a
/// name, the CRC, or a central entry that disagrees with its local header.
/// Only stored files are read; it is the writers' check, not a general
/// unzip.
pub fn read_stored(z: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let u16_at = |i: usize| -> Option<usize> {
        Some(usize::from(u16::from_le_bytes(
            z.get(i..i + 2)?.try_into().ok()?,
        )))
    };
    let u32_at =
        |i: usize| -> Option<u32> { Some(u32::from_le_bytes(z.get(i..i + 4)?.try_into().ok()?)) };
    let end = z.len().checked_sub(22)?;
    (u32_at(end)? == 0x0605_4b50).then_some(())?;
    let count = u16_at(end + 10)?;
    let mut at = usize::try_from(u32_at(end + 16)?).ok()?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        (u32_at(at)? == 0x0201_4b50).then_some(())?;
        let name_len = u16_at(at + 28)?;
        let local = usize::try_from(u32_at(at + 42)?).ok()?;
        let name = String::from_utf8(z.get(at + 46..at + 46 + name_len)?.to_vec()).ok()?;
        (u32_at(local)? == 0x0403_4b50 && u16_at(local + 8)? == 0).then_some(())?;
        let size = usize::try_from(u32_at(local + 18)?).ok()?;
        let start = local + 30 + u16_at(local + 26)?;
        let data = z.get(start..start + size)?.to_vec();
        let crc = u32_at(local + 14)?;
        (crc32(&data) == crc && u32_at(at + 16)? == crc).then_some(())?;
        out.push((name, data));
        at += 46 + name_len;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_known_value() {
        // The reference value of zlib for "123456789".
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn a_stored_zip_reads_back_as_written_and_always_the_same() {
        let files: [(&str, &[u8]); 3] = [
            ("a.xml", b"<a/>"),
            ("dir/b.bin", &[0, 1, 255]),
            ("empty", b""),
        ];
        let z = zip_stored(&files);
        assert_eq!(z, zip_stored(&files));
        let back = read_stored(&z).expect("reads back");
        let names: Vec<&str> = back.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a.xml", "dir/b.bin", "empty"]);
        assert_eq!(back[1].1, [0, 1, 255]);
        // A flipped byte in a file, or a file cut short, is caught.
        let mut bad = z.clone();
        bad[30 + "a.xml".len()] ^= 1;
        assert!(read_stored(&bad).is_none());
        assert!(read_stored(&z[..z.len() - 1]).is_none());
        assert!(read_stored(b"").is_none());
    }

    #[test]
    fn xml_text_is_escaped_and_refused_characters_go() {
        assert_eq!(
            escape("a<b & \"c\" 'd'\u{1}\te\u{FFFF}"),
            "a&lt;b &amp; &quot;c&quot; &#39;d&#39;\te"
        );
    }
}
