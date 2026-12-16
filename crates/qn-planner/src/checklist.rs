//! As caixas de seleção de uma nota (fase 13, entrega 5).
//!
//! Uma nota marca uma tarefa com uma linha de lista que começa por uma
//! caixa: `- [ ] Ler o capítulo 2` está aberta, `- [x] Marcar a banca`
//! está feita. Este módulo lê essas linhas, como quem passa o olho pela
//! página procurando quadradinhos vazios: só o texto, sem guardar nada.
//!
//! O mesmo leitor serve à nota (o botão que cria as tarefas das caixas
//! abertas) e ao Assistente (a **Lista de tarefas**, que responde em
//! linhas `- [ ]`), para que os dois entendam uma linha do mesmo jeito.

use crate::date::Date;

/// O máximo de tarefas criadas das caixas de um texto de uma vez. Uma nota
/// com mais caixas novas que isso cria as primeiras e diz quantas ficaram,
/// que um novo clique cria; serve de teto para um texto enorme não virar
/// milhares de tarefas num clique.
pub const MAX_ITEMS: usize = 100;

/// O dia em que a caixa foi dita, quando ela termina com a marca que o
/// resumo de uma reunião escreve: `«· 01:14 · 2026-12-15»` (o momento da
/// reunião e o dia dela). Uma data falada na caixa ("amanhã", "sexta")
/// conta a partir desse dia, e não do dia em que alguém transforma a caixa
/// em tarefa: o "amanhã" de uma reunião de segunda é terça, mesmo que o
/// botão seja apertado na quarta. Como o carimbo do protocolo numa carta:
/// o prazo corre da data carimbada, não de quando a carta foi aberta.
/// Qualquer outra caixa devolve `None` e segue o dia de hoje.
pub fn said_on(item: &str) -> Option<Date> {
    let inner = item.trim_end().strip_suffix('»')?;
    let open = inner.rfind('«')?;
    let stamp = inner[open + '«'.len_utf8()..].strip_prefix("· ")?;
    let (_, day) = stamp.rsplit_once(" · ")?;
    day.parse().ok()
}

/// A caixa de uma linha de lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `[ ]`: a tarefa está aberta.
    Open,
    /// `[x]` ou `[X]`: a tarefa está feita.
    Done,
    /// Uma linha de lista sem caixa.
    Plain,
}

/// Uma linha de lista: a caixa e as palavras depois dela. Aceita os
/// marcadores `-`, `*` e `+` e os números `1.` e `1)` (até três dígitos),
/// com qualquer recuo. Uma linha que não é de lista (um título, uma
/// frase) devolve `None`.
pub fn list_item(line: &str) -> Option<(Mark, &str)> {
    let t = line.trim();
    let rest = if let Some(r) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        r
    } else {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 3 {
            return None;
        }
        let after = &t[digits..];
        after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))?
    };
    let rest = rest.trim_start();
    for (box_, mark) in [
        ("[ ]", Mark::Open),
        ("[x]", Mark::Done),
        ("[X]", Mark::Done),
    ] {
        if let Some(r) = rest.strip_prefix(box_) {
            return Some((mark, r.trim()));
        }
    }
    Some((Mark::Plain, rest.trim()))
}

/// Uma cerca de bloco de código: o caractere (crase ou til), quantos são
/// (três ou mais) e o que vem depois deles na linha.
fn fence(line: &str) -> Option<(u8, usize, &str)> {
    let t = line.trim_start();
    let mark = *t.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let len = t.bytes().take_while(|&c| c == mark).count();
    (len >= 3).then(|| (mark, len, &t[len..]))
}

