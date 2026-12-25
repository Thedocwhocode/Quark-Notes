//! Filtros de uma linha, como `@trabalho & (até amanhã | atrasadas) & !p4`.
//!
//! A gramática é pequena: `|` (ou), `&` (e), `!` (não) e parênteses. Cada
//! termo entre os operadores é uma coisa que a tarefa tem ou não tem:
//! etiqueta, projeto, prioridade, uma data, "atrasadas", "sem data",
//! "feitas", "recorrentes", "7 dias" (os próximos sete), "até sexta" ou
//! um texto entre aspas para procurar no título. As palavras valem nos
//! quatro idiomas, como na entrada rápida.
//!
//! Tarefas concluídas só entram quando o filtro fala em "feitas"; as da
//! lixeira nunca entram. É a mesma lógica de uma gaveta de arquivo
//! morto: você só abre quando procura por ela de propósito.

use crate::Lang;
use crate::date::Date;
use crate::model::{Priority, Task};
use crate::words::{self, Rules, Token};

/// Profundidade máxima de parênteses e negações, contra filtros
/// patológicos que estourariam a pilha.
const MAX_DEPTH: usize = 64;

/// Por que um filtro não pôde ser lido.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FilterError {
    /// O filtro está vazio.
    #[error("empty filter")]
    Empty,
    /// Parêntese aberto sem fechar, ou fechado sem abrir.
    #[error("unbalanced parentheses")]
    Unbalanced,
    /// Um termo que não quer dizer nada conhecido.
    #[error("unknown filter term: {0}")]
    UnknownTerm(String),
    /// Um operador sem algo dos dois lados (`@a &`, `| p1`).
    #[error("operator without a term")]
    Dangling,
    /// Parênteses ou negações demais, um dentro do outro.
    #[error("filter nested too deeply")]
    TooDeep,
}

/// Uma condição simples sobre a tarefa.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Term {
    /// Tem esta etiqueta (comparada sem acento e sem caixa).
    Label(String),
    /// Está neste projeto ou num subprojeto dele.
    Project(String),
    /// Tem esta prioridade.
    Priority(Priority),
    /// O dia marcado passou.
    Overdue,
    /// Não tem dia marcado.
    NoDate,
    /// Está concluída.
    Done,
    /// Repete.
    Recurring,
    /// Marcada entre hoje e esta data, inclusive.
    Within(Date),
    /// Marcada até esta data (atrasadas inclusive).
    By(Date),
    /// Marcada exatamente neste dia.
    On(Date),
    /// O título contém este texto.
    Title(String),
}

/// A árvore do filtro.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Expr {
    /// Um termo.
    Term(Term),
    /// Não.
    Not(Box<Expr>),
    /// E, de todos os itens. Uma lista, e não uma árvore de pares, para
    /// que `a & b & … ` com milhares de termos não aprofunde a pilha.
    And(Vec<Expr>),
    /// Ou, de algum dos itens (lista pelo mesmo motivo).
    Or(Vec<Expr>),
}

/// Um filtro já lido, pronto para testar tarefas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    /// A árvore.
    expr: Expr,
    /// O dia em que foi lido ("hoje" e "atrasadas" contam dele).
    today: Date,
    /// O filtro fala em concluídas, então elas podem entrar.
    wants_done: bool,
}

/// Um pedaço do filtro: operador ou o texto de um termo.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// `&`.
    And,
    /// `|`.
    Or,
    /// `!`.
    Not,
    /// `(`.
    Open,
    /// `)`.
    Close,
    /// O texto entre operadores.
    Text(String),
}

/// Corta o filtro em operadores e textos; o que está entre aspas não é
/// operador.
fn pieces(src: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut quoted = false;
    let flush = |text: &mut String, out: &mut Vec<Piece>| {
        let t = text.trim();
        if !t.is_empty() {
            out.push(Piece::Text(t.to_owned()));
        }
        text.clear();
    };
    for c in src.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        let op = match c {
            _ if quoted => None,
            '&' => Some(Piece::And),
            '|' => Some(Piece::Or),
            '!' => Some(Piece::Not),
            '(' => Some(Piece::Open),
            ')' => Some(Piece::Close),
            _ => None,
        };
        match op {
            Some(p) => {
                flush(&mut text, &mut out);
                out.push(p);
            }
            None => text.push(c),
        }
    }
    flush(&mut text, &mut out);
    out
}

