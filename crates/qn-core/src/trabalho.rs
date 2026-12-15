//! Mede quanto tempo de processador um trecho de código gasta, só nos
//! testes. Os testes de rapidez (o grafo de 10.000 notas, as ligações de
//! volta) comparam com um limite fixo; no CI, centenas de testes rodam ao
//! mesmo tempo em poucos núcleos, e o relógio de parede também conta o
//! tempo que o trecho passou na fila esperando a vez (uma leitura de
//! 0,15 s sozinha chegou a 1,7 s lá). O tempo de processador da própria
//! linha de execução conta só o trabalho feito (o SQLite roda nela), então
//! o limite continua o mesmo e mede o que o teste quer medir.

use std::time::{Duration, Instant};

/// Qual relógio uma medição usou: o de processador desta linha de
/// execução ou, onde ele não existe, o de parede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clock {
    /// Tempo de processador, de `/proc/thread-self/schedstat`.
    Processor,
    /// Relógio de parede, quando o de processador não responde.
    Wall,
}

/// Roda `f` e devolve o resultado com o tempo de processador que esta
/// linha de execução gastou nele. No Linux (onde o gate roda) ele vem de
/// `/proc/thread-self/schedstat`, em nanossegundos; onde esse arquivo não
/// existe (macOS, Windows, núcleo sem estatística de agendamento), o
/// relógio de parede, que é mais estrito.
pub(crate) fn work_time<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let (out, spent, _) = measure(f);
    (out, spent)
}

/// O mesmo que `work_time`, mas diz também qual relógio foi escolhido no
/// começo da medição, para quem precisa saber como ler o número sem
/// perguntar ao relógio de novo (a resposta pode mudar no meio).
pub(crate) fn measure<T>(f: impl FnOnce() -> T) -> (T, Duration, Clock) {
    match on_cpu() {
        Some(before) => {
            let out = f();
            // O arquivo que respondeu antes responde de novo; se não
            // responder, o teste falha em vez de medir errado.
            let after = on_cpu().expect("o relógio de processador sumiu");
            (out, after.saturating_sub(before), Clock::Processor)
        }
        None => {
            let started = Instant::now();
            let out = f();
            (out, started.elapsed(), Clock::Wall)
        }
    }
}

/// O tempo que esta linha de execução passou no processador, lido do
/// primeiro campo de `/proc/thread-self/schedstat` (nanossegundos), ou
/// `None` onde ele não existe.
fn on_cpu() -> Option<Duration> {
    // O núcleo só soma o tempo de uma linha nova no tique seguinte, então
    // ela pode ler zero logo ao nascer. Até 50 ms de trabalho tiram a
    // dúvida; se ainda for zero, o núcleo não conta, e vale o relógio de
    // parede.
    let started = Instant::now();
    loop {
        let nanos = read_schedstat()?;
        if nanos > 0 {
            return Some(Duration::from_nanos(nanos));
        }
        if started.elapsed() > Duration::from_millis(50) {
            return None;
        }
        std::hint::spin_loop();
    }
}

/// O primeiro campo de `/proc/thread-self/schedstat`: nanossegundos no
/// processador, ou `None` onde o arquivo não existe.
fn read_schedstat() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    text.split_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_does_not_count_as_work() {
        // Dormir não gasta processador: um relógio de parede contaria os
        // 200 ms, o de trabalho quase nada. O limite só vale quando esta
        // medição usou o relógio de processador; no de parede, os 200 ms
        // aparecem inteiros, como deve ser.
        let ((), slept, clock) = measure(|| std::thread::sleep(Duration::from_millis(200)));
        match clock {
            Clock::Processor => assert!(slept < Duration::from_millis(100), "{slept:?}"),
            Clock::Wall => assert!(slept >= Duration::from_millis(200), "{slept:?}"),
        }
        // Trabalho de verdade aparece.
        let (sum, busy) = work_time(|| {
            let mut x = 0u64;
            for i in 0..20_000_000u64 {
                x = std::hint::black_box(x.wrapping_add(i * i));
            }
            x
        });
        assert!(sum > 0);
        assert!(busy > Duration::ZERO, "{busy:?}");
    }
}
