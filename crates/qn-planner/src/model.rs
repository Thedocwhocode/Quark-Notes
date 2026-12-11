//! A tarefa e o que acontece com ela ao longo da vida: criada pela
//! entrada rápida, concluída (ou remarcada, se repete), reaberta, posta
//! na lixeira e apagada de vez depois de 30 dias.

use serde::{Deserialize, Serialize};

use crate::date::{Date, Time};
use crate::quick::QuickTask;
use crate::reminder::Reminder;
use crate::repeat::Repeat;

/// Dias que uma tarefa fica na lixeira antes de poder ser apagada de vez.
pub const TRASH_DAYS: i64 = 30;

/// Prioridade, de P1 (a mais urgente) a P4 (sem prioridade, o padrão).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    /// Urgente.
    P1,
    /// Alta.
    P2,
    /// Média.
    P3,
    /// Sem prioridade.
    #[default]
    P4,
}

impl Priority {
    /// A prioridade de um número de 1 a 4; `None` fora disso.
    pub fn from_level(level: u32) -> Option<Priority> {
        match level {
            1 => Some(Priority::P1),
            2 => Some(Priority::P2),
            3 => Some(Priority::P3),
            4 => Some(Priority::P4),
            _ => None,
        }
    }
}

/// Uma tarefa guardada no cofre.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    /// Identificador estável (um UUID gerado por quem cria).
    pub id: String,
    /// O texto da tarefa.
    pub title: String,
    /// Projeto, com subprojetos separados por barra ("Tese/Capítulo 2").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Etiquetas, sem o `@`, na ordem em que foram dadas.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Prioridade.
    pub priority: Priority,
    /// Dia marcado.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    /// Hora marcada, dentro do dia.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Time>,
    /// Tempo estimado, em minutos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    /// Tempo já gasto (somado pelo Pomodoro), em minutos.
    pub spent_min: u32,
    /// Regra de repetição.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    /// Tarefa mãe, quando esta é uma subtarefa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Dia em que foi concluída.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_on: Option<Date>,
    /// Dia em que foi para a lixeira.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trashed_on: Option<Date>,
    /// Nota livre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Posição na lista ao arrastar (ver [`crate::rank`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<String>,
    /// Coluna do quadro do projeto em que está; sem coluna, fica na
    /// primeira.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
    /// A nota a que a tarefa está ligada (o id dela), quando há uma. Uma
    /// versão antiga que não conhece o campo o ignora ao ler e nunca o
    /// apaga, porque cada campo é gravado à parte.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Quando o aviso do sistema lembra da tarefa (ver [`Reminder`]). Como
    /// o `link`, uma versão antiga o ignora ao ler e nunca o apaga.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remind: Option<Reminder>,
}

/// O que aconteceu ao concluir uma tarefa. Vai para a tela como
/// `{"kind": "done"}` ou `{"kind": "rescheduled", "due": "2026-12-14"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "due", rename_all = "snake_case")]
pub enum Completion {
    /// Ficou concluída.
    Done,
    /// Repete: continua aberta, agora marcada para esta data.
    Rescheduled(Date),
}

impl Task {
    /// Uma tarefa nova com o que a entrada rápida entendeu.
    pub fn from_quick(id: impl Into<String>, quick: QuickTask) -> Task {
        Task {
            id: id.into(),
            title: quick.title,
            project: quick.project,
            labels: quick.labels,
            priority: quick.priority,
            due: quick.due,
            at: quick.at,
            estimate_min: quick.estimate_min,
            repeat: quick.repeat,
            ..Task::default()
        }
    }

    /// Se está aberta: nem concluída nem na lixeira.
    pub fn is_open(&self) -> bool {
        self.done_on.is_none() && self.trashed_on.is_none()
    }

    /// Se está aberta e o dia marcado já passou.
    pub fn is_overdue(&self, today: Date) -> bool {
        self.is_open() && self.due.is_some_and(|d| d < today)
    }

    /// Conclui em `today`. Uma tarefa que repete não fica concluída: ganha
    /// a próxima data da série. Quando a série acaba, conclui de verdade.
    pub fn complete(&mut self, today: Date) -> Completion {
        let next = self
            .repeat
            .as_ref()
            .and_then(|r| r.next(self.due.unwrap_or(today), today));
        match next {
            Some(date) => {
                self.due = Some(date);
                // Remarcada continua aberta, mesmo que viesse concluída.
                self.done_on = None;
                Completion::Rescheduled(date)
            }
            None => {
                self.done_on = Some(today);
                Completion::Done
            }
        }
    }

    /// Desfaz a conclusão.
    pub fn reopen(&mut self) {
        self.done_on = None;
    }

    /// Põe na lixeira em `today`.
    pub fn trash(&mut self, today: Date) {
        self.trashed_on = Some(today);
    }

    /// Tira da lixeira.
    pub fn restore(&mut self) {
        self.trashed_on = None;
    }

    /// Se já está há [`TRASH_DAYS`] dias na lixeira e pode ser apagada de vez.
    pub fn purge_due(&self, today: Date) -> bool {
        self.trashed_on
            .is_some_and(|t| t.days_until(today) >= TRASH_DAYS)
    }
}

