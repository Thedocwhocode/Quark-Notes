//! The Zotero reader against a stand-in server on this computer, with
//! invented items shaped as Zotero's documented API answers.

use std::sync::mpsc::Receiver;
use std::time::Instant;

use serde_json::json;

use super::*;

/// A server on this computer that answers each request in turn with the
/// next `(status line, body)` of `answers`, and hands back each request
/// line it read ("GET /api/... HTTP/1.1") with its headers.
fn serve(answers: Vec<(&str, String)>) -> (Zotero, Receiver<String>) {
    let answers = answers
        .into_iter()
        .map(|(h, b)| (h.to_owned(), b))
        .collect();
    let (base, rx) = crate::test_support::serve_http(
        answers,
        Duration::ZERO,
        "Content-Type: application/json\r\n",
    );
    (Zotero::at(&format!("{base}/api")), rx)
}

const OK: &str = "HTTP/1.1 200 OK";

/// An item as the API writes it with `include=data,csljson`.
fn item(key: &str, version: u64, kind: &str, title: &str) -> Value {
    json!({
        "key": key,
        "version": version,
        "library": {"type": "user", "id": 0},
        "data": {"key": key, "version": version, "itemType": kind, "title": title},
        "csljson": {
            "id": format!("0/{key}"),
            "type": "article-journal",
            "title": title,
            "author": [{"family": "Prado", "given": "Lia"}],
            "issued": {"date-parts": [[2022]]},
            "DOI": "10.5555/EXEMPLO"
        }
    })
}

#[test]
fn collections_are_read_with_their_parent_and_count() {
    let page = json!([
        {"key": "AB23CD45", "version": 3,
         "data": {"key": "AB23CD45", "name": " Tese ", "parentCollection": false},
         "meta": {"numItems": 12}},
        {"key": "EF67GH89", "version": 4,
         "data": {"key": "EF67GH89", "name": "Capítulo 2", "parentCollection": "AB23CD45"},
         "meta": {"numItems": 3}}
    ]);
    let (z, rx) = serve(vec![(OK, page.to_string())]);
    let got = z.collections().unwrap();
    assert_eq!(
        got,
        vec![
            ZoteroCollection {
                key: "AB23CD45".into(),
                name: "Tese".into(),
                parent: None,
                items: 12
            },
            ZoteroCollection {
                key: "EF67GH89".into(),
                name: "Capítulo 2".into(),
                parent: Some("AB23CD45".into()),
                items: 3
            },
        ]
    );
    let request = rx.recv().unwrap();
    assert!(
        request
            .starts_with("GET /api/users/0/collections?format=json&limit=100&start=0 HTTP/1.1\r\n"),
        "{request}"
    );
    assert!(
        request
            .to_ascii_lowercase()
            .contains("zotero-api-version: 3"),
        "{request}"
    );
}

#[test]
fn items_come_as_marked_records_without_notes_files_or_repeats() {
    let page = json!([
        item("AB23CD45", 7, "journalArticle", "Sono no plantão"),
        item("EF67GH89", 2, "note", "Uma nota solta"),
        item("JK23LM45", 1, "attachment", "arquivo.pdf"),
    ]);
    // The same item again in the second collection.
    let second = json!([item("AB23CD45", 7, "journalArticle", "Sono no plantão")]);
    let (z, rx) = serve(vec![(OK, page.to_string()), (OK, second.to_string())]);
    let got = z
        .items(&["NP23QR45".to_owned(), "ST67UV89".to_owned()])
        .unwrap();
    assert_eq!(got.len(), 1);
    let r = &got[0];
    assert_eq!(r.title, "Sono no plantão");
    assert_eq!(r.doi, "10.5555/exemplo");
    assert_eq!(r.id, "", "Zotero's own id is no citation key");
    assert_eq!(qn_core::zotero_key(r), Some("AB23CD45"));
    assert_eq!(r.extra.get(ZOTERO_VERSION), Some(&json!(7)));
    let first = rx.recv().unwrap();
    assert!(
        first.starts_with(
            "GET /api/users/0/collections/NP23QR45/items/top?format=json&include=data,csljson&limit=100&start=0 HTTP/1.1"
        ),
        "{first}"
    );
}

#[test]
fn a_full_page_asks_for_the_next_one() {
    let full: Vec<Value> = (0..PAGE)
        .map(|i| item(&key_number(i), 1, "book", &format!("Obra {i}")))
        .collect();
    let (z, rx) = serve(vec![
        (OK, Value::Array(full).to_string()),
        (
            OK,
            json!([item("ZZ23ZZ45", 1, "book", "Última")]).to_string(),
        ),
    ]);
    let got = z.items(&["NP23QR45".to_owned()]).unwrap();
    assert_eq!(got.len(), PAGE + 1);
    rx.recv().unwrap();
    assert!(rx.recv().unwrap().contains("&start=100 HTTP/1.1"));
}

