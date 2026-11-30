//! Builds the demo vaults used for the README screenshots.
//!
//! ```sh
//! qn-sync-server &            # in memory, 127.0.0.1:8787
//! cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo
//! QUARK_NOTES_DIR=/tmp/qn-demo/ana target/debug/quark-notes
//! ```
//!
//! It makes four vaults under the given folder, all with the password
//! `quark-demo-2026` and synced through `ws://127.0.0.1:8787/v1/sync`:
//!
//! - `ana`: folders, a rich Quarkdown note, a whiteboard, a pinned list,
//!   and a meeting note shared with Bia (reader) and Caio (editor).
//! - `ana-laptop`: a second device of Ana's account (for the device list).
//! - `bia`: her own notes and Ana's invite, still unanswered.
//! - `caio`: accepted Ana's invite.
//!
//! Nothing here is used by the app itself.

use std::sync::Arc;
use std::time::{Duration, Instant};

use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use quark_notes_desktop::backend::{Backend, engine_path};

const PASSWORD: &str = "quark-demo-2026";
const SERVER: &str = "ws://127.0.0.1:8787/v1/sync";

const RESEARCH: &str = r#"# Memória paramétrica em modelos pequenos

.var {modelo} {Qwen 1.5B}

Piloto com o **.modelo** treinado em QLoRA sobre o livro-texto, avaliado com
questões comentadas. Três braços: *livro fechado*, *RAG* e *memória*.

.box {Hipótese} type:{tip}
    Um modelo pequeno que *memoriza* o corpus responde melhor que o mesmo
    modelo consultando trechos recuperados.

.row alignment:{spacebetween} gap:{1cm}
    **Corpus:** 1 livro-texto

    **Avaliação:** 2560 questões

    **GPU:** L4 / A100

## Resultados esperados

| Braço | Acurácia | Custo por pergunta |
|:------|---------:|-------------------:|
| Livro fechado | 41% | baixo |
| RAG | 58% | médio |
| Memória | 63% | baixo |

A perda de treino segue $ L = -\frac{1}{N}\sum_i \log p_\theta(x_i) $.

.foreach {.range {1} {3}}
    n:
    - Rodada .n: treinar, avaliar, comparar.

```python "Avaliação"
acc = sum(r.correct for r in runs) / len(runs)
```
"#;

const LESSON: &str = r#"# Aula: insuficiência cardíaca

.box {Objetivo} type:{tip}
    Reconhecer os quatro perfis hemodinâmicos à beira do leito.

1. Quente e seco
2. Quente e úmido
3. Frio e seco
4. Frio e úmido

> Congestão se trata com diurético; baixo débito, com suporte.
"#;

const MEETING: &str = r#"# Ata da reunião de produto

**Participantes:** Ana, Bia, Caio

- [x] Fechar o protocolo 2 (papéis e troca de chave)
- [x] Tela de contatos e aparelhos
- [ ] Capturas para o README
- [ ] Integração com Rig (agente de escrita)

.box {Decisão}
    Remover alguém troca a chave da nota: quem sai não lê o que vier depois.
"#;

const GROCERIES: &str = "# Lista de compras\n\n- [ ] café\n- [ ] pão\n- [x] frutas\n- [ ] queijo\n";