/// Palavras de "atrasadas".
const OVERDUE: &[&[&str]] = &[
    &["atrasadas"],
    &["atrasada"],
    &["atrasados"],
    &["atrasado"],
    &["vencidas"],
    &["vencidos"],
    &["overdue"],
    &["逾期"],
    &["过期"],
];

/// Palavras de "sem data".
const NO_DATE: &[&[&str]] = &[
    &["sem", "data"],
    &["no", "date"],
    &["sin", "fecha"],
    &["无日期"],
    &["没有日期"],
];

/// Palavras de "feitas".
const DONE: &[&[&str]] = &[
    &["feitas"],
    &["feitos"],
    &["concluidas"],
    &["concluidos"],
    &["done"],
    &["completed"],
    &["hechas"],
    &["completadas"],
    &["已完成"],
];

/// Palavras de "recorrentes".
const RECURRING: &[&[&str]] = &[
    &["recorrentes"],
    &["recurring"],
    &["recurrentes"],
    &["重复"],
];

/// Prefixos de "próximos N dias" (o número vem logo depois).
const WITHIN_PREFIX: &[&[&str]] = &[&["proximos"], &["next"], &["未来"]];

/// Palavras de prazo antes de uma data ("até", "by").
const BY_PREFIX: &[&[&str]] = &[
    &["ate"],
    &["until"],
    &["by"],
    &["hasta"],
    &["截至"],
    &["before"],
    &["antes", "de"],
];

/// Se a frase da tabela ocupa todos os pedaços.
fn whole(t: &[Token<'_>], table: &[&[&str]]) -> bool {
    words::longest(t, 0, table) == Some(t.len())
}

/// Uma data que ocupa todos os pedaços a partir de `i`.
fn date_to_end(t: &[Token<'_>], i: usize, today: Date, lang: Lang) -> Option<Date> {
    words::date_at(t, i, today, lang, Rules::Now)
        .filter(|m| i + m.len == t.len())
        .and_then(|m| m.date)
}

/// O termo de um texto entre operadores.
fn term(text: &str, today: Date, lang: Lang) -> Result<Term, FilterError> {
    let unknown = || FilterError::UnknownTerm(text.to_owned());
    if let Some(inner) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Ok(Term::Title(words::plain(inner)));
    }
    if let Some(name) = text.strip_prefix('@').filter(|n| !n.is_empty()) {
        return Ok(Term::Label(words::plain(name)));
    }
    if let Some(name) = text.strip_prefix('#').filter(|n| !n.is_empty()) {
        return Ok(Term::Project(words::plain(name.trim_matches('/'))));
    }
    let toks = words::tokenize(text);
    let t = &toks.list;
    let level = words::fold(text)
        .strip_prefix('p')
        .and_then(words::number)
        .and_then(Priority::from_level);
    if let Some(p) = level {
        return Ok(Term::Priority(p));
    }
    let simple = [
        (OVERDUE, Term::Overdue),
        (NO_DATE, Term::NoDate),
        (DONE, Term::Done),
        (RECURRING, Term::Recurring),
    ];
    if let Some((_, found)) = simple.into_iter().find(|(table, _)| whole(t, table)) {
        return Ok(found);
    }
    let skip = words::longest(t, 0, WITHIN_PREFIX).unwrap_or(0);
    let unit =
        words::word(t, skip + 1).filter(|w| matches!(*w, "dias" | "days" | "dia" | "day" | "天"));
    if let (Some(n), Some(_), true) = (
        words::word(t, skip).and_then(words::number),
        unit,
        skip + 2 == t.len(),
    ) {
        return Ok(Term::Within(today.add_days(i64::from(n))));
    }
    if let Some(p) = words::longest(t, 0, BY_PREFIX) {
        return date_to_end(t, p, today, lang)
            .map(Term::By)
            .ok_or_else(unknown);
    }
    if words::word(t, t.len().saturating_sub(1)) == Some("前") {
        let head = &t[..t.len() - 1];
        if let Some(d) = date_to_end(head, 0, today, lang) {
            return Ok(Term::By(d));
        }
    }
    date_to_end(t, 0, today, lang)
        .map(Term::On)
        .ok_or_else(unknown)
}

/// Lê os pedaços com precedência: `!` liga mais forte que `&`, que liga
/// mais forte que `|`.
struct Parser<'p> {
    /// Os pedaços.
    pieces: &'p [Piece],
    /// Onde a leitura está.
    pos: usize,
    /// Data de hoje.
    today: Date,
    /// Idioma de quem escreve.
    lang: Lang,
}