/// As tarefas abertas de um texto: as palavras de cada linha `- [ ]`, na
/// ordem da página, sem as repetidas e sem as que não têm letra nem número.
/// Linhas dentro de um bloco de código ficam de fora, porque ali a caixa é
/// exemplo, não tarefa. Como no Markdown, o bloco só fecha numa cerca do
/// mesmo caractere, pelo menos do mesmo tamanho e sem nada depois; um bloco
/// que não fecha vai até o fim do texto.
///
/// Não há teto aqui: quem cria as tarefas aplica [`MAX_ITEMS`] depois de
/// tirar as que já existem, para um novo clique pegar as que ficaram.
pub fn open_items(text: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // O bloco de código aberto, se há um: o caractere e o tamanho da cerca.
    let mut code: Option<(u8, usize)> = None;
    for line in text.lines() {
        if let Some((mark, len, rest)) = fence(line) {
            match code {
                None => {
                    code = Some((mark, len));
                    continue;
                }
                Some((m, l)) if m == mark && len >= l && rest.trim().is_empty() => {
                    code = None;
                    continue;
                }
                Some(_) => {}
            }
        }
        if code.is_some() {
            continue;
        }
        let Some((Mark::Open, words)) = list_item(line) else {
            continue;
        };
        if words.chars().any(char::is_alphanumeric) && seen.insert(words) {
            items.push(words.to_owned());
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_three_marks_and_plain_items() {
        assert_eq!(list_item("- [ ] Ler"), Some((Mark::Open, "Ler")));
        assert_eq!(list_item("  * [x] Feito "), Some((Mark::Done, "Feito")));
        assert_eq!(list_item("+ [X] Feito"), Some((Mark::Done, "Feito")));
        assert_eq!(list_item("3. [ ] Contado"), Some((Mark::Open, "Contado")));
        assert_eq!(list_item("12) Sem caixa"), Some((Mark::Plain, "Sem caixa")));
        assert_eq!(list_item("# Título"), None);
        assert_eq!(list_item("1234. longo demais"), None);
        assert_eq!(list_item("-sem espaço"), None);
    }

    #[test]
    fn open_items_skips_done_code_repeats_and_empty_boxes() {
        let text = "# Plano\n- [ ] Ler o capítulo\n- [x] Marcar a banca\n```\n- [ ] exemplo\n```\n\
                    - [ ] Ler o capítulo\n- [ ]   \n- [ ] ...\n1. [ ] Escrever\nTexto solto";
        assert_eq!(open_items(text), vec!["Ler o capítulo", "Escrever"]);
    }

    #[test]
    fn an_unclosed_fence_hides_the_rest() {
        assert_eq!(open_items("- [ ] Antes\n~~~\n- [ ] Dentro"), vec!["Antes"]);
    }

    #[test]
    fn only_a_matching_fence_closes_the_block() {
        // A shorter fence, the other mark, or a fence with words after it
        // stays inside the block.
        let text = "````\n```\n- [ ] a\n~~~~\n- [ ] b\n```` fim\n- [ ] c\n`````\n- [ ] Fora";
        assert_eq!(open_items(text), vec!["Fora"]);
        assert_eq!(open_items("~~~ rust\n- [ ] x\n~~~\n- [ ] y"), vec!["y"]);
    }

    #[test]
    fn a_minutes_stamp_gives_the_day_the_box_was_said() {
        let day = Date::from_ymd(2026, 12, 15);
        assert_eq!(said_on("Bia envia amanhã «· 01:14 · 2026-12-15»"), day);
        assert_eq!(said_on("Bia envia «· 1:02:05 · 2026-12-15»  "), day);
        // Only that stamp, at the end, with a day that exists.
        for other in [
            "Bia envia amanhã",
            "Bia envia «· 01:14»",
            "Bia envia «· 01:14 · 2026-12-15» depois",
            "Bia envia «01:14 · 2026-12-15»",
            "Bia envia «· 01:14 · 2026-02-30»",
            "Bia envia «· 01:14 · 15/12/2026»",
            "Bia envia 2026-12-15»",
        ] {
            assert_eq!(said_on(other), None, "{other}");
        }
    }

    #[test]
    fn reads_every_box_without_a_cap() {
        let text: String = (0..MAX_ITEMS + 3)
            .map(|i| format!("- [ ] t{i}\n"))
            .collect();
        assert_eq!(open_items(&text).len(), MAX_ITEMS + 3);
    }
}
