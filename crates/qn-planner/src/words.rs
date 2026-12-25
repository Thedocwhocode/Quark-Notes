//! As palavras que a entrada rápida e os filtros reconhecem, nos quatro
//! idiomas.
//!
//! Funciona como um leitor que passa o dedo pela frase: primeiro a frase
//! vira uma fila de pedaços (palavras, números, ideogramas), depois cada
//! reconhecedor olha a partir de uma posição e diz "daqui até ali é uma
//! data" (ou hora, duração, repetição). Quem chama decide a ordem e o que
//! fazer com cada achado.
//!
//! O chinês não separa palavras com espaço, então os trechos em
//! ideogramas são cortados pela palavra-chave mais longa que começa em
//! cada ponto (今天, 下周一, 每个工作日…); o resto vira um pedaço só.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::Lang;
use crate::date::{Date, Time, Weekday};
use crate::repeat::Every;

/// Um pedaço da frase.
#[derive(Debug, Clone)]
pub(crate) struct Token<'a> {
    /// O texto como foi escrito.
    pub raw: &'a str,
    /// O texto dobrado: minúsculo, sem acento, sem pontuação no fim.
    pub norm: String,
    /// Início e fim em bytes na frase original.
    pub span: (usize, usize),
    /// Veio de dentro de aspas: é texto, não comando.
    pub literal: bool,
    /// É um trecho em ideogramas.
    pub cjk: bool,
}

/// A frase cortada em pedaços, mais a posição das aspas (que somem do
/// título, mas cujo conteúdo fica).
#[derive(Debug, Clone)]
pub(crate) struct Tokens<'a> {
    /// Os pedaços, na ordem da frase.
    pub list: Vec<Token<'a>>,
    /// Onde estavam as aspas, em bytes.
    pub quote_marks: Vec<(usize, usize)>,
}

/// Palavras-chave em chinês usadas para cortar trechos de ideogramas.
const ZH_KEYWORDS: &[&str] = &[
    "今天",
    "明天",
    "后天",
    "下周一",
    "下周二",
    "下周三",
    "下周四",
    "下周五",
    "下周六",
    "下周日",
    "下周天",
    "下周",
    "周一",
    "周二",
    "周三",
    "周四",
    "周五",
    "周六",
    "周日",
    "周天",
    "星期一",
    "星期二",
    "星期三",
    "星期四",
    "星期五",
    "星期六",
    "星期日",
    "星期天",
    "星期",
    "每个工作日",
    "工作日",
    "每天",
    "每日",
    "每周一",
    "每周二",
    "每周三",
    "每周四",
    "每周五",
    "每周六",
    "每周日",
    "每周天",
    "每周",
    "每星期一",
    "每星期二",
    "每星期三",
    "每星期四",
    "每星期五",
    "每星期六",
    "每星期日",
    "每星期天",
    "每星期",
    "每个月",
    "每月",
    "每年",
    "完成后",
    "直到",
    "截至",
    "为止",
    "逾期",
    "过期",
    "无日期",
    "没有日期",
    "已完成",
    "重复",
    "上午",
    "早上",
    "中午",
    "下午",
    "晚上",
    "半小时",
    "个小时",
    "小时",
    "分钟",
    "个月",
    "未来",
    "每",
    "周",
    "点",
    "半",
    "分",
    "天",
    "月",
    "年",
    "日",
    "号",
    "后",
    "前",
    "和",
];

/// Se o caractere é um ideograma (ou kana) que se escreve sem espaços.
fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

/// Pontuação chinesa que separa pedaços como um espaço.
fn is_cjk_punct(c: char) -> bool {
    matches!(
        c,
        '，' | '。' | '、' | '；' | '：' | '！' | '？' | '（' | '）' | '【' | '】'
    )
}

/// A aspa que fecha a que abre em `c`, se `c` abre uma.
fn closing_quote(c: char) -> Option<char> {
    match c {
        '"' => Some('"'),
        '“' => Some('”'),
        '「' => Some('」'),
        '«' => Some('»'),
        _ => None,
    }
}

