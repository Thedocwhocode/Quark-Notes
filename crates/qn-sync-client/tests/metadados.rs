//! "Metadados": phase 10, deliverable 4 of the maturity plan.
//!
//! The test "nada em claro" proves the server never reads what the user
//! writes. This one measures what the server can still work out without
//! reading anything: how long each note and each file is, when a note was
//! made, how many notes an account has. One device writes notes of very
//! different lengths and three PDFs, everything syncs through a real
//! server, and the test looks at what the server kept:
//!
//! - every sealed blob has one of a few padded sizes, so a one-letter note
//!   and a paragraph look the same, and two PDFs a few kilobytes apart
//!   too; a PDF of several pieces shows only its piece count;
//! - a new note's id is random (UUID v4), so the id in a share envelope no
//!   longer tells when the note was made;
//! - what is still known on purpose (see `docs/METADADOS.md`): one server
//!   document per note and per file, so their count shows (a PDF brings a
//!   note of its own, its reference, besides its file).
//!
//! It prints the sizes it saw, the measurement the document quotes.

mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::{Dev, pdf_with_content, serve};
use qn_core::NoteKind;
use qn_core::proto::Role;
use qn_crypto::{ASSET_CHUNK, ASSET_PIECE_MAX, NONCE_LEN, TAG_LEN};
use qn_sync_proto::{MANIFEST_SALT, asset_salt, doc_id, doc_salt};
use qn_sync_server::MemRepo;

/// How long a device waits for something before the test fails.
const WAIT: Duration = Duration::from_secs(30);

/// What a synced blob adds around its padded plaintext: key version and
/// update id in clear, nonce and tag.
const SYNC_OVERHEAD: usize = 4 + 16 + NONCE_LEN + TAG_LEN;
/// What the owner's signatures add before an edit's data (ML-DSA part c3:
/// Ed25519 and ML-DSA-87, no pass), the same for every edit. Measured by
/// hand on v0.9.55 and kept here, not read from the code under test
/// (`edit_head_is_the_measured_one` holds the helper to it).
const EDIT_HEAD: usize = 4762;

/// The helper the app pads with agrees with the size measured by hand.
#[test]
fn edit_head_is_the_measured_one() {
    assert_eq!(qn_crypto::hybrid_edit_overhead(0), EDIT_HEAD);
}
/// What a file's piece adds around its plaintext: place and piece count in
/// clear, nonce and tag.
const PIECE_OVERHEAD: usize = 8 + NONCE_LEN + TAG_LEN;

/// Note bodies from empty to about twenty kilobytes.
const BODY_LENGTHS: [usize; 8] = [0, 5, 40, 150, 450, 1_500, 6_000, 20_000];

/// The padded size of content that, with its marker byte, is `n` bytes
/// long, written here from the specification and not taken from
/// `qn_crypto::padded_len`, so a bug there cannot agree with itself: 512
/// bytes at least, then the next power of two up to 4 KiB, then Padmé
/// (keep the top `floor(log2(e)) + 1` bits of the length, where `e` is the
/// position of its highest bit, and round the rest up).
fn bucket(n: usize) -> usize {
    if n <= 512 {
        return 512;
    }
    if n <= 4096 {
        let mut p = 1;
        while p < n {
            p *= 2;
        }
        return p;
    }
    let e = (n as f64).log2().floor() as u32;
    let kept = (e as f64).log2().floor() as u32 + 1;
    let step = 1usize << (e - kept);
    n.div_ceil(step) * step
}

/// Whether `n` is a size padding produces: one it would leave as it is.
fn is_bucket(n: usize) -> bool {
    bucket(n) == n
}

