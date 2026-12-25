//! A entrada rápida: uma linha em linguagem natural vira uma tarefa.
//!
//! "Revisar capítulo 2 #Tese @leitura p2 sexta às 15h 30min" vira o
//! título "Revisar capítulo 2", projeto Tese, etiqueta leitura,
//! prioridade 2, data na próxima sexta, hora 15:00 e estimativa de 30
//! minutos. O que não é reconhecido fica no título; o que está entre
//! aspas fica no título mesmo parecendo data ("Ler \"Cem anos\" amanhã").
//! Como um secretário que anota o recado e sublinha só o que tem
//! certeza de que é data, hora ou etiqueta.

use crate::Lang;
use crate::date::{Date, Time};
use crate::model::Priority;
use crate::repeat::{Every, Repeat};
use crate::words::{self, Rules, Token};

/// O que a entrada rápida entendeu de uma linha.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct QuickTask {
    /// O texto que sobrou, sem as partes reconhecidas.
    pub title: String,
    /// Projeto (`#Tese` ou `#Tese/Cap2`).
    pub project: Option<String>,
    /// Etiquetas (`@leitura`), sem repetição.
    pub labels: Vec<String>,
    /// Prioridade (`p1` a `p4`).
    pub priority: Priority,
    /// Data marcada.
    pub due: Option<Date>,
    /// Hora marcada.
    pub at: Option<Time>,
    /// Estimativa, em minutos.
    pub estimate_min: Option<u32>,
    /// Regra de repetição.
    pub repeat: Option<Repeat>,
    /// Avisos para mostrar embaixo do campo, sem impedir a criação.
    pub issues: Vec<Issue>,
}

/// Um aviso sobre a linha digitada. Vai para a tela como
/// `{"kind": "two_dates"}` ou `{"kind": "bad_date", "text": "31/02"}`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "text", rename_all = "snake_case")]
pub enum Issue {
    /// Depois de tirar datas e marcadores não sobrou título.
    NoTitle,
    /// Havia duas datas; valeu a primeira, a outra ficou no título.
    TwoDates,
    /// Algo com forma de data que não existe (31/02); ficou no título.
    BadDate(String),
}

/// Um achado: quantos pedaços ocupa e o que significa.
enum Found {
    /// `#projeto`.
    Project(String),
    /// `@etiqueta`.
    Label(String),
    /// `p1` a `p4`.
    Priority(Priority),
    /// "Depois de concluir".
    AfterDone,
    /// "Até 31/12".
    Until(Date),
    /// Uma regra de repetição (mês e ano ainda com dia 0).
    Repeat(Every),
    /// Uma data (`None` quando não existe), o texto dela para o aviso e o
    /// dia do mês pedido em palavras, quando houver.
    Date(Option<Date>, String, Option<u32>),
    /// Uma hora.
    Time(Time),
    /// Uma estimativa em minutos.
    Estimate(u32),
}

/// Um marcador (`#`, `@`, `p1`) no pedaço.
fn marker(tok: &Token<'_>) -> Option<Found> {
    if tok.literal {
        return None;
    }
    let raw = tok.raw.trim_end_matches([',', ';', '.', '!', '?', ':']);
    if let Some(name) = raw.strip_prefix('#') {
        let ok =
            !name.is_empty() && !name.bytes().all(|b| b.is_ascii_digit()) && !name.starts_with('#');
        return ok.then(|| Found::Project(name.trim_matches('/').to_owned()));
    }
    if let Some(name) = raw.strip_prefix('@') {
        return (!name.is_empty() && !name.contains('@')).then(|| Found::Label(name.to_owned()));
    }
    let level = tok.norm.strip_prefix('p').and_then(words::number)?;
    crate::model::Priority::from_level(level)
        .filter(|_| tok.norm.len() == 2)
        .map(Found::Priority)
}

