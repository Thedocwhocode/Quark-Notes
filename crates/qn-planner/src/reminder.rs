//! O lembrete de uma tarefa (fase 13, entrega 3b; `docs/PLANEJADOR.md`,
//! seção 12): quando o aviso do sistema deve tocar, contado a partir do
//! dia e da hora da tarefa.
//!
//! Analogia: o despertador não guarda a hora do compromisso, guarda "toque
//! 15 minutos antes". Se o compromisso muda de dia (uma tarefa que repete
//! ganha a próxima data), o despertador vai junto, sem ninguém regular de
//! novo.
//!
//! Tudo aqui é puro: o instante sai do dia, da hora e do fuso que quem
//! chama passa; nenhum relógio é lido.

use serde::{Deserialize, Serialize};

use crate::date::{Date, Time};

/// O máximo de minutos antes da hora: uma semana.
pub const MAX_BEFORE_MIN: u32 = 7 * 24 * 60;
/// O máximo de dias antes do dia marcado, no lembrete de hora fixa.
pub const MAX_DAYS_BEFORE: u32 = 30;

/// Quando o aviso de uma tarefa toca. Fica guardado como
/// `{"before": 15}` (15 minutos antes da hora) ou
/// `{"at": "09:00", "days": 1}` (às 9h da véspera).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Raw", into = "Raw")]
pub enum Reminder {
    /// Minutos antes da hora da tarefa (0 é na hora). Só toca numa tarefa
    /// que tem hora: sem hora não há de onde contar.
    Before(u32),
    /// Numa hora fixa, tantos dias antes do dia marcado (0 é no próprio
    /// dia). Serve à tarefa com hora e à sem hora.
    At(Time, u32),
}

/// A forma guardada, campo a campo, para recusar o que não fecha (os dois
/// jeitos ao mesmo tempo, nenhum, ou um número fora da faixa) em vez de
/// adivinhar.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    days: Option<u32>,
}

/// Por que um lembrete guardado não foi aceito.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a reminder is minutes before the task's time, or a time some days before its day")]
pub struct BadReminder;

impl TryFrom<Raw> for Reminder {
    type Error = BadReminder;

    /// Aceita só um dos dois jeitos, com os números dentro da faixa.
    fn try_from(raw: Raw) -> Result<Reminder, BadReminder> {
        let reminder = match raw {
            Raw {
                before: Some(min),
                at: None,
                days: None,
            } => Reminder::Before(min),
            Raw {
                before: None,
                at: Some(at),
                days,
            } => Reminder::At(at, days.unwrap_or(0)),
            _ => return Err(BadReminder),
        };
        reminder.is_valid().then_some(reminder).ok_or(BadReminder)
    }
}

impl From<Reminder> for Raw {
    /// O dia 0 não é escrito: `{"at": "09:00"}` é no próprio dia.
    fn from(r: Reminder) -> Raw {
        match r {
            Reminder::Before(min) => Raw {
                before: Some(min),
                at: None,
                days: None,
            },
            Reminder::At(at, days) => Raw {
                before: None,
                at: Some(at),
                days: (days > 0).then_some(days),
            },
        }
    }
}

impl Reminder {
    /// Se os números estão dentro da faixa.
    pub fn is_valid(self) -> bool {
        match self {
            Reminder::Before(min) => min <= MAX_BEFORE_MIN,
            Reminder::At(_, days) => days <= MAX_DAYS_BEFORE,
        }
    }

    /// O instante local em que toca, como dia e minuto do dia (0 a 1439),
    /// para uma tarefa marcada no dia `due`, na hora `at` quando tem uma.
    /// `None` quando não há de onde contar: "antes da hora" numa tarefa
    /// sem hora, ou um instante fora do calendário aceito.
    pub fn moment(self, due: Date, at: Option<Time>) -> Option<(Date, u32)> {
        let (day, minute) = match self {
            Reminder::Before(min) => {
                let (h, m) = at?.hm();
                let start = i64::from(h * 60 + m);
                let total = start - i64::from(min);
                (
                    due.checked_add_days(total.div_euclid(1440))?,
                    total.rem_euclid(1440),
                )
            }
            Reminder::At(time, days) => {
                let (h, m) = time.hm();
                (
                    due.checked_add_days(-i64::from(days))?,
                    i64::from(h * 60 + m),
                )
            }
        };
        Some((day, minute as u32))
    }
}