/// A PDF whose size pads to the same bucket as `other` but is not the
/// same size: the server must not tell the two apart.
fn pdf_in_the_same_bucket_as(other: &[u8]) -> Vec<u8> {
    let target = bucket(other.len() + 1);
    // At least a kilobyte apart, so the sizes differ by more than noise.
    (1_000..3_000)
        .map(|extra| pdf_with_content(&"b".repeat(300_000 + extra)))
        .find(|p| p.len() != other.len() && bucket(p.len() + 1) == target)
        .expect("a size in the same bucket")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_server_sees_only_padded_sizes_and_random_note_ids() {
    let repo = MemRepo::new();
    let addr = serve(repo.clone(), "metadados").await;

    let small_pdf = pdf_with_content(&"a".repeat(300_000));
    let near_pdf = pdf_in_the_same_bucket_as(&small_pdf);
    let big_pdf = pdf_with_content(&"c".repeat(2 * 1024 * 1024 + 300_000));

    let (mut dev, _) = Dev::create();
    let account = dev.with(|w| w.account());
    let (notes, files): (Vec<String>, Vec<String>) = dev.with(|w| {
        let ids = BODY_LENGTHS
            .iter()
            .map(|&len| {
                let n = w.create_note(None, NoteKind::Doc).unwrap();
                w.set_note_text(&n.id, &"z".repeat(len)).unwrap();
                n.id
            })
            .collect();
        let files = [
            ("pequeno.pdf", &small_pdf),
            ("vizinho.pdf", &near_pdf),
            ("grande.pdf", &big_pdf),
        ]
        .into_iter()
        .map(|(name, pdf)| match w.add_pdf(None, name, pdf).unwrap() {
            qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
            _ => panic!("{name} was not kept"),
        })
        .collect();
        (ids, files)
    });
    dev.start(addr).await;
    dev.sent("every note sent").await;
    // Updates and file pieces go in separate queues: wait for both.
    dev.until("every file piece sent", |d| {
        d.with(|w| w.store().unpushed_pieces(10).unwrap().is_empty())
    })
    .await;

    // New notes have random ids: the version digit of a UUID v4 is 4.
    for id in &notes {
        let id = uuid_version(id);
        assert_eq!(id, '4', "a note id that is not UUID v4");
    }

    // Every blob the server keeps has a padded size, checked by what its
    // document holds: a file's pieces, or a note's or the manifest's edits.
    let logged = repo.logged_updates();
    let file_docs: Vec<_> = files
        .iter()
        .map(|id| doc_id(&account, &asset_salt(id)))
        .collect();
    let manifest = doc_id(&account, &MANIFEST_SALT);
    let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
    let mut odd = Vec::new();
    for (doc, blob) in &logged {
        *sizes.entry(blob.len()).or_default() += 1;
        let padded = if file_docs.contains(doc) {
            blob.len()
                .checked_sub(PIECE_OVERHEAD)
                .is_some_and(|n| is_bucket(n) || n == ASSET_CHUNK || n == ASSET_PIECE_MAX)
        } else if *doc == manifest {
            blob.len().checked_sub(SYNC_OVERHEAD).is_some_and(is_bucket)
        } else {
            // A note's edit: the signatures before its data are the same
            // size every time and left out of the rounding (`pad_after`).
            blob.len()
                .checked_sub(SYNC_OVERHEAD + EDIT_HEAD)
                .is_some_and(is_bucket)
        };
        if !padded {
            odd.push(blob.len());
        }
    }
    eprintln!("tamanhos guardados no servidor (bytes: quantos):");
    for (len, count) in &sizes {
        eprintln!("  {len}: {count}");
    }
    assert!(odd.is_empty(), "blobs sem preenchimento: {odd:?}");

    // What each note's document holds, by the length of its body.
    let sizes_of = |doc| {
        let mut v: Vec<usize> = logged
            .iter()
            .filter(|(d, _)| *d == doc)
            .map(|(_, b)| b.len())
            .collect();
        v.sort_unstable();
        v
    };
    eprintln!("cada nota (caracteres no corpo: tamanhos guardados):");
    let by_note: Vec<Vec<usize>> = notes
        .iter()
        .zip(BODY_LENGTHS)
        .map(|(id, len)| {
            let got = sizes_of(doc_id(&account, &doc_salt(id)));
            eprintln!("  {len}: {got:?}");
            got
        })
        .collect();
    eprintln!(
        "manifesto: {:?}",
        sizes_of(doc_id(&account, &MANIFEST_SALT))
    );
    // The four shortest notes, empty to 150 characters, look the same:
    // each is blobs of the smallest padded size past the signatures.
    let floor = SYNC_OVERHEAD + EDIT_HEAD + 512;
    for (got, len) in by_note.iter().zip(BODY_LENGTHS).take(4) {
        assert!(
            !got.is_empty() && got.iter().all(|&n| n == floor),
            "{len}: {got:?}"
        );
    }

    // What padding costs on files: the PDFs' sizes against what the
    // server keeps of them, nonce and tag left out.
    for (name, pdf) in [
        ("pequeno", &small_pdf),
        ("vizinho", &near_pdf),
        ("grande", &big_pdf),
    ] {
        let pieces = pdf.len().div_ceil(ASSET_CHUNK);
        let kept = if pieces == 1 {
            bucket(pdf.len() + 1)
        } else {
            (pieces - 1) * ASSET_CHUNK + ASSET_PIECE_MAX
        };
        eprintln!(
            "PDF {name}: {} bytes, {kept} no servidor (+{:.1}%)",
            pdf.len(),
            (kept - pdf.len()) as f64 * 100.0 / pdf.len() as f64
        );
    }

    // The two close PDFs: same sealed size on the server.
    let piece_len = |pdf: &[u8]| PIECE_OVERHEAD + bucket(pdf.len() + 1);
    assert_eq!(piece_len(&small_pdf), piece_len(&near_pdf));
    for pdf in [&small_pdf, &near_pdf] {
        assert!(
            sizes.contains_key(&piece_len(pdf)),
            "no piece of {} bytes",
            piece_len(pdf)
        );
    }
    // The big one: its last piece is padded to a full piece (with the
    // marker), so only "three pieces" shows, not where in the third
    // megabyte the file ends.
    assert_eq!(sizes.get(&(PIECE_OVERHEAD + ASSET_CHUNK)).copied(), Some(2));
    assert_eq!(
        sizes.get(&(PIECE_OVERHEAD + ASSET_PIECE_MAX)).copied(),
        Some(1)
    );

    // Known and kept on purpose (docs/METADADOS.md): one server document
    // per note, per file and the manifest, so the count shows. Each PDF
    // brings a note of its own (its reference) besides its file.
    let docs: std::collections::BTreeSet<_> = logged.iter().map(|(d, _)| *d).collect();
    eprintln!(
        "documentos no servidor: {} ({} notas escritas, 3 notas de PDF, 3 arquivos, 1 manifesto)",
        docs.len(),
        notes.len()
    );
    assert_eq!(docs.len(), notes.len() + 3 + 3 + 1);
}

/// Entrega 8b2: an invite waiting in the server's inbox shows neither the
/// note id, nor the role, nor when it was made, nor the editor's pass: all
/// of them travel in the envelope's hidden part. A key epoch leaves the
/// note id out as well. A reader's invite and an
/// editor's have the same size. The server still learns the document and
/// the role from the grant it enforces (kept on purpose, see
/// `docs/METADADOS.md`).
#[tokio::test]
async fn a_stored_invite_shows_no_note_role_or_time() {
    let repo = MemRepo::new();
    let addr = serve(repo.clone(), "convite-cifrado").await;

    // Bia's app publishes her ML-KEM card on its first connection, then
    // goes offline, so the invites wait in her inbox for the test to read.
    let (mut bia, _) = Dev::create();
    let bia_account = bia.with(|w| w.account());
    let bia_code = bia.code();
    bia.start(addr).await;
    bia.until("Bia's card on the server", |_| {
        repo.has_kem_card(bia_account)
    })
    .await;
    bia.stop().await;

    let (mut ana, _) = Dev::create();
    let (reader_note, editor_note) = ana.with(|w| {
        w.name_contact(&bia_code, "Bia").unwrap();
        let mut note = |text: &str| {
            let n = w.create_note(None, NoteKind::Doc).unwrap();
            w.set_note_text(&n.id, text).unwrap();
            n.id
        };
        (note("Para ler\num"), note("Para editar\ndois"))
    });
    ana.start(addr).await;
    ana.sent("both notes sent").await;
    ana.client()
        .share_as(&reader_note, &bia_code, Role::Reader)
        .await
        .unwrap();
    ana.client()
        .share_as(&editor_note, &bia_code, Role::Editor)
        .await
        .unwrap();
    ana.until("both invites in Bia's inbox", |_| {
        repo.inbox_of(bia_account).len() == 2
    })
    .await;

    let stored = repo.inbox_of(bia_account);
    for payload in &stored {
        for leak in [
            reader_note.as_str(),
            editor_note.as_str(),
            "reader",
            "editor",
            "issued_at",
            "envelope_id",
            "signed_from",
            "\"role\"",
            "\"pass\"",
        ] {
            assert!(
                !String::from_utf8_lossy(payload).contains(leak),
                "{leak} readable in a stored invite"
            );
        }
        let v: serde_json::Value = serde_json::from_slice(payload).unwrap();
        let env = &v["envelope"];
        assert!(
            env.get("note_id").is_none_or(|id| id == ""),
            "the note id in clear"
        );
        assert!(
            env["context"].as_str().is_none_or(str::is_empty),
            "a context in clear"
        );
        assert!(env["hidden"].as_str().is_some_and(|h| !h.is_empty()));
    }
    // Same size: the reader's invite and the editor's, whose pass now
    // travels hidden, cannot be told apart by length. The envelope's JSON
    // has the same length; the sealed title, written as a list of numbers,
    // has the same number of bytes (only its digits vary).
    let parts = |p: &[u8]| {
        let v: serde_json::Value = serde_json::from_slice(p).unwrap();
        (
            v["envelope"].to_string().len(),
            v["meta"].as_array().map(Vec::len),
        )
    };
    assert_eq!(parts(&stored[0]), parts(&stored[1]), "invite sizes differ");
    eprintln!("convite guardado no servidor: {} bytes", stored[0].len());

    // Bia still gets both, each with its role.
    bia.start(addr).await;
    bia.until("both invites", |d| {
        d.with(|w| w.incoming_shares().unwrap().len()) == 2
    })
    .await;
    let mut got: Vec<_> = bia.with(|w| {
        w.incoming_shares()
            .unwrap()
            .into_iter()
            .map(|s| (s.title, s.role))
            .collect()
    });
    got.sort();
    assert_eq!(
        got,
        [
            ("Para editar".to_owned(), "editor".to_owned()),
            ("Para ler".to_owned(), "reader".to_owned()),
        ]
    );
    let ids: Vec<u64> = bia.with(|w| w.incoming_shares().unwrap().iter().map(|s| s.id).collect());
    for id in ids {
        bia.with(|w| w.accept_share(id).unwrap());
    }
    assert!(
        bia.with(|w| w.store().note(&reader_note).is_ok() && w.store().note(&editor_note).is_ok())
    );

    // Taking Bia off the editor's note changes its key: the key epoch goes
    // to the note's log without the note id too, so nothing the server
    // keeps names either note.
    ana.client().unshare(&editor_note, &bia_code).await.unwrap();
    ana.until("the key epoch in the log", |_| {
        repo.logged_updates()
            .iter()
            .any(|(_, data)| data.windows(11).any(|w| w == b"\"envelopes\""))
    })
    .await;
    for piece in repo.stored_bytes() {
        for id in [&reader_note, &editor_note] {
            assert!(
                !piece.windows(id.len()).any(|w| w == id.as_bytes()),
                "the server keeps a note id in clear"
            );
        }
    }
}

/// The version digit of a UUID in its text form.
fn uuid_version(id: &str) -> char {
    id.chars().nth(14).expect("a UUID")
}
