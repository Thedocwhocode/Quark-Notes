//! The evaluation of "Pergunte às notas": 50 questions over a vault of 25
//! notes, answered by a real model through the real pipeline.
//!
//! A question with an expected note counts as right when the answer cites
//! that note; a question the notes cannot answer counts as right when the
//! answer says so. The bar is 80%, the plan's "8 out of 10".
//!
//! Runs only with `QN_AVALIACAO=1`, `QN_LLAMA_SERVER` and `QN_ASK_MODEL`.
//! With `QN_SEM_REDE=1` it first proves the machine has no network (CI
//! runs it in a network namespace with only loopback), so a pass also
//! shows that nothing needed to leave the computer.

#![cfg(feature = "llm")]

use std::net::{SocketAddr, TcpStream};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use qn_ask::sidecar::{LlamaServer, ServerConfig};
use qn_ask::{RigLlm, answer, hardware};
use qn_core::{KdfParams, NoteKind, QueryVector, TextEdit, Workspace};
use qn_semantic::{Embedder, HashEmbedder};
use serde::Deserialize;

const BAR: f64 = 0.80;

#[derive(Deserialize)]
struct Note {
    id: String,
    title: String,
    body: String,
}

#[derive(Deserialize)]
struct Question {
    q: String,
    note: Option<String>,
}

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/avaliacao")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn no_network() {
    for addr in ["1.1.1.1:443", "8.8.8.8:53", "140.82.112.3:443"] {
        let a: SocketAddr = addr.parse().unwrap();
        assert!(
            TcpStream::connect_timeout(&a, Duration::from_secs(2)).is_err(),
            "{addr} respondeu: a avaliação deveria rodar sem rede"
        );
    }
    eprintln!("rede: nenhum endereço externo alcançável");
}

#[test]
fn the_answers_cite_the_right_note() {
    if std::env::var("QN_AVALIACAO").as_deref() != Ok("1") {
        eprintln!("QN_AVALIACAO=1 ausente: avaliação pulada");
        return;
    }
    if std::env::var("QN_SEM_REDE").as_deref() == Ok("1") {
        no_network();
    }
    let exe = PathBuf::from(std::env::var_os("QN_LLAMA_SERVER").expect("QN_LLAMA_SERVER"));
    let model = PathBuf::from(std::env::var_os("QN_ASK_MODEL").expect("QN_ASK_MODEL"));

    // The vault, indexed by words and by the hashing stand-in for meaning.
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(
        dir.path(),
        "avaliação das perguntas às notas",
        KdfParams::insecure_fast(),
    )
    .unwrap();
    let notes: Vec<Note> = fixture("notas.json");
    let mut ids = std::collections::HashMap::new();
    for n in &notes {
        let created = ws.create_note(None, NoteKind::Doc).unwrap();
        ws.edit_note(
            &created.id,
            &[TextEdit {
                from: 0,
                to: 0,
                insert: format!("{}\n{}", n.title, n.body),
            }],
        )
        .unwrap();
        ids.insert(created.id, n.id.clone());
    }
    let e = HashEmbedder::default();
    loop {
        let jobs = ws.semantic_jobs(e.model_id(), 32).unwrap();
        if jobs.is_empty() {
            break;
        }
        for job in jobs {
            let v = e.embed_passages(&job.chunks).unwrap();
            ws.semantic_save(e.model_id(), &job, v).unwrap();
        }
    }

    let machine = hardware::measure();
    let cfg = ServerConfig::new(exe, model, hardware::threads(&machine));
    let started = Instant::now();
    let server = LlamaServer::start(&cfg, || true).expect("servidor");
    eprintln!(
        "modelo carregado em {:.1} s",
        started.elapsed().as_secs_f64()
    );
    let llm = RigLlm::connect(server.socket(), server.token(), server.peer_check()).unwrap();

    let questions: Vec<Question> = fixture("perguntas.json");
    let mut right = 0;
    for (i, q) in questions.iter().enumerate() {
        let t = Instant::now();
        let v = e.embed_query(&q.q).unwrap();
        let passages = ws
            .ask_passages(
                &q.q,
                Some(QueryVector {
                    model: e.model_id(),
                    vector: &v,
                    window: e.score_window(),
                }),
            )
            .unwrap();
        let a = answer(&q.q, passages, &llm, |_| ControlFlow::Continue(()), &|| {
            true
        })
        .expect("resposta");
        let cited: Vec<&str> = a
            .cited_notes()
            .iter()
            .filter_map(|id| ids.get(*id).map(String::as_str))
            .collect();
        let ok = match &q.note {
            Some(want) => cited.contains(&want.as_str()),
            None => a.not_found,
        };
        right += usize::from(ok);
        eprintln!(
            "{:>2}. {} {:<55} esperado {:<9} citou {:?} ({:.1} s)\n    {}",
            i + 1,
            if ok { "✓" } else { "✗" },
            q.q,
            q.note.as_deref().unwrap_or("nenhuma"),
            cited,
            t.elapsed().as_secs_f64(),
            a.text.replace('\n', " ")
        );
    }
    let rate = right as f64 / questions.len() as f64;
    eprintln!(
        "acertos: {right} de {} ({:.0}%), mínimo {:.0}%",
        questions.len(),
        rate * 100.0,
        BAR * 100.0
    );
    assert!(rate >= BAR, "abaixo do mínimo: {:.0}%", rate * 100.0);
}