/// Só sem acento e em minúsculas, nada mais: para comparar nomes que o
/// usuário escolheu (#segunda-feira/compras continua segunda-feira), e,
/// fora daqui, as palavras de uma pergunta com as de uma nota como o índice
/// de palavras as compara (sem acento).
pub fn plain(s: &str) -> String {
    s.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Dobra um texto para reconhecer palavras: como [`plain`], e ainda tira
/// pontuação das pontas e o "-feira" dos dias da semana.
pub(crate) fn fold(s: &str) -> String {
    let lower = plain(s);
    let trimmed = lower
        .trim_end_matches([',', ';', '.', '!', '?', ':', ')'])
        .trim_start_matches(['(', '¡', '¿']);
    trimmed.strip_suffix("-feira").unwrap_or(trimmed).to_owned()
}

impl<'a> Tokens<'a> {
    /// Acrescenta um pedaço com o texto `input[start..end]`.
    fn push(&mut self, input: &'a str, start: usize, end: usize, literal: bool) {
        let raw = &input[start..end];
        self.list.push(Token {
            raw,
            norm: fold(raw),
            span: (start, end),
            literal,
            cjk: raw.chars().next().is_some_and(is_cjk),
        });
    }

    /// Corta um trecho de ideogramas pela palavra-chave mais longa em cada
    /// ponto; o que não é palavra-chave fica junto num pedaço só.
    fn push_cjk(&mut self, input: &'a str, start: usize, end: usize) {
        let mut pos = start;
        let mut plain = start;
        while pos < end {
            let rest = &input[pos..end];
            let hit = ZH_KEYWORDS
                .iter()
                .filter(|k| rest.starts_with(**k))
                .map(|k| k.len())
                .max();
            match hit {
                Some(len) => {
                    if plain < pos {
                        self.push(input, plain, pos, false);
                    }
                    self.push(input, pos, pos + len, false);
                    pos += len;
                    plain = pos;
                }
                None => pos += rest.chars().next().map_or(1, char::len_utf8),
            }
        }
        if plain < end {
            self.push(input, plain, end, false);
        }
    }

    /// Acrescenta uma sequência sem espaços, separando os trechos em
    /// ideogramas do resto ("3点" vira "3" e "点"). Marcadores (`#`, `@`)
    /// ficam inteiros, mesmo com ideogramas dentro.
    fn push_run(&mut self, input: &'a str, start: usize, end: usize) {
        let run = &input[start..end];
        if run.starts_with(['#', '@']) {
            self.push(input, start, end, false);
            return;
        }
        let mut seg_start = start;
        let mut seg_cjk = run.chars().next().is_some_and(is_cjk);
        for (off, c) in run.char_indices() {
            if is_cjk(c) != seg_cjk {
                self.push_segment(input, seg_start, start + off, seg_cjk);
                seg_start = start + off;
                seg_cjk = !seg_cjk;
            }
        }
        self.push_segment(input, seg_start, end, seg_cjk);
    }

    /// Um trecho homogêneo: ideogramas são cortados, o resto vira um pedaço.
    fn push_segment(&mut self, input: &'a str, start: usize, end: usize, cjk: bool) {
        if cjk {
            self.push_cjk(input, start, end);
        } else if start < end {
            self.push(input, start, end, false);
        }
    }
}

/// Se o caractere `k` abre aspas que fecham mais adiante: a posição e o
/// caractere de fechamento. Uma aspa sem par ("5\" de tela") é só texto.
/// `last` guarda a última posição de cada aspa de fechamento, para que uma
/// linha cheia de aspas sem par não vire uma busca quadrática.
fn matching_quote(
    chars: &[(usize, char)],
    k: usize,
    last: &[(char, usize)],
) -> Option<(usize, char)> {
    let q = closing_quote(chars[k].1)?;
    let after = last.iter().any(|(c, at)| *c == q && *at > k);
    after
        .then(|| {
            (k + 1..chars.len())
                .find(|j| chars[*j].1 == q)
                .map(|j| (j, q))
        })
        .flatten()
}

/// Corta a frase em pedaços.
pub(crate) fn tokenize(input: &str) -> Tokens<'_> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let byte_at = |k: usize| chars.get(k).map_or(input.len(), |(b, _)| *b);
    let last: Vec<(char, usize)> = ['"', '”', '」', '»']
        .into_iter()
        .filter_map(|q| chars.iter().rposition(|(_, c)| *c == q).map(|k| (q, k)))
        .collect();
    let mut out = Tokens {
        list: Vec::new(),
        quote_marks: Vec::new(),
    };
    let mut k = 0;
    while k < chars.len() {
        let (pos, c) = chars[k];
        if c.is_whitespace() || is_cjk_punct(c) {
            k += 1;
            continue;
        }
        if let Some((j, q)) = matching_quote(&chars, k, &last) {
            out.quote_marks.push((pos, pos + c.len_utf8()));
            if byte_at(k + 1) < byte_at(j) {
                out.push(input, byte_at(k + 1), byte_at(j), true);
            }
            out.quote_marks
                .push((byte_at(j), byte_at(j) + q.len_utf8()));
            k = j + 1;
            continue;
        }
        let start = k;
        k += 1;
        while k < chars.len() {
            let c = chars[k].1;
            if c.is_whitespace() || is_cjk_punct(c) || matching_quote(&chars, k, &last).is_some() {
                break;
            }
            k += 1;
        }
        out.push_run(input, byte_at(start), byte_at(k));
    }
    out
}

