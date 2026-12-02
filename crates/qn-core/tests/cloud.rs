//! The cloud key: kept encrypted in the vault, reachable only once the
//! user switches the cloud on, gone when forgotten.

use qn_core::*;

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";
const KEY: &str = "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn every_file_holds(dir: &std::path::Path, needle: &[u8]) -> bool {
    let mut found = false;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found |= every_file_holds(&path, needle);
        } else if let Ok(bytes) = std::fs::read(&path) {
            found |= bytes.windows(needle.len()).any(|w| w == needle);
        }
    }
    found
}

#[test]
fn a_key_does_nothing_until_the_cloud_is_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    assert_eq!(ws.cloud_choice().unwrap(), CloudChoice::default());
    assert!(ws.set_cloud_on(true).is_err(), "on with no key");

    ws.set_cloud_key(KEY).unwrap();
    assert_eq!(
        ws.cloud_choice().unwrap(),
        CloudChoice {
            has_key: true,
            on: false
        }
    );
    assert!(ws.cloud_key().unwrap().is_none(), "kept, but not chosen");

    ws.set_cloud_on(true).unwrap();
    assert_eq!(
        ws.cloud_key().unwrap().as_deref().map(String::as_str),
        Some(KEY)
    );
    ws.set_cloud_on(false).unwrap();
    assert!(ws.cloud_key().unwrap().is_none());
    assert!(ws.cloud_choice().unwrap().has_key);
}

#[test]
fn the_key_survives_a_lock_and_never_sits_on_disk_in_the_clear() {
    let dir = tempfile::tempdir().unwrap();
    {
        let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        ws.set_cloud_key(KEY).unwrap();
        ws.set_cloud_on(true).unwrap();
    }
    assert!(!every_file_holds(dir.path(), KEY.as_bytes()));
    assert!(!every_file_holds(dir.path(), b"sk-ant-"));

    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(
        ws.cloud_key().unwrap().as_deref().map(String::as_str),
        Some(KEY)
    );
}

#[test]
fn forgetting_the_key_switches_the_cloud_off_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    ws.set_cloud_key(KEY).unwrap();
    ws.set_cloud_on(true).unwrap();
    ws.forget_cloud_key().unwrap();
    assert_eq!(ws.cloud_choice().unwrap(), CloudChoice::default());
    assert!(ws.cloud_key().unwrap().is_none());
    // A new key starts switched off: the old choice went with the old key.
    ws.set_cloud_key(KEY).unwrap();
    assert!(!ws.cloud_choice().unwrap().on);
}

#[test]
fn a_bad_paste_is_turned_down_and_the_old_key_stays() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    ws.set_cloud_key(KEY).unwrap();
    ws.set_cloud_on(true).unwrap();
    assert!(ws.set_cloud_key("sk-proj-isso-nao-e-da-anthropic").is_err());
    assert!(ws.set_cloud_key(&format!("{KEY}\n")).is_err());
    assert_eq!(
        ws.cloud_key().unwrap().as_deref().map(String::as_str),
        Some(KEY)
    );
}
