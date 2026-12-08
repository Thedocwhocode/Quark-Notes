//! Datas e horas do calendário civil, sem fuso e sem biblioteca externa.
//!
//! Uma tarefa "para quarta" é para a quarta de quem a escreveu, onde quer
//! que ela esteja: por isso aqui não há fuso. A data é guardada como o
//! número de dias desde 1º de janeiro de 1970, o que torna somar dias e
//! comparar datas uma conta de inteiros. As conversões entre esse número
//! e ano, mês e dia seguem o algoritmo público de Howard Hinnant
//! ("chrono-compatible low-level date algorithms").

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Primeiro dia aceito (0001-01-01), em dias desde 1970-01-01.
const MIN_DAYS: i32 = -719_162;
/// Último dia aceito (9999-12-31), em dias desde 1970-01-01.
const MAX_DAYS: i32 = 2_932_896;

/// Um dia do calendário, entre 0001-01-01 e 9999-12-31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date {
    days: i32,
}

/// Dia da semana, de segunda (0) a domingo (6), como no calendário ISO.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    /// Segunda-feira.
    Mon,
    /// Terça-feira.
    Tue,
    /// Quarta-feira.
    Wed,
    /// Quinta-feira.
    Thu,
    /// Sexta-feira.
    Fri,
    /// Sábado.
    Sat,
    /// Domingo.
    Sun,
}

/// Os sete dias na ordem do calendário ISO, para converter de índice.
const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

impl Weekday {
    /// Posição do dia na semana: segunda é 0, domingo é 6.
    pub fn index(self) -> u32 {
        self as u32
    }

    /// O dia da semana de uma posição (o resto por 7, então 7 é segunda).
    pub fn from_index(i: u32) -> Weekday {
        WEEK[(i % 7) as usize]
    }

    /// Se é dia útil (segunda a sexta).
    pub fn is_workday(self) -> bool {
        self.index() < 5
    }
}

/// Se o ano tem 29 de fevereiro.
fn is_leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Quantos dias tem o mês `m` (1 a 12) do ano `y`.
pub(crate) fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Dias desde 1970-01-01 de uma data já validada (Hinnant, days_from_civil).
fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12; // março é 0, fevereiro é 11
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i32;
    era * 146_097 + doe - 719_468
}

/// Ano, mês e dia de um número de dias desde 1970-01-01 (Hinnant,
/// civil_from_days).
fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i32::from(m <= 2);
    (y, m, d)
}

impl Date {
    /// A data de ano, mês e dia; `None` quando o dia não existe (31/02) ou
    /// o ano sai de 1 a 9999.
    pub fn from_ymd(y: i32, m: u32, d: u32) -> Option<Date> {
        let valid = (1..=9999).contains(&y)
            && (1..=12).contains(&m)
            && (1..=days_in_month(y, m)).contains(&d);
        valid.then(|| Date {
            days: days_from_civil(y, m, d),
        })
    }

    /// Ano, mês e dia desta data.
    pub fn ymd(self) -> (i32, u32, u32) {
        civil_from_days(self.days)
    }

    /// Dia do mês (1 a 31).
    pub fn day(self) -> u32 {
        self.ymd().2
    }

    /// A data `n` dias depois (ou antes, com `n` negativo), parando no
    /// primeiro e no último dia aceitos em vez de estourar.
    pub fn add_days(self, n: i64) -> Date {
        let days = i64::from(self.days)
            .saturating_add(n)
            .clamp(i64::from(MIN_DAYS), i64::from(MAX_DAYS));
        Date { days: days as i32 }
    }

    /// A data `n` dias depois, ou `None` se ela sai do calendário aceito:
    /// para quem precisa saber que bateu na parede, e não parar nela.
    pub(crate) fn checked_add_days(self, n: i64) -> Option<Date> {
        let days = i64::from(self.days).checked_add(n)?;
        (i64::from(MIN_DAYS)..=i64::from(MAX_DAYS))
            .contains(&days)
            .then_some(Date { days: days as i32 })
    }

    /// Quantos dias faltam desta data até `other` (negativo se já passou).
    pub fn days_until(self, other: Date) -> i64 {
        i64::from(other.days) - i64::from(self.days)
    }

    /// O dia da semana desta data (1970-01-01 foi uma quinta).
    pub fn weekday(self) -> Weekday {
        Weekday::from_index((self.days + 3).rem_euclid(7) as u32)
    }

    /// A segunda-feira da semana desta data.
    pub fn monday(self) -> Date {
        self.add_days(-i64::from(self.weekday().index()))
    }

    /// O dia `day` do mês que fica `months` meses depois deste; num mês
    /// mais curto, o último dia dele (dia 31 em fevereiro vira 28 ou 29).
    pub fn add_months(self, months: u32, day: u32) -> Date {
        self.checked_add_months(months, day)
            .unwrap_or(Date { days: MAX_DAYS })
    }

