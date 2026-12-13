//! Writing a grid of cells as a file another program opens: CSV, and the
//! `.xlsx` spreadsheet of Excel, LibreOffice and Google Sheets. Used by the
//! extraction matrix's export ([`crate::matrix`]).
//!
//! The spreadsheet is written here, with no library: an `.xlsx` file is a
//! zip of five small XML files. The zip stores them as they are (no
//! compression), which every reader takes and which keeps the writer to a
//! few dozen lines. Text goes in as inline strings, which a spreadsheet
//! never runs as a formula.
//!
//! Analogy: the matrix is filled in on index cards; these are the two ways
//! of copying it onto paper for someone else's binder, a plain list with
//! commas and a printed form with its columns already drawn.

use std::fmt::Write as _;

/// One cell of the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    Text(String),
    Number(i64),
    Empty,
}

/// Whether a spreadsheet opening this CSV text could take it as a formula:
/// it starts with `=`, `+`, `@`, a tab or a carriage return, or with `-`
/// and is not a plain number ("-0.32" stays as it is, "-2+3" does not).
fn looks_like_formula(s: &str) -> bool {
    match s.chars().next() {
        Some('=' | '+' | '@' | '\t' | '\r') => true,
        Some('-') => s.trim().parse::<f64>().is_err(),
        _ => false,
    }
}

/// The grid as CSV (RFC 4180): fields split by commas, lines by CR LF, a
/// field with a comma, a quote or a line break between quotes, its quotes
/// doubled. A text a spreadsheet would run as a formula gets a `'` in
/// front, so opening the file cannot run anything.
pub(crate) fn csv(rows: &[Vec<Cell>]) -> String {
    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .map(|c| match c {
                Cell::Empty => String::new(),
                Cell::Number(n) => n.to_string(),
                Cell::Text(s) => {
                    let s = if looks_like_formula(s) {
                        format!("'{s}")
                    } else {
                        s.clone()
                    };
                    if s.contains([',', '"', '\n', '\r']) {
                        format!("\"{}\"", s.replace('"', "\"\""))
                    } else {
                        s
                    }
                }
            })
            .collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

/// `s` without the control characters XML 1.0 does not allow (a tab and a
/// line break stay).
fn xml_chars(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r')
                || !(c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        })
        .collect()
}

/// `s` with the five characters special to XML escaped.
fn markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    qn_cite::escape_markup(&mut out, s);
    out
}

/// `s` made safe inside XML text or an attribute (see [`xml_chars`] and
/// [`markup`]).
pub(crate) fn xml(s: &str) -> String {
    markup(&xml_chars(s))
}

/// A cell's text as the worksheet holds it. The characters XML refuses go
/// first, and only then is text that looks like an escape protected: done
/// the other way round, `_x00` + U+0001 + `41_` would lose its U+0001 after
/// the check and reach the spreadsheet as `_x0041_`, read back as "A".
fn cell_text(s: &str) -> String {
    markup(&literal_escapes(&xml_chars(s)))
}

/// `s` with every `_xHHHH_` it holds kept as written: a spreadsheet reads
/// that pattern in a cell's text as an escaped character (`_x0041_` is
/// "A"), so its first underscore is itself escaped (`_x005F_`), as the
/// format asks for text that only looks like an escape.
fn literal_escapes(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    for (i, ch) in s.char_indices() {
        let looks = ch == '_'
            && b.get(i + 1) == Some(&b'x')
            && b.get(i + 2..i + 6)
                .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
            && b.get(i + 6) == Some(&b'_');
        if looks {
            out.push_str("_x005F");
        }
        out.push(ch);
    }
    out
}

