//! Posição de uma tarefa na lista, como texto que se ordena letra a letra
//! (`docs/PLANEJADOR.md`, seção 7).
//!
//! Pôr uma tarefa entre duas outras gera um texto entre os delas, sem
//! renumerar mais nada. Dois aparelhos que reordenam ao mesmo tempo mudam,
//! cada um, só a tarefa que arrastaram, e as duas mudanças se juntam.
//!
//! Cada posição é uma fração em base 62 escrita só com os dígitos depois da
//! vírgula: `"V"` é perto de meio, `"1"` perto do começo. Nunca termina em
//! `0`, para que sempre caiba outra antes dela.

/// Os 62 dígitos, já em ordem de bytes (`0`–`9`, `A`–`Z`, `a`–`z`).
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Maior tamanho aceito numa posição vinda de outro aparelho; acima disso
/// é tratada como inválida. Quem grava redistribui a lista com [`spread`]
/// muito antes disso (veja [`TOO_LONG`]).
const MAX_LEN: usize = 256;

/// Tamanho a partir do qual uma posição nova pede que a lista inteira seja
/// redistribuída: arrastar sempre para o mesmo vão alonga as posições, e
/// redistribuir as encurta de novo.
pub const TOO_LONG: usize = 32;

/// Se uma posição nova ainda cabe sem redistribuir. Quando o vão entre
/// duas posições se esgota, [`between`] devolve um texto maior que
/// [`TOO_LONG`] (no limite, maior até que o aceito na leitura), e quem
/// chama redistribui a lista com [`spread`] antes de gravar.
pub fn has_room(rank: &str) -> bool {
    rank.len() <= TOO_LONG
}

/// O valor de um dígito, ou `None` para um caractere de fora.
fn value(c: u8) -> Option<usize> {
    DIGITS.iter().position(|&d| d == c)
}

/// Se o texto é uma posição bem formada: só dígitos, não vazia, sem `0` no
/// fim e de tamanho razoável. Uma posição mal formada (de um aparelho com
/// defeito) é ignorada por quem ordena.
pub fn is_valid(rank: &str) -> bool {
    !rank.is_empty()
        && rank.len() <= MAX_LEN
        && !rank.ends_with('0')
        && rank.bytes().all(|c| value(c).is_some())
}

/// Uma posição entre `before` e `after` (qualquer um pode faltar: começo ou
/// fim da lista). Posições mal formadas contam como ausentes. Se as duas
/// vierem trocadas, são destrocadas; se forem iguais (duas tarefas que
/// ganharam a mesma posição em aparelhos diferentes), a nova vai logo
/// depois delas. Confira com [`has_room`] antes de gravar o resultado.
pub fn between(before: Option<&str>, after: Option<&str>) -> String {
    let mut a = before.filter(|r| is_valid(r)).unwrap_or("");
    let mut b = after.filter(|r| is_valid(r));
    if let Some(bb) = b {
        if a == bb {
            b = None;
        } else if a > bb {
            (a, b) = (bb, Some(a));
        }
    }
    match b {
        Some(b) => midpoint(a.as_bytes(), Some(b.as_bytes())),
        None if a.is_empty() => midpoint(&[], None),
        None => past_end(a),
    }
}

/// A posição mais curta depois de `a`, para pôr uma tarefa no fim: o primeiro
/// dígito que não é o último (`z`) sobe um, e o resto cai. Assim o fim da lista
/// cresce um caractere a cada 61 tarefas, e não a cada 6 como o meio faria.
fn past_end(a: &str) -> String {
    let bytes = a.as_bytes();
    match bytes.iter().position(|&c| c != DIGITS[DIGITS.len() - 1]) {
        Some(i) => {
            let up = value(bytes[i]).map_or(0, |v| v + 1);
            let mut out = String::from_utf8_lossy(&bytes[..i]).into_owned();
            out.push(char::from(DIGITS[up]));
            out
        }
        // Só `z`: um dígito a mais, o menor que não termina em zero.
        None => format!("{a}{}", char::from(DIGITS[1])),
    }
}

/// O meio entre duas frações, com `a < b`, as duas sem `0` no fim (`a` pode
/// ser vazia, que vale zero; `b` ausente vale um).
fn midpoint(a: &[u8], b: Option<&[u8]>) -> String {
    let digit = |s: &[u8], i: usize| s.get(i).and_then(|&c| value(c)).unwrap_or(0);
    // O começo em comum fica como está; o meio se acha depois dele.
    if let Some(b) = b {
        let shared = (0..b.len())
            .take_while(|&i| digit(a, i) == digit(b, i))
            .count();
        if shared > 0 {
            let rest_a = a.get(shared..).unwrap_or(&[]);
            let mut out = String::from_utf8_lossy(&b[..shared]).into_owned();
            out.push_str(&midpoint(rest_a, Some(&b[shared..])));
            return out;
        }
    }
    let da = digit(a, 0);
    let db = b.map_or(DIGITS.len(), |b| digit(b, 0));
    if db - da > 1 {
        // Cabe um dígito inteiro entre os dois.
        return char::from(DIGITS[(da + db) / 2]).to_string();
    }
    match b {
        // Dígitos vizinhos e `b` continua: o primeiro dígito de `b` sozinho
        // já fica entre os dois.
        Some(b) if b.len() > 1 => char::from(b[0]).to_string(),
        // Senão, mantém o dígito de `a` e acha o meio entre o resto dele e um.
        _ => {
            let mut out = char::from(DIGITS[da]).to_string();
            out.push_str(&midpoint(a.get(1..).unwrap_or(&[]), None));
            out
        }
    }
}

