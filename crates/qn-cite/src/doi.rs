//! DOIs: finding one in running text (the first pages of a PDF, a pasted
//! citation) and writing it in one canonical form.
//!
//! A DOI is "10." + a registrant code of digits (sometimes with dots) +
//! "/" + any suffix without spaces. DOIs are case-insensitive, so the
//! canonical form is lowercase, without "doi:" or a resolver address.

/// The DOI in canonical form, or `None` when `s` holds no DOI at its start
/// (after any "doi:", "info:doi/" or resolver address). `s` is a DOI field,
/// so everything up to the first space belongs to it, `<` and `>` included
/// (old Wiley DOIs carry them).
pub fn normalize_doi(s: &str) -> Option<String> {
    let lower = percent_decode(s.trim()).to_lowercase();
    let mut rest = lower.as_str();
    // Prefixes come stacked ("doi: https://www.doi.org/..."), so strip
    // them until none is left.
    loop {
        let before = rest.len();
        for prefix in [
            "https://",
            "http://",
            "www.",
            "dx.",
            "doi.org/",
            "info:doi/",
            "doi:",
            "doi ",
        ] {
            if let Some(r) = rest.strip_prefix(prefix) {
                rest = r.trim_start();
            }
        }
        if rest.len() == before {
            break;
        }
    }
    scan(rest, char::is_whitespace)
}

/// Whether `s` is already a DOI in the canonical form [`normalize_doi`]
/// gives (lowercase, a 4 to 9 digit registrant, a suffix that does not end
/// in punctuation), checked without decoding its escapes again: a "%23"
/// kept in a saved DOI stays as it is.
pub(crate) fn is_canonical_doi(s: &str) -> bool {
    !s.chars()
        .any(|c| c.is_whitespace() || c.is_control() || c.is_uppercase())
        && scan(s, char::is_whitespace).as_deref() == Some(s)
}

/// The first DOI in `text`, canonical. In running text a DOI also ends at a
/// quote, a brace or a backslash. Escapes such as "%2F" are read as in
/// `normalize_doi`, so a DOI inside a link is found either way.
pub fn find_doi(text: &str) -> Option<String> {
    let mut first = None;
    each_doi(text, |doi| {
        first = Some(doi);
        false
    });
    first
}

/// Every DOI in `text`, canonical, each once, in the order they come. Read
/// as [`find_doi`] reads the first.
pub fn find_dois(text: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<String> = Vec::new();
    each_doi(text, |doi| {
        if seen.insert(doi.clone()) {
            all.push(doi);
        }
        true
    });
    all
}

/// Hands each DOI in `text` to `found`, which returns false to stop. The
/// search goes on after the end of each DOI found, so a long run of DOIs
/// with no space between them is read once.
fn each_doi(text: &str, mut found: impl FnMut(String) -> bool) {
    let lower = percent_decode(text).to_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("10.") {
        let at = from + i;
        // "10." must start a token, not sit inside a number like 210.5.
        let before_ok = lower[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '.');
        if before_ok
            && let Some(doi) = scan(&lower[at..], |c| {
                c.is_whitespace() || matches!(c, '"' | '{' | '}' | '\\')
            })
        {
            // The DOI is the start of `lower[at..]`, so its end is a char
            // boundary there.
            from = at + doi.len();
            if !found(doi) {
                return;
            }
            continue;
        }
        from = at + 3;
    }
}

/// "%2F" and the like, as DOIs come in links. Only ASCII escapes are
/// decoded; anything else is left as it is.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
            && h < 8
        {
            out.push(h * 16 + l);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// The value of an ASCII hex digit, or `None` for any other byte.
fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|d| d as u8)
}

/// Reads a DOI starting exactly at `s`, up to the first char for which
/// `stop` holds.
fn scan(s: &str, stop: impl Fn(char) -> bool) -> Option<String> {
    let rest = s.strip_prefix("10.")?;
    let reg_len = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let registrant = &rest[..reg_len];
    let digits = registrant.split('.').next().unwrap_or("");
    if !(4..=9).contains(&digits.len()) || registrant.ends_with('.') {
        return None;
    }
    let after = rest[reg_len..].strip_prefix('/')?;
    let end = after.find(stop).unwrap_or(after.len());
    let suffix = trim_end(&after[..end]);
    if suffix.is_empty() {
        return None;
    }
    Some(format!("10.{registrant}/{suffix}"))
}

