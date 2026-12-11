//! "Importar do Zotero" through the window's commands, with a stand-in in
//! place of the Zotero on this computer.

mod common;

use std::sync::{Arc, Mutex};

use common::backend;
use qn_ask::zotero::{ZoteroCollection, ZoteroProblem};
use qn_cite::Reference;
use quark_notes_desktop::zotero::ZoteroSource;
use serde_json::json;

/// A Zotero that answers with `items` (or `problem`) and remembers which
/// collections it was asked for.
struct StandIn {
    items: Vec<Reference>,
    problem: Option<ZoteroProblem>,
    asked: Arc<Mutex<Vec<Vec<String>>>>,
}

impl ZoteroSource for StandIn {
    fn collections(&self) -> Result<Vec<ZoteroCollection>, ZoteroProblem> {
        if let Some(p) = self.problem {
            return Err(p);
        }
        Ok(vec![ZoteroCollection {
            key: "AB23CD45".into(),
            name: "Tese".into(),
            parent: None,
            items: 1,
        }])
    }

    fn items(&self, keys: &[String]) -> Result<Vec<Reference>, ZoteroProblem> {
        self.asked.lock().unwrap().push(keys.to_vec());
        match self.problem {
            Some(p) => Err(p),
            None => Ok(self.items.clone()),
        }
    }
}

/// An item as the reader hands it over.
fn item(key: &str, edit: u64, title: &str) -> Reference {
    let mut r = Reference {
        title: title.into(),
        ..Default::default()
    };
    r.extra.insert(qn_core::ZOTERO_KEY.into(), json!(key));
    r.extra.insert(
        qn_core::ZOTERO_SOURCE.into(),
        json!(format!("fingerprint-{edit}")),
    );
    r
}

fn stand_in(
    items: Vec<Reference>,
    problem: Option<ZoteroProblem>,
) -> (StandIn, Arc<Mutex<Vec<Vec<String>>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    (
        StandIn {
            items,
            problem,
            asked: Arc::clone(&asked),
        },
        asked,
    )
}

#[test]
fn the_picked_collections_become_notes_and_a_second_import_updates_them() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Zotero", None).unwrap();
    let (z, asked) = stand_in(vec![item("EF67GH89", 1, "Sono no plantão")], None);
    b.use_zotero(z);

    let library = b.zotero_collections(Some(&folder.id)).unwrap();
    assert_eq!(library.collections[0].name, "Tese");
    assert!(library.picked.is_empty());
    let keys = vec!["AB23CD45".to_owned()];
    let report = b.zotero_import(Some(&folder.id), &keys).unwrap();
    assert_eq!(report.added.len(), 1);
    assert_eq!(
        asked.lock().unwrap().as_slice(),
        std::slice::from_ref(&keys)
    );
    // Next time, the folder's collections come ticked; other folders' do not.
    assert_eq!(b.zotero_collections(Some(&folder.id)).unwrap().picked, keys);
    assert!(b.zotero_collections(None).unwrap().picked.is_empty());

    let (z, _) = stand_in(vec![item("EF67GH89", 2, "Sono no plantão (revisto)")], None);
    b.use_zotero(z);
    let again = b.zotero_import(Some(&folder.id), &keys).unwrap();
    assert_eq!((again.added.len(), again.updated.len()), (0, 1));
    let rows = b.library_list(Some(&folder.id)).unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn each_problem_reaches_the_window_by_its_own_message() {
    for (p, code) in [
        (ZoteroProblem::NotRunning, "zotero_not_running"),
        (ZoteroProblem::Disabled, "zotero_disabled"),
        (ZoteroProblem::Unrecognized, "zotero_unrecognized"),
        (ZoteroProblem::TooMany, "zotero_over_limit"),
        (
            ZoteroProblem::TooManyCollections,
            "zotero_collections_over_limit",
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend(tmp.path());
        let (z, _) = stand_in(Vec::new(), Some(p));
        b.use_zotero(z);
        assert_eq!(b.zotero_collections(None).unwrap_err().code, code);
        assert_eq!(
            b.zotero_import(None, &["AB23CD45".to_owned()])
                .unwrap_err()
                .code,
            code
        );
    }
}

#[test]
fn nothing_is_read_with_the_vault_locked_or_no_collection_picked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (z, asked) = stand_in(vec![item("EF67GH89", 1, "Obra")], None);
    b.use_zotero(z);
    assert_eq!(
        b.zotero_import(None, &[]).unwrap_err().code,
        "invalid_input"
    );
    b.lock();
    assert!(b.zotero_collections(None).is_err());
    assert!(b.zotero_import(None, &["AB23CD45".to_owned()]).is_err());
    assert!(asked.lock().unwrap().is_empty(), "Zotero was never read");
}
