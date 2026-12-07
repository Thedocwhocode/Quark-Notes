//! Regras de repetição: "todo dia", "toda segunda e quarta", "todo mês no
//! dia 5", "a cada 3 dias depois de concluir".
//!
//! Há dois relógios possíveis. No agendado (o padrão) a série fica presa
//! à data marcada, como a conta de luz que vence todo dia 10 mesmo que
//! você pague no dia 15. No "depois de concluir" a próxima data conta a
//! partir do dia em que a tarefa foi feita, como regar uma planta três
//! dias depois da última rega.

use serde::{Deserialize, Serialize};

use crate::Lang;
use crate::date::{Date, Weekday};

/// De quanto em quanto tempo a tarefa volta.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Every {
    /// A cada `n` dias (`n` ≥ 1).
    Days {
        /// Intervalo em dias.
        n: u32,
    },
    /// De segunda a sexta.
    Weekdays,
    /// A cada `n` semanas; `on` vazio repete no mesmo dia da semana da
    /// data marcada, senão nos dias listados.
    Weeks {
        /// Intervalo em semanas.
        n: u32,
        /// Dias da semana, em ordem e sem repetição.
        #[serde(default)]
        on: Vec<Weekday>,
    },
    /// A cada `n` meses, no dia `day` (no último dia, em meses mais curtos).
    Months {
        /// Intervalo em meses.
        n: u32,
        /// Dia do mês, de 1 a 31.
        day: u32,
    },
    /// A cada `n` anos, no dia `day` do mês `month`.
    Years {
        /// Intervalo em anos.
        n: u32,
        /// Mês, de 1 a 12.
        month: u32,
        /// Dia do mês, de 1 a 31.
        day: u32,
    },
}

/// Uma regra completa: o intervalo, de onde ele conta e até quando vale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repeat {
    /// O intervalo.
    pub every: Every,
    /// Conta a partir da conclusão, e não da data marcada.
    #[serde(default)]
    pub after_done: bool,
    /// Última data em que ainda pode haver repetição.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Date>,
}

impl Every {
    /// O mesmo intervalo com números fora da faixa trazidos para dentro
    /// (zero vira um, dia 40 vira 31), para que nenhuma conta trave.
    pub fn normalized(self) -> Every {
        match self {
            Every::Days { n } => Every::Days { n: n.max(1) },
            Every::Weekdays => Every::Weekdays,
            Every::Weeks { n, mut on } => {
                on.sort();
                on.dedup();
                Every::Weeks { n: n.max(1), on }
            }
            Every::Months { n, day } => Every::Months {
                n: n.max(1),
                day: day.clamp(1, 31),
            },
            Every::Years { n, month, day } => Every::Years {
                n: n.max(1),
                month: month.clamp(1, 12),
                day: day.clamp(1, 31),
            },
        }
    }

    /// A primeira data da série no dia `from` ou depois dele.
    fn first_on_or_after(&self, from: Date) -> Date {
        match self {
            Every::Days { .. } => from,
            Every::Weekdays => next_matching(from.add_days(-1), Weekday::is_workday),
            Every::Weeks { on, .. } if on.is_empty() => from,
            Every::Weeks { on, .. } => next_matching(from.add_days(-1), |w| on.contains(&w)),
            Every::Months { day, .. } => {
                let this = from.add_months(0, *day);
                if this >= from {
                    this
                } else {
                    from.add_months(1, *day)
                }
            }
            Every::Years { month, day, .. } => {
                let (y, _, _) = from.ymd();
                let this = year_date(y, *month, *day);
                if this >= from {
                    this
                } else {
                    year_date(y + 1, *month, *day)
                }
            }
        }
    }

    /// A data seguinte da série depois de `d`, contando o ciclo a partir
    /// de `d` (que se supõe já estar na série).
    fn step(&self, d: Date) -> Date {
        match self {
            Every::Days { n } => d.add_days(i64::from(*n)),
            Every::Weekdays => next_matching(d, Weekday::is_workday),
            Every::Weeks { n, on } => {
                let later_this_week = on.iter().find(|w| w.index() > d.weekday().index());
                match (later_this_week, on.first()) {
                    (Some(w), _) => d.monday().add_days(i64::from(w.index())),
                    (None, Some(first)) => d
                        .monday()
                        .add_days(7 * i64::from(*n) + i64::from(first.index())),
                    (None, None) => d.add_days(7 * i64::from(*n)),
                }
            }
            Every::Months { n, day } => d.add_months(*n, *day),
            Every::Years { n, month, day } => {
                let (y, _, _) = d.ymd();
                year_date(y.saturating_add(*n as i32), *month, *day)
            }
        }
    }