impl Parser<'_> {
    /// O próximo pedaço, sem consumir.
    fn peek(&self) -> Option<&Piece> {
        self.pieces.get(self.pos)
    }

    /// `a | b | c`.
    fn or(&mut self, depth: usize) -> Result<Expr, FilterError> {
        let mut items = vec![self.and(depth)?];
        while self.peek() == Some(&Piece::Or) {
            self.pos += 1;
            items.push(self.and(depth)?);
        }
        Ok(one_or(items, Expr::Or))
    }

    /// `a & b & c`.
    fn and(&mut self, depth: usize) -> Result<Expr, FilterError> {
        let mut items = vec![self.unary(depth)?];
        while self.peek() == Some(&Piece::And) {
            self.pos += 1;
            items.push(self.unary(depth)?);
        }
        Ok(one_or(items, Expr::And))
    }

    /// `!a`, `(…)` ou um termo.
    fn unary(&mut self, depth: usize) -> Result<Expr, FilterError> {
        if depth > MAX_DEPTH {
            return Err(FilterError::TooDeep);
        }
        let piece = self.peek().cloned();
        self.pos += 1;
        match piece {
            Some(Piece::Not) => Ok(Expr::Not(Box::new(self.unary(depth + 1)?))),
            Some(Piece::Open) => {
                let inner = self.or(depth + 1)?;
                if self.peek() != Some(&Piece::Close) {
                    return Err(FilterError::Unbalanced);
                }
                self.pos += 1;
                Ok(inner)
            }
            Some(Piece::Text(text)) => term(&text, self.today, self.lang).map(Expr::Term),
            Some(Piece::Close) => Err(FilterError::Unbalanced),
            Some(Piece::And | Piece::Or) | None => Err(FilterError::Dangling),
        }
    }
}

/// O único item sozinho, ou a lista inteira embrulhada em `wrap`.
fn one_or(mut items: Vec<Expr>, wrap: fn(Vec<Expr>) -> Expr) -> Expr {
    if items.len() == 1 {
        items.pop().expect("um item")
    } else {
        wrap(items)
    }
}

/// Se a árvore menciona concluídas em algum lugar.
fn mentions_done(expr: &Expr) -> bool {
    match expr {
        Expr::Term(t) => *t == Term::Done,
        Expr::Not(e) => mentions_done(e),
        Expr::And(items) | Expr::Or(items) => items.iter().any(mentions_done),
    }
}

impl Filter {
    /// Lê um filtro. `today` resolve "hoje", "amanhã" e "7 dias".
    pub fn parse(src: &str, today: Date, lang: Lang) -> Result<Filter, FilterError> {
        let pieces = pieces(src);
        if pieces.is_empty() {
            return Err(FilterError::Empty);
        }
        let mut parser = Parser {
            pieces: &pieces,
            pos: 0,
            today,
            lang,
        };
        let expr = parser.or(0)?;
        match parser.peek() {
            None => Ok(Filter {
                wants_done: mentions_done(&expr),
                expr,
                today,
            }),
            Some(Piece::Close) => Err(FilterError::Unbalanced),
            Some(_) => Err(FilterError::Dangling),
        }
    }

    /// Se a tarefa passa no filtro.
    pub fn matches(&self, task: &Task) -> bool {
        let eligible = task.trashed_on.is_none() && (self.wants_done || task.done_on.is_none());
        eligible && self.holds(&self.expr, task)
    }

    /// Avalia um nó da árvore.
    fn holds(&self, expr: &Expr, task: &Task) -> bool {
        match expr {
            Expr::Term(term) => self.test(term, task),
            Expr::Not(e) => !self.holds(e, task),
            Expr::And(items) => items.iter().all(|e| self.holds(e, task)),
            Expr::Or(items) => items.iter().any(|e| self.holds(e, task)),
        }
    }

