//! RIS, the tagged format EndNote, Mendeley, Zotero and most journal sites
//! export: one "XX  - value" line per field, from "TY" to "ER".

use crate::{CiteError, Date, Kind, Name, Reference, Result, normalize_doi};
use std::fmt::Write as _;

/// The kind of reference an RIS `TY` stands for; an unknown one is a document.
fn kind_of(ty: &str) -> Kind {
    match ty {
        "JOUR" | "JFULL" | "EJOUR" => Kind::Article,
        "MGZN" => Kind::from_csl("article-magazine"),
        "NEWS" => Kind::from_csl("article-newspaper"),
        "BOOK" | "EBOOK" | "EDBOOK" => Kind::Book,
        "CHAP" | "ECHAP" => Kind::Chapter,
        "ENCYC" => Kind::from_csl("entry-encyclopedia"),
        "DICT" => Kind::from_csl("entry-dictionary"),
        "CONF" | "CPAPER" => Kind::Conference,
        "THES" => Kind::Thesis,
        "RPRT" | "GOVDOC" => Kind::Report,
        "ELEC" | "WEB" => Kind::Webpage,
        "BLOG" => Kind::from_csl("post-weblog"),
        "UNPB" | "INPR" | "MANSCPT" => Kind::Preprint,
        "DATA" | "DBASE" => Kind::Dataset,
        other => match OTHER_TYPES.iter().find(|(ty, _)| *ty == other) {
            Some((_, csl)) => Kind::from_csl(csl),
            None => Kind::Other("document".into()),
        },
    }
}

/// RIS types with a CSL type of their own and no named kind.
const OTHER_TYPES: &[(&str, &str)] = &[
    ("PAT", "patent"),
    ("COMP", "software"),
    ("CASE", "legal_case"),
    ("STAT", "legislation"),
    ("BILL", "bill"),
    ("HEAR", "hearing"),
    ("MAP", "map"),
    ("ART", "graphic"),
    ("VIDEO", "motion_picture"),
    ("MPCT", "motion_picture"),
    ("SOUND", "song"),
    ("MUSIC", "musical_score"),
    ("PCOMM", "personal_communication"),
    ("ICOMM", "personal_communication"),
    ("SLIDE", "speech"),
    ("STAND", "standard"),
];

/// The RIS `TY` a kind of reference is written as, by its CSL type first and then by
/// its base kind.
fn ty_of(kind: &Kind) -> &'static str {
    match kind.csl() {
        "article-magazine" => return "MGZN",
        "article-newspaper" => return "NEWS",
        "entry-encyclopedia" => return "ENCYC",
        "entry-dictionary" => return "DICT",
        "post-weblog" => return "BLOG",
        csl => {
            if let Some((ty, _)) = OTHER_TYPES.iter().find(|(_, c)| *c == csl) {
                return ty;
            }
        }
    }
    match kind.base() {
        Kind::Article => "JOUR",
        Kind::Book => "BOOK",
        Kind::Chapter => "CHAP",
        Kind::Conference => "CPAPER",
        Kind::Thesis => "THES",
        Kind::Report => "RPRT",
        Kind::Webpage => "ELEC",
        Kind::Preprint => "UNPB",
        Kind::Dataset => "DATA",
        Kind::Other(_) => "GEN",
    }
}

/// The tags of the RIS specification. A line in the standard shape
/// ("XX  - ") is a field whatever its tag; a line in a looser shape ("XX -",
/// "XX-") only when its tag is one of these, so a wrapped line that starts
/// "UK - based" continues the field above. In a file that uses the
/// standard shape anywhere, only TY and ER may be loose.
const TAGS: &[&str] = &[
    "TY", "A1", "A2", "A3", "A4", "AB", "AD", "AN", "AU", "BT", "C1", "C2", "C3", "C4", "C5", "C6",
    "C7", "C8", "CA", "CN", "CP", "CT", "CY", "DA", "DB", "DO", "DP", "ED", "EP", "ET", "ID", "IS",
    "J1", "J2", "JA", "JF", "JO", "KW", "L1", "L2", "L3", "L4", "LA", "LB", "LK", "M1", "M2", "M3",
    "N1", "N2", "NV", "OP", "PB", "PP", "PY", "RI", "RN", "RP", "SE", "SN", "SP", "ST", "T1", "T2",
    "T3", "TA", "TI", "TT", "U1", "U2", "U3", "U4", "U5", "UR", "VL", "VO", "Y1", "Y2", "ER",
];