/// Drops what ends the sentence around a DOI: punctuation, and closing
/// brackets with no opening one inside the DOI. One pass, so a long run of
/// brackets costs no more than reading it.
fn trim_end(suffix: &str) -> &str {
    let count = |c: char| suffix.chars().filter(|&x| x == c).count();
    let mut extra = [
        (')', count(')').saturating_sub(count('('))),
        (']', count(']').saturating_sub(count('['))),
        ('>', count('>').saturating_sub(count('<'))),
    ];
    let mut end = suffix.len();
    while let Some(c) = suffix[..end].chars().next_back() {
        if matches!(c, '.' | ',' | ';' | ':' | '\'' | '’' | '”') {
            end -= c.len_utf8();
            continue;
        }
        match extra.iter_mut().find(|(close, n)| *close == c && *n > 0) {
            Some((_, n)) => {
                *n -= 1;
                end -= 1;
            }
            None => break,
        }
    }
    &suffix[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_distinct_dois_are_read_in_one_pass() {
        let text: String = (0..50_000).map(|n| format!("doi:10.1000/a{n} ")).collect();
        let all = find_dois(&text);
        assert_eq!(all.len(), 50_000);
        assert_eq!(all[0], "10.1000/a0");
        assert_eq!(all[49_999], "10.1000/a49999");
    }

    #[test]
    fn canonical_form() {
        assert_eq!(
            normalize_doi("10.1000/ABC.123").as_deref(),
            Some("10.1000/abc.123")
        );
        assert_eq!(
            normalize_doi("https://doi.org/10.1000/x").as_deref(),
            Some("10.1000/x")
        );
        assert_eq!(
            normalize_doi("doi: 10.1000/x").as_deref(),
            Some("10.1000/x")
        );
        assert_eq!(normalize_doi("DOI:10.1000/x").as_deref(), Some("10.1000/x"));
        assert_eq!(
            normalize_doi("http://dx.doi.org/10.1000/x").as_deref(),
            Some("10.1000/x")
        );
        assert_eq!(normalize_doi("10.12/x"), None, "registrant too short");
        assert_eq!(normalize_doi("10.1000/"), None);
        assert_eq!(normalize_doi("ver 10.1000/x"), None);
        assert_eq!(normalize_doi(""), None);
    }

    #[test]
    fn found_in_running_text() {
        let page = "Lancet 2020; 395: 497–506. Published Online January 24, 2020 \
                    https://doi.org/10.1016/S0140-6736(20)30183-5. See Comment";
        assert_eq!(
            find_doi(page).as_deref(),
            Some("10.1016/s0140-6736(20)30183-5")
        );
        assert_eq!(
            find_doi("(doi:10.1371/journal.pone.0123456).").as_deref(),
            Some("10.1371/journal.pone.0123456")
        );
        assert_eq!(
            find_doi("valor 210.5/3 e 10.5555/abc;").as_deref(),
            Some("10.5555/abc")
        );
        assert_eq!(
            find_doi("DOI 10.1093/ije/dyab123, 2021").as_deref(),
            Some("10.1093/ije/dyab123")
        );
        assert_eq!(find_doi("sem identificador 10.5 mg"), None);
        assert_eq!(
            find_doi("<10.1000/x>").as_deref(),
            Some("10.1000/x"),
            "an unmatched > is not part of it"
        );
    }

    #[test]
    fn old_wiley_dois_keep_their_angle_brackets() {
        let a = "10.1002/(SICI)1097-4636(199709)36:4<507::AID-JBM10>3.0.CO;2-A";
        let b = "10.1002/(SICI)1097-4636(199709)36:4<515::AID-JBM11>3.0.CO;2-B";
        assert_eq!(normalize_doi(a), Some(a.to_lowercase()));
        assert_ne!(normalize_doi(a), normalize_doi(b));
        assert_eq!(find_doi(&format!("see {a}.")), Some(a.to_lowercase()));
    }

    #[test]
    fn every_way_a_doi_is_written_gives_the_same_form() {
        for s in [
            "https://www.doi.org/10.1000/x",
            "doi: https://doi.org/10.1000/x",
            "info:doi/10.1000/x",
            "https://doi.org/10.1000%2Fx",
            "http://dx.doi.org/10.1000/X",
        ] {
            assert_eq!(normalize_doi(s).as_deref(), Some("10.1000/x"), "{s}");
        }
    }

    #[test]
    fn a_long_run_of_closing_brackets_is_trimmed_in_one_pass() {
        let s = format!("10.1000/a{}", ")".repeat(200_000));
        let t = std::time::Instant::now();
        assert_eq!(find_doi(&s).as_deref(), Some("10.1000/a"));
        assert!(t.elapsed().as_secs() < 2, "took {:?}", t.elapsed());
    }

    #[test]
    fn an_escaped_slash_in_a_link_is_found() {
        assert_eq!(
            find_doi("veja https://doi.org/10.1000%2Fx agora").as_deref(),
            Some("10.1000/x")
        );
        assert_eq!(
            find_doi("https://doi.org/10.1000/x").as_deref(),
            Some("10.1000/x")
        );
    }

    #[test]
    fn every_doi_in_a_text_is_found_once_in_order() {
        let t =
            "Este artigo: doi:10.1000/a. Citado: https://doi.org/10.2000/B, e de novo 10.1000/A.";
        assert_eq!(find_dois(t), ["10.1000/a", "10.2000/b"]);
        assert!(find_dois("nada aqui, 210.5 e 10.12/x").is_empty());
    }

    #[test]
    fn a_long_run_of_dois_with_no_space_is_read_once() {
        // Each "10." here starts a DOI that runs to the end of the text;
        // read from every one of them, the search would take n² steps.
        let s = "10.1234/".repeat(100_000);
        let t = std::time::Instant::now();
        assert_eq!(find_dois(&s).len(), 1);
        assert!(t.elapsed().as_secs() < 2, "took {:?}", t.elapsed());
    }
}