    /// O dia local de um instante: `ms` em milissegundos desde 1970 (UTC)
    /// e `offset_min` em minutos a leste de UTC (Brasília é -180). Um fuso
    /// fora de ±14 h é trazido para dentro, e um instante fora do
    /// calendário aceito para no primeiro ou no último dia.
    pub fn local(ms: i64, offset_min: i32) -> Date {
        let offset = i64::from(offset_min.clamp(-14 * 60, 14 * 60)) * 60_000;
        let day = ms.saturating_add(offset).div_euclid(86_400_000);
        Date { days: 0 }.add_days(day)
    }

    /// Como [`Date::add_months`], mas `None` quando o mês cai depois de
    /// dezembro de 9999, em vez de parar no último dia.
    pub(crate) fn checked_add_months(self, months: u32, day: u32) -> Option<Date> {
        let (y, m, _) = self.ymd();
        let total = i64::from(y) * 12 + i64::from(m - 1) + i64::from(months);
        if total > 9999 * 12 + 11 {
            return None;
        }
        let year = total.div_euclid(12) as i32;
        let month = (total.rem_euclid(12) + 1) as u32;
        let day = day.clamp(1, days_in_month(year, month));
        Date::from_ymd(year, month, day)
    }
}

impl fmt::Display for Date {
    /// Escreve no formato ISO, `AAAA-MM-DD`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

/// O texto não é uma data `AAAA-MM-DD` que existe.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a valid YYYY-MM-DD date or HH:MM time: {0}")]
pub struct BadDate(String);

/// Se `part` tem exatamente `len` algarismos ASCII: a leitura de inteiros
/// do Rust aceitaria "+1", que não é ISO e não volta igual ao ser escrito.
fn digits(part: &str, len: usize) -> bool {
    part.len() == len && part.bytes().all(|b| b.is_ascii_digit())
}

impl FromStr for Date {
    type Err = BadDate;

    /// Lê `AAAA-MM-DD`, só esse formato (o das tarefas guardadas).
    fn from_str(s: &str) -> Result<Date, BadDate> {
        let bad = || BadDate(s.to_owned());
        let mut parts = s.split('-');
        let (Some(y), Some(m), Some(d), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        if !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
            return Err(bad());
        }
        let (y, m, d) = (
            y.parse().map_err(|_| bad())?,
            m.parse().map_err(|_| bad())?,
            d.parse().map_err(|_| bad())?,
        );
        Date::from_ymd(y, m, d).ok_or_else(bad)
    }
}

impl TryFrom<String> for Date {
    type Error = BadDate;

    /// Para o serde: a data guardada como texto ISO.
    fn try_from(s: String) -> Result<Date, BadDate> {
        s.parse()
    }
}

impl From<Date> for String {
    /// Para o serde: a data vira texto ISO.
    fn from(d: Date) -> String {
        d.to_string()
    }
}

/// Uma hora do dia, de 00:00 a 23:59, sem segundos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Time {
    minutes: u16,
}

impl Time {
    /// A hora `h:m`; `None` fora de 0–23 e 0–59.
    pub fn from_hm(h: u32, m: u32) -> Option<Time> {
        (h < 24 && m < 60).then(|| Time {
            minutes: (h * 60 + m) as u16,
        })
    }

    /// Hora (0 a 23) e minuto (0 a 59).
    pub fn hm(self) -> (u32, u32) {
        (u32::from(self.minutes) / 60, u32::from(self.minutes) % 60)
    }
}

impl fmt::Display for Time {
    /// Escreve `HH:MM`, com 24 horas.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (h, m) = self.hm();
        write!(f, "{h:02}:{m:02}")
    }
}

impl FromStr for Time {
    type Err = BadDate;

    /// Lê `HH:MM`, com 24 horas.
    fn from_str(s: &str) -> Result<Time, BadDate> {
        let bad = || BadDate(s.to_owned());
        let (h, m) = s.split_once(':').ok_or_else(bad)?;
        if !digits(h, 2) || !digits(m, 2) {
            return Err(bad());
        }
        Time::from_hm(h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?).ok_or_else(bad)
    }
}

impl TryFrom<String> for Time {
    type Error = BadDate;

    /// Para o serde: a hora guardada como `HH:MM`.
    fn try_from(s: String) -> Result<Time, BadDate> {
        s.parse()
    }
}