fn backend(dir: std::path::PathBuf) -> Arc<Backend> {
    Arc::new(Backend::new(
        dir,
        EngineClient::new(engine_path()),
        KdfParams::default(),
    ))
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn online(b: &Backend) -> bool {
    b.sync_info().map(|i| i.state == "online").unwrap_or(false)
}

fn el(id: &str, json: serde_json::Value) -> (String, String) {
    let mut v = json;
    v["id"] = id.into();
    (id.to_string(), v.to_string())
}

fn whiteboard() -> Vec<(String, String)> {
    use serde_json::json;
    let boxed = |id: &str, x: f64, y: f64, w: f64, color: &str, bg: &str| {
        el(
            id,
            json!({"type":"rectangle","x":x,"y":y,"width":w,"height":80.0,"strokeColor":color,
                   "backgroundColor":bg,"fillStyle":"solid","roughness":1.0,"seed":7}),
        )
    };
    let label = |id: &str, x: f64, y: f64, t: &str, size: f64| {
        el(
            id,
            json!({"type":"text","x":x,"y":y,"text":t,"fontSize":size,"fontFamily":1,"strokeColor":"#1e1e1e"}),
        )
    };
    let arrow = |id: &str, x: f64, y: f64, dx: f64, dy: f64| {
        el(
            id,
            json!({"type":"arrow","x":x,"y":y,"width":dx.abs(),"height":dy.abs(),
                   "points":[[0.0,0.0],[dx,dy]],"endArrowhead":"arrow","strokeColor":"#495057","seed":3}),
        )
    };
    vec![
        label("t0", 80.0, 30.0, "Quark Notes: como os dados andam", 36.0),
        boxed("b1", 80.0, 130.0, 220.0, "#1971c2", "#a5d8ff"),
        label("t1", 105.0, 155.0, "Editor (React)", 24.0),
        boxed("b2", 420.0, 130.0, 240.0, "#2f9e44", "#b2f2bb"),
        label("t2", 440.0, 155.0, "Núcleo Rust + CRDT", 24.0),
        boxed("b3", 780.0, 130.0, 220.0, "#e8590c", "#ffd8a8"),
        label("t3", 800.0, 155.0, "Cofre SQLCipher", 24.0),
        boxed("b4", 420.0, 330.0, 240.0, "#6741d9", "#d0bfff"),
        label("t4", 445.0, 355.0, "Servidor (cego)", 24.0),
        arrow("a1", 300.0, 170.0, 120.0, 0.0),
        arrow("a2", 660.0, 170.0, 120.0, 0.0),
        arrow("a3", 540.0, 210.0, 0.0, 120.0),
        label("t5", 560.0, 250.0, "só blobs cifrados", 20.0),
        el(
            "e1",
            json!({"type":"ellipse","x":780.0,"y":320.0,"width":220.0,"height":100.0,
                   "strokeColor":"#c2255c","backgroundColor":"#fcc2d7","fillStyle":"hachure","seed":11}),
        ),
        label("t6", 815.0, 355.0, "Outro aparelho", 22.0),
        arrow("a4", 660.0, 370.0, 120.0, 0.0),
    ]
}

#[tokio::main]
async fn main() {
    // The first argument is just where to write the demo vault; nothing here
    // trusts it. (args()[0], the program's own path, is never read.)
    // nosemgrep: rust.lang.security.args.args
    let out: std::path::PathBuf = std::env::args()
        .nth(1)
        .expect("usage: demo_vault <folder>")
        .into();
    std::fs::create_dir_all(&out).unwrap();

    // Ana: the vault the screenshots show.
    let ana = backend(out.join("ana"));
    let words = ana.create(PASSWORD).unwrap().join(" ");
    let research = ana.create_folder("Pesquisa", None).unwrap();
    let classes = ana.create_folder("Aulas", None).unwrap();
    let personal = ana.create_folder("Pessoal", None).unwrap();
    let n = ana.create_note(Some(&research.id), "doc").unwrap();
    ana.set_note_text(&n.id, RESEARCH).unwrap();
    let n = ana.create_note(Some(&classes.id), "doc").unwrap();
    ana.set_note_text(&n.id, LESSON).unwrap();
    let n = ana.create_note(Some(&personal.id), "doc").unwrap();
    ana.set_note_text(&n.id, GROCERIES).unwrap();
    ana.pin_note(&n.id, true).unwrap();
    let board = ana.create_note(Some(&research.id), "canvas").unwrap();
    for (id, json) in whiteboard() {
        ana.canvas_put(&board.id, &id, &json).unwrap();
    }
    let meeting = ana.create_note(None, "doc").unwrap();
    ana.set_note_text(&meeting.id, MEETING).unwrap();
    ana.sync_enable(SERVER).unwrap();
    until("ana online", || online(&ana)).await;

    // A second device of Ana's account.
    let laptop = backend(out.join("ana-laptop"));
    laptop.link_device(SERVER, &words, PASSWORD).await.unwrap();
    until("laptop online", || online(&laptop)).await;

    // Bia and Caio.
    let bia = backend(out.join("bia"));
    bia.create(PASSWORD).unwrap();
    let n = bia.create_note(None, "doc").unwrap();
    bia.set_note_text(
        &n.id,
        "# Leituras da semana\n\n- Artigo sobre CRDTs\n- Capítulo 3 do livro\n",
    )
    .unwrap();
    bia.sync_enable(SERVER).unwrap();
    let caio = backend(out.join("caio"));
    caio.create(PASSWORD).unwrap();
    caio.sync_enable(SERVER).unwrap();
    until("bia and caio online", || online(&bia) && online(&caio)).await;

    // Ana's meeting note reaches the server before she shares it.
    tokio::time::sleep(Duration::from_secs(6)).await;
    let bia_code = bia.sync_info().unwrap().share_code;
    let caio_code = caio.sync_info().unwrap().share_code;
    ana.share_note(&meeting.id, &bia_code, "reader")
        .await
        .unwrap();
    ana.share_note(&meeting.id, &caio_code, "editor")
        .await
        .unwrap();
    ana.name_contact(&bia_code, "Bia").unwrap();
    ana.name_contact(&caio_code, "Caio").unwrap();
    until("caio's invite", || {
        caio.incoming_shares()
            .map(|s| s.len() == 1)
            .unwrap_or(false)
    })
    .await;
    let invite = caio.incoming_shares().unwrap().remove(0);
    caio.accept_share(invite.id).unwrap();
    until("bia's invite", || {
        bia.incoming_shares().map(|s| s.len() == 1).unwrap_or(false)
    })
    .await;
    // Give the pushes a moment, then lock everything.
    tokio::time::sleep(Duration::from_secs(6)).await;
    for b in [&ana, &laptop, &bia, &caio] {
        b.lock();
    }
    println!("demo vaults ready in {}", out.display());
}
