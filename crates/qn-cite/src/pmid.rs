//! PMIDs: PubMed's number for an article, written in one canonical form.
//!
//! A PMID is a positive whole number (eight digits today). People write it
//! as "PMID: 12345678", "pmid:12345678" or as PubMed's address, so the
//! canonical form is the bare number with no leading zeros.

use crate::Reference;

/// The longest PMID read: PubMed's numbers have eight digits and will
/// need nine some day; anything longer is not one.
const MAX_DIGITS: usize = 9;

/// The PMID in canonical form ("12345678"), or `None` when `s` is not
/// one: after any "PMID:", "PubMed:" or PubMed address, only digits, at
/// most nine of them, and not all zeros.
pub fn normalize_pmid(s: &str) -> Option<String> {
    let lower = s.trim().to_ascii_lowercase();
    let mut rest = lower.as_str();
    for prefix in [
        "https://",
        "http://",
        "www.",
        "pubmed.ncbi.nlm.nih.gov/",
        "ncbi.nlm.nih.gov/pubmed/",
        "pmid:",
        "pmid",
        "pubmed:",
    ] {
        if let Some(r) = rest.strip_prefix(prefix) {
            rest = r.trim_start();
        }
    }
    let digits = rest.strip_suffix('/').unwrap_or(rest);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = digits.trim_start_matches('0');
    (!number.is_empty() && number.len() <= MAX_DIGITS).then(|| number.to_owned())
}

impl Reference {
    /// The record's PMID (CSL keeps it under "PMID", as text or a
    /// number), canonical, when it has a real one.
    pub fn pmid(&self) -> Option<String> {
        match self.extra.get("PMID")? {
            serde_json::Value::String(s) => normalize_pmid(s),
            serde_json::Value::Number(n) => normalize_pmid(&n.to_string()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_form() {
        for written in [
            "12345678",
            " PMID: 12345678 ",
            "pmid:12345678",
            "PMID 12345678",
            "PubMed:12345678",
            "https://pubmed.ncbi.nlm.nih.gov/12345678/",
            "http://www.ncbi.nlm.nih.gov/pubmed/12345678",
            "0012345678",
        ] {
            assert_eq!(
                normalize_pmid(written).as_deref(),
                Some("12345678"),
                "{written}"
            );
        }
    }

    #[test]
    fn what_is_not_a_pmid_reads_as_none() {
        for written in [
            "",
            "0",
            "000",
            "12a45",
            "-12",
            "1234567890",
            "10.1000/x",
            "PMID:",
            "12 34",
            "123/456",
        ] {
            assert_eq!(normalize_pmid(written), None, "{written}");
        }
    }

    #[test]
    fn the_record_keeps_its_pmid_as_text_or_number() {
        let mut r = Reference::default();
        assert_eq!(r.pmid(), None);
        r.extra.insert("PMID".into(), json!("PMID: 00777"));
        assert_eq!(r.pmid().as_deref(), Some("777"));
        r.extra.insert("PMID".into(), json!(4242));
        assert_eq!(r.pmid().as_deref(), Some("4242"));
        r.extra.insert("PMID".into(), json!("N/A"));
        assert_eq!(r.pmid(), None);
    }
}
