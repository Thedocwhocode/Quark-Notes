//! Citing by identifier through the window's commands: `@doi:` or
//! `@pmid:` typed in a note finds the library's reference, or, after the
//! person's yes, looks the identifier up and makes one. A stand-in answers
//! in place of Crossref, OpenAlex and PubMed.

mod common;

use common::{backend, finder, lookup_failures};
use qn_ask::doi_lookup::Service;
use serde_json::json;

/// An invented article as PubMed describes it.
fn pubmed_record(pmid: &str) -> qn_cite::Reference {
    let mut r = qn_cite::Reference {
        title: "Sono em plantões noturnos".into(),
        authors: vec![qn_cite::Name::new("C. A.", "Moreira")],
        container: "Revista Inventada".into(),
        issued: Some(qn_cite::Date::year(2019)),
        ..Default::default()
    };
    r.extra.insert("PMID".into(), json!(pmid));
    r
}

#[test]
fn a_pmid_is_sent_only_to_pubmed_and_becomes_a_reference_once() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let asked = finder(&b, Ok(pubmed_record("4242")));

    // The library has nothing yet, and finding that out asks nobody.
    assert_eq!(b.reference_find_id("pmid", "4242").unwrap(), None);
    assert!(asked.lock().unwrap().is_empty());

    let cited = b
        .reference_cite_id("pmid", "PMID: 004242", "pubmed")
        .unwrap();
    assert_eq!(
        *asked.lock().unwrap(),
        [(Service::PubMed, "4242".to_owned())]
    );
    assert!(cited.added);
    assert_eq!(cited.key, "moreira2019sono");
    let note = b.read_note(&cited.note_id).unwrap();
    assert!(
        note.body.starts_with("# Sono em plantões noturnos"),
        "{}",
        note.body
    );

    // From now on the library answers, and nothing more is sent.
    let found = b.reference_find_id("pmid", "4242").unwrap().unwrap();
    assert_eq!(
        (found.key.as_str(), found.added),
        ("moreira2019sono", false)
    );
    let again = b.reference_cite_id("pmid", "4242", "pubmed").unwrap();
    assert_eq!(
        (again.note_id.as_str(), again.added),
        (cited.note_id.as_str(), false)
    );
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn each_identifier_goes_only_to_its_own_services() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let asked = finder(&b, Ok(pubmed_record("4242")));
    for (kind, id, service) in [
        ("pmid", "4242", "crossref"),
        ("doi", "10.5555/x", "pubmed"),
        ("doi", "não é doi", "crossref"),
        ("pmid", "42&db=x", "pubmed"),
        ("isbn", "4242", "pubmed"),
        ("pmid", "4242", "google"),
    ] {
        let err = b.reference_cite_id(kind, id, service).unwrap_err();
        assert_eq!(err.code, "invalid_input", "{kind} {id} {service}");
    }
    assert_eq!(
        b.reference_find_id("isbn", "1").unwrap_err().code,
        "invalid_input"
    );
    assert!(asked.lock().unwrap().is_empty(), "nothing was looked up");
    // The record panel's lookup takes no PMID service either.
    let err = b
        .reference_lookup("any", "pubmed", "10.5555/x")
        .unwrap_err();
    assert_eq!(err.code, "invalid_input");
}

#[test]
fn a_doi_the_service_answers_about_another_work_makes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let other = qn_cite::Reference {
        title: "Outra obra".into(),
        doi: "10.5555/outra".into(),
        ..Default::default()
    };
    let asked = finder(&b, Ok(other));
    let err = b
        .reference_cite_id("doi", "10.5555/sono", "openalex")
        .unwrap_err();
    assert_eq!(err.code, "invalid_input");
    assert_eq!(
        *asked.lock().unwrap(),
        [(Service::OpenAlex, "10.5555/sono".to_owned())]
    );
    assert!(
        b.reference_find_id("doi", "10.5555/outra")
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_lookup_that_brings_nothing_names_the_service_and_makes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    for (problem, code) in lookup_failures() {
        finder(&b, Err(problem));
        let err = b.reference_cite_id("pmid", "4242", "pubmed").unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(
            err.params
                .get("service")
                .map(ToString::to_string)
                .as_deref(),
            Some("PubMed")
        );
    }
    assert!(b.reference_find_id("pmid", "4242").unwrap().is_none());
}