/// O que começa no pedaço `i`, testando na ordem que resolve as
/// ambiguidades: "toda segunda" é repetição antes de ser data, "até
/// sexta" é fim antes de ser data, "2h" é hora antes de ser duração.
///
/// `rules` escolhe as regras de uma versão: as de agora, ou as de antes,
/// que [`legacy_titles`] usa.
fn found_at(
    t: &[Token<'_>],
    i: usize,
    today: Date,
    lang: Lang,
    rules: Rules,
) -> Option<(usize, Found)> {
    if let Some(f) = marker(&t[i]) {
        return Some((1, f));
    }
    if let Some(len) = words::after_done_at(t, i) {
        return Some((len, Found::AfterDone));
    }
    if let Some((len, date)) = words::until_at(t, i, today, lang, rules) {
        return Some((len, Found::Until(date)));
    }
    if let Some((len, every)) = words::repeat_at(t, i) {
        return Some((len, Found::Repeat(every)));
    }
    if let Some(m) = words::date_at(t, i, today, lang, rules) {
        // Um dia da semana solto só conta no fim da linha, antes de uma
        // hora ou escrito com "-feira": "revisar segunda versão" não é data.
        // Projeto, etiqueta e prioridade depois dele saem do título, então
        // "mandar o resumo sexta #Tese p2" ainda termina na sexta (desde a
        // v0.10.32).
        let at_end = t[i + m.len..]
            .iter()
            .all(|tok| tok.literal || (rules > Rules::V31 && marker(tok).is_some()));
        if !m.bare || at_end || words::time_at(t, i + m.len).is_some() {
            // O texto do aviso é a própria data, não a palavra de ligação.
            let raw = raw_text(&t[i + m.skip..i + m.len]);
            return Some((m.len, Found::Date(m.date, raw, m.day)));
        }
    }
    if let Some((len, time)) = words::time_at(t, i) {
        return Some((len, Found::Time(time)));
    }
    words::estimate_at(t, i).map(|(len, min)| (len, Found::Estimate(min)))
}

/// O texto de pedaços seguidos como foi escrito: com um espaço onde havia
/// espaço, junto onde não havia ("2月30日").
fn raw_text(t: &[Token<'_>]) -> String {
    let mut out = String::new();
    let mut end = None;
    for tok in t {
        if end.is_some_and(|e| e < tok.span.0) {
            out.push(' ');
        }
        out.push_str(tok.raw);
        end = Some(tok.span.1);
    }
    out
}

/// Troca o dia 0 que a repetição de mês e de ano traz pelo dia pedido em
/// palavras ("todo mês no dia 31" fica no 31 mesmo marcada em fevereiro)
/// ou, sem ele, pelo dia da data marcada (ou de hoje).
fn settle(every: Every, anchor: Date, asked: Option<u32>) -> Every {
    let (_, month, anchor_day) = anchor.ymd();
    let day = asked.unwrap_or(anchor_day);
    match every {
        Every::Months { n, day: 0 } => Every::Months { n, day },
        Every::Years { n, month: 0, .. } => Every::Years { n, month, day },
        other => other,
    }
}

/// O título: a linha sem os trechos reconhecidos e sem as aspas, com os
/// espaços arrumados e sem pontuação solta nas pontas.
fn title_of(input: &str, cut: &[(usize, usize)]) -> String {
    let mut cut = cut.to_vec();
    cut.sort_unstable();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    for (start, end) in cut {
        if start >= pos {
            out.push_str(&input[pos..start]);
            out.push(' ');
            pos = end;
        }
    }
    out.push_str(&input[pos..]);
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let edge = [',', ';', ':', '-', '–', '—', '，', '、', '；', '：'];
    joined
        .trim_matches(|c: char| edge.contains(&c) || c.is_whitespace())
        .to_owned()
}

/// Registra o aviso uma vez só: três datas na linha ainda são um aviso de
/// "duas datas", não dois.
fn note(issues: &mut Vec<Issue>, issue: Issue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

/// Guarda `value` só se o lugar ainda está vazio e diz se guardou: na
/// entrada rápida vale o primeiro de cada coisa, e o segundo fica no título.
fn keep_first<T>(slot: &mut Option<T>, value: T) -> bool {
    let empty = slot.is_none();
    if empty {
        *slot = Some(value);
    }
    empty
}

/// Lê uma linha da entrada rápida. `today` é a data de quem escreve;
/// `lang` decide a ordem de dia e mês em "03/04".
pub fn parse(input: &str, today: Date, lang: Lang) -> QuickTask {
    parse_with(input, today, lang, Rules::Now)
}

/// Os títulos que a linha teria em versões anteriores: até a v0.10.31, um
/// dia da semana solto seguido de projeto, etiqueta ou prioridade ficava
/// no título ("Mandar o resumo sexta"); até a v0.10.33, "15 de março"
/// também ficava, e "a quinta edição" perdia "a quinta". Servem para
/// reconhecer uma tarefa feita antes com um desses títulos e não criá-la
/// de novo.
pub fn legacy_titles(input: &str, today: Date, lang: Lang) -> [String; 2] {
    [Rules::V31, Rules::V33].map(|rules| parse_with(input, today, lang, rules).title)
}

/// [`parse`], com as regras de uma versão (veja [`found_at`]).
fn parse_with(input: &str, today: Date, lang: Lang, rules: Rules) -> QuickTask {
    let toks = words::tokenize(input);
    let t = &toks.list;
    let mut out = QuickTask::default();
    let mut cut = toks.quote_marks.clone();
    let mut every = None;
    // "Até", "depois de concluir" e a data só são cortados no fim, quando
    // se sabe se há repetição: sem ela, "até" é prazo e disputa com a data
    // pela posição, e "depois de concluir" é só texto.
    let (mut until, mut after_done, mut date) = (None, None, None);
    let mut priority = None;
    let mut i = 0;
    while i < t.len() {
        let Some((len, found)) = (!t[i].literal)
            .then(|| found_at(t, i, today, lang, rules))
            .flatten()
        else {
            i += 1;
            continue;
        };
        let span = (t[i].span.0, t[i + len - 1].span.1);
        let take = match found {
            Found::Project(p) => keep_first(&mut out.project, p),
            Found::Label(l) => {
                if !out.labels.contains(&l) {
                    out.labels.push(l);
                }
                true
            }
            Found::Priority(p) => keep_first(&mut priority, p),
            Found::Repeat(e) => keep_first(&mut every, e),
            Found::Time(time) => keep_first(&mut out.at, time),
            Found::Estimate(min) => keep_first(&mut out.estimate_min, min),
            Found::AfterDone => {
                after_done.get_or_insert(span);
                false
            }
            Found::Until(d) => {
                // Um segundo "até" fica no título e avisa, como uma
                // segunda data.
                if until.is_some() {
                    note(&mut out.issues, Issue::TwoDates);
                }
                until.get_or_insert((span, d));
                false
            }
            Found::Date(None, raw, _) => {
                out.issues.push(Issue::BadDate(raw));
                false
            }
            Found::Date(Some(d), _, asked) => {
                if date.is_some() {
                    note(&mut out.issues, Issue::TwoDates);
                }
                date.get_or_insert((span, d, asked));
                false
            }
        };
        // O trecho reconhecido é pulado inteiro mesmo quando não é usado:
        // assim uma segunda "toda segunda" não vira data pela metade e uma
        // data impossível com "em" não gera dois avisos.
        if take {
            cut.push(span);
        }
        i += len;
    }
    out.priority = priority.unwrap_or_default();
    if let Some((span, d, _)) = date {
        out.due = Some(d);
        cut.push(span);
    }
    match every {
        Some(e) => {
            let asked = date.and_then(|(_, _, asked)| asked);
            let rule = Repeat {
                every: settle(e, out.due.unwrap_or(today), asked).normalized(),
                after_done: after_done.is_some(),
                until: until.map(|(_, d)| d),
            };
            cut.extend(after_done);
            cut.extend(until.map(|(span, _)| span));
            if out.due.is_none() {
                out.due = rule.first_on_or_after(today);
            }
            out.repeat = Some(rule);
        }
        // Sem repetição, "até" é prazo: vale o que vem primeiro na linha.
        None => match (until, date) {
            (Some((span, d)), None) => {
                out.due = Some(d);
                cut.push(span);
            }
            (Some((until_span, d)), Some((date_span, _, _))) => {
                note(&mut out.issues, Issue::TwoDates);
                if until_span < date_span {
                    out.due = Some(d);
                    cut.retain(|s| *s != date_span);
                    cut.push(until_span);
                }
            }
            _ => {}
        },
    }
    // Hora sem data é para hoje, menos numa repetição que já acabou antes
    // da primeira vez: ela fica sem data, e não num dia que a regra não gera.
    if out.at.is_some() && out.due.is_none() && out.repeat.is_none() {
        out.due = Some(today);
    }
    out.title = title_of(input, &cut);
    if out.title.is_empty() {
        out.issues.push(Issue::NoTitle);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Weekday;
    use crate::test_day as d;
    use proptest::prelude::*;

    /// Segunda-feira, 7 de dezembro de 2026.
    fn today() -> Date {
        d(2026, 12, 7)
    }

    fn hm(h: u32, m: u32) -> Option<Time> {
        Time::from_hm(h, m)
    }

    fn pt(s: &str) -> QuickTask {
        parse(s, today(), Lang::Pt)
    }

    #[test]
    fn a_full_line_in_portuguese() {
        let q = pt("Revisar capítulo 2 #Tese/Cap2 @leitura @Leitura p2 sexta-feira às 15h 30min");
        assert_eq!(q.title, "Revisar capítulo 2");
        assert_eq!(q.project.as_deref(), Some("Tese/Cap2"));
        assert_eq!(q.labels, ["leitura", "Leitura"]);
        assert_eq!(q.priority, Priority::P2);
        assert_eq!(q.due, Some(d(2026, 12, 11)));
        assert_eq!(q.at, hm(15, 0));
        assert_eq!(q.estimate_min, Some(30));
        assert!(q.issues.is_empty(), "{:?}", q.issues);
    }

    #[test]
    fn full_lines_in_the_other_three_languages() {
        let en = parse(
            "Review chapter 2 #Thesis @reading p2 friday at 3pm 30min",
            today(),
            Lang::En,
        );
        assert_eq!(
            (en.title.as_str(), en.due, en.at, en.estimate_min),
            (
                "Review chapter 2",
                Some(d(2026, 12, 11)),
                hm(15, 0),
                Some(30)
            )
        );
        let es = parse(
            "Revisar capítulo 2 #Tesis @lectura p2 el viernes a las 3 de la tarde 30 minutos",
            today(),
            Lang::Es,
        );
        assert_eq!(
            (es.title.as_str(), es.due, es.at, es.estimate_min),
            (
                "Revisar capítulo 2",
                Some(d(2026, 12, 11)),
                hm(15, 0),
                Some(30)
            )
        );
        let zh = parse("明天下午3点开会 #项目 @工作 p2 半小时", today(), Lang::Zh);
        assert_eq!(
            (zh.title.as_str(), zh.due, zh.at, zh.estimate_min),
            ("开会", Some(d(2026, 12, 8)), hm(15, 0), Some(30))
        );
        assert_eq!(
            (zh.project.as_deref(), zh.labels.as_slice(), zh.priority),
            (Some("项目"), ["工作".to_owned()].as_slice(), Priority::P2)
        );
        for q in [&en, &es, &zh] {
            assert!(q.issues.is_empty(), "{q:?}");
        }
    }

    #[test]
    fn relative_dates_in_four_languages() {
        let cases = [
            ("Pagar conta hoje", Lang::Pt, d(2026, 12, 7)),
            ("Ligar amanhã", Lang::Pt, d(2026, 12, 8)),
            ("Ligar depois de amanhã", Lang::Pt, d(2026, 12, 9)),
            ("Entregar em 3 dias", Lang::Pt, d(2026, 12, 10)),
            ("Revisar daqui a 2 semanas", Lang::Pt, d(2026, 12, 21)),
            ("Planejar semana que vem", Lang::Pt, d(2026, 12, 14)),
            ("Call mom tomorrow", Lang::En, d(2026, 12, 8)),
            ("Renew in 1 month", Lang::En, d(2027, 1, 7)),
            ("Submit next friday", Lang::En, d(2026, 12, 11)),
            ("Llamar pasado mañana", Lang::Es, d(2026, 12, 9)),
            ("Enviar el viernes", Lang::Es, d(2026, 12, 11)),
            ("Pagar dentro de 2 dias", Lang::Es, d(2026, 12, 9)),
            ("明天开会", Lang::Zh, d(2026, 12, 8)),
            ("下周一交报告", Lang::Zh, d(2026, 12, 14)),
            ("3天后复查", Lang::Zh, d(2026, 12, 10)),
            ("周五开会", Lang::Zh, d(2026, 12, 11)),
        ];
        for (input, lang, due) in cases {
            let q = parse(input, today(), lang);
            assert_eq!(q.due, Some(due), "{input}");
            assert!(!q.title.is_empty() && q.issues.is_empty(), "{input}: {q:?}");
        }
    }

    #[test]
    fn the_title_keeps_only_what_was_not_recognised() {
        assert_eq!(pt("Comprar pão amanhã").title, "Comprar pão");
        assert_eq!(
            pt("Entregar relatório para sexta").title,
            "Entregar relatório"
        );
        assert_eq!(
            parse("Call mom on friday", today(), Lang::En).title,
            "Call mom"
        );
        assert_eq!(parse("明天下午3点开会", today(), Lang::Zh).title, "开会");
        assert_eq!(
            pt("Reunião amanhã, às 15h, com Ana").title,
            "Reunião com Ana"
        );
    }

    #[test]
    fn a_loose_weekday_word_is_not_always_a_date() {
        let q = pt("Revisar segunda versão do texto");
        assert_eq!(q.due, None);
        assert_eq!(q.title, "Revisar segunda versão do texto");
        assert_eq!(pt("Revisar o texto segunda").due, Some(d(2026, 12, 7)));
        assert_eq!(
            pt("Revisar segunda-feira o texto").due,
            Some(d(2026, 12, 7))
        );
        assert_eq!(pt("Revisar segunda 10h o texto").at, hm(10, 0));
        assert_eq!(pt("Revisar na quinta o texto").due, Some(d(2026, 12, 10)));
        assert_eq!(pt("Revisar próxima segunda").due, Some(d(2026, 12, 14)));
        assert_eq!(pt("Revisar segunda que vem").due, Some(d(2026, 12, 14)));
        // Markers after the weekday leave the title, so it still ends there.
        let q = pt("Mandar o resumo sexta #Tese p2");
        assert_eq!(q.due, Some(d(2026, 12, 11)));
        assert_eq!(q.title, "Mandar o resumo");
        assert_eq!(pt("Revisar segunda #Tese versão do texto").due, None);
        // The title the rule before gave, to know a task made back then.
        let old = |s: &str| legacy_titles(s, today(), Lang::Pt);
        assert_eq!(
            old("Mandar o resumo sexta #Tese p2")[0],
            "Mandar o resumo sexta"
        );
        assert_eq!(old("Ler o capítulo até sexta")[0], "Ler o capítulo");
    }

    #[test]
    fn a_day_and_a_month_by_name_are_a_date() {
        // O caso que motivou a regra: a prova virava hoje às 8h.
        let q = pt("Prova em 15 de março às 8");
        assert_eq!((q.due, q.at), (Some(d(2027, 3, 15)), hm(8, 0)));
        assert_eq!(q.title, "Prova");
        assert!(q.issues.is_empty(), "{:?}", q.issues);
        let cases = [
            ("Natal 25 de dezembro", Lang::Pt, d(2026, 12, 25)),
            ("Feriado no dia 1º de maio", Lang::Pt, d(2027, 5, 1)),
            ("Feriado 1o de maio", Lang::Pt, d(2027, 5, 1)),
            ("Defesa em 3 de fevereiro de 2028", Lang::Pt, d(2028, 2, 3)),
            ("Prova 15 março", Lang::Pt, d(2027, 3, 15)),
            ("Entregar até 20 de janeiro", Lang::Pt, d(2027, 1, 20)),
            ("Entrega el 5 de enero", Lang::Es, d(2027, 1, 5)),
            ("Examen 2 de septiembre del 2027", Lang::Es, d(2027, 9, 2)),
            ("Exam on March 15th", Lang::En, d(2027, 3, 15)),
            ("Exam on March 15, 2028", Lang::En, d(2028, 3, 15)),
            ("Exam May 3", Lang::En, d(2027, 5, 3)),
            ("Exam on the 15th of March", Lang::En, d(2027, 3, 15)),
            ("Exam 15 december", Lang::En, d(2026, 12, 15)),
            // O ano escrito vale, por longe que esteja.
            ("Revisão 15 de março de 2100", Lang::Pt, d(2100, 3, 15)),
            ("Exam March 15, 2100", Lang::En, d(2100, 3, 15)),
        ];
        for (input, lang, due) in cases {
            let q = parse(input, today(), lang);
            assert_eq!(q.due, Some(due), "{input}: {q:?}");
            assert_eq!(q.title.split(' ').count(), 1, "{input}: {q:?}");
            assert!(q.issues.is_empty(), "{input}: {q:?}");
        }
        // Um número solto depois do mês não é o ano.
        let q = pt("Escrever até 15 de março 2000 palavras");
        assert_eq!(q.due, Some(d(2027, 3, 15)), "{q:?}");
        assert_eq!(q.title, "Escrever 2000 palavras");
        // Uma repetição de ano pega o dia e o mês escritos.
        assert_eq!(
            pt("Aniversário todo ano 9 de março").repeat.unwrap().every,
            Every::Years {
                n: 1,
                month: 3,
                day: 9
            }
        );
    }

    #[test]
    fn a_month_name_that_is_not_a_date_stays_in_the_title() {
        for (input, lang) in [
            ("Escrever o capítulo 3 marco teórico", Lang::Pt),
            ("Ler sobre março de 1964", Lang::Pt),
            ("Viagem de 15 a 20 de março", Lang::Pt),
            ("Viagem dia 15 a 20 de março", Lang::Pt),
            ("Viagem de 15 de março a 20 de abril", Lang::Pt),
            ("Congresso 15 e 16 de março", Lang::Pt),
            ("Congresso dia 15 e 16 de março", Lang::Pt),
            ("Trip March 15 to April 2", Lang::En),
            ("Viagem dia 15 de março a 20 de abril", Lang::Pt),
            ("Viagem 15 de março de 2027 a 20 de abril de 2027", Lang::Pt),
            // Um ano do passado conta uma história, não um prazo.
            ("Ler sobre a revolta de 15 de março de 1964", Lang::Pt),
            ("Ler sobre o dia 15 de março de 1964", Lang::Pt),
            ("Chapter 3 may need work", Lang::En),
            ("Troops march 15 miles", Lang::En),
            ("Trip March 15 to 20", Lang::En),
            ("Run in March 50 miles", Lang::En),
        ] {
            let q = parse(input, today(), lang);
            assert_eq!((q.due, q.title.as_str()), (None, input), "{q:?}");
        }
        // Um dia que não existe avisa com a data inteira e fica no título.
        let q = pt("Prova em 31 de fevereiro");
        assert_eq!(q.issues, [Issue::BadDate("31 de fevereiro".to_owned())]);
        assert_eq!(
            (q.due, q.title.as_str()),
            (None, "Prova em 31 de fevereiro")
        );
        // Nem um dia que nenhum mês tem.
        for (input, lang, said) in [
            ("Prova em 32 de fevereiro", Lang::Pt, "32 de fevereiro"),
            ("Exam February 32", Lang::En, "February 32"),
        ] {
            let q = parse(input, today(), lang);
            assert_eq!(q.issues, [Issue::BadDate(said.to_owned())]);
            assert_eq!((q.due, q.title.as_str()), (None, input));
        }
    }

    #[test]
    fn a_leap_day_that_passed_is_never_the_day_of_a_task() {
        for input in ["Prova 29 de fevereiro", "Prova 29/02"] {
            let q = parse(input, d(2028, 3, 1), Lang::Pt);
            assert_eq!((q.due, q.issues.len()), (None, 1), "{q:?}");
            let q = parse(input, d(2028, 2, 1), Lang::Pt);
            assert_eq!(q.due, Some(d(2028, 2, 29)), "{q:?}");
        }
    }

    #[test]
    fn an_ordinal_before_a_noun_is_not_a_weekday() {
        for input in [
            "Ler a quinta edição do Harrison",
            "Revisar a segunda versão",
            "Corrigir o erro na segunda versão do texto",
            "Passar para a segunda fase",
            "Estudar até a terça parte do livro",
        ] {
            let q = pt(input);
            assert_eq!((q.due, q.title.as_str()), (None, input), "{q:?}");
            assert!(q.issues.is_empty(), "{q:?}");
        }
        // O ordinal não rouba o lugar da data que vem depois.
        let q = pt("Entregar a segunda via na sexta");
        assert_eq!(q.due, Some(d(2026, 12, 11)));
        assert_eq!(q.title, "Entregar a segunda via");
        assert!(q.issues.is_empty(), "{q:?}");
        // E o dia da semana de verdade continua data.
        for (input, due) in [
            ("Reunião na quinta com Ana", d(2026, 12, 10)),
            ("Adiar para a quinta", d(2026, 12, 10)),
            ("Adiar para a quinta a reunião", d(2026, 12, 10)),
            ("Ler na quinta-feira edição nova", d(2026, 12, 10)),
        ] {
            assert_eq!(pt(input).due, Some(due), "{input}");
        }
    }

    #[test]
    fn older_titles_of_a_line_are_still_known() {
        let old = |s: &str| legacy_titles(s, today(), Lang::Pt);
        // Aqui cada versão deu um título: a mais antiga deixava "sexta".
        assert_eq!(
            old("Prova em 15 de março sexta #Tese"),
            ["Prova em 15 de março sexta", "Prova em 15 de março"]
        );
        assert!(old("Prova em 15 de março às 8").contains(&"Prova em 15 de março".to_owned()));
        assert!(
            old("Ler a quinta edição do Harrison").contains(&"Ler edição do Harrison".to_owned())
        );
        assert!(
            old("Mandar o resumo sexta #Tese p2").contains(&"Mandar o resumo sexta".to_owned())
        );
    }

    #[test]
    fn numeric_dates_follow_the_language() {
        assert_eq!(pt("Prova 03/04").due, Some(d(2027, 4, 3)));
        assert_eq!(
            parse("Exam 03/04", today(), Lang::En).due,
            Some(d(2027, 3, 4))
        );
        assert_eq!(pt("Natal 25/12").due, Some(d(2026, 12, 25)));
        assert_eq!(pt("Viagem 10/01/27").due, Some(d(2027, 1, 10)));
        assert_eq!(pt("Defesa 2027-03-15").due, Some(d(2027, 3, 15)));
        assert_eq!(pt("Pagar no dia 5").due, Some(d(2027, 1, 5)));
        assert_eq!(pt("Pagar dia 20").due, Some(d(2026, 12, 20)));
        assert_eq!(
            parse("12月25日聚会", today(), Lang::Zh).due,
            Some(d(2026, 12, 25))
        );
        assert_eq!(
            parse("5号交房租", today(), Lang::Zh).due,
            Some(d(2027, 1, 5))
        );
    }

    #[test]
    fn times_in_many_shapes() {
        let at = |s: &str, lang| parse(s, today(), lang).at;
        assert_eq!(at("Ligar 15h30", Lang::Pt), hm(15, 30));
        assert_eq!(at("Ligar às 9", Lang::Pt), hm(9, 0));
        assert_eq!(at("Ligar às 3 da tarde", Lang::Pt), hm(15, 0));
        assert_eq!(at("Almoço meio-dia", Lang::Pt), hm(12, 0));
        assert_eq!(at("Call at 3pm", Lang::En), hm(15, 0));
        assert_eq!(at("Call 3:30 pm", Lang::En), hm(15, 30));
        assert_eq!(at("Call at 7 in the evening", Lang::En), hm(19, 0));
        assert_eq!(at("Llamar a las 8 de la noche", Lang::Es), hm(20, 0));
        assert_eq!(at("Call at 12:30 in the morning", Lang::En), hm(0, 30));
        assert_eq!(at("Call at 7:30 in the morning", Lang::En), hm(7, 30));
        assert_eq!(at("Call at 12:30 am", Lang::En), hm(0, 30));
        assert_eq!(at("下午3点半开会", Lang::Zh), hm(15, 30));
        assert_eq!(at("9点30分开会", Lang::Zh), hm(9, 30));
        // Um número solto sem "às" é só número.
        let q = pt("Ler 15 páginas");
        assert_eq!((q.at, q.title.as_str()), (None, "Ler 15 páginas"));
        // Hora sem data é para hoje.
        assert_eq!(pt("Ligar 15h").due, Some(today()));
    }

    #[test]
    fn estimates_in_many_shapes() {
        let est = |s: &str, lang| parse(s, today(), lang).estimate_min;
        assert_eq!(est("Ler 45min", Lang::Pt), Some(45));
        assert_eq!(est("Escrever por 2 horas", Lang::Pt), Some(120));
        assert_eq!(est("Write 1h30min", Lang::En), Some(90));
        assert_eq!(est("Write for 1.5h", Lang::En), Some(90));
        assert_eq!(est("Leer 20 minutos", Lang::Es), Some(20));
        assert_eq!(est("写作2小时", Lang::Zh), Some(120));
        assert_eq!(est("阅读半小时", Lang::Zh), Some(30));
        // "2h" é hora, não duração.
        let q = pt("Reunião 2h");
        assert_eq!((q.at, q.estimate_min), (hm(2, 0), None));
    }

    #[test]
    fn repetitions_in_four_languages() {
        let rule = |s: &str, lang| parse(s, today(), lang).repeat.map(|r| r.every);
        let mon_wed = Every::Weeks {
            n: 1,
            on: vec![Weekday::Mon, Weekday::Wed],
        };
        assert_eq!(
            rule("Academia toda segunda e quarta", Lang::Pt),
            Some(mon_wed.clone())
        );
        assert_eq!(
            rule("Gym every monday and wednesday", Lang::En),
            Some(mon_wed.clone())
        );
        assert_eq!(
            rule("Gimnasio cada lunes y miércoles", Lang::Es),
            Some(mon_wed.clone())
        );
        assert_eq!(rule("每周一和周三健身", Lang::Zh), Some(mon_wed));
        let sunday = Every::Weeks {
            n: 1,
            on: vec![Weekday::Sun],
        };
        assert_eq!(rule("每周天健身", Lang::Zh), Some(sunday.clone()));
        assert_eq!(rule("每星期天健身", Lang::Zh), Some(sunday));
        assert_eq!(parse("每周天健身", today(), Lang::Zh).title, "健身");
        assert_eq!(
            rule("Tomar remédio todo dia", Lang::Pt),
            Some(Every::Days { n: 1 })
        );
        assert_eq!(
            rule("Standup every weekday", Lang::En),
            Some(Every::Weekdays)
        );
        assert_eq!(
            rule("Regar a cada 3 dias", Lang::Pt),
            Some(Every::Days { n: 3 })
        );
        assert_eq!(
            rule("Backup every other week", Lang::En),
            Some(Every::Weeks { n: 2, on: vec![] })
        );
        assert_eq!(
            rule("Aluguel todo dia 5", Lang::Pt),
            Some(Every::Months { n: 1, day: 5 })
        );
        assert_eq!(
            rule("每3个月体检", Lang::Zh),
            Some(Every::Months { n: 3, day: 7 })
        );
        assert_eq!(
            rule("Aniversário todo ano 25/12", Lang::Pt),
            Some(Every::Years {
                n: 1,
                month: 12,
                day: 25
            })
        );
        assert_eq!(
            rule("Revisão a cada 2 semanas na sexta", Lang::Pt),
            Some(Every::Weeks {
                n: 2,
                on: vec![Weekday::Fri]
            })
        );
    }

    #[test]
    fn a_repetition_without_a_date_starts_on_its_first_day() {
        let q = pt("Academia toda quarta");
        assert_eq!(q.due, Some(d(2026, 12, 9)));
        assert_eq!(q.title, "Academia");
        let q = pt("Regar a cada 3 dias depois de concluir até 31/12");
        let r = q.repeat.unwrap();
        assert!(r.after_done);
        assert_eq!(r.until, Some(d(2026, 12, 31)));
        assert_eq!(q.due, Some(today()));
        assert_eq!(q.title, "Regar");
    }

    #[test]
    fn until_without_a_repetition_is_a_deadline() {
        assert_eq!(pt("Entregar até sexta").due, Some(d(2026, 12, 11)));
        assert_eq!(
            parse("Submit until 12/20", today(), Lang::En).due,
            Some(d(2026, 12, 20))
        );
        let q = pt("Entregar amanhã até sexta");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.issues, [Issue::TwoDates]);
    }

    #[test]
    fn warnings_do_not_block_the_task() {
        let q = pt("Prova 31/02");
        assert_eq!(q.due, None);
        assert_eq!(q.title, "Prova 31/02");
        assert_eq!(q.issues, [Issue::BadDate("31/02".to_owned())]);
        let q = pt("Ligar amanhã e sexta-feira");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.issues, [Issue::TwoDates]);
        assert_eq!(q.title, "Ligar e sexta-feira");
        assert_eq!(pt("amanhã #Casa").issues, [Issue::NoTitle]);
    }

    #[test]
    fn the_first_of_each_thing_wins_and_the_second_stays_in_the_title() {
        let q = pt("Ligar 10h 15h #Casa #Obra p2 p1 30min 1h");
        assert_eq!(q.at, hm(10, 0));
        assert_eq!(q.project.as_deref(), Some("Casa"));
        assert_eq!(q.priority, Priority::P2);
        assert_eq!(q.estimate_min, Some(30));
        assert_eq!(q.title, "Ligar 15h #Obra p1 1h");
        // O aviso de data impossível mostra a data, não a palavra "em".
        let q = pt("Prova em 31/02");
        assert_eq!(q.issues, [Issue::BadDate("31/02".to_owned())]);
        assert_eq!(q.title, "Prova em 31/02");
        let q = pt("Ligar amanhã e na sexta");
        assert_eq!(q.issues, [Issue::TwoDates]);
        assert_eq!(q.title, "Ligar e na sexta");
        let q = pt("Treino toda segunda toda quarta");
        assert_eq!(q.due, Some(d(2026, 12, 7)));
        assert_eq!(q.title, "Treino toda quarta");
    }

    #[test]
    fn deadlines_phrases_and_month_days_are_resolved_at_the_end() {
        // "Até" sem repetição disputa com a outra data pela posição.
        let q = pt("Entregar até sexta amanhã");
        assert_eq!(q.due, Some(d(2026, 12, 11)));
        assert_eq!(q.title, "Entregar amanhã");
        assert_eq!(q.issues, [Issue::TwoDates]);
        let q = pt("Entregar amanhã até sexta");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.title, "Entregar até sexta");
        // Dois "até" e três datas: vale o primeiro, e o aviso sai uma vez.
        let q = pt("Entregar até amanhã até sexta");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.title, "Entregar até sexta");
        assert_eq!(q.issues, [Issue::TwoDates]);
        let q = pt("Revisar toda quarta até 30/12 até 31/12");
        assert_eq!(q.repeat.unwrap().until, Some(d(2026, 12, 30)));
        assert_eq!(q.issues, [Issue::TwoDates]);
        let q = pt("Entregar amanhã sexta sábado");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.issues, [Issue::TwoDates]);
        // "Depois de concluir" sem repetição é só texto.
        let q = pt("Enviar depois de concluir o relatório");
        assert_eq!(q.title, "Enviar depois de concluir o relatório");
        assert_eq!(q.repeat, None);
        // Uma repetição que acaba antes da primeira vez fica sem data,
        // mesmo com hora.
        let q = pt("Revisar toda quarta às 9 até amanhã");
        assert_eq!(q.due, None);
        assert_eq!(q.at, hm(9, 0));
        // "Todo mês no dia 31" marcado em fevereiro segue no 31.
        let q = parse("Pagar todo mês no dia 31", d(2027, 2, 1), Lang::Pt);
        assert_eq!(q.due, Some(d(2027, 2, 28)));
        let rule = q.repeat.unwrap();
        assert_eq!(rule.every, Every::Months { n: 1, day: 31 });
        assert_eq!(
            rule.next(d(2027, 2, 28), d(2027, 2, 28)),
            Some(d(2027, 3, 31))
        );
    }

    #[test]
    fn quotes_and_markers_stay_text_when_they_should() {
        let q = pt("Ler \"Cem anos de solidão amanhã\" hoje");
        assert_eq!(q.title, "Ler Cem anos de solidão amanhã");
        assert_eq!(q.due, Some(today()));
        let q = pt("Issue #123 e email a@b");
        assert_eq!(q.project, None);
        assert_eq!(q.title, "Issue #123 e email a@b");
        assert_eq!(pt("Tarefa p5").priority, Priority::P4);
        assert_eq!(pt("Tarefa P1").priority, Priority::P1);
        assert_eq!(pt("会议 #项目 明天").project.as_deref(), Some("项目"));
    }

    #[test]
    fn a_meeting_moment_in_guillemets_is_no_time_but_a_date_outside_still_is() {
        // As the minutes of a meeting write a task: the moment of the
        // meeting it was said in, which is no clock time of the task.
        let q = pt("Bia envia o relatório «· 01:14»");
        assert_eq!((q.due, q.at), (None, None));
        assert_eq!(q.title, "Bia envia o relatório · 01:14");
        let q = pt("Bia envia o relatório amanhã «· 1:02:34»");
        assert_eq!(q.due, Some(d(2026, 12, 8)));
        assert_eq!(q.at, None);
        assert_eq!(q.title, "Bia envia o relatório · 1:02:34");
        // The separator goes inside the guillemets: outside, it would be a
        // word after a bare weekday, which then counts as no date.
        let q = pt("Bia envia sexta «· 01:14»");
        assert_eq!(q.due, Some(d(2026, 12, 11)));
        assert_eq!(q.at, None);
        assert_eq!(q.title, "Bia envia · 01:14");
        assert_eq!(pt("Bia envia sexta · «01:14»").due, None);
    }

    #[test]
    fn simple_rules_read_back_from_their_description() {
        let rules = [
            Every::Days { n: 1 },
            Every::Days { n: 4 },
            Every::Weekdays,
            Every::Weeks { n: 1, on: vec![] },
            Every::Weeks { n: 3, on: vec![] },
            Every::Weeks {
                n: 1,
                on: vec![Weekday::Tue, Weekday::Sat],
            },
            Every::Weeks {
                n: 2,
                on: vec![Weekday::Mon, Weekday::Thu],
            },
            Every::Months { n: 1, day: 15 },
            Every::Months { n: 6, day: 1 },
            Every::Years {
                n: 1,
                month: 3,
                day: 9,
            },
        ];
        for every in rules {
            for lang in [Lang::Pt, Lang::En, Lang::Es, Lang::Zh] {
                let mut rule = Repeat::new(every.clone());
                rule.after_done = matches!(every, Every::Days { n: 4 });
                let text = format!("Tarefa {}", rule.describe(lang));
                let back = parse(&text, today(), lang);
                assert_eq!(back.repeat.as_ref(), Some(&rule), "{text} → {back:?}");
                assert_eq!(back.title, "Tarefa", "{text}");
            }
        }
    }

    proptest! {
        #[test]
        fn any_line_parses_without_panicking(input in "\\PC{0,60}", lang in 0usize..4) {
            let lang = [Lang::Pt, Lang::En, Lang::Es, Lang::Zh][lang];
            let q = parse(&input, today(), lang);
            prop_assert!(q.title.len() <= input.len());
        }

        #[test]
        fn word_salad_parses_without_panicking(
            pieces in proptest::collection::vec(prop_oneof![
                Just("amanhã"), Just("toda"), Just("segunda"), Just("e"), Just("às"), Just("15h"),
                Just("31/02"), Just("dia"), Just("5"), Just("a"), Just("cada"), Just("每"), Just("周一"),
                Just("下午"), Just("点"), Just("半"), Just("\""), Just("#x"), Just("@y"), Just("p1"),
                Just("até"), Just("depois"), Just("de"), Just("concluir"), Just("3"), Just("天"), Just("后"),
            ], 0..12),
        ) {
            let input = pieces.join(" ");
            let q = parse(&input, today(), Lang::Pt);
            prop_assert!(q.title.len() <= input.len());
        }
    }
}