/// Quantas subtarefas de `parent` estão concluídas, e de quantas (as da
/// lixeira não contam), para a barrinha de progresso da tarefa mãe.
pub fn progress(tasks: &[Task], parent: &str) -> (usize, usize) {
    tasks
        .iter()
        .filter(|t| t.parent.as_deref() == Some(parent) && t.trashed_on.is_none())
        .fold((0, 0), |(done, total), t| {
            (done + usize::from(t.done_on.is_some()), total + 1)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lang;
    use crate::repeat::Every;
    use crate::test_day as d;

    #[test]
    fn a_quick_entry_becomes_a_task() {
        let today = d(2026, 12, 7);
        let quick = crate::quick::parse(
            "Revisar capítulo #Tese @leitura p2 amanhã 30min",
            today,
            Lang::Pt,
        );
        let task = Task::from_quick("t1", quick);
        assert_eq!(task.id, "t1");
        assert_eq!(task.title, "Revisar capítulo");
        assert_eq!(task.project.as_deref(), Some("Tese"));
        assert_eq!(task.labels, vec!["leitura".to_owned()]);
        assert_eq!(task.priority, Priority::P2);
        assert_eq!(task.due, Some(d(2026, 12, 8)));
        assert_eq!(task.estimate_min, Some(30));
        assert!(task.is_open());
    }

    #[test]
    fn completing_a_plain_task_and_reopening_it() {
        let today = d(2026, 12, 7);
        let mut task = Task {
            due: Some(d(2026, 12, 5)),
            ..Task::default()
        };
        assert!(task.is_overdue(today));
        assert_eq!(task.complete(today), Completion::Done);
        assert_eq!(task.done_on, Some(today));
        assert!(!task.is_open() && !task.is_overdue(today));
        task.reopen();
        assert!(task.is_open());
    }

    #[test]
    fn completing_a_repeating_task_moves_it_until_the_series_ends() {
        let mut rule = Repeat::new(Every::Days { n: 7 });
        rule.until = Some(d(2026, 12, 20));
        let mut task = Task {
            due: Some(d(2026, 12, 7)),
            repeat: Some(rule),
            ..Task::default()
        };
        assert_eq!(
            task.complete(d(2026, 12, 7)),
            Completion::Rescheduled(d(2026, 12, 14))
        );
        assert!(task.is_open());
        assert_eq!(task.complete(d(2026, 12, 14)), Completion::Done);
        // Uma série concluída por engano e concluída de novo volta aberta.
        let mut stale = Task {
            due: Some(d(2026, 12, 7)),
            done_on: Some(d(2026, 12, 7)),
            repeat: Some(Repeat::new(Every::Days { n: 1 })),
            ..Task::default()
        };
        assert_eq!(
            stale.complete(d(2026, 12, 7)),
            Completion::Rescheduled(d(2026, 12, 8))
        );
        assert!(stale.is_open());
        // Uma regra sem data marcada conta a partir de hoje.
        let mut loose = Task {
            repeat: Some(Repeat::new(Every::Days { n: 1 })),
            ..Task::default()
        };
        assert_eq!(
            loose.complete(d(2026, 12, 7)),
            Completion::Rescheduled(d(2026, 12, 8))
        );
    }

    #[test]
    fn the_trash_keeps_a_task_for_thirty_days() {
        let mut task = Task::default();
        task.trash(d(2026, 12, 1));
        assert!(!task.is_open());
        assert!(!task.purge_due(d(2026, 12, 30)));
        assert!(task.purge_due(d(2026, 12, 31)));
        task.restore();
        assert!(task.is_open() && !task.purge_due(d(2027, 6, 1)));
    }

    #[test]
    fn subtask_progress_ignores_the_trash() {
        let child = |done: bool, trashed: bool| Task {
            parent: Some("mae".to_owned()),
            done_on: done.then(|| d(2026, 12, 7)),
            trashed_on: trashed.then(|| d(2026, 12, 7)),
            ..Task::default()
        };
        let tasks = vec![
            child(true, false),
            child(false, false),
            child(true, true),
            Task::default(),
        ];
        assert_eq!(progress(&tasks, "mae"), (1, 2));
        assert_eq!(progress(&tasks, "outra"), (0, 0));
    }

    #[test]
    fn priorities_and_storage() {
        assert_eq!(Priority::from_level(1), Some(Priority::P1));
        assert_eq!(Priority::from_level(4), Some(Priority::P4));
        assert_eq!(Priority::from_level(5), None);
        assert!(Priority::P1 < Priority::P4);
        let task = Task {
            id: "a".to_owned(),
            title: "Ler".to_owned(),
            due: Some(d(2026, 12, 7)),
            ..Task::default()
        };
        let json = serde_json::to_string(&task).unwrap();
        assert_eq!(
            json,
            r#"{"id":"a","title":"Ler","priority":"p4","due":"2026-12-07","spent_min":0}"#
        );
        assert_eq!(serde_json::from_str::<Task>(&json).unwrap(), task);
        // Um campo novo que esta versão não conhece não estraga a leitura.
        let newer: Task = serde_json::from_str(r#"{"id":"b","color":"red"}"#).unwrap();
        assert_eq!(newer.id, "b");
    }
}
