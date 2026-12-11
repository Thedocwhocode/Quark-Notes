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

/// An item as the API writes it with `include=data,csljson`: the CSL-JSON
/// comes as text, an array of one item, as Zotero's export writes it.
fn item(key: &str, kind: &str, title: &str) -> Value {
    let csl = json!([{
        "id": format!("0/{key}"),
        "type": "article-journal",
        "title": title,
        "author": [{"family": "Prado", "given": "Lia"}],
        "issued": {"date-parts": [[2022]]},
        "DOI": "10.5555/EXEMPLO"
    }]);
    json!({
        "key": key,
        "version": 0,
        "library": {"type": "user", "id": 0},
        "data": {"key": key, "version": 0, "itemType": kind, "title": title},
        "csljson": serde_json::to_string_pretty(&csl).unwrap()
    })
}

/// The answer of `format=keys`: one key a line.
fn keys_answer(keys: &[String]) -> String {
    keys.join("\n")
}

/// A distinct Zotero key for `n` (up to 33³).
fn key_number(n: usize) -> String {
    let letters: Vec<char> = KEY_LETTERS.chars().collect();
    let l = letters.len();
    format!(
        "AAAAA{}{}{}",
        letters[n / (l * l)],
        letters[(n / l) % l],
        letters[n % l]
    )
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
    let first = ["AB23CD45", "EF67GH89", "JK23LM45"].map(String::from);
    // The same item again in the second collection.
    let second = ["AB23CD45".to_owned()];
    // Zotero gives the records in its own order (last edit first).
    let records = json!([
        item("JK23LM45", "attachment", "arquivo.pdf"),
        item("EF67GH89", "note", "Uma nota solta"),
        item("AB23CD45", "journalArticle", "Sono no plantão"),
    ]);
    let (z, rx) = serve(vec![
        (OK, keys_answer(&first)),
        (OK, keys_answer(&second)),
        (OK, records.to_string()),
    ]);
    let got = z
        .items(&["NP23QR45".to_owned(), "ST67UV89".to_owned()])
        .unwrap();
    assert_eq!(got.len(), 1);
    let r = &got[0];
    assert_eq!(r.title, "Sono no plantão");
    assert_eq!(r.doi, "10.5555/exemplo");
    assert_eq!(r.id, "", "Zotero's own id is no citation key");
    assert_eq!(qn_core::zotero_key(r), Some("AB23CD45"));
    let source = r.extra[ZOTERO_SOURCE].as_str().unwrap();
    assert_eq!(source.len(), 64, "{source}");
    let requests: Vec<String> = (0..3).map(|_| rx.recv().unwrap()).collect();
    assert!(
        requests[0]
            .starts_with("GET /api/users/0/collections/NP23QR45/items/top?format=keys HTTP/1.1"),
        "{}",
        requests[0]
    );
    assert!(
        requests[2].starts_with(
            "GET /api/users/0/items?format=json&include=data,csljson&itemKey=AB23CD45,EF67GH89,JK23LM45 HTTP/1.1"
        ),
        "{}",
        requests[2]
    );
}

#[test]
fn the_fingerprint_follows_what_the_record_says() {
    let read = |title: &str| {
        let (z, _rx) = serve(vec![
            (OK, "AB23CD45".to_owned()),
            (OK, json!([item("AB23CD45", "book", title)]).to_string()),
        ]);
        let r = z.items(&["NP23QR45".to_owned()]).unwrap().remove(0);
        r.extra[ZOTERO_SOURCE].clone()
    };
    // Zotero's version stays 0 in a library that never syncs: the record
    // itself tells an edit apart.
    assert_eq!(read("Obra"), read("Obra"));
    assert_ne!(read("Obra"), read("Obra revista"));
}

#[test]
fn records_come_in_the_keys_order_however_many_batches() {
    let keys: Vec<String> = (0..=BATCH).map(key_number).collect();
    let mut first: Vec<Value> = keys[..BATCH]
        .iter()
        .map(|k| item(k, "book", &format!("Obra {k}")))
        .collect();
    // An item edited while it was read comes first in Zotero's order.
    first.reverse();
    let (z, rx) = serve(vec![
        (OK, keys_answer(&keys)),
        (OK, Value::Array(first).to_string()),
        (
            OK,
            json!([item(&keys[BATCH], "book", "Última")]).to_string(),
        ),
    ]);
    let got = z.items(&["NP23QR45".to_owned()]).unwrap();
    let got_keys: Vec<&str> = got.iter().filter_map(qn_core::zotero_key).collect();
    assert_eq!(
        got_keys,
        keys.iter().map(String::as_str).collect::<Vec<_>>()
    );
    rx.recv().unwrap();
    rx.recv().unwrap();
    let last = rx.recv().unwrap();
    assert!(
        last.contains(&format!("&itemKey={} HTTP/1.1", keys[BATCH])),
        "{last}"
    );
}