    /// Uma data da série que começa em `anchor`, no máximo em `target` e
    /// perto dele, para não andar de passo em passo por anos de atraso.
    fn near(&self, anchor: Date, target: Date) -> Date {
        let gap = anchor.days_until(target);
        match self {
            Every::Days { n } => anchor.add_days(gap / i64::from(*n) * i64::from(*n)),
            Every::Weekdays | Every::Weeks { .. } => {
                let n = match self {
                    Every::Weeks { n, .. } => i64::from(*n),
                    _ => 1,
                };
                let weeks = anchor.monday().days_until(target.monday()) / 7;
                let k = weeks / n * n;
                match self {
                    _ if k < n => anchor,
                    // Sem dias listados, a série anda no dia da semana da âncora.
                    Every::Weeks { on, .. } if on.is_empty() => anchor.add_days(7 * (k - n)),
                    // Uma volta inteira antes da semana do alvo: começa no
                    // primeiro dia da série naquela semana.
                    _ => self.first_on_or_after(anchor.monday().add_days(7 * (k - n))),
                }
            }
            Every::Months { n, day } => {
                let (ay, am, _) = anchor.ymd();
                let (ty, tm, _) = target.ymd();
                let months = i64::from(ty - ay) * 12 + i64::from(tm) - i64::from(am);
                let n = i64::from(*n);
                let k = months / n * n;
                if k < n {
                    anchor
                } else {
                    anchor.add_months((k - n) as u32, *day)
                }
            }
            Every::Years { n, month, day } => {
                let (ay, _, _) = anchor.ymd();
                let (ty, _, _) = target.ymd();
                let n = *n as i32;
                let k = (ty - ay) / n * n;
                if k < n {
                    anchor
                } else {
                    year_date(ay + k - n, *month, *day)
                }
            }
        }
    }
}

/// O primeiro dia depois de `d` cujo dia da semana passa no teste.
fn next_matching(d: Date, ok: impl Fn(Weekday) -> bool) -> Date {
    (1..=7)
        .map(|i| d.add_days(i))
        .find(|x| ok(x.weekday()))
        .unwrap_or_else(|| d.add_days(1))
}

/// O dia `day` do mês `month` do ano `y`, no último dia do mês quando ele
/// é mais curto (29 de fevereiro vira 28 em ano comum).
fn year_date(y: i32, month: u32, day: u32) -> Date {
    let y = y.clamp(1, 9999);
    let day = day.clamp(1, crate::date::days_in_month(y, month));
    Date::from_ymd(y, month, day).unwrap_or_else(|| Date::from_ymd(9999, 12, 31).expect("last day"))
}

impl Repeat {
    /// Uma regra agendada, sem fim e sem "depois de concluir".
    pub fn new(every: Every) -> Repeat {
        Repeat {
            every: every.normalized(),
            after_done: false,
            until: None,
        }
    }

    /// A primeira data da série no dia `from` ou depois (ou `None` se já
    /// passou do fim).
    pub fn first_on_or_after(&self, from: Date) -> Option<Date> {
        self.within_end(self.every.first_on_or_after(from))
    }