/// O texto dobrado do pedaço `i`, se existe e não está entre aspas.
pub(crate) fn word<'t>(t: &'t [Token<'_>], i: usize) -> Option<&'t str> {
    t.get(i)
        .filter(|tok| !tok.literal)
        .map(|tok| tok.norm.as_str())
}

/// Um número inteiro curto escrito só com algarismos.
pub(crate) fn number(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// O número do pedaço `i`.
fn number_at(t: &[Token<'_>], i: usize) -> Option<u32> {
    word(t, i).and_then(number)
}

/// Se os pedaços a partir de `i` são exatamente estas palavras.
pub(crate) fn seq(t: &[Token<'_>], i: usize, words: &[&str]) -> bool {
    words
        .iter()
        .enumerate()
        .all(|(k, w)| word(t, i + k) == Some(*w))
}

/// O tamanho da frase mais longa da tabela que começa em `i`.
pub(crate) fn longest(t: &[Token<'_>], i: usize, table: &[&[&str]]) -> Option<usize> {
    table.iter().filter(|p| seq(t, i, p)).map(|p| p.len()).max()
}

/// Se o pedaço `i` é uma das palavras.
fn is_one_of(t: &[Token<'_>], i: usize, words: &[&str]) -> bool {
    word(t, i).is_some_and(|w| words.contains(&w))
}

/// Dias da semana nos quatro idiomas, já dobrados.
const WEEKDAY_WORDS: &[(&str, Weekday)] = &[
    ("segunda", Weekday::Mon),
    ("terca", Weekday::Tue),
    ("quarta", Weekday::Wed),
    ("quinta", Weekday::Thu),
    ("sexta", Weekday::Fri),
    ("sabado", Weekday::Sat),
    ("domingo", Weekday::Sun),
    ("monday", Weekday::Mon),
    ("tuesday", Weekday::Tue),
    ("wednesday", Weekday::Wed),
    ("thursday", Weekday::Thu),
    ("friday", Weekday::Fri),
    ("saturday", Weekday::Sat),
    ("sunday", Weekday::Sun),
    ("lunes", Weekday::Mon),
    ("martes", Weekday::Tue),
    ("miercoles", Weekday::Wed),
    ("jueves", Weekday::Thu),
    ("viernes", Weekday::Fri),
    ("周一", Weekday::Mon),
    ("周二", Weekday::Tue),
    ("周三", Weekday::Wed),
    ("周四", Weekday::Thu),
    ("周五", Weekday::Fri),
    ("周六", Weekday::Sat),
    ("周日", Weekday::Sun),
    ("周天", Weekday::Sun),
    ("星期一", Weekday::Mon),
    ("星期二", Weekday::Tue),
    ("星期三", Weekday::Wed),
    ("星期四", Weekday::Thu),
    ("星期五", Weekday::Fri),
    ("星期六", Weekday::Sat),
    ("星期日", Weekday::Sun),
    ("星期天", Weekday::Sun),
];

/// O dia da semana de uma palavra, aceitando o plural ("segundas").
fn weekday_of(s: &str) -> Option<(Weekday, bool)> {
    let find = |w: &str| {
        WEEKDAY_WORDS
            .iter()
            .find(|(name, _)| *name == w)
            .map(|(_, d)| *d)
    };
    find(s)
        .map(|d| (d, false))
        .or_else(|| s.strip_suffix('s').and_then(find).map(|d| (d, true)))
}

/// O dia da semana de "下周X" (a semana que vem) ou "每周X" (toda semana).
fn zh_prefixed_weekday(s: &str, prefix: &str) -> Option<Weekday> {
    s.strip_prefix(prefix).and_then(weekday_of).map(|(d, _)| d)
}

/// Unidade de tempo de um intervalo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    /// Dias.
    Day,
    /// Semanas.
    Week,
    /// Meses.
    Month,
    /// Anos.
    Year,
}

/// A unidade de uma palavra ("dias", "weeks", "个月"…).
fn unit_of(s: &str) -> Option<Unit> {
    match s {
        "dia" | "dias" | "day" | "days" | "天" => Some(Unit::Day),
        "semana" | "semanas" | "week" | "weeks" | "周" | "星期" => Some(Unit::Week),
        "mes" | "meses" | "month" | "months" | "个月" | "月" => Some(Unit::Month),
        "ano" | "anos" | "year" | "years" | "年" => Some(Unit::Year),
        _ => None,
    }
}

/// `n` unidades depois de `from`.
fn shift(from: Date, n: u32, unit: Unit) -> Date {
    match unit {
        Unit::Day => from.add_days(i64::from(n)),
        Unit::Week => from.add_days(7 * i64::from(n)),
        Unit::Month => from.add_months(n, from.day()),
        Unit::Year => from.add_months(n.saturating_mul(12), from.day()),
    }
}

/// Uma data achada na frase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DateMatch {
    /// Quantos pedaços ela ocupa, com as palavras de ligação.
    pub len: usize,
    /// Quantos desses pedaços são palavras de ligação antes dela.
    pub skip: usize,
    /// A data; `None` quando parece data mas o dia não existe (31/02).
    pub date: Option<Date>,
    /// Um dia da semana sozinho, sem "na", "next" ou "toda" antes: pode
    /// ser só uma palavra ("segunda versão") e quem chama decide.
    pub bare: bool,
    /// O dia do mês pedido em palavras ("dia 31", "31号"), que pode ser
    /// maior que o da data num mês curto: "todo mês no dia 31" segue no 31.
    pub day: Option<u32>,
}

/// Palavras de ligação que podem vir antes de uma data e somem com ela.
const FILLERS: &[&str] = &[
    "na", "no", "nesta", "neste", "nessa", "nesse", "esta", "este", "em", "para", "pra", "o", "a",
    "on", "this", "by", "for", "the", "el", "la", "al", "在", "于",
];

/// "Depois de amanhã" nos quatro idiomas.
const AFTER_TOMORROW: &[&[&str]] = &[
    &["depois", "de", "amanha"],
    &["day", "after", "tomorrow"],
    &["pasado", "manana"],
    &["后天"],
];

/// "Semana que vem" nos quatro idiomas.
const NEXT_WEEK: &[&[&str]] = &[
    &["semana", "que", "vem"],
    &["proxima", "semana"],
    &["next", "week"],
    &["semana", "que", "viene"],
    &["下周"],
];

/// Prefixos de "daqui a N dias".
const IN_PREFIX: &[&[&str]] = &[
    &["em"],
    &["in"],
    &["en"],
    &["dentro", "de"],
    &["daqui", "a"],
];

/// As regras de leitura de uma versão, da mais antiga para a de agora. As
/// antigas só servem para saber que título uma linha tinha antes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rules {
    /// Até a v0.10.31.
    V31,
    /// Da v0.10.32 à v0.10.33.
    V33,
    /// As de agora: mês por extenso e ordinais.
    Now,
}

/// Dias da semana que em português também são ordinais ou frações, já
/// dobrados ("segunda versão", "terça parte").
const ORDINAL_WEEKDAYS: &[&str] = &["segunda", "terca", "quarta", "quinta", "sexta"];

/// Substantivos que, logo depois de um desses, dizem que ele é um ordinal
/// mesmo com "na" ou "para a" antes ("na segunda versão"). Ficam de fora os
/// que também combinam com um dia ("na quinta reunião com Ana", "na sexta
/// prova"), já dobrados.
const ORDINAL_NOUNS: &[&str] = &[
    "versao",
    "edicao",
    "via",
    "parte",
    "fase",
    "etapa",
    "vez",
    "rodada",
    "serie",
    "semana",
    "turma",
    "lista",
    "dose",
    "opcao",
    "tentativa",
    "pagina",
    "secao",
    "unidade",
    "temporada",
    "coluna",
    "linha",
    "metade",
    "camada",
    "chamada",
    "questao",
    "figura",
    "tabela",
    "hipotese",
    "onda",
    "geracao",
    "posicao",
    "colocacao",
    "categoria",
    "capa",
];

/// Se o pedaço `i` é um dia da semana que pode ser ordinal: "quinta", mas
/// não "quinta-feira" nem "quintas".
fn maybe_ordinal(t: &[Token<'_>], i: usize) -> bool {
    is_one_of(t, i, ORDINAL_WEEKDAYS) && !t[i].raw.to_lowercase().contains("feira")
}

/// Uma data a partir do pedaço `i`, aceitando até duas palavras de ligação
/// antes ("para o dia 5").
pub(crate) fn date_at(
    t: &[Token<'_>],
    i: usize,
    today: Date,
    lang: Lang,
    rules: Rules,
) -> Option<DateMatch> {
    for skip in 0..=2 {
        if skip > 0 && !is_one_of(t, i + skip - 1, FILLERS) {
            return None;
        }
        let at = i + skip;
        let ordinal = rules == Rules::Now && maybe_ordinal(t, at);
        if ordinal && is_one_of(t, at + 1, ORDINAL_NOUNS) {
            return None;
        }
        if let Some(m) = date_core(t, at, today, lang, rules) {
            // Só o artigo antes ("a quinta edição") não faz do ordinal uma
            // data: ele segue solto, e quem chama decide.
            let article = ordinal && skip == 1 && word(t, i) == Some("a");
            return Some(DateMatch {
                len: m.len + skip,
                skip,
                bare: m.bare && (skip == 0 || article),
                ..m
            });
        }
    }
    None
}

/// O próximo `w` a partir de hoje: hoje mesmo conta, a menos que
/// `strictly` peça o seguinte.
fn next_weekday(today: Date, w: Weekday, strictly: bool) -> Date {
    let ahead = (7 + w.index() - today.weekday().index()) % 7;
    let ahead = if ahead == 0 && strictly { 7 } else { ahead };
    today.add_days(i64::from(ahead))
}

/// Um dia do mês: neste mês se ainda não passou, senão no seguinte.
fn day_of_month(today: Date, day: u32) -> Date {
    let this = today.add_months(0, day);
    if this >= today {
        this
    } else {
        today.add_months(1, day)
    }
}

/// Dia e mês sem ano: este ano se ainda não passou, senão o próximo. Nada
/// quando o dia não existe lá (29/02), em vez de uma data que já passou.
fn month_day(today: Date, month: u32, day: u32) -> Option<Date> {
    let (y, _, _) = today.ymd();
    let this = Date::from_ymd(y, month, day);
    match this {
        Some(d) if d >= today => Some(d),
        _ => Date::from_ymd(y + 1, month, day),
    }
}

/// Uma data com algarismos: 31/12, 31/12/2026, 12/31 em inglês ou
/// 2026-12-31. `Some(None)` quando tem forma de data mas não existe.
fn numeric_date(s: &str, today: Date, lang: Lang) -> Option<Option<Date>> {
    if s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        return s
            .split('-')
            .all(|p| number(p).is_some())
            .then(|| s.parse().ok());
    }
    let parts: Vec<&str> = s.split('/').collect();
    if !(2..=3).contains(&parts.len()) || parts[..2].iter().any(|p| p.len() > 2) {
        return None;
    }
    let nums: Vec<u32> = parts.iter().map(|p| number(p)).collect::<Option<_>>()?;
    let (day, month) = if lang == Lang::En {
        (nums[1], nums[0])
    } else {
        (nums[0], nums[1])
    };
    let date = match (nums.get(2), parts.get(2).map(|p| p.len())) {
        (Some(y), Some(2)) => Date::from_ymd(2000 + *y as i32, month, day),
        (Some(y), Some(4)) => Date::from_ymd(*y as i32, month, day),
        (Some(_), _) => None,
        (None, _) => month_day(today, month, day),
    };
    Some(date)
}

/// Os meses em inglês, a língua que põe o mês antes do dia ("March 15").
const ENGLISH_MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// O mês de um nome por extenso em português, inglês ou espanhol, já
/// dobrado.
fn month_of(s: &str) -> Option<u32> {
    const NAMES: [&[&str]; 12] = [
        &["janeiro", "january", "enero"],
        &["fevereiro", "february", "febrero"],
        &["marco", "march", "marzo"],
        &["abril", "april"],
        &["maio", "may", "mayo"],
        &["junho", "june", "junio"],
        &["julho", "july", "julio"],
        &["agosto", "august"],
        &["setembro", "september", "septiembre", "setiembre"],
        &["outubro", "october", "octubre"],
        &["novembro", "november", "noviembre"],
        &["dezembro", "december", "diciembre"],
    ];
    (1..)
        .zip(NAMES)
        .find(|(_, n)| n.contains(&s))
        .map(|(m, _)| m)
}

/// O dia do mês do pedaço `i`: "15", "1º", "1o", "15th" ou "primeiro".
fn month_day_number(t: &[Token<'_>], i: usize) -> Option<u32> {
    written_day(t, i).filter(|n| *n <= 31)
}

/// Como `month_day_number`, mas aceita um dia que nenhum mês tem ("32").
fn written_day(t: &[Token<'_>], i: usize) -> Option<u32> {
    let s = word(t, i)?;
    if matches!(s, "primeiro" | "primero") {
        return Some(1);
    }
    let (n, tail) = lead_digits(s)?;
    let day = matches!(tail, "" | "º" | "°" | "o" | "st" | "nd" | "rd" | "th");
    (day && (1..=99).contains(&n)).then_some(n)
}

/// Palavras que juntam dois dias num intervalo ou numa lista ("15 a 20 de
/// março", "15 e 16 de março").
const SPAN: &[&str] = &[
    "a", "ao", "al", "ate", "to", "-", "–", "e", "y", "and", "ou", "o", "or", "&",
];

/// Se o pedaço `i` abre "dia 15 a 20 de março": o mês está escrito, então
/// "dia 15" sozinho seria o dia 15 do mês errado.
fn opens_a_span(t: &[Token<'_>], i: usize) -> bool {
    is_one_of(t, i, &["dia", "dias", "day", "days"])
        && month_day_number(t, i + 1).is_some()
        && is_one_of(t, i + 2, SPAN)
        && month_day_number(t, i + 3).is_some()
        && word(t, i + 4 + usize::from(is_one_of(t, i + 4, &["de", "of"])))
            .and_then(month_of)
            .is_some()
}

/// O que há num pedaço que pode abrir um dia com o mês por extenso.
enum NamedMonth {
    /// Uma data.
    Date(DateMatch),
    /// Um dia escrito que não marca a tarefa: parte de um intervalo ou de
    /// uma lista, ou um ano do passado ("a revolta de 15 de março de
    /// 1964"). Fica todo no título; "dia 15" sozinho seria outro dia.
    Text,
    /// Nada disso.
    No,
}

/// Se antes do pedaço `end` termina um dia, um mês ou o ano de um mês
/// ("15", "15 de março", "15 de março de 2027").
fn date_ends_before(t: &[Token<'_>], end: usize) -> bool {
    let month = |i: usize| word(t, i).and_then(month_of).is_some();
    let Some(last) = end.checked_sub(1) else {
        return false;
    };
    let year = number_at(t, last).is_some_and(|y| (1000..=9999).contains(&y));
    let of = usize::from(last >= 1 && is_one_of(t, last - 1, &["de", "del", "of"]));
    month(last)
        || month_day_number(t, last).is_some()
        || year && last.checked_sub(of + 1).is_some_and(month)
}

/// Uma data com o mês por extenso: "15 de março", "dia 1º de maio de 2027",
/// "15th of March", "March 15, 2027".
fn named_month(t: &[Token<'_>], i: usize, today: Date) -> NamedMonth {
    let j = i + usize::from(is_one_of(t, i, &["dia", "day"]));
    let month_at = |k: usize| word(t, k).and_then(month_of);
    let (day, month, at, joined, mut end) = if let Some(day) = written_day(t, j) {
        let of = usize::from(is_one_of(t, j + 1, &["de", "of"]));
        let at = j + 1 + of;
        let Some(month) = month_at(at) else {
            return NamedMonth::No;
        };
        (day, month, at, of == 1, at + 1)
    } else {
        // O mês antes do dia só se escreve em inglês.
        let english = is_one_of(t, j, ENGLISH_MONTHS);
        match (month_at(j), written_day(t, j + 1)) {
            (Some(month), Some(day)) if english => (day, month, j, false, j + 2),
            _ => return NamedMonth::No,
        }
    };
    let raw = t[at].raw;
    // "Marco" é também um nome e "marco teórico": sem "de" antes, só com
    // cedilha é o mês.
    if !joined && word(t, at) == Some("marco") && !raw.to_lowercase().contains('ç') {
        return NamedMonth::No;
    }
    // Com "de" ou uma vírgula antes, o número é o ano, qualquer que seja.
    // Solto, só um ano próximo: "15 de março 2000 palavras" não tem ano.
    let of = usize::from(is_one_of(t, end, &["de", "del", "of"]));
    let written = of == 1 || t[end - 1].raw.ends_with(',');
    let now = today.ymd().0;
    let year = number_at(t, end + of)
        .filter(|y| (1000..=9999).contains(y))
        .map(|y| y as i32)
        .filter(|y| written || (now - 1..=now + 20).contains(y));
    if year.is_some() {
        end += of + 1;
    }
    // "32 de fevereiro" é um dia escrito errado; "March 50 miles", uma conta.
    if day > 31 && !joined && end < t.len() {
        return NamedMonth::No;
    }
    let starts_after_one = j
        .checked_sub(1)
        .is_some_and(|before| is_one_of(t, before, SPAN) && date_ends_before(t, before));
    let one_follows = is_one_of(t, end, SPAN)
        && (month_day_number(t, end + 1).is_some() || month_at(end + 1).is_some());
    if starts_after_one || one_follows || year.is_some_and(|y| y < 2000) {
        return NamedMonth::Text;
    }
    // "May" e "march" em minúsculas são também verbos: contam só no fim da
    // linha, antes de uma hora ou com "on", como um dia da semana solto.
    let verb = !joined && matches!(raw, "may" | "march");
    NamedMonth::Date(DateMatch {
        len: end - i,
        skip: 0,
        date: match year {
            Some(y) => Date::from_ymd(y, month, day),
            None => month_day(today, month, day),
        },
        bare: verb && year.is_none(),
        day: None,
    })
}

/// Uma data exatamente no pedaço `i`, sem palavras de ligação.
fn date_core(
    t: &[Token<'_>],
    i: usize,
    today: Date,
    lang: Lang,
    rules: Rules,
) -> Option<DateMatch> {
    let s = word(t, i)?;
    let hit = |len: usize, date: Date| {
        Some(DateMatch {
            len,
            skip: 0,
            date: Some(date),
            bare: false,
            day: None,
        })
    };
    if rules == Rules::Now {
        match named_month(t, i, today) {
            NamedMonth::Date(m) => return Some(m),
            NamedMonth::Text => return None,
            NamedMonth::No => {}
        }
        if opens_a_span(t, i) {
            return None;
        }
    }
    match s {
        "hoje" | "today" | "hoy" | "今天" => return hit(1, today),
        "amanha" | "tomorrow" | "manana" | "明天" => return hit(1, today.add_days(1)),
        _ => {}
    }
    if let Some(len) = longest(t, i, AFTER_TOMORROW) {
        return hit(len, today.add_days(2));
    }
    if let Some(w) = zh_prefixed_weekday(s, "下") {
        return hit(1, today.monday().add_days(7 + i64::from(w.index())));
    }
    if let Some(len) = longest(t, i, NEXT_WEEK) {
        return hit(len, today.monday().add_days(7));
    }
    if let Some(m) = relative_date(t, i, today) {
        return Some(m);
    }
    if is_one_of(t, i, &["proxima", "proximo", "next"])
        && let Some((w, false)) = word(t, i + 1).and_then(weekday_of)
    {
        return hit(2, next_weekday(today, w, true));
    }
    if let Some((w, false)) = weekday_of(s) {
        if seq(t, i + 1, &["que", "vem"]) || seq(t, i + 1, &["que", "viene"]) {
            return hit(3, next_weekday(today, w, true));
        }
        let bare = !t[i].cjk && !t[i].raw.to_lowercase().contains("feira");
        return Some(DateMatch {
            len: 1,
            skip: 0,
            date: Some(next_weekday(today, w, false)),
            bare,
            day: None,
        });
    }
    if let Some(date) = numeric_date(s, today, lang) {
        return Some(DateMatch {
            len: 1,
            skip: 0,
            date,
            bare: false,
            day: None,
        });
    }
    if let Some(n) = number(s) {
        let day_word = |k: usize| is_one_of(t, k, &["日", "号"]);
        if word(t, i + 1) == Some("月")
            && day_word(i + 3)
            && let Some(day) = number_at(t, i + 2)
        {
            return Some(DateMatch {
                len: 4,
                skip: 0,
                date: month_day(today, n, day),
                bare: false,
                day: None,
            });
        }
        if day_word(i + 1) && (1..=31).contains(&n) {
            return Some(asked_day(2, today, n));
        }
    }
    if matches!(s, "dia" | "day")
        && let Some(n) = number_at(t, i + 1).filter(|n| (1..=31).contains(n))
    {
        return Some(asked_day(2, today, n));
    }
    None
}

/// O achado de um dia do mês pedido em palavras: a data e o dia pedido.
fn asked_day(len: usize, today: Date, day: u32) -> DateMatch {
    DateMatch {
        len,
        skip: 0,
        date: Some(day_of_month(today, day)),
        bare: false,
        day: Some(day),
    }
}

/// "Em 3 dias", "in 2 weeks", "daqui a 1 mês", "3天后".
fn relative_date(t: &[Token<'_>], i: usize, today: Date) -> Option<DateMatch> {
    let found = |len: usize, date: Date| {
        Some(DateMatch {
            len,
            skip: 0,
            date: Some(date),
            bare: false,
            day: None,
        })
    };
    if let Some(p) = longest(t, i, IN_PREFIX)
        && let (Some(n), Some(unit)) = (number_at(t, i + p), word(t, i + p + 1).and_then(unit_of))
    {
        return found(p + 2, shift(today, n, unit));
    }
    let n = number_at(t, i)?;
    let unit = word(t, i + 1)
        .filter(|_| t.get(i + 1).is_some_and(|tok| tok.cjk))
        .and_then(unit_of)?;
    (word(t, i + 2) == Some("后"))
        .then(|| shift(today, n, unit))
        .and_then(|d| found(3, d))
}

/// Manhã ou tarde num relógio de 12 horas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meridiem {
    /// Antes do meio-dia.
    Am,
    /// Depois do meio-dia.
    Pm,
}

/// O meridiano de uma palavra ("pm", "a.m").
fn meridiem_of(s: &str) -> Option<Meridiem> {
    match s {
        "am" | "a.m" => Some(Meridiem::Am),
        "pm" | "p.m" => Some(Meridiem::Pm),
        _ => None,
    }
}

/// Os algarismos do começo de `s` e o que sobra depois deles.
fn lead_digits(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    number(&s[..end]).map(|n| (n, &s[end..]))
}

/// Uma hora num pedaço só: "15h", "15h30", "15:30", "3pm", "3:30pm".
/// O último campo diz se veio só o número (que precisa de "às" antes).
fn clock_of(s: &str) -> Option<(u32, u32, Option<Meridiem>, bool)> {
    let (h, rest) = lead_digits(s)?;
    if rest.is_empty() {
        return Some((h, 0, None, true));
    }
    if let Some(m) = meridiem_of(rest) {
        return Some((h, 0, Some(m), false));
    }
    let mut chars = rest.chars();
    let sep = chars.next().filter(|c| *c == 'h' || *c == ':')?;
    let after = chars.as_str();
    if after.is_empty() {
        return (sep == 'h').then_some((h, 0, None, false));
    }
    let (m, tail) = lead_digits(after)?;
    let two_digits = after.len() - tail.len() == 2;
    match (two_digits, tail) {
        (true, "") => Some((h, m, None, false)),
        (true, tail) if sep == ':' => meridiem_of(tail).map(|mer| (h, m, Some(mer), false)),
        _ => None,
    }
}

/// Aplica manhã/tarde a uma hora de 1 a 12.
fn apply_meridiem(h: u32, m: Meridiem) -> Option<u32> {
    (1..=12).contains(&h).then(|| match m {
        Meridiem::Am => h % 12,
        Meridiem::Pm => h % 12 + 12,
    })
}

/// Palavras depois da hora que a passam para a tarde ou a noite.
const PM_SUFFIX: &[&[&str]] = &[
    &["da", "tarde"],
    &["de", "tarde"],
    &["da", "noite"],
    &["de", "noite"],
    &["a", "noite"],
    &["de", "la", "tarde"],
    &["de", "la", "noche"],
    &["in", "the", "afternoon"],
    &["in", "the", "evening"],
    &["at", "night"],
];

/// Palavras depois da hora que confirmam a manhã.
const AM_SUFFIX: &[&[&str]] = &[
    &["da", "manha"],
    &["de", "manha"],
    &["de", "la", "manana"],
    &["in", "the", "morning"],
];

/// Uma hora do dia a partir do pedaço `i`.
pub(crate) fn time_at(t: &[Token<'_>], i: usize) -> Option<(usize, Time)> {
    if let Some(hit) = zh_time(t, i) {
        return Some(hit);
    }
    let prefix = if seq(t, i, &["a", "las"]) || seq(t, i, &["a", "la"]) {
        2
    } else {
        usize::from(is_one_of(t, i, &["as", "at", "alle"]))
    };
    let j = i + prefix;
    let s = word(t, j)?;
    let (mut h, m, mut len) = match s {
        "meio-dia" | "meiodia" | "noon" | "mediodia" => (12, 0, 1),
        "meia-noite" | "meianoite" | "midnight" | "medianoche" => (0, 0, 1),
        _ => {
            let (h, m, mer, bare) = clock_of(s)?;
            let next = word(t, j + 1).and_then(meridiem_of);
            match (mer, next) {
                (Some(mer), _) => (apply_meridiem(h, mer)?, m, 1),
                (None, Some(mer)) => (apply_meridiem(h, mer)?, m, 2),
                (None, None) if bare && prefix == 0 => return None,
                (None, None) => (h, m, 1),
            }
        }
    };
    if let Some(n) = longest(t, j + len, PM_SUFFIX) {
        h = if h < 12 { h + 12 } else { h };
        len += n;
    } else if let Some(n) = longest(t, j + len, AM_SUFFIX) {
        // "12:30 da manhã" é meia-noite e meia; as outras horas ficam.
        if h == 12 {
            h = 0;
        }
        len += n;
    }
    Time::from_hm(h, m).map(|time| (prefix + len, time))
}

/// "下午3点半", "9点30分", "晚上8点".
fn zh_time(t: &[Token<'_>], i: usize) -> Option<(usize, Time)> {
    let period = word(t, i).filter(|w| ["上午", "早上", "中午", "下午", "晚上"].contains(w));
    let j = i + usize::from(period.is_some());
    let h = number_at(t, j)?;
    if word(t, j + 1) != Some("点") {
        return None;
    }
    let (m, extra) = if word(t, j + 2) == Some("半") {
        (30, 1)
    } else if let (Some(m), Some("分")) = (number_at(t, j + 2), word(t, j + 3)) {
        (m, 2)
    } else {
        (0, 0)
    };
    let h = match period {
        Some("下午" | "晚上") if h < 12 => h + 12,
        _ => h,
    };
    Time::from_hm(h, m).map(|time| (j - i + 2 + extra, time))
}

/// Maior estimativa aceita: uma semana, em minutos.
const MAX_ESTIMATE: u32 = 7 * 24 * 60;

/// Uma duração num pedaço só: "30min", "1h30min", "1.5h", "2horas".
fn duration_of(s: &str) -> Option<u32> {
    if s == "半小时" {
        return Some(30);
    }
    let (n, rest) = lead_digits(s)?;
    match rest {
        "min" | "mins" | "minuto" | "minutos" | "minute" | "minutes" => Some(n),
        "hora" | "horas" | "hour" | "hours" | "hr" | "hrs" => n.checked_mul(60),
        _ => {
            if let Some(after) = rest.strip_prefix('h') {
                let (m, unit) = lead_digits(after)?;
                return matches!(unit, "min" | "m").then(|| n * 60 + m);
            }
            let frac = rest.strip_prefix(['.', ','])?.strip_suffix('h')?;
            let (f, tail) = lead_digits(frac)?;
            (tail.is_empty() && frac.len() <= 2)
                .then(|| n * 60 + f * 60 / 10u32.pow(frac.len() as u32))
        }
    }
}

/// Uma estimativa de tempo a partir do pedaço `i` ("30min", "por 2
/// horas", "1小时").
pub(crate) fn estimate_at(t: &[Token<'_>], i: usize) -> Option<(usize, u32)> {
    let prefix = usize::from(is_one_of(t, i, &["por", "for", "durante"]));
    let j = i + prefix;
    let s = word(t, j)?;
    let (len, minutes) = match duration_of(s) {
        Some(m) => (1, m),
        None => {
            let n = number(s)?;
            let minutes = match word(t, j + 1)? {
                "min" | "mins" | "minuto" | "minutos" | "minute" | "minutes" | "分钟" => n,
                "hora" | "horas" | "hour" | "hours" | "hr" | "hrs" | "小时" | "个小时" => {
                    n.checked_mul(60)?
                }
                _ => return None,
            };
            (2, minutes)
        }
    };
    (1..=MAX_ESTIMATE)
        .contains(&minutes)
        .then_some((prefix + len, minutes))
}

/// Frases de "todo dia útil".
const WORKDAYS: &[&[&str]] = &[
    &["todo", "dia", "util"],
    &["todos", "os", "dias", "uteis"],
    &["dias", "uteis"],
    &["de", "segunda", "a", "sexta"],
    &["every", "weekday"],
    &["every", "workday"],
    &["weekdays"],
    &["cada", "dia", "laborable"],
    &["todos", "los", "dias", "laborables"],
    &["dias", "laborables"],
    &["de", "lunes", "a", "viernes"],
    &["每个工作日"],
    &["每", "工作日"],
];

/// Frases de "todo dia".
const DAILY: &[&[&str]] = &[
    &["todo", "dia"],
    &["todos", "os", "dias"],
    &["diariamente"],
    &["every", "day"],
    &["everyday"],
    &["daily"],
    &["cada", "dia"],
    &["todos", "los", "dias"],
    &["每天"],
    &["每日"],
];

/// Frases de "toda semana".
const WEEKLY: &[&[&str]] = &[
    &["toda", "semana"],
    &["todas", "as", "semanas"],
    &["semanalmente"],
    &["every", "week"],
    &["weekly"],
    &["cada", "semana"],
    &["todas", "las", "semanas"],
    &["每周"],
    &["每星期"],
];

/// Frases de "todo mês".
const MONTHLY: &[&[&str]] = &[
    &["todo", "mes"],
    &["todos", "os", "meses"],
    &["mensalmente"],
    &["every", "month"],
    &["monthly"],
    &["cada", "mes"],
    &["todos", "los", "meses"],
    &["mensualmente"],
    &["每月"],
    &["每个月"],
];

/// Frases de "todo ano".
const YEARLY: &[&[&str]] = &[
    &["todo", "ano"],
    &["todos", "os", "anos"],
    &["anualmente"],
    &["every", "year"],
    &["yearly"],
    &["annually"],
    &["cada", "ano"],
    &["todos", "los", "anos"],
    &["每年"],
];

/// "Toda", "every", "cada"… antes de uma lista de dias da semana.
const EVERY_PREFIX: &[&[&str]] = &[
    &["toda"],
    &["todo"],
    &["todas", "as"],
    &["todos", "os"],
    &["every"],
    &["cada"],
    &["todos", "los"],
];

/// "A cada", "every", "cada", "每" antes de um intervalo com número.
const INTERVAL_PREFIX: &[&[&str]] = &[&["a", "cada"], &["cada"], &["every"], &["每"]];

/// Uma lista de dias da semana a partir de `j` ("segunda, quarta e
/// sexta", "周一和周三"), em ordem e sem repetição.
fn weekday_list(
    t: &[Token<'_>],
    j: usize,
    first: Option<Weekday>,
) -> Option<(usize, Vec<Weekday>)> {
    let (mut days, mut k) = match first {
        Some(w) => (vec![w], j),
        None => (vec![word(t, j).and_then(weekday_of)?.0], j + 1),
    };
    loop {
        let link = usize::from(is_one_of(t, k, &["e", "and", "y", "和"]));
        match word(t, k + link).and_then(weekday_of) {
            Some((w, _)) => {
                days.push(w);
                k += link + 1;
            }
            None => break,
        }
    }
    days.sort();
    days.dedup();
    Some((k - j, days))
}

/// Dias da semana depois de uma repetição semanal: "na segunda", "on
/// monday and friday", "周一".
fn on_days(t: &[Token<'_>], j: usize) -> Option<(usize, Vec<Weekday>)> {
    if is_one_of(
        t,
        j,
        &[
            "na", "no", "nas", "nos", "on", "el", "los", "las", "em", "aos",
        ],
    ) {
        return weekday_list(t, j + 1, None).map(|(n, days)| (n + 1, days));
    }
    t.get(j)
        .filter(|tok| tok.cjk)
        .and_then(|_| weekday_list(t, j, None))
}

/// Uma regra de repetição a partir do pedaço `i`. Mês e ano saem com dia
/// 0, que quem chama troca pelo dia da data marcada.
pub(crate) fn repeat_at(t: &[Token<'_>], i: usize) -> Option<(usize, Every)> {
    let weeks = |len: usize, n: u32| {
        let (extra, on) = on_days(t, i + len).unwrap_or_default();
        Some((len + extra, Every::Weeks { n, on }))
    };
    if let Some(len) = longest(t, i, WORKDAYS) {
        return Some((len, Every::Weekdays));
    }
    if let Some(len) = longest(t, i, DAILY) {
        // "Todo dia 5" é todo mês no dia 5.
        return match number_at(t, i + len).filter(|n| (1..=31).contains(n)) {
            Some(day) if len == 2 && word(t, i) == Some("todo") => {
                Some((len + 1, Every::Months { n: 1, day }))
            }
            _ => Some((len, Every::Days { n: 1 })),
        };
    }
    if let Some(len) = longest(t, i, WEEKLY) {
        return weeks(len, 1);
    }
    if let Some(len) = longest(t, i, MONTHLY) {
        return Some((len, Every::Months { n: 1, day: 0 }));
    }
    if let Some(len) = longest(t, i, YEARLY) {
        return Some((
            len,
            Every::Years {
                n: 1,
                month: 0,
                day: 0,
            },
        ));
    }
    if let Some(w) = word(t, i).and_then(|s| zh_prefixed_weekday(s, "每")) {
        return weekday_list(t, i + 1, Some(w)).map(|(n, on)| (n + 1, Every::Weeks { n: 1, on }));
    }
    if let Some(p) = longest(t, i, EVERY_PREFIX)
        && let Some((n, on)) = weekday_list(t, i + p, None)
    {
        return Some((p + n, Every::Weeks { n: 1, on }));
    }
    let p = longest(t, i, INTERVAL_PREFIX)?;
    let n = match word(t, i + p)? {
        "other" => 2,
        s => number(s).filter(|n| *n >= 1)?,
    };
    let len = p + 2;
    match unit_of(word(t, i + p + 1)?)? {
        Unit::Day => Some((len, Every::Days { n })),
        Unit::Week => weeks(len, n),
        Unit::Month => Some((len, Every::Months { n, day: 0 })),
        Unit::Year => Some((
            len,
            Every::Years {
                n,
                month: 0,
                day: 0,
            },
        )),
    }
}

/// "Depois de concluir" nos quatro idiomas.
const AFTER_DONE: &[&[&str]] = &[
    &["depois", "de", "concluir"],
    &["depois", "de", "concluida"],
    &["depois", "de", "concluido"],
    &["depois", "de", "feita"],
    &["depois", "de", "feito"],
    &["apos", "concluir"],
    &["apos", "conclusao"],
    &["apos", "a", "conclusao"],
    &["after", "done"],
    &["after", "completion"],
    &["after", "completed"],
    &["after", "completing"],
    &["despues", "de", "completar"],
    &["despues", "de", "terminar"],
    &["tras", "completar"],
    &["完成后"],
];

/// "Depois de concluir" a partir do pedaço `i`.
pub(crate) fn after_done_at(t: &[Token<'_>], i: usize) -> Option<usize> {
    longest(t, i, AFTER_DONE)
}

/// Palavras de "até" (fim de uma repetição, ou prazo).
pub(crate) const UNTIL: &[&[&str]] = &[
    &["ate"],
    &["until"],
    &["till"],
    &["hasta"],
    &["直到"],
    &["截至"],
];

/// "Até 31/12" a partir do pedaço `i`: tamanho e a data.
pub(crate) fn until_at(
    t: &[Token<'_>],
    i: usize,
    today: Date,
    lang: Lang,
    rules: Rules,
) -> Option<(usize, Date)> {
    let p = longest(t, i, UNTIL)?;
    let m = date_at(t, i + p, today, lang, rules)?;
    let date = m.date?;
    let tail = usize::from(word(t, i + p + m.len) == Some("为止"));
    Some((p + m.len + tail, date))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norms(input: &str) -> Vec<String> {
        tokenize(input).list.into_iter().map(|t| t.norm).collect()
    }

    #[test]
    fn folding_drops_accents_case_and_trailing_marks() {
        assert_eq!(fold("Amanhã,"), "amanha");
        assert_eq!(fold("Sexta-feira."), "sexta");
        assert_eq!(fold("MIÉRCOLES"), "miercoles");
        assert_eq!(fold("¿Mañana?"), "manana");
        assert_eq!(fold("明天"), "明天");
    }

    #[test]
    fn chinese_is_cut_at_keywords_and_digits() {
        assert_eq!(
            norms("明天下午3点开会"),
            ["明天", "下午", "3", "点", "开会"]
        );
        assert_eq!(
            norms("每周一和周三 #项目"),
            ["每周一", "和", "周三", "#项目"]
        );
        assert_eq!(norms("写日记，今天"), ["写", "日", "记", "今天"]);
    }

    #[test]
    fn quotes_keep_their_text_as_literal() {
        let toks = tokenize("Ler \"amanhã de manhã\" hoje");
        let literal: Vec<bool> = toks.list.iter().map(|t| t.literal).collect();
        assert_eq!(literal, [false, true, false]);
        assert_eq!(toks.list[1].raw, "amanhã de manhã");
        assert_eq!(toks.quote_marks.len(), 2);
        // Aspa sem par é só um caractere.
        assert_eq!(norms("polegada 5\" x"), ["polegada", "5\"", "x"]);
        assert_eq!(word(&toks.list, 1), None);
    }

    #[test]
    fn numbers_stay_short() {
        assert_eq!(number("2026"), Some(2026));
        assert_eq!(number("123456"), None);
        assert_eq!(number("1a"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn clocks_and_durations_in_one_piece() {
        assert_eq!(clock_of("15h30"), Some((15, 30, None, false)));
        assert_eq!(clock_of("3:05pm"), Some((3, 5, Some(Meridiem::Pm), false)));
        assert_eq!(clock_of("15"), Some((15, 0, None, true)));
        assert_eq!(clock_of("15h3"), None);
        assert_eq!(clock_of("15x"), None);
        assert_eq!(duration_of("1h30min"), Some(90));
        assert_eq!(duration_of("1.5h"), Some(90));
        assert_eq!(duration_of("2,25h"), Some(135));
        assert_eq!(duration_of("2horas"), Some(120));
        assert_eq!(duration_of("2h"), None);
        assert_eq!(apply_meridiem(12, Meridiem::Am), Some(0));
        assert_eq!(apply_meridiem(13, Meridiem::Pm), None);
    }
}