/// A distinct Zotero key for `i`.
fn key_number(i: usize) -> String {
    let letters: Vec<char> = KEY_LETTERS.chars().collect();
    let n = letters.len();
    format!("AAAAAA{}{}", letters[i / n], letters[i % n])
}

#[test]
fn each_answer_maps_to_what_the_person_is_told() {
    for (head, body, want) in [
        (
            "HTTP/1.1 403 Forbidden",
            "Local API is not enabled",
            ZoteroProblem::Disabled,
        ),
        ("HTTP/1.1 400 Bad Request", "", ZoteroProblem::Unrecognized),
        (
            "HTTP/1.1 501 Not Implemented",
            "",
            ZoteroProblem::Unrecognized,
        ),
        (OK, "not json", ZoteroProblem::Unrecognized),
        (OK, "{\"items\": []}", ZoteroProblem::Unrecognized),
        // A redirect is not followed: it could leave the computer.
        (
            "HTTP/1.1 302 Found\r\nLocation: http://example.org/api",
            "",
            ZoteroProblem::Unrecognized,
        ),
    ] {
        let (z, _rx) = serve(vec![(head, body.to_owned())]);
        assert_eq!(z.collections().unwrap_err(), want, "{head} {body}");
    }
}

#[test]
fn an_item_shaped_otherwise_stops_the_import() {
    for bad in [
        json!([{"key": "../users", "version": 1, "data": {"itemType": "book"}, "csljson": {}}]),
        json!([{"key": "AB23CD45", "data": {"itemType": "book"}, "csljson": {}}]),
        json!([{"key": "AB23CD45", "version": 1, "data": {"itemType": "book"}}]),
        json!([{"key": "AB23CD45", "version": 1, "csljson": {}}]),
    ] {
        let (z, _rx) = serve(vec![(OK, bad.to_string())]);
        assert_eq!(
            z.items(&["NP23QR45".to_owned()]).unwrap_err(),
            ZoteroProblem::Unrecognized,
            "{bad}"
        );
    }
}

#[test]
fn a_collection_key_that_could_change_the_address_is_refused_unsent() {
    let (z, rx) = serve(vec![]);
    for bad in ["../../x", "AB23CD4", "ab23cd45", "AB23CD45?x", "AB23CD0O"] {
        assert_eq!(
            z.items(&[bad.to_owned()]).unwrap_err(),
            ZoteroProblem::Unrecognized
        );
    }
    assert!(rx.try_recv().is_err(), "nothing was sent");
}

#[test]
fn more_items_than_one_import_takes_are_refused() {
    let pages = MAX_IMPORT_REFS / PAGE + 1;
    let answers: Vec<(&str, String)> = (0..pages)
        .map(|p| {
            let page: Vec<Value> = (0..PAGE)
                .map(|i| {
                    let n = p * PAGE + i;
                    let letters: Vec<char> = KEY_LETTERS.chars().collect();
                    let l = letters.len();
                    let key = format!(
                        "AAAAA{}{}{}",
                        letters[n / (l * l)],
                        letters[(n / l) % l],
                        letters[n % l]
                    );
                    item(&key, 1, "book", &format!("Obra {n}"))
                })
                .collect();
            (OK, Value::Array(page).to_string())
        })
        .collect();
    let (z, _rx) = serve(answers);
    assert_eq!(
        z.items(&["NP23QR45".to_owned()]).unwrap_err(),
        ZoteroProblem::TooMany
    );
}

#[test]
fn zotero_closed_is_not_running() {
    let base = format!("{}/api", crate::test_support::dead_address());
    assert_eq!(
        Zotero::at(&base).collections().unwrap_err(),
        ZoteroProblem::NotRunning
    );
}

#[test]
fn an_answer_too_slow_is_given_up() {
    let base = format!(
        "{}/api",
        crate::test_support::silent_server(Duration::from_millis(1500))
    );
    let started = Instant::now();
    let got = Zotero::at(&base)
        .within(Duration::from_millis(300))
        .collections();
    assert_eq!(got.unwrap_err(), ZoteroProblem::NotRunning);
    assert!(started.elapsed() < Duration::from_millis(1200));
}

#[test]
fn the_local_address_is_this_computer() {
    assert!(LOCAL_API.starts_with("http://127.0.0.1:23119/"));
}