    /// A data que a tarefa ganha ao ser concluída em `done_on`, estando
    /// marcada para `due`; `None` quando a série acabou.
    ///
    /// Agendada: a primeira data da série depois do maior entre `due` e
    /// `done_on`, então quem atrasa não acumula repetições vencidas.
    /// Depois de concluir: um intervalo contado de `done_on`.
    pub fn next(&self, due: Date, done_on: Date) -> Option<Date> {
        let every = self.every.clone().normalized();
        if self.after_done {
            let from_done = match every {
                Every::Months { n, .. } => Every::Months {
                    n,
                    day: done_on.day(),
                },
                Every::Years { n, .. } => {
                    let (_, m, d) = done_on.ymd();
                    Every::Years {
                        n,
                        month: m,
                        day: d,
                    }
                }
                other => other,
            };
            let next = from_done.step(done_on);
            return (next > done_on)
                .then_some(next)
                .and_then(|d| self.within_end(d));
        }
        let floor = due.max(done_on);
        let mut d = every.first_on_or_after(due);
        if d < floor {
            d = every.near(d, floor);
        }
        while d <= floor {
            let s = every.step(d);
            if s <= d {
                return None; // chegou ao último dia do calendário
            }
            d = s;
        }
        self.within_end(d)
    }

    /// `d`, se ainda está dentro do fim da série.
    fn within_end(&self, d: Date) -> Option<Date> {
        match self.until {
            Some(end) if d > end => None,
            _ => Some(d),
        }
    }

    /// A regra em palavras, no idioma pedido; a entrada rápida entende de
    /// volta as formas simples.
    pub fn describe(&self, lang: Lang) -> String {
        let mut out = describe_every(&self.every, lang);
        if self.after_done {
            out.push_str(match lang {
                Lang::Pt => " depois de concluir",
                Lang::En => " after done",
                Lang::Es => " después de completar",
                Lang::Zh => "完成后",
            });
        }
        if let Some(end) = self.until {
            let word = match lang {
                Lang::Pt => " até ",
                Lang::En => " until ",
                Lang::Es => " hasta ",
                Lang::Zh => "，直到",
            };
            out.push_str(word);
            out.push_str(&end.to_string());
        }
        out
    }
}

/// Nome do dia da semana no idioma pedido.
pub(crate) fn weekday_name(w: Weekday, lang: Lang) -> &'static str {
    const PT: [&str; 7] = [
        "segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo",
    ];
    const EN: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    const ES: [&str; 7] = [
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
        "domingo",
    ];
    const ZH: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
    let table = match lang {
        Lang::Pt => PT,
        Lang::En => EN,
        Lang::Es => ES,
        Lang::Zh => ZH,
    };
    table[w.index() as usize]
}

/// Uma lista de dias da semana unida pela conjunção do idioma
/// ("segunda, quarta e sexta").
fn weekday_list(on: &[Weekday], lang: Lang) -> String {
    let names: Vec<&str> = on.iter().map(|w| weekday_name(*w, lang)).collect();
    let (sep, and) = match lang {
        Lang::Pt => (", ", " e "),
        Lang::En => (", ", " and "),
        Lang::Es => (", ", " y "),
        Lang::Zh => ("、", "和"),
    };
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{}{and}{last}", rest.join(sep)),
        None => String::new(),
    }
}