impl From<Time> for String {
    /// Para o serde: a hora vira `HH:MM`.
    fn from(t: Time) -> String {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_day as d;
    use proptest::prelude::*;

    #[test]
    fn a_moment_falls_on_its_local_day() {
        // 2026-12-08 02:30 UTC ainda é dia 7 em Brasília (-03:00).
        let ms = 1_796_697_000_000;
        assert_eq!(Date::local(ms, 0), d(2026, 12, 8));
        assert_eq!(Date::local(ms, -180), d(2026, 12, 7));
        assert_eq!(Date::local(ms, 9 * 60), d(2026, 12, 8));
        // Antes de 1970 também, e um fuso absurdo é trazido para ±14 h.
        assert_eq!(Date::local(-1, 0), d(1969, 12, 31));
        assert_eq!(Date::local(ms, i32::MIN), Date::local(ms, -14 * 60));
        assert_eq!(Date::local(i64::MAX, 0), d(9999, 12, 31));
    }

    #[test]
    fn known_dates_and_weekdays() {
        assert_eq!(d(1970, 1, 1).days, 0);
        assert_eq!(d(1970, 1, 1).weekday(), Weekday::Thu);
        assert_eq!(d(2026, 12, 7).weekday(), Weekday::Mon);
        assert_eq!(d(2000, 2, 29).weekday(), Weekday::Tue);
        assert_eq!(d(2026, 12, 9).monday(), d(2026, 12, 7));
        assert_eq!(d(2026, 12, 7).days_until(d(2027, 1, 1)), 25);
        assert_eq!(d(2026, 12, 7).day(), 7);
    }

    #[test]
    fn days_that_do_not_exist_are_refused() {
        assert!(Date::from_ymd(2026, 2, 29).is_none());
        assert!(Date::from_ymd(2028, 2, 29).is_some());
        assert!(Date::from_ymd(1900, 2, 29).is_none());
        assert!(Date::from_ymd(2000, 2, 29).is_some());
        assert!(Date::from_ymd(2026, 4, 31).is_none());
        assert!(Date::from_ymd(2026, 13, 1).is_none());
        assert!(Date::from_ymd(0, 1, 1).is_none());
        assert!(Date::from_ymd(10_000, 1, 1).is_none());
    }

    #[test]
    fn months_keep_the_day_or_take_the_last_one() {
        assert_eq!(d(2026, 1, 31).add_months(1, 31), d(2026, 2, 28));
        assert_eq!(d(2026, 2, 28).add_months(1, 31), d(2026, 3, 31));
        assert_eq!(d(2026, 11, 15).add_months(3, 15), d(2027, 2, 15));
        assert_eq!(d(2027, 2, 15).add_months(12, 29), d(2028, 2, 29));
    }

    #[test]
    fn adding_days_stops_at_the_edges() {
        assert_eq!(d(9999, 12, 30).add_days(10), d(9999, 12, 31));
        assert_eq!(d(1, 1, 2).add_days(-10), d(1, 1, 1));
        assert_eq!(d(9999, 12, 1).add_months(5, 1), d(9999, 12, 31));
        // Números enormes não estouram antes de parar na borda.
        assert_eq!(d(1970, 1, 2).add_days(i64::MAX), d(9999, 12, 31));
        assert_eq!(d(1970, 1, 2).add_days(i64::MIN), d(1, 1, 1));
        assert_eq!(d(9999, 12, 30).checked_add_days(1), Some(d(9999, 12, 31)));
        assert_eq!(d(9999, 12, 30).checked_add_days(2), None);
        assert_eq!(
            d(9999, 11, 30).checked_add_months(1, 31),
            Some(d(9999, 12, 31))
        );
        assert_eq!(d(9999, 12, 1).checked_add_months(1, 1), None);
    }

    #[test]
    fn text_forms_round_trip_and_reject_junk() {
        assert_eq!("2026-12-07".parse::<Date>().unwrap(), d(2026, 12, 7));
        assert_eq!(d(2026, 3, 4).to_string(), "2026-03-04");
        for junk in [
            "2026-2-07",
            "2026-02-30",
            "26-12-07",
            "2026-12-07-1",
            "abcd-ef-gh",
            "+001-01-01",
            "2026-+1-01",
            "2026-01-+1",
            "",
        ] {
            assert!(junk.parse::<Date>().is_err(), "{junk}");
        }
        assert_eq!(
            "09:05".parse::<Time>().unwrap(),
            Time::from_hm(9, 5).unwrap()
        );
        assert_eq!(Time::from_hm(23, 59).unwrap().to_string(), "23:59");
        for junk in ["24:00", "9:05", "12:60", "1200", "+9:05", "09:+5", ""] {
            assert!(junk.parse::<Time>().is_err(), "{junk}");
        }
        let json =
            serde_json::to_string(&(d(2026, 12, 7), Time::from_hm(15, 30).unwrap())).unwrap();
        assert_eq!(json, r#"["2026-12-07","15:30"]"#);
        let back: (Date, Time) = serde_json::from_str(&json).unwrap();
        assert_eq!(back.0, d(2026, 12, 7));
        assert!(serde_json::from_str::<Date>(r#""2026-02-30""#).is_err());
    }

    #[test]
    fn weekday_helpers() {
        assert_eq!(Weekday::from_index(7), Weekday::Mon);
        assert!(Weekday::Fri.is_workday());
        assert!(!Weekday::Sat.is_workday());
    }

    proptest! {
        #[test]
        fn every_accepted_day_converts_both_ways(days in MIN_DAYS..=MAX_DAYS) {
            let (y, m, dd) = civil_from_days(days);
            let date = Date::from_ymd(y, m, dd).expect("a real day");
            prop_assert_eq!(date.days, days);
            prop_assert_eq!(date.to_string().parse::<Date>().unwrap(), date);
        }
    }
}