#[test]
fn an_item_deleted_while_read_is_left_out() {
    let keys = ["AB23CD45", "EF67GH89"].map(String::from);
    let (z, _rx) = serve(vec![
        (OK, keys_answer(&keys)),
        (OK, json!([item("AB23CD45", "book", "Ficou")]).to_string()),
    ]);
    let got = z.items(&["NP23QR45".to_owned()]).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].title, "Ficou");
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
    let csl = item("AB23CD45", "book", "Obra")["csljson"].clone();
    let two = serde_json::to_string(&json!([{"type": "book"}, {"type": "book"}])).unwrap();
    for bad in [
        json!([{"key": "../users", "data": {"itemType": "book"}, "csljson": csl}]),
        json!([{"key": "AB23CD45", "csljson": csl}]),
        json!([{"key": "AB23CD45", "data": {"itemType": "book"}}]),
        // The record as an object, not as Zotero's text.
        json!([{"key": "AB23CD45", "data": {"itemType": "book"}, "csljson": {"type": "book"}}]),
        json!([{"key": "AB23CD45", "data": {"itemType": "book"}, "csljson": two}]),
        // A record that was not asked for.
        json!([item("ZZ23ZZ45", "book", "Outra")]),
    ] {
        let (z, _rx) = serve(vec![(OK, "AB23CD45".to_owned()), (OK, bad.to_string())]);
        assert_eq!(
            z.items(&["NP23QR45".to_owned()]).unwrap_err(),
            ZoteroProblem::Unrecognized,
            "{bad}"
        );
    }
}

#[test]
fn a_key_list_shaped_otherwise_stops_the_import_unsent() {
    let (z, rx) = serve(vec![(OK, "AB23CD45\n../users".to_owned())]);
    assert_eq!(
        z.items(&["NP23QR45".to_owned()]).unwrap_err(),
        ZoteroProblem::Unrecognized
    );
    rx.recv().unwrap();
    assert!(rx.try_recv().is_err(), "no record was asked for");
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
    let keys: Vec<String> = (0..=MAX_IMPORT_REFS).map(key_number).collect();
    let mut answers = vec![(OK, keys_answer(&keys))];
    for batch in keys.chunks(BATCH) {
        let page: Vec<Value> = batch.iter().map(|k| item(k, "book", k)).collect();
        answers.push((OK, Value::Array(page).to_string()));
    }
    let (z, _rx) = serve(answers);
    assert_eq!(
        z.items(&["NP23QR45".to_owned()]).unwrap_err(),
        ZoteroProblem::TooMany
    );
}

#[test]
fn more_collections_than_the_picker_lists_are_refused() {
    let answers: Vec<(&str, String)> = (0..=MAX_COLLECTIONS / PAGE)
        .map(|p| {
            let page: Vec<Value> = (0..PAGE)
                .map(|i| {
                    let key = key_number(p * PAGE + i);
                    json!({"key": key, "data": {"key": key, "name": "C", "parentCollection": false}})
                })
                .collect();
            (OK, Value::Array(page).to_string())
        })
        .collect();
    let (z, _rx) = serve(answers);
    assert_eq!(
        z.collections().unwrap_err(),
        ZoteroProblem::TooManyCollections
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
    let (server, accepted) = crate::test_support::silent_server(Duration::from_millis(1500));
    let base = format!("{server}/api");
    let started = Instant::now();
    let got = Zotero::at(&base)
        .within(Duration::from_millis(300))
        .collections();
    assert_eq!(got.unwrap_err(), ZoteroProblem::NotRunning);
    assert!(started.elapsed() < Duration::from_millis(1200));
    accepted
        .recv_timeout(Duration::from_secs(5))
        .expect("the request reached the server before it was given up");
}

#[test]
fn the_local_address_is_this_computer() {
    assert!(LOCAL_API.starts_with("http://127.0.0.1:23119/"));
}
