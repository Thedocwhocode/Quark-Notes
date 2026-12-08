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

/// O máximo de caixas lidas de um texto de uma vez. Uma nota com mais que
/// isso cria as primeiras e diz quantas ficaram; serve de teto para um
/// texto enorme não virar milhares de tarefas num clique.
pub const MAX_ITEMS: usize = 100;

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

/// Se a linha abre ou fecha um bloco de código (três crases ou três tis).
fn is_fence(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// As tarefas abertas de um texto: as palavras de cada linha `- [ ]`, na
/// ordem da página, sem as repetidas, sem as que não têm letra nem número
/// e no máximo [`MAX_ITEMS`]. Linhas dentro de um bloco de código ficam de
/// fora, porque ali a caixa é exemplo, não tarefa.
///
/// Devolve também quantas caixas abertas passaram do teto, para a tela
/// dizer que nem todas viraram tarefa.
pub fn open_items(text: &str) -> (Vec<String>, usize) {
    let mut items: Vec<String> = Vec::new();
    let mut over = 0;
    let mut in_code = false;
    for line in text.lines() {
        if is_fence(line) {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let Some((Mark::Open, words)) = list_item(line) else {
            continue;
        };
        if !words.chars().any(char::is_alphanumeric) || items.iter().any(|i| i == words) {
            continue;
        }
        if items.len() == MAX_ITEMS {
            over += 1;
        } else {
            items.push(words.to_owned());
        }
    }
    (items, over)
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
        let (items, over) = open_items(text);
        assert_eq!(items, vec!["Ler o capítulo", "Escrever"]);
        assert_eq!(over, 0);
    }

    #[test]
    fn an_unclosed_fence_hides_the_rest() {
        let (items, _) = open_items("- [ ] Antes\n~~~\n- [ ] Dentro");
        assert_eq!(items, vec!["Antes"]);
    }

    #[test]
    fn stops_at_the_cap_and_counts_the_rest() {
        let text: String = (0..MAX_ITEMS + 3)
            .map(|i| format!("- [ ] t{i}\n"))
            .collect();
        let (items, over) = open_items(&text);
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(over, 3);
    }
}
