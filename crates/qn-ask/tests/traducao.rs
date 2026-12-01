//! "Traduzir nota" with the real model: a note with every kind of
//! formatting goes through the real llama-server, and what must not change
//! comes back as it went.
//!
//! Runs only with `QN_AVALIACAO=1`, `QN_LLAMA_SERVER` and `QN_ASK_MODEL`
//! (CI runs it with Qwen3 1.7B, the smallest model the app offers).

#![cfg(feature = "llm")]

use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use qn_ask::sidecar::{LlamaServer, ServerConfig};
use qn_ask::translate::{Target, translate};
use qn_ask::{Llm, Result, RigLlm, hardware};

/// The real model, with every call written down, so a failure shows what
/// was sent and what came back, not only which lines stayed.
struct Traced<'a> {
    llm: &'a dyn Llm,
    calls: Mutex<Vec<String>>,
}

impl Llm for Traced<'_> {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> Result<()> {
        let mut reply = String::new();
        let out = self.llm.complete(
            system,
            user,
            &mut |piece| {
                reply.push_str(piece);
                sink(piece)
            },
            keep_going,
        );
        let insisted = if system.contains("unchanged last time") {
            " (de novo)"
        } else {
            ""
        };
        self.calls.lock().unwrap().push(format!(
            "-- enviado{insisted}:\n{user}\n-- resposta:\n{reply:?}"
        ));
        out
    }
}

const NOTE: &str = "# Pressão arterial\n\
\n\
A pressão é medida em mmHg e a fórmula da média é $PAM = PAD + (PAS - PAD)/3$.\n\
\n\
- Medir com o paciente sentado e em repouso.\n\
- [ ] Revisar o [guia da sociedade](https://example.com/guia) antes da prova.\n\
1. Repetir a medida depois de cinco minutos.\n\
> Valores altos em consultório nem sempre indicam hipertensão.\n\
\n\
$$\n\
PAM = \\frac{PAS + 2 \\cdot PAD}{3}\n\
$$\n\
\n\
```python\n\
print(\"pressão\")\n\
```\n\
\n\
| Medida | Valor |\n\
| --- | --- |\n\
| Sistólica | 120 |\n\
\n\
Use `mmHg` sempre e veja .text {nota} size:{small} no fim.";

/// What must come back exactly as it went.
const KEPT: [&str; 9] = [
    "$PAM = PAD + (PAS - PAD)/3$",
    "](https://example.com/guia)",
    "PAM = \\frac{PAS + 2 \\cdot PAD}{3}",
    "```python",
    "print(\"pressão\")",
    "| --- | --- |",
    "`mmHg`",
    ".text {nota} size:{small}",
    "| 120 |",
];

/// The marks that start each line, in order.
const MARKS: [&str; 6] = ["# ", "- ", "- [ ] ", "1. ", "> ", "$$"];