/// RIS tags that have a CSL variable but no field of their own in a
/// Reference: read into `extra` under the CSL name and written back.
const EXTRA: &[(&str, &str)] = &[
    ("N1", "note"),
    ("ST", "title-short"),
    ("AN", "archive_location"),
    ("ET", "edition"),
];

/// A line's tag and value, if it is a tagged line ("AU  - Silva, Ana").
/// Some exporters write one space before the hyphen, none after it, or
/// end a record with "ER -".
pub(crate) fn tagged(line: &str, strict: bool) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_uppercase() || !bytes[1].is_ascii_alphanumeric() {
        return None;
    }
    let tag = &line[..2];
    if line[2..].starts_with("  -") {
        let value = &line[5..];
        return Some((tag, value.strip_prefix(' ').unwrap_or(value).trim_end()));
    }
    let rest = line[2..].trim_start_matches(' ');
    let value = rest.strip_prefix('-')?;
    // In a file that uses the standard shape, a loose line is a field only
    // for TY and ER: "CT - guided biopsy" in an abstract is a wrapped line.
    // "TY-JOUR", with no space at all, is read the same way.
    let loose_ok = TAGS.contains(&tag) && (!strict || tag == "TY" || tag == "ER");
    if !loose_ok {
        return None;
    }
    Some((tag, value.strip_prefix(' ').unwrap_or(value).trim_end()))
}

/// Whether the file uses the standard tag shape ("XX  -") anywhere, which
/// makes loose shapes count only for TY and ER (see `tagged`).
pub(crate) fn strict(text: &str) -> bool {
    text.lines().any(|l| {
        let b = l.trim_start_matches('\u{feff}').as_bytes();
        b.len() >= 5
            && b[0].is_ascii_uppercase()
            && b[1].is_ascii_alphanumeric()
            && &b[2..5] == b"  -"
    })
}

/// A line as `from_ris` reads it: files joined end to end carry a
/// byte-order mark on later lines, and Windows ends lines with "\r".
pub(crate) fn clean(raw: &str) -> &str {
    raw.trim_end_matches('\r').trim_start_matches('\u{feff}')
}

/// Parses an RIS file. Lines without a tag continue the previous field.
pub fn from_ris(text: &str) -> Result<Vec<Reference>> {
    let text = text.trim_start_matches('\u{feff}');
    let mut refs = Vec::new();
    let mut current: Option<Vec<(String, String)>> = None;
    let strict = strict(text);
    for (n, raw) in text.lines().enumerate() {
        let line = clean(raw);
        match tagged(line, strict) {
            Some(("TY", ty)) => {
                if current.is_some() {
                    return Err(CiteError::Ris {
                        line: n + 1,
                        why: "TY before ER".into(),
                    });
                }
                current = Some(vec![("TY".into(), ty.trim().to_ascii_uppercase())]);
            }
            Some(("ER", _)) => match current.take() {
                Some(fields) => refs.push(fields_to_reference(&fields)),
                None => {
                    return Err(CiteError::Ris {
                        line: n + 1,
                        why: "ER without TY".into(),
                    });
                }
            },
            Some((tag, value)) => match current.as_mut() {
                Some(fields) => fields.push((tag.into(), value.into())),
                None => {
                    return Err(CiteError::Ris {
                        line: n + 1,
                        why: "field before TY".into(),
                    });
                }
            },
            None if line.trim().is_empty() => {}
            // Text between records (a header, a note) is not part of any.
            None => {
                if let Some((_, value)) = current.as_mut().and_then(|f| f.last_mut()) {
                    value.push(' ');
                    value.push_str(line.trim());
                }
            }
        }
    }
    if current.is_some() {
        return Err(CiteError::Ris {
            line: text.lines().count(),
            why: "record without ER".into(),
        });
    }
    // Text with no record in it is not an empty library.
    if refs.is_empty() && !text.trim().is_empty() {
        return Err(CiteError::Ris {
            line: 1,
            why: "no record found".into(),
        });
    }
    Ok(refs)
}

