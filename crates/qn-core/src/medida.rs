//! Measures what the app does with a realistic vault (a thousand notes):
//! unlock, list, open, search and typing. Run by hand, in release mode:
//!
//! QN_MEDIDA_MEMSEC=on|off QN_MEDIDA_CACHE_KIB=2000 \
//!   cargo test -p qn-core --release --lib medida -- --ignored --nocapture
//!
//! SQLCipher's memory security is one switch for the whole process, so
//! each setting runs in its own process.

use crate::{KdfParams, NoteKind, TextEdit, Workspace};
use std::time::{Duration, Instant};

const NOTES: usize = 1000;
const WORDS: &[&str] = &[
    "hipótese",
    "amostra",
    "resultado",
    "método",
    "análise",
    "variável",
    "coorte",
    "revisão",
    "literatura",
    "evidência",
    "paciente",
    "protocolo",
    "desfecho",
    "intervalo",
    "confiança",
    "regressão",
    "viés",
    "seleção",
    "medida",
    "efeito",
    "tratamento",
    "controle",
    "grupo",
    "estudo",
    "dados",
    "tabela",
    "figura",
    "capítulo",
    "tese",
    "orientador",
    "artigo",
    "referência",
    "citação",
    "fonte",
    "o",
    "a",
    "de",
    "que",
    "e",
    "do",
    "da",
    "em",
    "um",
    "para",
    "com",
    "não",
    "uma",
    "os",
    "no",
    "se",
    "na",
    "por",
    "mais",
    "as",
    "dos",
    "como",
    "mas",
];

/// A small deterministic generator, so every run writes the same vault.
struct Lcg(u64);
impl Lcg {
    /// The next pseudo-random number (64-bit LCG, high bits).
    fn next(&mut self) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize
    }
    /// A note of `words` words: a title line, then paragraphs.
    fn text(&mut self, words: usize) -> String {
        let mut t = String::from("# ");
        for i in 0..words {
            t.push_str(WORDS[self.next() % WORDS.len()]);
            t.push(if i % 90 == 89 { '\n' } else { ' ' });
            if i == 6 {
                t.push_str("\n\n");
            }
        }
        t
    }
}

/// The middle value of the timings.
fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

#[test]
#[ignore = "medida manual: veja o topo do arquivo"]
fn medida() {
    let memsec = std::env::var("QN_MEDIDA_MEMSEC").is_ok_and(|v| v == "on");
    let cache_kib: u32 = std::env::var("QN_MEDIDA_CACHE_KIB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    // Chosen before any store opens: memory security cannot be turned off
    // once on, and the cache counts from the very first opening.
    qn_store::para_medir(memsec, cache_kib).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut rng = Lcg(14);
    let ids: Vec<String> = {
        let (mut w, _) = Workspace::create(
            dir.path(),
            "senha longa de teste",
            KdfParams::insecure_fast(),
        )
        .unwrap();
        (0..NOTES)
            .map(|_| {
                let n = w.create_note(None, NoteKind::Doc).unwrap();
                let words = 300 + rng.next() % 1200;
                w.set_note_text(&n.id, &rng.text(words)).unwrap();
                n.id
            })
            .collect()
    };
    let size = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok()?.metadata().ok())
        .map(|m| m.len())
        .sum::<u64>();

    let (mut unlock, mut list, mut open, mut search, mut typing) =
        (vec![], vec![], vec![], vec![], vec![]);
    for _ in 0..3 {
        let t = Instant::now();
        let mut w = Workspace::unlock(dir.path(), "senha longa de teste").unwrap();
        unlock.push(t.elapsed());
        assert_eq!(w.store.memory_security().unwrap(), memsec);
        assert_eq!(w.store.cache_kib().unwrap(), i64::from(cache_kib));

        let t = Instant::now();
        for _ in 0..20 {
            assert_eq!(w.notes(None).unwrap().len(), NOTES);
        }
        list.push(t.elapsed() / 20);

        // Opening 200 notes, never opened since the unlock.
        let t = Instant::now();
        for i in 0..200 {
            let id = &ids[(i * 7919) % NOTES];
            assert!(!w.read_note(id).unwrap().body.is_empty());
        }
        open.push(t.elapsed() / 200);

        let t = Instant::now();
        for q in [
            "hipótese",
            "regressão logística",
            "viés de seleção",
            "orientador",
            "desfecho primário",
        ]
        .iter()
        .cycle()
        .take(50)
        {
            w.search(q).unwrap();
        }
        search.push(t.elapsed() / 50);

        // Typing: one character at a time, across 10 notes, as the editor
        // sends it.
        let t = Instant::now();
        for i in 0..500 {
            let id = &ids[(i % 10) * 97];
            let at = 2 + i / 10;
            w.edit_note(
                id,
                &[TextEdit {
                    from: at,
                    to: at,
                    insert: "x".into(),
                }],
            )
            .unwrap();
        }
        typing.push(t.elapsed() / 500);
    }
    println!(
        "MEDIDA memsec={memsec} cache_kib={cache_kib} cofre={:.1}MiB abrir_cofre={:?} listar={:?} abrir_nota={:?} buscar={:?} tecla={:?}",
        size as f64 / 1048576.0,
        median(unlock),
        median(list),
        median(open),
        median(search),
        median(typing)
    );
}
