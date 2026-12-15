//! Writes the starting corpus of each fuzz target into `corpus/<target>/`:
//! real frames, sealed blobs, signed edits and JSON, made with throwaway
//! keys. libFuzzer then mutates them, so it explores the code behind a
//! valid header instead of spending hours finding one byte by byte.
//!
//! Usage (from `fuzz/`): `cargo +1.100.1 run -p qn-fuzz-semear`.

use std::fs;
use std::path::Path;

use qn_crypto::{
    ContentKind, EditorPass, Identity, KdfParams, KeyEpoch, MasterKey, NoteKey, Vault, piece_blob,
    seal_share, sign_edit, sign_edit_hybrid,
};
use qn_sync_proto::{ClientMsg, Fixed, Item, ItemKind, ServerMsg, encode};
use serde_bytes::ByteBuf;

/// A fresh identity, as a device makes from its Master Key.
fn person() -> Identity {
    Identity::from_master(&MasterKey::generate().expect("master key"))
}

/// Writes `seeds` as `corpus/<target>/seed-<n>`, replacing older seeds.
fn write(target: &str, seeds: &[Vec<u8>]) {
    let dir = Path::new("corpus").join(target);
    fs::create_dir_all(&dir).expect("corpus folder");
    for (n, seed) in seeds.iter().enumerate() {
        fs::write(dir.join(format!("seed-{n}")), seed).expect("seed file");
    }
    println!("{target}: {} seeds", seeds.len());
}

/// One message of each common kind, from both sides of the connection.
fn frames(blob: &[u8]) -> Vec<Vec<u8>> {
    let (doc, update) = (Fixed([1; 16]), Fixed([2; 16]));
    let client = [
        ClientMsg::Push {
            doc,
            update,
            data: ByteBuf::from(blob.to_vec()),
            kind: ItemKind::Data,
        },
        ClientMsg::DeleteDoc {
            doc,
            receipt: Some(ByteBuf::from(vec![9; 40])),
        },
    ];
    let server = [
        ServerMsg::Ack {
            doc,
            update,
            seq: 7,
            duplicate: false,
        },
        ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq: 1,
                data: ByteBuf::from(blob.to_vec()),
                kind: ItemKind::Data,
            }],
            live: true,
        },
        ServerMsg::Subscribed {
            doc,
            head: 3,
            writable: true,
        },
        ServerMsg::Header {
            blob: Some(ByteBuf::from(blob.to_vec())),
        },
        ServerMsg::Deleted {
            doc,
            receipt: Some(ByteBuf::from(vec![9; 40])),
        },
    ];
    let mut out: Vec<Vec<u8>> = client.iter().map(|m| encode(m).expect("frame")).collect();
    out.extend(server.iter().map(|m| encode(m).expect("frame")));
    out
}

/// Gera um exemplo válido de cada formato e grava em `corpus/<alvo>/`, para o
/// fuzzer começar de dentro do formato e não de bytes ao acaso.
fn main() {
    let fast = KdfParams::insecure_fast();
    let (header, _, phrase) = Vault::create("pw", fast).expect("vault");
    let mk = MasterKey::generate().expect("master key");
    let note = NoteKey::generate().expect("note key");
    let id = Fixed([5; 16]);
    let update = note
        .seal_update("n", &id, b"loro-update-bytes")
        .expect("update");
    let blobs = vec![
        update.clone(),
        note.encrypt("n", ContentKind::Meta, b"{\"title\":\"Nota\"}")
            .expect("content"),
        mk.manifest_key()
            .seal(&id, b"manifest-entry")
            .expect("manifest"),
        phrase
            .link_secret()
            .expect("link")
            .seal_header(&header)
            .expect("header"),
        piece_blob(0, 2, &update),
    ];
    write("blobs_selados", &blobs);
    write("quadros_sync", &frames(&update));

    let (owner, editor, member) = (person(), person(), person());
    let pass = EditorPass::issue(&owner, "n1", 7, &editor.public());
    // ML-DSA part c3: hybrid passes (with and without the editor's ML-DSA
    // key) and edits signed with both keys.
    let hybrid_pass =
        EditorPass::issue_hybrid(&owner, "n1", 7, &editor.public(), Some(&editor.dsa_key()))
            .expect("pass");
    let bare_pass =
        EditorPass::issue_hybrid(&owner, "n1", 7, &editor.public(), None).expect("pass");
    write(
        "edicoes_assinadas",
        &[
            sign_edit(&editor, "n1", 7, &id, Some(&pass), b"loro-update-bytes"),
            sign_edit(&owner, "n1", 7, &id, None, b"loro-update-bytes"),
            sign_edit_hybrid(
                &editor,
                "n1",
                7,
                &id,
                Some(&hybrid_pass),
                b"loro-update-bytes",
            )
            .expect("edit"),
            sign_edit_hybrid(&owner, "n1", 7, &id, None, b"loro-update-bytes").expect("edit"),
            pass.to_bytes(),
            hybrid_pass.to_bytes(),
            bare_pass.to_bytes(),
            b"legacy-loro-bytes".to_vec(),
        ],
    );

    let envelope =
        seal_share(&owner, &member.public().into(), "nota", &note, b"ctx").expect("share");
    // The hybrid envelope (X25519 + ML-KEM-1024) and the signed card it is
    // sealed from.
    let card = member.kem_card().expect("card");
    let to = card.verify(&member.public()).expect("card");
    let hybrid = seal_share(&owner, &to, "nota", &note, b"ctx").expect("share");
    let newer = note.rotate().expect("rotate");
    let epoch = KeyEpoch::create(
        &owner,
        "n1",
        &note,
        &newer,
        &[owner.public().into(), to.clone()],
    )
    .expect("epoch");
    write(
        "json_de_fora",
        &[
            serde_json::to_vec(&header).expect("json"),
            serde_json::to_vec(&envelope).expect("json"),
            serde_json::to_vec(&hybrid).expect("json"),
            serde_json::to_vec(&card).expect("json"),
            serde_json::to_vec(&epoch).expect("json"),
            phrase.words().join(" ").into_bytes(),
        ],
    );
    write("imagens", &images());
}

/// Small PNGs as the window sends them, with and without transparency,
/// and one carrying the extra blocks a photo brings (a comment and a
/// place), which the vault drops.
fn images() -> Vec<Vec<u8>> {
    let plain = |w: u32, h: u32, alpha: bool| {
        let n = (w * h) as usize * if alpha { 4 } else { 3 };
        let pixels = (0..n).map(|i| (i * 37 % 251) as u8).collect();
        let image = qn_imagem::Image::new(w, h, alpha, pixels).expect("image");
        qn_imagem::encode(&image).expect("png")
    };
    let rgb = plain(3, 2, false);
    let rgba = plain(5, 4, true);
    // The signature and the header block take the first 33 bytes.
    let (head, rest) = rgba.split_at(33);
    let mut photo = head.to_vec();
    qn_imagem::chunk(&mut photo, *b"tEXt", b"Comment\0nota");
    qn_imagem::chunk(&mut photo, *b"eXIf", b"MM\0*");
    photo.extend_from_slice(rest);
    vec![rgb, rgba, photo, plain(17, 9, false)]
}