#[test]
fn a_note_keeps_its_formatting_through_the_real_model() {
    if std::env::var("QN_AVALIACAO").as_deref() != Ok("1") {
        eprintln!("QN_AVALIACAO=1 ausente: tradução real pulada");
        return;
    }
    let exe = PathBuf::from(std::env::var_os("QN_LLAMA_SERVER").expect("QN_LLAMA_SERVER"));
    let model = PathBuf::from(std::env::var_os("QN_ASK_MODEL").expect("QN_ASK_MODEL"));
    let machine = hardware::measure();
    let cfg = ServerConfig::new(exe, model, hardware::threads(&machine));
    let server = LlamaServer::start(&cfg, || true).expect("servidor");
    let llm = RigLlm::connect(server.socket(), server.token(), server.peer_check()).unwrap();


    // EXPERIMENTO TEMPORÁRIO: que pedido faz o modelo pequeno traduzir para o chinês.
    {
        let group = "Pressão arterial\nA pressão é medida em mmHg e a fórmula da média é ⟦1⟧.\nMedir com o paciente sentado e em repouso.\nRevisar o ⟦2⟧guia da sociedade⟦3⟧ antes da prova.\nRepetir a medida depois de cinco minutos.\nValores altos em consultório nem sempre indicam hipertensão.\n⟦4⟧ Medida ⟦5⟧ Valor ⟦6⟧\n⟦7⟧ Sistólica ⟦8⟧ 120 ⟦9⟧\nUse ⟦10⟧ sempre e veja ⟦11⟧ no fim.";
        let zh_sys = "你是翻译。把用户的消息翻译成简体中文。\n规则：\n1. 只回复译文：不要解释、评论、引号或代码块。\n2. 行数必须完全相同。回复的第 n 行是消息第 n 行的译文。\n3. 像 ⟦1⟧ 这样的标记代表不能翻译的部分。每个标记原样保留一次，放在译文中合适的位置。\n4. 每一行都要翻译，包括标题和短行。名字和数字保持不变。";
        for text in [group, "Pressão arterial"] {
            for (name, sys, user) in [
                ("A atual", qn_ask::translate::system(Target::ZhCn), text.to_owned()),
                ("B pedido no usuário", qn_ask::translate::system(Target::ZhCn), format!("Translate into Simplified Chinese:\n\n{text}")),
                ("C pedido em chinês no usuário", qn_ask::translate::system(Target::ZhCn), format!("翻译成简体中文：\n\n{text}")),
                ("D sistema em chinês", zh_sys.to_owned(), text.to_owned()),
                ("E sistema em chinês + pedido", zh_sys.to_owned(), format!("翻译成简体中文：\n\n{text}")),
                ("F es atual", qn_ask::translate::system(Target::Es), text.to_owned()),
            ] {
                let mut reply = String::new();
                let t = Instant::now();
                llm.complete(&sys, &user, &mut |p| { reply.push_str(p); ControlFlow::Continue(()) }, &|| true).unwrap();
                eprintln!("## {name} ({:.1} s):\n{reply:?}\n", t.elapsed().as_secs_f64());
            }
        }
    }
    for target in [Target::En, Target::ZhCn] {
        let started = Instant::now();
        let traced = Traced {
            llm: &llm,
            calls: Mutex::new(Vec::new()),
        };
        let out = translate(&traced, NOTE, target, &mut |_, _| {}, &|| true).expect("tradução");
        let calls = traced.calls.into_inner().unwrap();
        eprintln!("== {}: {} chamadas feitas", target.code(), calls.len());
        for call in &calls {
            eprintln!("{call}");
        }
        eprintln!(
            "== {} em {:.1} s, {} chamadas, {} de {} linhas mantidas\n{}\n",
            target.code(),
            started.elapsed().as_secs_f64(),
            out.pieces,
            out.kept,
            out.lines,
            out.text
        );
        assert_eq!(out.text.lines().count(), NOTE.lines().count(), "same lines");
        for part in KEPT {
            assert!(out.text.contains(part), "{part} changed:\n{}", out.text);
        }
        for (before, after) in NOTE.lines().zip(out.text.lines()) {
            for mark in MARKS {
                if before.starts_with(mark) {
                    assert!(after.starts_with(mark), "{before:?} became {after:?}");
                }
            }
        }
        assert!(
            out.kept * 2 <= out.lines,
            "more than half the lines stayed untranslated:\n{}",
            out.text
        );
        assert_ne!(
            out.text.lines().next(),
            NOTE.lines().next(),
            "the title was translated"
        );
        // And into the language asked for, not just changed.
        match target {
            Target::En => {
                let lower = out.text.to_lowercase();
                let words = [
                    "pressure", "blood", "measure", "patient", "minutes", "values",
                ];
                let found: Vec<&str> = words.into_iter().filter(|w| lower.contains(w)).collect();
                assert!(
                    found.len() >= 2,
                    "too little English ({found:?}):\n{}",
                    out.text
                );
            }
            Target::ZhCn => {
                let cjk = out
                    .text
                    .chars()
                    .filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c))
                    .count();
                assert!(cjk >= 10, "only {cjk} Chinese characters:\n{}", out.text);
            }
            _ => {}
        }
    }
}
