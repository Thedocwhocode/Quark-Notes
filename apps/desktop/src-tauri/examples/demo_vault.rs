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
//! - `ana`: folders with icons and colors, a rich Quarkdown note, a
//!   whiteboard, a pinned list, a meeting note shared with Bia (reader) and
//!   Caio (editor), and a "Cardiologia" folder of imported articles (each
//!   with its kind of study, two with a PDF) for the library view and the
//!   covers; the lesson note has a cover chosen, and one template of her
//!   own sits beside the app's.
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

// The "Cardiologia" articles, as CSL-JSON with the kind of study the app
// keeps. Made up for the screenshots: no such papers exist, and the DOIs
// use the prefix kept for examples.
const ARTICLES: &str = r#"[
  {"id": "silva2024", "type": "article-journal",
   "title": "Metformina e mortalidade cardiovascular em idosos com diabetes tipo 2: ensaio clínico randomizado",
   "author": [{"family": "Silva", "given": "Ana"}, {"family": "Costa", "given": "Bruno"}, {"family": "Moura", "given": "Clara"}],
   "container-title": "Revista Brasileira de Cardiologia Clínica",
   "issued": {"date-parts": [[2024]]}, "DOI": "10.5555/demo.2024.017",
   "quark-study-type": "intervention"},
  {"id": "oliveira2023", "type": "article-journal",
   "title": "Insuficiência cardíaca com fração de ejeção preservada: revisão sistemática e metanálise",
   "author": [{"family": "Oliveira", "given": "Marina"}, {"family": "Santos", "given": "Rafael"}],
   "container-title": "Arquivos de Medicina Cardiovascular",
   "issued": {"date-parts": [[2023]]}, "DOI": "10.5555/demo.2023.204",
   "quark-study-type": "systematic-review"},
  {"id": "pereira2022", "type": "article-journal",
   "title": "Hipertensão resistente na atenção primária: coorte de dez anos",
   "author": [{"family": "Pereira", "given": "João"}, {"family": "Almeida", "given": "Carla"}],
   "container-title": "Revista de Atenção Primária",
   "issued": {"date-parts": [[2022]]},
   "quark-study-type": "observational"},
  {"id": "rocha2025", "type": "article-journal",
   "title": "Acurácia do NT-proBNP no diagnóstico de insuficiência cardíaca na emergência",
   "author": [{"family": "Rocha", "given": "Fernanda"}, {"family": "Mendes", "given": "Lucas"}],
   "container-title": "Emergência e Diagnóstico",
   "issued": {"date-parts": [[2025]]}, "DOI": "10.5555/demo.2025.031",
   "quark-study-type": "diagnostic"},
  {"id": "nunes2021", "type": "article-journal",
   "title": "A vida com fibrilação atrial em anticoagulação: estudo qualitativo",
   "author": [{"family": "Nunes", "given": "Tatiana"}],
   "container-title": "Revista de Enfermagem Cardiovascular",
   "issued": {"date-parts": [[2021]]},
   "quark-study-type": "qualitative"},
  {"id": "araujo2020", "type": "article-journal",
   "title": "Reabilitação cardíaca depois do infarto: revisão de escopo",
   "author": [{"family": "Araújo", "given": "Diego"}, {"family": "Freitas", "given": "Gabriela"}],
   "container-title": "Cadernos de Reabilitação",
   "issued": {"date-parts": [[2020]]},
   "quark-study-type": "scoping-review"}
]"#;

// A template of Ana's own, for the cover gallery.
const POSTER: &str = "# .read {titulo}\n\n.read {autores}\n\n.read {revista}, .read {ano}\n";

/// A small PDF with one page per item of `pages`, each a few lines of text.
fn pdf(pages: &[&[&str]]) -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream, dictionary};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let mut kids: Vec<Object> = Vec::new();
    for lines in pages {
        let mut ops = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("TL", vec![18.into()]),
            Operation::new("Td", vec![72.into(), 760.into()]),
        ];
        for line in lines.iter() {
            // WinAnsi: Latin-1 covers the accents used here; anything past
            // it would come out garbled, so it stops the demo instead.
            let bytes: Vec<u8> = line
                .chars()
                .map(|c| u8::try_from(u32::from(c)).expect("Latin-1 text only"))
                .collect();
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(bytes, lopdf::StringFormat::Literal)],
            ));
            ops.push(Operation::new("T*", vec![]));
        }
        ops.push(Operation::new("ET", vec![]));
        let content = doc.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode().unwrap(),
        ));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content,
            "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(page.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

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

/// Phase 9: folder icons and colors, the articles of "Cardiologia" with
/// their PDFs, a cover chosen for the lesson and a template of Ana's own.
fn phase_9(ana: &Backend, research: &str, classes: &str, personal: &str, lesson: &str) {
    ana.set_folder_style(research, Some("lucide:microscope"), Some("blue"))
        .unwrap();
    ana.set_folder_style(classes, Some("lucide:book-open"), Some("green"))
        .unwrap();
    ana.set_folder_style(personal, Some("lucide:heart"), Some("amber"))
        .unwrap();
    let cardio = ana.create_folder("Cardiologia", None).unwrap();
    ana.set_folder_style(&cardio.id, Some("health:heart-organ"), Some("red"))
        .unwrap();
    let report = ana.import_references(Some(&cardio.id), ARTICLES).unwrap();
    assert_eq!(report.added.len(), 6, "{report:?}");
    let trial = &report.added[0].id;
    ana.attach_pdf(
        trial,
        "Silva 2024 - metformina.pdf",
        &pdf(&[
            &[
                "Metformina e mortalidade cardiovascular em idosos",
                "com diabetes tipo 2: ensaio clínico randomizado",
                "",
                "Resumo. Objetivo: avaliar se a metformina reduz a",
                "mortalidade cardiovascular em idosos. Métodos: 1.240",
                "participantes sorteados para metformina ou placebo,",
                "seguidos por quatro anos.",
            ],
            &[
                "Resultados. A mortalidade cardiovascular foi menor no",
                "grupo da metformina (razão de riscos 0,82).",
                "Conclusão: o benefício foi maior acima dos 75 anos.",
            ],
        ]),
    )
    .unwrap();
    ana.attach_pdf(
        &report.added[1].id,
        "Oliveira 2023 - ICFEp.pdf",
        &pdf(&[&[
            "Insuficiência cardíaca com fração de ejeção preservada",
            "Revisão sistemática e metanálise de 38 ensaios.",
        ]]),
    )
    .unwrap();
    ana.note_cover_set(lesson, &qn_core::CoverChoice::Template("nota-cor".into()))
        .unwrap();
    ana.cover_save(None, "Pôster", qn_core::CoverKind::Scientific, POSTER)
        .unwrap();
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
    let lesson = ana.create_note(Some(&classes.id), "doc").unwrap();
    ana.set_note_text(&lesson.id, LESSON).unwrap();
    let n = ana.create_note(Some(&personal.id), "doc").unwrap();
    ana.set_note_text(&n.id, GROCERIES).unwrap();
    ana.pin_note(&n.id, true).unwrap();
    let board = ana.create_note(Some(&research.id), "canvas").unwrap();
    for (id, json) in whiteboard() {
        ana.canvas_put(&board.id, &id, &json).unwrap();
    }
    let meeting = ana.create_note(None, "doc").unwrap();
    ana.set_note_text(&meeting.id, MEETING).unwrap();
    phase_9(&ana, &research.id, &classes.id, &personal.id, &lesson.id);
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