    /// Testa um termo.
    fn test(&self, term: &Term, task: &Task) -> bool {
        let due = task.due;
        match term {
            Term::Label(l) => task.labels.iter().any(|x| words::plain(x) == *l),
            Term::Project(p) => task.project.as_deref().map(words::plain).is_some_and(|q| {
                q == *p
                    || q.strip_prefix(p.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }),
            Term::Priority(p) => task.priority == *p,
            Term::Overdue => task.done_on.is_none() && due.is_some_and(|d| d < self.today),
            Term::NoDate => due.is_none(),
            Term::Done => task.done_on.is_some(),
            Term::Recurring => task.repeat.is_some(),
            Term::Within(end) => due.is_some_and(|d| d >= self.today && d <= *end),
            Term::By(end) => due.is_some_and(|d| d <= *end),
            Term::On(day) => due == Some(*day),
            Term::Title(text) => words::plain(&task.title).contains(text.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repeat::{Every, Repeat};
    use crate::test_day as d;
    use proptest::prelude::*;

    /// Segunda-feira, 7 de dezembro de 2026.
    fn today() -> Date {
        d(2026, 12, 7)
    }

    fn task(title: &str, due: Option<Date>) -> Task {
        Task {
            id: title.to_owned(),
            title: title.to_owned(),
            due,
            ..Task::default()
        }
    }

    /// Os títulos das tarefas que passam no filtro.
    fn hits(src: &str, lang: Lang, tasks: &[Task]) -> Vec<String> {
        let f = Filter::parse(src, today(), lang).unwrap_or_else(|e| panic!("{src}: {e}"));
        tasks
            .iter()
            .filter(|t| f.matches(t))
            .map(|t| t.title.clone())
            .collect()
    }

    fn sample() -> Vec<Task> {
        let mut tese = task("Escrever capítulo", Some(d(2026, 12, 7)));
        tese.project = Some("Tese/Cap2".to_owned());
        tese.labels = vec!["Escrita".to_owned()];
        tese.priority = Priority::P1;
        let mut late = task("Pagar conta", Some(d(2026, 12, 1)));
        late.labels = vec!["casa".to_owned()];
        let mut gym = task("Academia", Some(d(2026, 12, 9)));
        gym.repeat = Some(Repeat::new(Every::Days { n: 2 }));
        let mut done = task("Ler artigo", Some(d(2026, 12, 7)));
        done.done_on = Some(d(2026, 12, 7));
        let mut trashed = task("Velha", Some(d(2026, 12, 7)));
        trashed.trashed_on = Some(d(2026, 12, 2));
        let mut other = task("Revisar tese antiga", Some(d(2026, 12, 20)));
        other.project = Some("Teses".to_owned());
        vec![
            tese,
            late,
            gym,
            done,
            trashed,
            other,
            task("Ideia solta", None),
        ]
    }

    #[test]
    fn terms_one_by_one() {
        let s = sample();
        assert_eq!(hits("hoje", Lang::Pt, &s), ["Escrever capítulo"]);
        assert_eq!(hits("today", Lang::En, &s), ["Escrever capítulo"]);
        assert_eq!(hits("@escrita", Lang::Pt, &s), ["Escrever capítulo"]);
        assert_eq!(hits("#tese", Lang::Pt, &s), ["Escrever capítulo"]);
        assert_eq!(hits("#Tese/Cap2", Lang::Pt, &s), ["Escrever capítulo"]);
        assert_eq!(hits("p1", Lang::Pt, &s), ["Escrever capítulo"]);
        assert_eq!(hits("atrasadas", Lang::Pt, &s), ["Pagar conta"]);
        assert_eq!(hits("逾期", Lang::Zh, &s), ["Pagar conta"]);
        assert_eq!(hits("sem data", Lang::Pt, &s), ["Ideia solta"]);
        assert_eq!(hits("sin fecha", Lang::Es, &s), ["Ideia solta"]);
        assert_eq!(hits("feitas", Lang::Pt, &s), ["Ler artigo"]);
        assert_eq!(hits("recurring", Lang::En, &s), ["Academia"]);
        assert_eq!(
            hits("7 dias", Lang::Pt, &s),
            ["Escrever capítulo", "Academia"]
        );
        assert_eq!(
            hits("next 7 days", Lang::En, &s),
            ["Escrever capítulo", "Academia"]
        );
        assert_eq!(
            hits("未来7天", Lang::Zh, &s),
            ["Escrever capítulo", "Academia"]
        );
        assert_eq!(
            hits("até quarta", Lang::Pt, &s),
            ["Escrever capítulo", "Pagar conta", "Academia"]
        );
        assert_eq!(
            hits("周三前", Lang::Zh, &s),
            ["Escrever capítulo", "Pagar conta", "Academia"]
        );
        assert_eq!(hits("20/12", Lang::Pt, &s), ["Revisar tese antiga"]);
        assert_eq!(hits("\"tese\"", Lang::Pt, &s), ["Revisar tese antiga"]);
        assert_eq!(
            hits("by tomorrow | no date", Lang::En, &s),
            ["Escrever capítulo", "Pagar conta", "Ideia solta"]
        );
        assert_eq!(
            hits("hasta mañana & vencidas", Lang::Es, &s),
            ["Pagar conta"]
        );
        assert_eq!(
            hits("截至明天 & !逾期", Lang::Zh, &s),
            ["Escrever capítulo"]
        );
    }

    #[test]
    fn operators_and_precedence() {
        let s = sample();
        assert_eq!(
            hits("hoje | atrasadas", Lang::Pt, &s),
            ["Escrever capítulo", "Pagar conta"]
        );
        assert_eq!(
            hits("!sem data & !#tese & até 31/12", Lang::Pt, &s),
            ["Pagar conta", "Academia", "Revisar tese antiga"]
        );
        // "&" liga mais forte que "|": p1 | (@casa & hoje) → só a p1.
        assert_eq!(
            hits("p1 | @casa & hoje", Lang::Pt, &s),
            ["Escrever capítulo"]
        );
        assert_eq!(hits("(p1 | @casa) & !hoje", Lang::Pt, &s), ["Pagar conta"]);
        assert_eq!(
            hits("feitas | hoje", Lang::Pt, &s),
            ["Escrever capítulo", "Ler artigo"]
        );
        assert_eq!(hits("\"a | b\"", Lang::Pt, &s), Vec::<String>::new());
    }

    #[test]
    fn long_flat_chains_and_names_with_weekdays() {
        let s = sample();
        // Cem mil termos lado a lado não aprofundam a pilha.
        let long = vec!["p1"; 100_000].join(" | ");
        assert_eq!(hits(&long, Lang::Pt, &s), ["Escrever capítulo"]);
        let long = vec!["!p4"; 100_000].join(" & ");
        assert_eq!(hits(&long, Lang::Pt, &s), ["Escrever capítulo"]);
        let dangling = format!("{} &", vec!["p1"; 100_000].join(" & "));
        assert_eq!(
            Filter::parse(&dangling, today(), Lang::Pt).unwrap_err(),
            FilterError::Dangling
        );
        // Um nome com "-feira" é comparado inteiro, como foi escrito.
        let mut feira = task("Comprar pão", None);
        feira.project = Some("Segunda-feira/Compras".to_owned());
        feira.labels = vec!["sexta-feira".to_owned()];
        let one = [feira];
        assert_eq!(hits("#segunda-feira", Lang::Pt, &one), ["Comprar pão"]);
        assert_eq!(hits("@sexta-feira", Lang::Pt, &one), ["Comprar pão"]);
        assert_eq!(hits("#segunda", Lang::Pt, &one), Vec::<String>::new());
    }

    #[test]
    fn broken_filters_say_why() {
        let err = |src: &str| Filter::parse(src, today(), Lang::Pt).unwrap_err();
        assert_eq!(err(""), FilterError::Empty);
        assert_eq!(err("   "), FilterError::Empty);
        assert_eq!(err("(hoje"), FilterError::Unbalanced);
        assert_eq!(err("hoje)"), FilterError::Unbalanced);
        assert_eq!(err(")"), FilterError::Unbalanced);
        assert_eq!(err("hoje &"), FilterError::Dangling);
        assert_eq!(err("| hoje"), FilterError::Dangling);
        assert_eq!(err("hoje (p1)"), FilterError::Dangling);
        assert_eq!(err("banana"), FilterError::UnknownTerm("banana".to_owned()));
        assert_eq!(
            err("até banana"),
            FilterError::UnknownTerm("até banana".to_owned())
        );
        assert_eq!(err(&"(".repeat(100)), FilterError::TooDeep);
        assert_eq!(err(&"!".repeat(100)), FilterError::TooDeep);
    }

    proptest! {
        #[test]
        fn any_filter_text_is_read_or_refused_without_panicking(src in "[()!&|@#p0-9a-z \"]{0,40}") {
            if let Ok(f) = Filter::parse(&src, today(), Lang::Pt) {
                for t in sample() {
                    let _ = f.matches(&t);
                }
            }
        }
    }
}