/// O intervalo em palavras, sem o "depois de concluir" nem o fim.
fn describe_every(every: &Every, lang: Lang) -> String {
    match (every, lang) {
        (Every::Days { n: 1 }, Lang::Pt) => "todo dia".to_owned(),
        (Every::Days { n: 1 }, Lang::En) => "every day".to_owned(),
        (Every::Days { n: 1 }, Lang::Es) => "cada día".to_owned(),
        (Every::Days { n: 1 }, Lang::Zh) => "每天".to_owned(),
        (Every::Days { n }, Lang::Pt) => format!("a cada {n} dias"),
        (Every::Days { n }, Lang::En) => format!("every {n} days"),
        (Every::Days { n }, Lang::Es) => format!("cada {n} días"),
        (Every::Days { n }, Lang::Zh) => format!("每{n}天"),
        (Every::Weekdays, Lang::Pt) => "todo dia útil".to_owned(),
        (Every::Weekdays, Lang::En) => "every weekday".to_owned(),
        (Every::Weekdays, Lang::Es) => "cada día laborable".to_owned(),
        (Every::Weekdays, Lang::Zh) => "每个工作日".to_owned(),
        (Every::Weeks { n: 1, on }, _) if !on.is_empty() => {
            let days = weekday_list(on, lang);
            match lang {
                Lang::Pt => format!("toda {days}"),
                Lang::En => format!("every {days}"),
                Lang::Es => format!("cada {days}"),
                Lang::Zh => format!("每{days}"),
            }
        }
        (Every::Weeks { n: 1, .. }, Lang::Pt) => "toda semana".to_owned(),
        (Every::Weeks { n: 1, .. }, Lang::En) => "every week".to_owned(),
        (Every::Weeks { n: 1, .. }, Lang::Es) => "cada semana".to_owned(),
        (Every::Weeks { n: 1, .. }, Lang::Zh) => "每周".to_owned(),
        (Every::Weeks { n, on }, _) => {
            let days = weekday_list(on, lang);
            let base = match lang {
                Lang::Pt => format!("a cada {n} semanas"),
                Lang::En => format!("every {n} weeks"),
                Lang::Es => format!("cada {n} semanas"),
                Lang::Zh => format!("每{n}周"),
            };
            if on.is_empty() {
                base
            } else {
                let on_word = match lang {
                    Lang::Pt => " na ",
                    Lang::En => " on ",
                    Lang::Es => " el ",
                    Lang::Zh => "",
                };
                format!("{base}{on_word}{days}")
            }
        }
        (Every::Months { n: 1, day }, Lang::Pt) => format!("todo mês no dia {day}"),
        (Every::Months { n: 1, day }, Lang::En) => format!("every month on day {day}"),
        (Every::Months { n: 1, day }, Lang::Es) => format!("cada mes el día {day}"),
        (Every::Months { n: 1, day }, Lang::Zh) => format!("每月{day}号"),
        (Every::Months { n, day }, Lang::Pt) => format!("a cada {n} meses no dia {day}"),
        (Every::Months { n, day }, Lang::En) => format!("every {n} months on day {day}"),
        (Every::Months { n, day }, Lang::Es) => format!("cada {n} meses el día {day}"),
        (Every::Months { n, day }, Lang::Zh) => format!("每{n}个月{day}号"),
        (Every::Years { n: 1, month, day }, Lang::Pt) => format!("todo ano em {day:02}/{month:02}"),
        (Every::Years { n: 1, month, day }, Lang::En) => {
            format!("every year on {month:02}/{day:02}")
        }
        (Every::Years { n: 1, month, day }, Lang::Es) => format!("cada año el {day:02}/{month:02}"),
        (Every::Years { n: 1, month, day }, Lang::Zh) => format!("每年{month}月{day}日"),
        (Every::Years { n, month, day }, Lang::Pt) => {
            format!("a cada {n} anos em {day:02}/{month:02}")
        }
        (Every::Years { n, month, day }, Lang::En) => {
            format!("every {n} years on {month:02}/{day:02}")
        }
        (Every::Years { n, month, day }, Lang::Es) => {
            format!("cada {n} años el {day:02}/{month:02}")
        }
        (Every::Years { n, month, day }, Lang::Zh) => format!("每{n}年{month}月{day}日"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_day as d;
    use proptest::prelude::*;

    fn rule(every: Every) -> Repeat {
        Repeat::new(every)
    }

    #[test]
    fn a_fixed_schedule_stays_on_its_day_even_when_done_late() {
        // Conta de luz: vence dia 10; paga no dia 15, a próxima é dia 10 do mês seguinte.
        let monthly = rule(Every::Months { n: 1, day: 10 });
        assert_eq!(
            monthly.next(d(2026, 12, 10), d(2026, 12, 15)),
            Some(d(2027, 1, 10))
        );
        // Atrasou três meses: não acumula, vai para a próxima ainda por vir.
        assert_eq!(
            monthly.next(d(2026, 9, 10), d(2026, 12, 15)),
            Some(d(2027, 1, 10))
        );
        // Feita adiantada: segue para a data seguinte à marcada.
        assert_eq!(
            monthly.next(d(2026, 12, 10), d(2026, 12, 1)),
            Some(d(2027, 1, 10))
        );
    }

    #[test]
    fn after_done_counts_from_the_day_it_was_done() {
        let mut water = rule(Every::Days { n: 3 });
        water.after_done = true;
        assert_eq!(
            water.next(d(2026, 12, 7), d(2026, 12, 9)),
            Some(d(2026, 12, 12))
        );
        let mut monthly = rule(Every::Months { n: 1, day: 10 });
        monthly.after_done = true;
        assert_eq!(
            monthly.next(d(2026, 12, 10), d(2026, 12, 15)),
            Some(d(2027, 1, 15))
        );
        let mut yearly = rule(Every::Years {
            n: 1,
            month: 1,
            day: 1,
        });
        yearly.after_done = true;
        assert_eq!(
            yearly.next(d(2026, 1, 1), d(2026, 3, 4)),
            Some(d(2027, 3, 4))
        );
    }

    #[test]
    fn weekdays_and_listed_days() {
        let work = rule(Every::Weekdays);
        // Sexta 11/12 → segunda 14/12.
        assert_eq!(
            work.next(d(2026, 12, 11), d(2026, 12, 11)),
            Some(d(2026, 12, 14))
        );
        let mon_wed = rule(Every::Weeks {
            n: 1,
            on: vec![Weekday::Wed, Weekday::Mon],
        });
        assert_eq!(
            mon_wed.next(d(2026, 12, 7), d(2026, 12, 7)),
            Some(d(2026, 12, 9))
        );
        assert_eq!(
            mon_wed.next(d(2026, 12, 9), d(2026, 12, 9)),
            Some(d(2026, 12, 14))
        );
        let fortnight = rule(Every::Weeks {
            n: 2,
            on: vec![Weekday::Mon],
        });
        assert_eq!(
            fortnight.next(d(2026, 12, 7), d(2026, 12, 7)),
            Some(d(2026, 12, 21))
        );
        // Um mês de atraso numa quinzena: continua no ritmo da data marcada.
        assert_eq!(
            fortnight.next(d(2026, 12, 7), d(2027, 1, 6)),
            Some(d(2027, 1, 18))
        );
        let weekly = rule(Every::Weeks { n: 1, on: vec![] });
        assert_eq!(
            weekly.next(d(2026, 12, 8), d(2026, 12, 8)),
            Some(d(2026, 12, 15))
        );
    }

    #[test]
    fn months_and_years_take_the_last_day_when_short() {
        let end = rule(Every::Months { n: 1, day: 31 });
        assert_eq!(
            end.next(d(2027, 1, 31), d(2027, 1, 31)),
            Some(d(2027, 2, 28))
        );
        assert_eq!(
            end.next(d(2027, 2, 28), d(2027, 2, 28)),
            Some(d(2027, 3, 31))
        );
        let leap = rule(Every::Years {
            n: 1,
            month: 2,
            day: 29,
        });
        assert_eq!(
            leap.next(d(2028, 2, 29), d(2028, 2, 29)),
            Some(d(2029, 2, 28))
        );
        let quarterly = rule(Every::Months { n: 3, day: 5 });
        assert_eq!(
            quarterly.next(d(2026, 1, 5), d(2026, 12, 7)),
            Some(d(2027, 1, 5))
        );
        let biennial = rule(Every::Years {
            n: 2,
            month: 6,
            day: 1,
        });
        assert_eq!(
            biennial.next(d(2020, 6, 1), d(2026, 12, 7)),
            Some(d(2028, 6, 1))
        );
    }

    #[test]
    fn the_series_ends_at_until_and_at_the_end_of_the_calendar() {
        let mut daily = rule(Every::Days { n: 1 });
        daily.until = Some(d(2026, 12, 8));
        assert_eq!(
            daily.next(d(2026, 12, 7), d(2026, 12, 7)),
            Some(d(2026, 12, 8))
        );
        assert_eq!(daily.next(d(2026, 12, 8), d(2026, 12, 8)), None);
        assert_eq!(daily.first_on_or_after(d(2026, 12, 9)), None);
        let forever = rule(Every::Days { n: 1 });
        assert_eq!(forever.next(d(9999, 12, 31), d(9999, 12, 31)), None);
    }

    #[test]
    fn the_first_date_of_a_series() {
        let rule_on = |every| rule(every).first_on_or_after(d(2026, 12, 12)); // um sábado
        assert_eq!(rule_on(Every::Weekdays), Some(d(2026, 12, 14)));
        assert_eq!(
            rule_on(Every::Weeks {
                n: 1,
                on: vec![Weekday::Sat]
            }),
            Some(d(2026, 12, 12))
        );
        assert_eq!(rule_on(Every::Months { n: 1, day: 5 }), Some(d(2027, 1, 5)));
        assert_eq!(
            rule_on(Every::Years {
                n: 1,
                month: 12,
                day: 25
            }),
            Some(d(2026, 12, 25))
        );
        assert_eq!(
            rule_on(Every::Years {
                n: 1,
                month: 1,
                day: 1
            }),
            Some(d(2027, 1, 1))
        );
    }

    #[test]
    fn numbers_out_of_range_are_brought_in() {
        let fixed = Every::Weeks {
            n: 0,
            on: vec![Weekday::Fri, Weekday::Mon, Weekday::Fri],
        }
        .normalized();
        assert_eq!(
            fixed,
            Every::Weeks {
                n: 1,
                on: vec![Weekday::Mon, Weekday::Fri]
            }
        );
        assert_eq!(
            Every::Months { n: 0, day: 40 }.normalized(),
            Every::Months { n: 1, day: 31 }
        );
        assert_eq!(rule(Every::Days { n: 0 }).every, Every::Days { n: 1 });
    }

    #[test]
    fn descriptions_in_four_languages() {
        let mut r = rule(Every::Weeks {
            n: 1,
            on: vec![Weekday::Mon, Weekday::Wed, Weekday::Fri],
        });
        assert_eq!(r.describe(Lang::Pt), "toda segunda, quarta e sexta");
        assert_eq!(r.describe(Lang::En), "every monday, wednesday and friday");
        assert_eq!(r.describe(Lang::Es), "cada lunes, miércoles y viernes");
        assert_eq!(r.describe(Lang::Zh), "每周一、周三和周五");
        r = rule(Every::Days { n: 3 });
        r.after_done = true;
        r.until = Some(d(2026, 12, 31));
        assert_eq!(
            r.describe(Lang::Pt),
            "a cada 3 dias depois de concluir até 2026-12-31"
        );
        assert_eq!(r.describe(Lang::Zh), "每3天完成后，直到2026-12-31");
        assert_eq!(
            rule(Every::Years {
                n: 1,
                month: 12,
                day: 25
            })
            .describe(Lang::En),
            "every year on 12/25"
        );
        assert_eq!(
            rule(Every::Months { n: 2, day: 5 }).describe(Lang::Es),
            "cada 2 meses el día 5"
        );
    }

    #[test]
    fn rules_survive_storage() {
        let mut r = rule(Every::Weeks {
            n: 2,
            on: vec![Weekday::Tue],
        });
        r.until = Some(d(2027, 6, 30));
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Repeat>(&json).unwrap(), r);
        let old: Repeat = serde_json::from_str(r#"{"every":{"kind":"days","n":2}}"#).unwrap();
        assert_eq!(old, rule(Every::Days { n: 2 }));
    }

    fn any_every() -> impl Strategy<Value = Every> {
        prop_oneof![
            (1u32..40).prop_map(|n| Every::Days { n }),
            Just(Every::Weekdays),
            (1u32..6, proptest::collection::vec(0u32..7, 0..4)).prop_map(|(n, on)| Every::Weeks {
                n,
                on: on.into_iter().map(Weekday::from_index).collect()
            }),
            (1u32..13, 1u32..32).prop_map(|(n, day)| Every::Months { n, day }),
            (1u32..4, 1u32..13, 1u32..32).prop_map(|(n, month, day)| Every::Years {
                n,
                month,
                day
            }),
        ]
    }

    proptest! {
        #[test]
        fn the_next_date_is_always_later_and_on_the_series(
            every in any_every(),
            due in -100_000i64..100_000,
            late in 0i64..3_000,
            after_done in any::<bool>(),
        ) {
            let base = d(2000, 1, 1);
            let due = base.add_days(due);
            let done = due.add_days(late);
            let mut r = rule(every);
            r.after_done = after_done;
            let next = r.next(due, done).expect("far from the calendar edge");
            prop_assert!(next > done && next > due);
            if !after_done {
                // Na série: a primeira data a partir dela é ela mesma.
                prop_assert_eq!(r.first_on_or_after(next), Some(next));
            }
        }
    }
}