/// `n` posições novas, em ordem e igualmente espaçadas, todas do mesmo
/// tamanho (o menor em que cabem com folga), para redistribuir uma lista
/// cujas posições ficaram longas ou repetidas. Cada uma é a fração
/// `(i + 1) / (n + 1)` escrita em base 62, sem os zeros do fim.
pub fn spread(n: usize) -> Vec<String> {
    let base = DIGITS.len() as u128;
    // Dígitos suficientes para ao menos dois valores por posição; 21 dígitos
    // cabem num u128 e servem para qualquer lista que caiba na memória.
    let mut width = 1u32;
    while width < 21 && base.pow(width) < 2 * (n as u128 + 1) {
        width += 1;
    }
    let span = base.pow(width);
    (0..n as u128)
        .map(|i| {
            let mut v = (i + 1) * span / (n as u128 + 1);
            let mut digits = vec![0u8; width as usize];
            for d in digits.iter_mut().rev() {
                *d = DIGITS[(v % base) as usize];
                v /= base;
            }
            while digits.last() == Some(&DIGITS[0]) {
                digits.pop();
            }
            String::from_utf8_lossy(&digits).into_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_first_rank_sits_in_the_middle() {
        assert_eq!(between(None, None), "V");
    }

    #[test]
    fn a_rank_fits_between_neighbours() {
        let a = between(None, None);
        let b = between(Some(&a), None);
        let mid = between(Some(&a), Some(&b));
        assert!(a < mid && mid < b, "{a} < {mid} < {b}");
        let first = between(None, Some(&a));
        assert!(first < a && is_valid(&first));
    }

    #[test]
    fn adjacent_digits_still_leave_room() {
        // "1" e "2" são vizinhos: o meio precisa de mais um dígito.
        let mid = between(Some("1"), Some("2"));
        assert!("1" < mid.as_str() && mid.as_str() < "2", "{mid}");
        let mid = between(Some("1"), Some("12"));
        assert!("1" < mid.as_str() && mid.as_str() < "12", "{mid}");
    }

    #[test]
    fn swapped_equal_and_broken_neighbours_are_handled() {
        // Trocadas: destroca.
        let mid = between(Some("k"), Some("V"));
        assert!("V" < mid.as_str() && mid.as_str() < "k");
        // Iguais: vai logo depois das duas.
        assert!(between(Some("V"), Some("V")).as_str() > "V");
        // Mal formadas contam como ausentes.
        assert_eq!(between(Some("V0"), Some("ü")), "V");
        assert!(!is_valid(""));
        assert!(!is_valid(&"V".repeat(MAX_LEN + 1)));
    }

    #[test]
    fn an_exhausted_gap_is_reported_as_having_no_room() {
        // O vão logo antes de "000…01" (256 dígitos) não tem espaço.
        let tight = format!("{}1", "0".repeat(255));
        let squeezed = between(None, Some(&tight));
        assert!(!has_room(&squeezed));
        assert!(squeezed < tight);
        // Depois de 256 "z" também não.
        assert!(!has_room(&between(Some(&"z".repeat(256)), None)));
        assert!(has_room(&between(Some("V"), None)));
    }

    #[test]
    fn spreading_gives_short_increasing_ranks() {
        for n in [0, 1, 2, 30, 31, 1_000, 100_000] {
            let ranks = spread(n);
            assert_eq!(ranks.len(), n);
            assert!(ranks.iter().all(|r| is_valid(r) && r.len() <= 3), "{n}");
            assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{n}");
        }
    }

    #[test]
    fn the_end_of_the_list_grows_slowly() {
        // Dez mil tarefas no fim ainda cabem em poucos caracteres.
        let mut last = between(None, None);
        for _ in 0..10_000 {
            let next = between(Some(&last), None);
            assert!(is_valid(&next) && next > last, "{last} -> {next}");
            last = next;
        }
        assert!(last.len() < 200, "{}", last.len());
        assert_eq!(between(Some("V"), None), "W");
        assert_eq!(between(Some("zzk"), None), "zzl");
        assert_eq!(between(Some("z"), None), "z1");
    }

    /// Uma posição qualquer bem formada.
    fn any_rank() -> impl Strategy<Value = String> {
        "[0-9A-Za-z]{0,6}[1-9A-Za-z]"
    }

    proptest! {
        #[test]
        fn between_is_always_strictly_between(a in any_rank(), b in any_rank()) {
            prop_assume!(a != b);
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            let mid = between(Some(&lo), Some(&hi));
            prop_assert!(is_valid(&mid), "{mid}");
            prop_assert!(lo < mid && mid < hi, "{lo} < {mid} < {hi}");
        }

        #[test]
        fn inserting_at_the_front_again_and_again_stays_valid(n in 1usize..200) {
            let mut first = between(None, None);
            for _ in 0..n {
                let next = between(None, Some(&first));
                prop_assert!(is_valid(&next) && next < first);
                first = next;
            }
        }
    }
}
