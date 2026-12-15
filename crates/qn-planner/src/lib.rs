//! Núcleo do planejador do Quark Notes (fase 13, entrega 1).
//!
//! Tudo aqui é puro: sem rede, sem relógio do sistema e sem disco. Quem
//! chama passa a data de hoje, e o resultado depende só da entrada. É o
//! que deixa as abas Hoje, Tarefas e Pomodoro (as próximas entregas)
//! testáveis sem truque.
//!
//! Sala limpa: as funções vêm da descrição em palavras nossas em
//! `docs/PLANEJADOR.md`, nunca de código de outro gerenciador de tarefas.
//!
//! - [`checklist`]: as caixas `- [ ]` de uma nota, para virarem tarefas.
//! - [`date`]: datas e horas do calendário, sem biblioteca externa.
//! - [`model`]: tarefa, prioridade e o que acontece ao concluir.
//! - [`repeat`]: regras de repetição e a próxima data de cada uma.
//! - [`filter`]: filtros de uma linha (`@trabalho & até amanhã & p1`).
//! - [`quick`]: a entrada rápida em linguagem natural, em quatro idiomas.
//! - [`rank`]: a posição de cada tarefa ao arrastar; normalmente só a
//!   arrastada muda, e a lista é redistribuída quando o vão se esgota.
//! - [`pomodoro`]: o relógio do Pomodoro, que guarda instantes e não
//!   segundos contados, e o registro de cada foco.
//! - [`reminder`]: o lembrete de uma tarefa e o instante em que toca.

pub mod checklist;
pub mod date;
pub mod filter;
pub mod model;
pub mod pomodoro;
pub mod quick;
pub mod rank;
pub mod reminder;
pub mod repeat;
mod words;

pub use date::{Date, Time, Weekday};
pub use filter::{Filter, FilterError};
pub use model::{Completion, Priority, Task};
pub use pomodoro::{Clock, FocusRecord, Phase, PomodoroError};
pub use quick::{Issue, QuickTask};
pub use reminder::Reminder;
pub use repeat::{Every, Repeat};
pub use words::plain;

/// Idioma de quem escreve. Decide só duas coisas: a ordem do dia e do mês
/// numa data com barras (31/12 em português, espanhol e chinês; 12/31 em
/// inglês) e o idioma em que uma regra de repetição é descrita. As
/// palavras dos quatro idiomas são entendidas sempre, como alguém que
/// mistura "amanhã" e "p1" na mesma frase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Português (padrão do app).
    #[default]
    Pt,
    /// Inglês.
    En,
    /// Espanhol.
    Es,
    /// Chinês simplificado.
    Zh,
}

impl Lang {
    /// Lê a etiqueta de idioma do app ("pt-BR", "en", "es", "zh-CN");
    /// qualquer outra cai no português.
    pub fn from_tag(tag: &str) -> Lang {
        match tag
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "en" => Lang::En,
            "es" => Lang::Es,
            "zh" => Lang::Zh,
            _ => Lang::Pt,
        }
    }
}

/// Atalho dos testes para escrever uma data: `test_day(2026, 12, 7)`.
#[cfg(test)]
pub(crate) fn test_day(y: i32, m: u32, day: u32) -> Date {
    Date::from_ymd(y, m, day).expect("a real day")
}

#[cfg(test)]
mod tests {
    use super::Lang;

    #[test]
    fn language_tags_map_to_the_four_languages() {
        for (tag, lang) in [
            ("pt-BR", Lang::Pt),
            ("en", Lang::En),
            ("en_US", Lang::En),
            ("es", Lang::Es),
            ("zh-CN", Lang::Zh),
            ("fr", Lang::Pt),
            ("", Lang::Pt),
        ] {
            assert_eq!(Lang::from_tag(tag), lang, "{tag}");
        }
    }
}