/// A column's letters, as a spreadsheet names it: 0 is A, 25 is Z, 26 is AA.
fn column_name(mut i: usize) -> String {
    let mut name = Vec::new();
    loop {
        // `i % 26` is below 26, so the cast cannot cut anything.
        #[allow(clippy::cast_possible_truncation)]
        name.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}

/// The longest sheet name a spreadsheet takes.
const MAX_SHEET_NAME: usize = 31;

/// A sheet name from `title`: the characters a spreadsheet refuses in one
/// (`[ ] : * ? / \`) left out, cut to 31, and "Matrix" when nothing is left.
fn sheet_name(title: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') && !c.is_control())
        .take(MAX_SHEET_NAME)
        .collect();
    let name = name.trim().trim_matches('\'').trim();
    if name.is_empty() {
        "Matrix".to_owned()
    } else {
        name.to_owned()
    }
}

/// The worksheet: the first row in bold and frozen at the top, so the
/// headings stay in view while scrolling.
fn worksheet(rows: &[Vec<Cell>]) -> String {
    let mut out = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetViews><sheetView workbookViewId="0">"#,
        r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#,
        r#"</sheetView></sheetViews><sheetData>"#,
    ));
    for (r, row) in rows.iter().enumerate() {
        let n = r + 1;
        let style = if r == 0 { r#" s="1""# } else { "" };
        let _ = write!(out, r#"<row r="{n}">"#);
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{n}", column_name(c));
            let _ = match cell {
                Cell::Empty => Ok(()),
                Cell::Number(v) => write!(out, r#"<c r="{at}"{style}><v>{v}</v></c>"#),
                Cell::Text(s) if s.is_empty() => Ok(()),
                Cell::Text(s) => write!(
                    out,
                    r#"<c r="{at}"{style} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                    cell_text(s)
                ),
            };
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData></worksheet>");
    out
}

/// The grid as an `.xlsx` spreadsheet with one sheet named after `title`.
pub(crate) fn xlsx(title: &str, rows: &[Vec<Cell>]) -> Vec<u8> {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const CT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{CT}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{CT}.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="{CT}.styles+xml"/></Types>"#
    );
    let rels = format!(
        r#"{HEAD}<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let workbook = format!(
        r#"{HEAD}<workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        xml(&sheet_name(title))
    );
    let book_rels = format!(
        r#"{HEAD}<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/styles" Target="styles.xml"/></Relationships>"#
    );
    // Two styles: the plain one, and bold for the headings.
    let styles = format!(
        r#"{HEAD}<styleSheet xmlns="{MAIN}"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#
    );
    zip_stored(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
        ("xl/worksheets/sheet1.xml", worksheet(rows).as_bytes()),
    ])
}

/// A zip of `files`, each stored as it is (method 0), dated 1 January 1980
/// (the earliest date a zip holds, so the same matrix always makes the same
/// file). Sizes fit in 32 bits: a matrix is far smaller than 4 GB.
fn zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    // Version 2.0, no flags, stored, time 00:00, date 1980-01-01.
    const COMMON: [u16; 5] = [20, 0, 0, 0, 0x21];
    let u16s = |out: &mut Vec<u8>, v: &[u16]| v.iter().for_each(|x| out.extend(x.to_le_bytes()));
    let u32s = |out: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|x| out.extend(x.to_le_bytes()));
    let len32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = len32(out.len());
        let crc = qn_qr::crc32(data);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Cell {
        Cell::Text(s.into())
    }

    #[test]
    fn csv_quotes_what_needs_it_and_never_starts_a_formula() {
        let rows = vec![
            vec![t("a,b"), t("say \"hi\""), Cell::Number(-3), Cell::Empty],
            vec![t("=HYPERLINK(1)"), t("-0.32"), t("-2+3"), t("two\nlines")],
            vec![t("@x"), t("+1"), t("plain"), t("")],
        ];
        assert_eq!(
            csv(&rows),
            "\"a,b\",\"say \"\"hi\"\"\",-3,\r\n'=HYPERLINK(1),-0.32,'-2+3,\"two\nlines\"\r\n'@x,'+1,plain,\r\n"
        );
    }

    #[test]
    fn columns_are_named_as_a_spreadsheet_names_them() {
        let names: Vec<String> = [0, 25, 26, 27, 51, 52, 701, 702]
            .into_iter()
            .map(column_name)
            .collect();
        assert_eq!(names, ["A", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA"]);
    }

    #[test]
    fn sheet_names_and_xml_text_are_made_safe() {
        assert_eq!(sheet_name("Review: [2026] a/b?"), "Review 2026 ab");
        assert_eq!(sheet_name("  ''  "), "Matrix");
        assert_eq!(sheet_name(&"x".repeat(40)).len(), 31);
        assert_eq!(xml("a<b & \"c\"\u{1}\td"), "a&lt;b &amp; &quot;c&quot;\td");
    }

    #[test]
    fn text_that_looks_like_an_escape_is_kept_as_typed() {
        assert_eq!(literal_escapes("_x0041_"), "_x005F_x0041_");
        assert_eq!(literal_escapes("a_x00e9_b_x41_"), "a_x005F_x00e9_b_x41_");
        assert_eq!(literal_escapes("já _x_ ok"), "já _x_ ok");
        let sheet = worksheet(&[vec![t("_x0041_")]]);
        assert!(sheet.contains(">_x005F_x0041_</t>"), "{sheet}");
        // A refused character inside the pattern goes before the check,
        // so what is left is still kept as typed.
        assert_eq!(cell_text("_x00\u{1}41_ <b>"), "_x005F_x0041_ &lt;b&gt;");
    }

    /// Reads a stored zip back: each file's name and bytes, with the CRC,
    /// the sizes and the central directory checked against what was written.
    fn unzip(z: &[u8]) -> Vec<(String, Vec<u8>)> {
        let u16_at = |i: usize| usize::from(u16::from_le_bytes([z[i], z[i + 1]]));
        let u32_at = |i: usize| u32::from_le_bytes([z[i], z[i + 1], z[i + 2], z[i + 3]]);
        let end = z.len() - 22;
        assert_eq!(u32_at(end), 0x0605_4b50);
        let count = u16_at(end + 10);
        let mut at = u32_at(end + 16) as usize;
        let mut out = Vec::new();
        for _ in 0..count {
            assert_eq!(u32_at(at), 0x0201_4b50);
            let name_len = u16_at(at + 28);
            let local = u32_at(at + 42) as usize;
            let name = String::from_utf8(z[at + 46..at + 46 + name_len].to_vec()).unwrap();
            assert_eq!(u32_at(local), 0x0403_4b50);
            let size = u32_at(local + 18) as usize;
            let start = local + 30 + u16_at(local + 26);
            let data = z[start..start + size].to_vec();
            assert_eq!(qn_qr::crc32(&data), u32_at(local + 14));
            assert_eq!(u32_at(at + 16), u32_at(local + 14));
            out.push((name, data));
            at += 46 + name_len;
        }
        out
    }

    #[test]
    fn the_spreadsheet_is_a_zip_of_the_parts_excel_reads() {
        let rows = vec![
            vec![t("Article"), t("Sample (page)")],
            vec![t("A & B <1>"), Cell::Number(3)],
            vec![Cell::Empty, t("")],
        ];
        let z = xlsx("Review", &rows);
        // The same grid always makes the same file.
        assert_eq!(z, xlsx("Review", &rows));
        let files = unzip(&z);
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/styles.xml",
                "xl/worksheets/sheet1.xml",
            ]
        );
        let sheet = String::from_utf8(files[5].1.clone()).unwrap();
        assert!(sheet.contains(
            r#"<c r="A1" s="1" t="inlineStr"><is><t xml:space="preserve">Article</t></is></c>"#
        ));
        assert!(sheet.contains(r#"<t xml:space="preserve">A &amp; B &lt;1&gt;</t>"#));
        assert!(sheet.contains(r#"<c r="B2"><v>3</v></c>"#));
        // Empty cells are left out, and the third row is there with none.
        assert!(sheet.contains(r#"<row r="3"></row>"#));
        let book = String::from_utf8(files[2].1.clone()).unwrap();
        assert!(book.contains(r#"<sheet name="Review" sheetId="1" r:id="rId1"/>"#));
    }
}
