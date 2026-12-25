//! Builds the demo vaults used for the README screenshots.
//!
//! ```sh
//! qn-sync-server &            # in memory, 127.0.0.1:8787
//! cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo 2026-12-22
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

use std::fmt::Write as _;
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
/// Gives the "Cardiologia" folder, the article notes and the trial's PDF,
/// which the later phases build on.
fn phase_9(
    ana: &Backend,
    research: &str,
    classes: &str,
    personal: &str,
    lesson: &str,
) -> (String, Vec<String>, String) {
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
    let added = ana
        .attach_pdf(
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
    let pdf_id = match added {
        qn_core::PdfAdded::Kept { attachment, .. }
        | qn_core::PdfAdded::AlreadyKept { attachment, .. } => attachment.id,
    };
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
    let articles = report.added.iter().map(|n| n.id.clone()).collect();
    (cardio.id, articles, pdf_id)
}

/// What phases 1 to 9 left in Ana's vault that the later ones point at.
struct Seeded {
    /// The "Pesquisa" folder.
    research: String,
    /// The research note in it.
    research_note: String,
    /// The lesson note in "Aulas".
    lesson: String,
    /// The "Cardiologia" folder.
    cardio: String,
    /// The article notes of "Cardiologia", in import order.
    articles: Vec<String>,
    /// The trial's PDF.
    pdf: String,
    /// The day the tasks fall on ([`seed_day`]).
    day: String,
}

/// The day the tasks are seeded on, as `YYYY-MM-DD`: the second argument
/// when given (the screenshots' own day, in the local calendar), or else
/// today in UTC, which in the evening west of Greenwich is already
/// tomorrow. Printed, so whoever takes the screenshots sees which it was.
fn seed_day(asked: Option<String>) -> String {
    let day = match asked {
        Some(day) => {
            let b = day.as_bytes();
            let ok = b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
            assert!(ok, "the day must be written as YYYY-MM-DD, not {day:?}");
            day
        }
        None => today_utc(),
    };
    println!("tasks seeded on {day}");
    day
}

/// Today as `YYYY-MM-DD` in UTC, from the system clock (days since 1970 to
/// a civil date, H. Hinnant's method).
fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let z = i64::try_from(secs / 86_400).unwrap() + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Ops for one of the keyed notes, written as the window sends them.
fn ops<T: serde::de::DeserializeOwned>(json: serde_json::Value) -> Vec<T> {
    serde_json::from_value(json).expect("demo ops match the note's shape")
}

/// Phases 11 to 20, so every page the README shows has something on it:
/// tasks for Today and the board, a table, a mind map, a dashboard, a
/// Mermaid diagram, linked notes for the graph, an extraction matrix, a
/// screening with its PRISMA counts, a manuscript, a review card and a
/// guarded note.
fn phases_11_to_20(ana: &Backend, s: &Seeded) {
    use serde_json::json;
    let day = s.day.clone();

    // Phase 13: tasks typed as quick-entry lines.
    for line in [
        "Revisar o capítulo 2 hoje às 9 por 2 horas #Tese p1",
        "Preparar a aula de arritmias hoje 14h 1h30min #Aulas",
        "Ler a metanálise de ICFEp hoje 17h 45min #Leitura",
        "Mandar o resumo ao congresso sexta #Tese p2",
        "Responder à banca semana que vem #Tese",
        "Atualizar a matriz de extração amanhã #Tese @revisao",
        "Caminhada todo dia útil 7h 30min @saude",
        "Pagar a conta de luz dia 5 @casa",
    ] {
        ana.tasks_add(line, &day, "pt-BR", Default::default())
            .unwrap();
    }

    // Phase 11: a table of shifts.
    let table = ana.create_note(Some(&s.research), "table").unwrap();
    let mut t = vec![json!({"op":"setTitle","title":"Plantões de dezembro"})];
    // Each column and row goes after the one before it, as typed: with no
    // `after`, a new one would go first.
    let mut prev: Option<&str> = None;
    for (id, name, kind) in [
        ("cdia", "Dia", "date"),
        ("chosp", "Hospital", "select"),
        ("choras", "Horas", "number"),
        ("cpago", "Pago", "check"),
        ("cobs", "Observação", "text"),
    ] {
        t.push(json!({"op":"addColumn","id":id,"name":name,"type":kind,"after":prev}));
        prev = Some(id);
    }
    t.push(json!({"op":"setColumn","id":"chosp","options":["Central","Norte","Pronto-socorro"]}));
    for (i, (d, h, hours, paid, note)) in [
        ("2026-12-03", "Central", 12, true, "Sala vermelha"),
        ("2026-12-08", "Norte", 6, true, ""),
        ("2026-12-14", "Pronto-socorro", 12, false, "Troca com a Bia"),
        ("2026-12-20", "Central", 24, false, "Fim de semana"),
        ("2026-12-27", "Norte", 12, false, ""),
    ]
    .into_iter()
    .enumerate()
    {
        let row = format!("r{i}");
        let after = i.checked_sub(1).map(|p| format!("r{p}"));
        t.push(json!({"op":"addRow","id":row,"after":after}));
        for (col, value) in [
            ("cdia", json!(d)),
            ("chosp", json!(h)),
            ("choras", json!(hours)),
            ("cpago", json!(paid)),
            ("cobs", json!(note)),
        ] {
            t.push(json!({"op":"setCell","row":row,"col":col,"value":value}));
        }
    }
    ana.table_apply(&table.id, ops(json!(t))).unwrap();

    // Phase 11: a mind map of the thesis.
    let map = ana.create_note(Some(&s.research), "mindmap").unwrap();
    let mut m =
        vec![json!({"op":"setText","id":"root","text":"Tese: memória em modelos pequenos"})];
    let mut last: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for (id, parent, text) in [
        ("n1", "root", "Pergunta"),
        ("n11", "n1", "O que cabe nos pesos?"),
        ("n12", "n1", "Quando buscar fora?"),
        ("n2", "root", "Métodos"),
        ("n21", "n2", "Ajuste fino com LoRA"),
        ("n22", "n2", "Recuperação (RAG)"),
        ("n23", "n2", "Três braços de avaliação"),
        ("n3", "root", "Dados"),
        ("n31", "n3", "2.560 questões validadas"),
        ("n32", "n3", "Livro-texto como corpus"),
        ("n4", "root", "Resultados esperados"),
        ("n41", "n4", "Acurácia por braço"),
        ("n42", "n4", "Custo por resposta"),
    ] {
        // After its last sibling so far, so the branches keep this order.
        let after = last.insert(parent, id);
        m.push(json!({"op":"addNode","id":id,"parent":parent,"text":text,"after":after}));
    }
    ana.mindmap_apply(&map.id, ops(json!(m))).unwrap();

    // Phase 11: a Mermaid diagram as a code note.
    let code = ana.create_note(Some(&s.research), "code").unwrap();
    ana.code_apply(
        &code.id,
        ops(json!([
            {"op":"setTitle","title":"Fluxo da revisão sistemática"},
            {"op":"setLang","lang":"Mermaid"},
        ])),
    )
    .unwrap();
    ana.set_note_text(
        &code.id,
        "flowchart TD\n    A[Busca nas bases] --> B[Remover duplicatas]\n    \
         B --> C{Título e resumo}\n    C -->|incluir| D[Texto completo]\n    \
         C -->|excluir| X[Fora]\n    D --> E[Matriz de extração]\n    \
         E --> F[Síntese e manuscrito]\n",
    )
    .unwrap();

    // Phase 18: notes linked to each other, for backlinks and the graph.
    let index = ana.create_note(Some(&s.research), "doc").unwrap();
    let link = |id: &str| format!("[[qn:{id}]]");
    ana.set_note_text(
        &index.id,
        &format!(
            "# Índice da pesquisa\n\nPonto de partida: {}.\n\nA aula que nasceu daqui: {}.\n\n\
             Artigos-chave: {} e {}.\n\nO mapa da tese: {}.\n",
            link(&s.research_note),
            link(&s.lesson),
            link(&s.articles[0]),
            link(&s.articles[1]),
            link(&map.id),
        ),
    )
    .unwrap();
    let ideas = ana.create_note(Some(&s.research), "doc").unwrap();
    ana.set_note_text(
        &ideas.id,
        &format!(
            "# Ideias soltas\n\nVoltar ao {} antes da qualificação.\n\n\
             Ligar a metformina ({}) ao capítulo de resultados.\n",
            link(&index.id),
            link(&s.articles[0]),
        ),
    )
    .unwrap();

    // Phase 11: a dashboard of the week.
    let board = ana.create_note(None, "dashboard").unwrap();
    ana.dashboard_apply(
        &board.id,
        ops(json!([
            {"op":"setTitle","title":"Minha semana"},
            {"op":"addBlock","id":"b1","kind":"counter","w":3,"h":1,"source":{"count":"openTasks"}},
            {"op":"addBlock","id":"b2","after":"b1","kind":"counter","w":3,"h":1,"source":{"count":"dueWeek"}},
            {"op":"addBlock","id":"b3","after":"b2","kind":"counter","w":3,"h":1,"source":{"count":"doneWeek"}},
            {"op":"addBlock","id":"b4","after":"b3","kind":"counter","w":3,"h":1,"source":{"count":"notes"}},
            {"op":"addBlock","id":"b5","after":"b4","kind":"tasks","w":6,"h":3,"source":{}},
            {"op":"addBlock","id":"b6","after":"b5","kind":"list","w":6,"h":3,
             "source":{"folder":s.research,"limit":5}},
            {"op":"addBlock","id":"b7","after":"b6","kind":"note","w":12,"h":3,
             "source":{"note":index.id}},
        ])),
    )
    .unwrap();

    // Phase 16: an extraction matrix over the cardiology articles.
    let matrix = ana.create_note(Some(&s.cardio), "matrix").unwrap();
    let mut x = vec![json!({"op":"setTitle","title":"Matriz: cardiologia no idoso"})];
    let mut prev: Option<&str> = None;
    for (id, name, ask) in [
        ("cdes", "Desenho", "Qual o desenho do estudo?"),
        ("cn", "Participantes", "Quantos participantes?"),
        (
            "cdesf",
            "Desfecho principal",
            "Qual o desfecho principal e o efeito?",
        ),
    ] {
        x.push(json!({"op":"addColumn","id":id,"name":name,"ask":ask,"after":prev}));
        prev = Some(id);
    }
    let cells: [[(&str, Option<u32>, &str); 3]; 3] = [
        [
            (
                "Ensaio clínico randomizado",
                Some(1),
                "ensaio clínico randomizado",
            ),
            ("1.240", Some(1), "1.240 participantes sorteados"),
            ("Mortalidade CV, RR 0,82", Some(2), "razão de riscos 0,82"),
        ],
        [
            (
                "Revisão sistemática e metanálise",
                Some(1),
                "Revisão sistemática e metanálise",
            ),
            ("38 ensaios", Some(1), "38 ensaios"),
            ("Hospitalização por IC", None, ""),
        ],
        [("Coorte", None, ""), ("", None, ""), ("", None, "")],
    ];
    for (i, (article, row)) in s.articles.iter().zip(cells).enumerate() {
        let id = format!("r{i}");
        let after = i.checked_sub(1).map(|p| format!("r{p}"));
        x.push(json!({"op":"addRow","id":id,"note":article,"after":after}));
        for ((text, page, quote), col) in row.into_iter().zip(["cdes", "cn", "cdesf"]) {
            if !text.is_empty() {
                x.push(json!({"op":"setCell","row":id,"col":col,"text":text,
                              "page":page,"quote":quote}));
            }
        }
    }
    ana.matrix_apply(&matrix.id, ops(json!(x))).unwrap();

    // Phase 16: a screening with its PRISMA counts.
    let screening = ana.create_note(Some(&s.cardio), "screening").unwrap();
    ana.screening_apply(
        &screening.id,
        ops(json!([
            {"op":"setTitle","title":"Revisão: metformina em idosos"},
            {"op":"addReason","id":"x1","label":"População fora do escopo"},
            {"op":"addReason","id":"x2","label":"Desenho não elegível","after":"x1"},
        ])),
    )
    .unwrap();
    let mut ris = String::new();
    for (i, (title, author, year, abstract_)) in [
        ("Metformin and frailty in older adults", "Costa, R.", 2022, "Made-up record for the demo. We followed 412 adults over 75 for three years. Those on metformin had a slower rise in frailty score than those on other drugs."),
        ("Glycemic control after 80: a cohort", "Nakamura, H.", 2021, "Made-up record for the demo. In 1,050 people over 80, tight control did not lower deaths and doubled episodes of low blood sugar."),
        ("Metformin in pregnancy outcomes", "Lopez, M.", 2020, "Made-up record for the demo. A trial of metformin in 300 pregnant women with type 2 diabetes, with birth weight as the main outcome."),
        ("SGLT2 inhibitors versus metformin in the elderly", "Schmidt, K.", 2023, "Made-up record for the demo. A comparison of two first choices in 640 people over 70, with hospital stays for heart failure as the main outcome."),
        ("Case report: lactic acidosis", "Ahmed, S.", 2019, "Made-up record for the demo. One patient of 84 with kidney failure who kept taking metformin."),
        ("Deprescribing metformin in nursing homes", "Brown, L.", 2024, "Made-up record for the demo. In 22 nursing homes, stopping metformin in frail residents did not raise blood sugar beyond the agreed limit."),
        ("Metformin and cognitive decline", "Rossi, P.", 2023, "Made-up record for the demo. Memory tests every year in 890 adults over 65, with and without metformin."),
    ]
    .into_iter()
    .enumerate()
    {
        // Writing to a String never fails.
        let _ = write!(
            ris,
            "TY  - JOUR\nTI  - {title}\nAU  - {author}\nPY  - {year}\n\
             JO  - Demo Journal\nDO  - 10.5555/demo.{i}\n\
             AB  - {abstract_}\nER  - \n\n"
        );
    }
    ana.screening_import(&screening.id, "PubMed", &day, &ris)
        .unwrap();
    let records = ana.screening_read(&screening.id).unwrap().records;
    let mut d = Vec::new();
    for (i, r) in records.iter().enumerate() {
        let (verdict, reason) = match i {
            2 => ("exclude", "x1"),
            4 => ("exclude", "x2"),
            6 => ("maybe", ""),
            _ => ("include", ""),
        };
        d.push(json!({"op":"decide","stage":"ta","record":r.id,
                      "verdict":verdict,"reason":reason}));
        // The full texts of those let in: three in, one out.
        if verdict == "include" {
            let (verdict, reason) = if i == 3 {
                ("exclude", "x2")
            } else {
                ("include", "")
            };
            d.push(json!({"op":"decide","stage":"ft","record":r.id,
                          "verdict":verdict,"reason":reason}));
        }
    }
    ana.screening_apply(&screening.id, ops(json!(d))).unwrap();

    // Phase 17: a manuscript with three chapters and a word goal.
    let thesis = ana.create_note(Some(&s.research), "manuscript").unwrap();
    ana.manuscript_apply(
        &thesis.id,
        ops(json!([
            {"op":"setTitle","title":"Tese de doutorado"},
            {"op":"setGoal","words":40000},
        ])),
    )
    .unwrap();
    for (section, title, body) in [
        (
            "s1",
            "Introdução",
            "Modelos de linguagem pequenos cabem num notebook, mas esquecem. \
             Esta tese pergunta o que vale guardar nos pesos e o que vale buscar \
             fora, em perguntas de medicina de emergência. Na clínica, a mesma \
             pergunta muda com cada ensaio novo .cite {silva2024} e cada revisão \
             .cite {oliveira2023}; um modelo que só lembra o que viu fica para \
             trás .cite {souza2019}.",
        ),
        (
            "s2",
            "Métodos",
            "Três braços: livro fechado, recuperação de trechos e memória \
             ajustada com LoRA, avaliados nas mesmas 2.560 questões.",
        ),
        (
            "s3",
            "Resultados",
            "A recuperação venceu nas perguntas de dose; a memória, nas de \
             raciocínio em várias etapas.",
        ),
    ] {
        let chapter = ana
            .manuscript_add_chapter(&thesis.id, section, title, 1)
            .unwrap();
        ana.set_note_text(&chapter.id, &format!("# {title}\n\n{body}\n"))
            .unwrap();
    }

    // Phase 16: a passage of the trial's PDF marked and made a review card.
    let made = ana
        .add_pdf_highlight(
            &s.pdf,
            2,
            &[qn_core::HighlightRect {
                x: 0.115,
                y: 0.083,
                w: 0.5,
                h: 0.047,
            }],
            "A mortalidade cardiovascular foi menor no grupo da metformina (razão de riscos 0,82).",
        )
        .unwrap();
    ana.set_review(&s.pdf, &made.highlight.id, true).unwrap();

    // Phase 20: a guarded note, behind the second password.
    let case = ana.create_note(Some(&s.cardio), "doc").unwrap();
    ana.set_note_text(
        &case.id,
        "# Caso clínico (anonimizado)\n\nPaciente de 82 anos, ICFEp, em uso de \
         metformina. Discutir na reunião de quinta.\n",
    )
    .unwrap();
    ana.note_sensitive_set(&case.id, true).unwrap();
}

#[tokio::main]
async fn main() {
    // The first argument is just where to write the demo vault, the second
    // the day the tasks fall on; nothing here trusts either. (args()[0],
    // the program's own path, is never read.)
    // nosemgrep: rust.lang.security.args.args
    let mut args = std::env::args().skip(1);
    let out: std::path::PathBuf = args
        .next()
        .expect("usage: demo_vault <folder> [YYYY-MM-DD]")
        .into();
    let day = seed_day(args.next());
    std::fs::create_dir_all(&out).unwrap();

    // Ana: the vault the screenshots show.
    let ana = backend(out.join("ana"));
    let words = ana.create(PASSWORD).unwrap().join(" ");
    let research = ana.create_folder("Pesquisa", None).unwrap();
    let classes = ana.create_folder("Aulas", None).unwrap();
    let personal = ana.create_folder("Pessoal", None).unwrap();
    let n = ana.create_note(Some(&research.id), "doc").unwrap();
    ana.set_note_text(&n.id, RESEARCH).unwrap();
    let first_note = n.id.clone();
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
    let (cardio, articles, pdf_id) =
        phase_9(&ana, &research.id, &classes.id, &personal.id, &lesson.id);
    let ids = Seeded {
        research: research.id.clone(),
        research_note: first_note.clone(),
        lesson: lesson.id.clone(),
        cardio,
        articles,
        pdf: pdf_id,
        day,
    };
    phases_11_to_20(&ana, &ids);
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