/// The tags of one RIS record as a Reference: the first tag in priority order
/// wins, and repeated tags (authors, keywords, notes) are all kept.
fn fields_to_reference(fields: &[(String, String)]) -> Reference {
    let all = |tags: &[&str]| -> Vec<String> {
        fields
            .iter()
            .filter(|(t, v)| tags.contains(&t.as_str()) && !v.trim().is_empty())
            .map(|(_, v)| v.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    };
    let first = |tags: &[&str]| -> String {
        // In tag-priority order, not file order.
        tags.iter()
            .find_map(|t| all(&[t]).into_iter().next())
            .unwrap_or_default()
    };
    let ty = first(&["TY"]);
    let kind = kind_of(&ty);
    // RIS writes people "Family, Given"; a name with no comma is an
    // organization, and so is one that ends in a comma, as EndNote marks
    // a corporate author ("Johnson & Johnson, Inc.,").
    let names = |tags: &[&str]| -> Vec<Name> {
        all(tags)
            .iter()
            .map(|n| {
                if let Some(org) = n.strip_suffix(',').filter(|o| o.contains(',')) {
                    Name::literal(org)
                } else if n.contains(',') || has_initial(n) {
                    Name::parse(n)
                } else {
                    Name::literal(n)
                }
            })
            .filter(|n| !n.is_empty())
            .collect()
    };
    let start = first(&["SP"]);
    let end = first(&["EP"]);
    let pages = match (start.is_empty(), end.is_empty()) {
        (false, false) if start != end => format!("{start}-{end}"),
        (false, _) => start.replace("--", "-"),
        // Only the last page: still the page there is.
        (true, false) => end,
        (true, true) => String::new(),
    };
    // SN holds an ISSN or an ISBN, sometimes both, one per line or
    // several on one line; the shape says which.
    let (mut isbn, mut issn) = (Vec::new(), Vec::new());
    for value in all(&["SN"]) {
        for sn in value.split([',', ';', ' ']).filter(|v| !v.is_empty()) {
            match standard_number(sn) {
                Some(false) => isbn.push(sn.to_string()),
                None if matches!(kind.base(), Kind::Book | Kind::Chapter) => {
                    isbn.push(sn.to_string())
                }
                Some(true) | None => issn.push(sn.to_string()),
            }
        }
    }
    let (isbn, issn) = (isbn.join(", "), issn.join(", "));
    let doi_raw = first(&["DO"]);
    let py = first(&["PY", "Y1"]);
    let issued = date(&py, &first(&["DA"]));
    // ED is always an editor; A2 is one for a chapter, book or paper
    // (for other kinds some exporters put a series editor there).
    let editors = {
        let mut eds = names(&["ED"]);
        if matches!(kind.base(), Kind::Chapter | Kind::Book | Kind::Conference) {
            eds.extend(names(&["A2"]));
        }
        eds
    };
    Reference {
        id: first(&["ID"]),
        kind,
        title: first(&["TI", "T1", "CT"]),
        authors: names(&["AU", "A1"]),
        editors,
        container: first(&["T2", "JF", "JO", "BT", "JA", "J2"]),
        issued,
        volume: first(&["VL"]),
        issue: first(&["IS", "CP"]),
        pages,
        doi: normalize_doi(&doi_raw).unwrap_or(doi_raw),
        url: first(&["UR", "L2"]),
        isbn,
        issn,
        publisher: first(&["PB"]),
        place: first(&["CY", "PP"]),
        abstract_: first(&["AB", "N2"]),
        keywords: all(&["KW"]),
        language: first(&["LA"]),
        // Zotero writes one N1 per note: they are kept, one per line.
        extra: {
            let mut extra: serde_json::Map<_, _> = EXTRA
                .iter()
                .filter_map(|(tag, csl)| {
                    let v = if *tag == "N1" {
                        all(&[tag]).join("\n")
                    } else {
                        first(&[tag])
                    };
                    (!v.is_empty()).then(|| ((*csl).to_string(), serde_json::Value::String(v)))
                })
                .collect();
            // "In press" in PY is no date; it is kept as written.
            let literal = py.trim_end_matches('/').trim();
            if issued.is_none() && !literal.is_empty() {
                extra.insert("issued".into(), serde_json::json!({ "literal": literal }));
            }
            extra
        },
    }
}

/// A name as RIS writes it: "Family, Given", or an organization as it is.
/// An organization with a comma in it ("Johnson & Johnson, Inc.") gets
/// the trailing comma EndNote uses for corporate authors, so it is not
/// read back as a person; readers without that convention may still split it.
fn ris_name(n: &Name) -> String {
    if !n.literal.is_empty() && n.literal.contains(',') {
        format!("{},", n.literal)
    } else {
        n.sortable()
    }
}

/// "J. Smith", "Ana M Silva": a word that is one capital letter, with or
/// without a dot, marks a person even without the comma.
fn has_initial(name: &str) -> bool {
    name.split_whitespace().any(|w| {
        let w = w.trim_end_matches('.');
        w.chars().count() == 1 && w.chars().all(char::is_uppercase)
    })
}

/// Some(true) for an ISSN ("1234-567X"), Some(false) for an ISBN (10 or
/// 13 digits, hyphens allowed), None when the shape says neither.
fn standard_number(s: &str) -> Option<bool> {
    let b = s.as_bytes();
    let digit = |c: &u8| c.is_ascii_digit();
    if b.len() == 9
        && b[..4].iter().all(digit)
        && b[4] == b'-'
        && b[5..8].iter().all(digit)
        && (b[8].is_ascii_digit() || b[8] == b'X' || b[8] == b'x')
    {
        return Some(true);
    }
    let core: Vec<u8> = b.iter().copied().filter(|c| *c != b'-').collect();
    let body = |n: usize| core[..n].iter().all(digit);
    match core.len() {
        13 if body(13) => Some(false),
        10 if body(9) && (core[9].is_ascii_digit() || core[9] == b'X' || core[9] == b'x') => {
            Some(false)
        }
        _ => None,
    }
}

/// PY holds the year (sometimes "2021///"); DA may add month and day. DA
/// counts only when its year agrees with PY.
fn date(py: &str, da: &str) -> Option<Date> {
    let year = Date::parse(py);
    let full = Date::parse(da);
    match (year, full) {
        (Some(y), Some(f)) if f.year == y.year && y.month.is_none() => Some(f),
        // DA adds the day PY left out, when they agree on the month.
        (Some(y), Some(f)) if f.year == y.year && f.month == y.month && y.day.is_none() => Some(f),
        (Some(y), _) => Some(y),
        (None, f) => f,
    }
}

/// Writes the references as RIS, with Windows line ends as the format's
/// specification asks (every reader also takes plain newlines).
pub fn to_ris(refs: &[Reference]) -> String {
    let mut out = String::new();
    for r in refs {
        let mut line = |tag: &str, value: &str| {
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            if !value.is_empty() {
                let _ = write!(out, "{tag}  - {value}\r\n");
            }
        };
        line("TY", ty_of(&r.kind));
        line("ID", &r.id);
        line("TI", &r.title);
        for a in &r.authors {
            line("AU", &ris_name(a));
        }
        for e in &r.editors {
            line("ED", &ris_name(e));
        }
        line("T2", &r.container);
        if let Some(d) = r.issued {
            line("PY", &d.year.to_string());
            // RIS dates are YYYY/MM/DD with empty parts left blank.
            let da = match (d.valid_month(), d.valid_day()) {
                (Some(m), Some(day)) => format!("{:04}/{m:02}/{day:02}", d.year),
                (Some(m), None) => format!("{:04}/{m:02}/", d.year),
                _ => String::new(),
            };
            line("DA", &da);
        } else if let Some(literal) = r.issued_literal() {
            // "in press": EndNote writes it in the year field too.
            line("PY", literal);
        }
        line("VL", &r.volume);
        line("IS", &r.issue);
        let pages = r.pages.replace(['–', '—'], "-");
        match pages.split_once('-') {
            Some((sp, ep)) => {
                line("SP", sp.trim());
                line("EP", ep.trim_start_matches('-').trim());
            }
            None => line("SP", &pages),
        }
        line("DO", &r.doi);
        line("UR", &r.url);
        for sn in [&r.isbn, &r.issn]
            .into_iter()
            .flat_map(|v| v.split([',', ';', ' ']))
            .filter(|v| !v.is_empty())
        {
            line("SN", sn);
        }
        line("PB", &r.publisher);
        line("CY", &r.place);
        line("AB", &r.abstract_);
        for k in &r.keywords {
            line("KW", k);
        }
        line("LA", &r.language);
        for (tag, csl) in EXTRA {
            let v = r.extra.get(*csl).and_then(|v| v.as_str()).unwrap_or("");
            // Notes are one N1 each, as they are read; any other field is
            // one line, since only its first tag is read back.
            if *tag == "N1" {
                for part in v.lines() {
                    line(tag, part);
                }
            } else {
                line(tag, v);
            }
        }
        out += "ER  - \r\n\r\n";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}TY  - JOUR\r\n\
        TI  - Exercício e sono:\r\n\
        \x20 um ensaio clínico\r\n\
        AU  - Silva, Ana Maria\r\n\
        AU  - van der Berg, Jan\r\n\
        JO  - Rev Saude\r\n\
        T2  - Revista de Saúde\r\n\
        PY  - 2021\r\n\
        DA  - 2021/03/09/\r\n\
        VL  - 12\r\n\
        IS  - 3\r\n\
        SP  - 101\r\n\
        EP  - 110\r\n\
        DO  - 10.5555/RS.2021.12\r\n\
        SN  - 1234-5678\r\n\
        KW  - sono\r\n\
        KW  - exercício\r\n\
        ER  - \r\n\
        \r\n\
        TY  - CHAP\r\n\
        TI  - Capítulo um\r\n\
        AU  - Lima, Pedro\r\n\
        A2  - Souza, Clara\r\n\
        BT  - Manual\r\n\
        PY  - 2019///\r\n\
        SN  - 978-85-0000-000-0\r\n\
        PB  - Editora\r\n\
        CY  - São Paulo\r\n\
        ER  -\r\n";

    #[test]
    fn reads_what_journal_sites_export() {
        let refs = from_ris(SAMPLE).unwrap();
        assert_eq!(refs.len(), 2);
        let a = &refs[0];
        assert_eq!(a.kind, Kind::Article);
        assert_eq!(a.title, "Exercício e sono: um ensaio clínico");
        assert_eq!(
            a.authors[1],
            Name {
                particle: "van der".into(),
                ..Name::new("Jan", "Berg")
            }
        );
        assert_eq!(
            a.container, "Revista de Saúde",
            "T2 wins over the abbreviation"
        );
        assert_eq!(
            a.issued,
            Some(Date {
                year: 2021,
                month: Some(3),
                day: Some(9)
            }),
            "DA adds to PY"
        );
        assert_eq!(a.pages, "101-110");
        assert_eq!(a.doi, "10.5555/rs.2021.12");
        assert_eq!(a.issn, "1234-5678");
        assert_eq!(a.keywords, ["sono", "exercício"]);
        let b = &refs[1];
        assert_eq!(b.kind, Kind::Chapter);
        assert_eq!(b.title, "Capítulo um");
        assert_eq!(b.editors, [Name::new("Clara", "Souza")]);
        assert_eq!(b.isbn, "978-85-0000-000-0");
        assert_eq!(b.place, "São Paulo");
    }

    #[test]
    fn broken_files_name_the_line() {
        assert_eq!(
            from_ris("AU  - Silva\r\n").unwrap_err(),
            CiteError::Ris {
                line: 1,
                why: "field before TY".into()
            }
        );
        assert_eq!(
            from_ris("TY  - JOUR\nTI  - x\nTY  - BOOK\n").unwrap_err(),
            CiteError::Ris {
                line: 3,
                why: "TY before ER".into()
            }
        );
        assert!(from_ris("TY  - JOUR\nTI  - x\n").is_err());
        assert!(from_ris("ER  - \n").is_err());
        assert!(from_ris("").unwrap().is_empty());
    }

    #[test]
    fn writing_then_reading_gives_the_same_references() {
        let refs = from_ris(SAMPLE).unwrap();
        let text = to_ris(&refs);
        assert!(text.contains("SP  - 101\r\nEP  - 110\r\n"));
        assert!(text.contains("DA  - 2021/03/09\r\n"));
        assert_eq!(from_ris(&text).unwrap(), refs);
    }

    #[test]
    fn loose_files_from_real_exporters() {
        let text = "Exportado pelo site X\r\n\
            \u{feff}TY  - JOUR\r\n\
            TI  - Um estudo\r\n\
            AB  - Resultado do\r\n\
            UK - based cohort\r\n\
            AU  - Organização Mundial da Saúde\r\n\
            ER -\r\n\
            nota solta\r\n\
            \u{feff}TY  - BOOK\r\n\
            TI  - Outro\r\n\
            ER  - \r\n";
        let refs = from_ris(text).unwrap();
        assert_eq!(
            refs.len(),
            2,
            "a header, a note and a second BOM are ignored"
        );
        assert_eq!(refs[0].abstract_, "Resultado do UK - based cohort");
        assert_eq!(
            refs[0].authors,
            [Name::literal("Organização Mundial da Saúde")]
        );
        assert_eq!(refs[1].title, "Outro");
    }

    #[test]
    fn editors_isbns_issns_and_notes_are_kept() {
        let text = "TY  - JOUR\nTI  - X\nED  - Souza, Clara\n\
            SN  - 1234-5678\nSN  - 2345-678X\nN1  - lido\nST  - X curto\nER  - \n\
            TY  - BOOK\nTI  - Y\nSN  - 0-306-40615-2\nSN  - 1111-2222\nER  - \n";
        let refs = from_ris(text).unwrap();
        assert_eq!(refs[0].editors, [Name::new("Clara", "Souza")]);
        assert_eq!(refs[0].issn, "1234-5678, 2345-678X");
        assert_eq!(refs[0].extra["note"], "lido");
        assert_eq!(refs[1].isbn, "0-306-40615-2");
        assert_eq!(
            refs[1].issn, "1111-2222",
            "an ISSN on a book is still an ISSN"
        );
        let out = to_ris(&refs);
        assert!(
            out.contains("SN  - 1234-5678\r\nSN  - 2345-678X\r\n"),
            "{out}"
        );
        assert!(out.contains("N1  - lido\r\n"), "{out}");
        assert_eq!(from_ris(&out).unwrap(), refs);
    }

    #[test]
    fn family_names_alone_and_subtypes_round_trip() {
        let r = Reference {
            kind: Kind::from_csl("article-newspaper"),
            title: "Notícia".into(),
            authors: vec![Name::new("", "Platão"), Name::literal("OMS")],
            issued: Some(Date {
                year: 2021,
                month: Some(13),
                day: Some(2),
            }),
            ..Default::default()
        };
        let out = to_ris(std::slice::from_ref(&r));
        assert!(out.starts_with("TY  - NEWS\r\n"), "{out}");
        assert!(!out.contains("DA  -"), "a bad month is not written: {out}");
        let back = &from_ris(&out).unwrap()[0];
        assert_eq!(back.kind, r.kind);
        assert_eq!(back.authors, r.authors);
    }

    #[test]
    fn loose_lines_in_a_standard_file_are_wrapped_text() {
        let text = "TY  - JOUR\nAB  - Patients underwent\nCT - guided biopsy.\nER - \n\
            TY - BOOK\nTI  - Outro\nER  - \n";
        let refs = from_ris(text).unwrap();
        assert_eq!(refs[0].abstract_, "Patients underwent CT - guided biopsy.");
        assert_eq!(refs[1].kind, Kind::Book, "TY may be loose");
        let loose = from_ris("TY - JOUR\nTI - Só solto\nAU - Silva, Ana\nER -\n").unwrap();
        assert_eq!(
            loose[0].title, "Só solto",
            "a file that is loose throughout"
        );
        assert_eq!(loose[0].authors, [Name::new("Ana", "Silva")]);
    }

    #[test]
    fn notes_types_initials_and_spacing_round_trip() {
        let text = "TY  - PAT\nTI  - A  patente\nAU  - J. Smith\nN1  - primeira nota\nN1  - segunda nota\nER  - \n";
        let refs = from_ris(text).unwrap();
        assert_eq!(refs[0].kind, Kind::from_csl("patent"));
        assert_eq!(refs[0].title, "A patente");
        assert_eq!(refs[0].authors, [Name::new("J.", "Smith")]);
        assert_eq!(refs[0].extra["note"], "primeira nota\nsegunda nota");
        let out = to_ris(&refs);
        assert!(out.starts_with("TY  - PAT\r\n"), "{out}");
        assert_eq!(from_ris(&out).unwrap(), refs);
    }

    #[test]
    fn tags_with_no_space_before_the_hyphen_are_read() {
        let refs = from_ris("TY-JOUR\nTI-Título\nAU-Silva, Ana\nER-\n").unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].title, "Título");
        // Text with no record is an error, not an empty library.
        assert!(from_ris("só texto\noutra linha\n").is_err());
        assert_eq!(from_ris("  \n").unwrap(), []);
        // In a standard file, a wrapped line stays text.
        let refs =
            from_ris("TY  - JOUR\r\nAB  - Uso de\r\nCT-guided biopsy\r\nER  - \r\n").unwrap();
        assert_eq!(refs[0].abstract_, "Uso de CT-guided biopsy");
    }

    #[test]
    fn an_organization_with_a_comma_stays_one() {
        let r = Reference {
            title: "T".into(),
            authors: vec![
                Name::literal("Johnson & Johnson, Inc."),
                Name::literal("World Health Organization"),
                Name::new("Ana", "Silva"),
            ],
            ..Default::default()
        };
        let out = to_ris(std::slice::from_ref(&r));
        assert!(out.contains("AU  - Johnson & Johnson, Inc.,\r\n"), "{out}");
        assert_eq!(from_ris(&out).unwrap()[0].authors, r.authors);
        // "Silva," is still a family name alone.
        let refs = from_ris("TY  - JOUR\nAU  - Platão,\nER  - \n").unwrap();
        assert_eq!(refs[0].authors[0].family, "Platão");
    }

    #[test]
    fn last_page_day_edition_and_press_survive() {
        let text = "TY  - JOUR\nEP  - 110\nPY  - 2021/03/\nDA  - 2021/03/09\nER  - \n";
        let refs = from_ris(text).unwrap();
        assert_eq!(refs[0].pages, "110");
        assert_eq!(refs[0].issued, Date::parse("2021-03-09"));
        let refs = from_ris("TY  - JOUR\nPY  - 2021/03/\nDA  - 2021/04/09\nER  - \n").unwrap();
        assert_eq!(refs[0].issued, Date::parse("2021-03"));

        let mut r = Reference {
            title: "T".into(),
            ..Default::default()
        };
        r.extra
            .insert("edition".into(), serde_json::json!("Segunda\nedição"));
        r.extra.insert(
            "issued".into(),
            serde_json::json!({ "literal": "in press" }),
        );
        let out = to_ris(std::slice::from_ref(&r));
        assert_eq!(out.matches("ET  - ").count(), 1, "{out}");
        assert!(out.contains("PY  - in press"), "{out}");
        let back = from_ris(&out).unwrap();
        assert_eq!(back[0].extra["edition"], "Segunda edição");
        assert_eq!(back[0].extra["issued"]["literal"], "in press");
        assert_eq!(back[0].issued, None);
    }
}