/// O instante em milissegundos desde 1970 (UTC) do minuto `minute` do dia
/// local `day`, no fuso `offset_min` (minutos a leste de UTC; Brasília é
/// -180). O fuso é o de agora: perto de uma troca de horário de verão, um
/// lembrete do outro lado da troca pode tocar uma hora antes ou depois.
pub fn utc_ms(day: Date, minute: u32, offset_min: i32) -> i64 {
    let epoch = Date::from_ymd(1970, 1, 1).expect("a real day");
    let offset = i64::from(offset_min.clamp(-14 * 60, 14 * 60));
    (epoch.days_until(day) * 1440 + i64::from(minute) - offset) * 60_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_day as d;

    fn t(h: u32, m: u32) -> Time {
        Time::from_hm(h, m).expect("a valid time")
    }

    #[test]
    fn the_two_forms_round_trip_and_mixed_or_out_of_range_ones_are_refused() {
        for (json, r) in [
            (r#"{"before":15}"#, Reminder::Before(15)),
            (r#"{"before":0}"#, Reminder::Before(0)),
            (r#"{"at":"09:00"}"#, Reminder::At(t(9, 0), 0)),
            (r#"{"at":"18:30","days":1}"#, Reminder::At(t(18, 30), 1)),
        ] {
            assert_eq!(serde_json::from_str::<Reminder>(json).unwrap(), r, "{json}");
            assert_eq!(serde_json::to_string(&r).unwrap(), json);
        }
        // Dia 0 escrito por extenso também lê.
        assert_eq!(
            serde_json::from_str::<Reminder>(r#"{"at":"09:00","days":0}"#).unwrap(),
            Reminder::At(t(9, 0), 0)
        );
        for bad in [
            "{}",
            r#"{"before":5,"at":"09:00"}"#,
            r#"{"before":5,"days":1}"#,
            r#"{"before":10081}"#,
            r#"{"at":"09:00","days":31}"#,
            r#"{"at":"24:00"}"#,
            r#"{"at":"09:00","extra":1}"#,
            r#"{"before":-1}"#,
            "15",
        ] {
            assert!(serde_json::from_str::<Reminder>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn minutes_before_count_back_from_the_time_even_across_days() {
        let due = d(2026, 12, 11);
        assert_eq!(
            Reminder::Before(15).moment(due, Some(t(15, 0))),
            Some((due, 14 * 60 + 45))
        );
        assert_eq!(
            Reminder::Before(0).moment(due, Some(t(15, 0))),
            Some((due, 15 * 60))
        );
        // 30 minutos antes das 00:10 é 23:40 da véspera.
        assert_eq!(
            Reminder::Before(30).moment(due, Some(t(0, 10))),
            Some((d(2026, 12, 10), 23 * 60 + 40))
        );
        // Uma semana antes.
        assert_eq!(
            Reminder::Before(MAX_BEFORE_MIN).moment(due, Some(t(8, 0))),
            Some((d(2026, 12, 4), 8 * 60))
        );
        // Sem hora não há de onde contar.
        assert_eq!(Reminder::Before(15).moment(due, None), None);
    }

    #[test]
    fn a_fixed_time_falls_some_days_before_with_or_without_a_task_time() {
        let due = d(2027, 3, 1);
        assert_eq!(
            Reminder::At(t(9, 0), 0).moment(due, None),
            Some((due, 9 * 60))
        );
        // A véspera de 1º de março é 28 de fevereiro.
        assert_eq!(
            Reminder::At(t(18, 0), 1).moment(due, Some(t(10, 0))),
            Some((d(2027, 2, 28), 18 * 60))
        );
    }

    #[test]
    fn moments_off_the_calendar_are_none() {
        let first = d(1, 1, 1);
        assert_eq!(Reminder::Before(60).moment(first, Some(t(0, 30))), None);
        assert_eq!(Reminder::At(t(9, 0), 1).moment(first, None), None);
    }

    #[test]
    fn a_local_moment_becomes_its_utc_instant() {
        // 2026-12-11 09:00 em Brasília (-03:00) é 12:00 UTC.
        let day = d(2026, 12, 11);
        let ms = utc_ms(day, 9 * 60, -180);
        assert_eq!(Date::local(ms, -180), day);
        assert_eq!(ms % 86_400_000, 12 * 3_600_000);
        assert_eq!(utc_ms(d(1970, 1, 1), 0, 0), 0);
        // Um fuso absurdo é trazido para ±14 h, como em Date::local.
        assert_eq!(utc_ms(day, 0, 10_000), utc_ms(day, 0, 14 * 60));
    }
}
