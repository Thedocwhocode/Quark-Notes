//! O Pomodoro (fase 13, entrega 4; `docs/PLANEJADOR.md`, seção 10).
//!
//! O relógio guarda instantes, não segundos contados: o momento em que a
//! fase começou, quanto tempo ficou pausada e, se está pausada agora,
//! desde quando. O que falta é sempre uma conta feita na hora com o
//! instante que quem chama passa. Por isso fechar a janela ou deixar o
//! computador dormir não perde nada: ao voltar, a conta dá certo.
//!
//! Analogia: o relógio de cozinha que conta no tique-taque perde a conta
//! se alguém o desliga. Este anota no papel a hora em que o botão foi
//! girado; quem olha o papel depois sabe quanto falta, sem precisar ter
//! ficado ouvindo.
//!
//! Como o resto do núcleo, aqui não se lê relógio: o instante (`now`, em
//! milissegundos desde 1970) e o identificador do ciclo vêm de quem chama.

use serde::{Deserialize, Serialize};

use crate::date::Date;

/// Um minuto, em milissegundos.
const MINUTE_MS: i64 = 60_000;

/// As três fases do Pomodoro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Tempo de foco.
    #[default]
    Focus,
    /// Pausa curta, depois de um foco.
    Short,
    /// Pausa longa, depois de alguns focos seguidos.
    Long,
}

/// Os tempos escolhidos, guardados na lista de tarefas e iguais em todo
/// aparelho. Um valor fora da faixa é trazido para dentro ao ler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Minutos de foco (1 a 180).
    pub focus_min: u32,
    /// Minutos da pausa curta (1 a 60).
    pub short_min: u32,
    /// Minutos da pausa longa (1 a 120).
    pub long_min: u32,
    /// Focos completos até a pausa sugerida ser a longa (2 a 12).
    pub long_every: u32,
}

impl Default for Settings {
    /// 25 minutos de foco, pausas de 5 e 15, longa a cada 4 focos.
    fn default() -> Self {
        Settings {
            focus_min: 25,
            short_min: 5,
            long_min: 15,
            long_every: 4,
        }
    }
}

impl Settings {
    /// Os tempos com cada valor trazido para a sua faixa.
    pub fn clamped(self) -> Settings {
        Settings {
            focus_min: self.focus_min.clamp(1, 180),
            short_min: self.short_min.clamp(1, 60),
            long_min: self.long_min.clamp(1, 120),
            long_every: self.long_every.clamp(2, 12),
        }
    }

    /// Quantos minutos dura uma fase, já dentro da faixa.
    pub fn minutes(self, phase: Phase) -> u32 {
        let s = self.clamped();
        match phase {
            Phase::Focus => s.focus_min,
            Phase::Short => s.short_min,
            Phase::Long => s.long_min,
        }
    }
}

/// A fase que está correndo (ou pausada) neste aparelho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    /// Identificador do ciclo: o registro do foco é guardado com ele, e
    /// gravá-lo duas vezes não soma duas vezes.
    pub cycle: String,
    /// A fase.
    pub phase: Phase,
    /// A tarefa ligada ao foco (uma pausa não tem).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Quando começou, em milissegundos desde 1970.
    pub started_ms: i64,
    /// Quanto dura, em minutos, como era ao começar.
    pub length_min: u32,
    /// Tempo pausado antes da pausa atual, em milissegundos.
    #[serde(default)]
    pub paused_ms: i64,
    /// Desde quando está pausada, se está.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<i64>,
}

impl Timer {
    /// A duração inteira, em milissegundos.
    fn length_ms(&self) -> i64 {
        i64::from(self.length_min).saturating_mul(MINUTE_MS)
    }

    /// Quanto já correu, sem contar o tempo pausado. Nunca é negativo,
    /// nem quando o relógio do sistema volta para trás.
    pub fn elapsed_ms(&self, now: i64) -> i64 {
        let until = self.paused_at.unwrap_or(now);
        until
            .saturating_sub(self.started_ms)
            .saturating_sub(self.paused_ms.max(0))
            .clamp(0, self.length_ms())
    }

    /// Quanto falta.
    pub fn left_ms(&self, now: i64) -> i64 {
        self.length_ms() - self.elapsed_ms(now)
    }

    /// O instante em que termina, se não for pausada de novo.
    pub fn ends_ms(&self) -> i64 {
        self.started_ms
            .saturating_add(self.paused_ms.max(0))
            .saturating_add(self.length_ms())
    }
}

/// Um foco que acabou (ou foi parado): vira um registro na tarefa ligada,
/// ou um registro solto, que só conta para o dia.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focused {
    /// O ciclo, que identifica o registro.
    pub cycle: String,
    /// A tarefa ligada, se havia.
    pub task: Option<String>,
    /// Minutos focados, inteiros.
    pub minutes: u32,
    /// Se o foco foi até o fim (só os completos contam na série e na
    /// conta de focos do dia).
    pub full: bool,
    /// O instante em que acabou, de onde sai o dia do registro.
    pub ended_ms: i64,
}

/// O registro de um foco, como fica guardado (`{"day": .., "min": ..,
/// "full": ..}`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusRecord {
    /// O dia local em que acabou.
    pub day: Date,
    /// Minutos focados.
    pub min: u32,
    /// Se foi até o fim.
    #[serde(default)]
    pub full: bool,
}

impl Focused {
    /// O registro a guardar, com o dia local de quando acabou.
    pub fn record(&self, offset_min: i32) -> FocusRecord {
        FocusRecord {
            day: Date::local(self.ended_ms, offset_min),
            min: self.minutes,
            full: self.full,
        }
    }
}

/// O que aconteceu quando uma fase acabou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// A fase que acabou.
    pub phase: Phase,
    /// O foco a registrar, quando a fase era de foco.
    pub focused: Option<Focused>,
}

/// Por que um pedido ao relógio foi recusado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PomodoroError {
    /// Já há uma fase correndo: é preciso pará-la antes de começar outra.
    #[error("a phase is already running")]
    Running,
    /// Não há fase correndo para pausar ou continuar.
    #[error("no phase is running")]
    Idle,
}

/// O relógio deste aparelho: a fase atual, se há, quantos focos completos
/// seguidos já houve e a próxima fase sugerida. Não sincroniza, para que
/// dois aparelhos nunca registrem o mesmo foco.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    /// A fase correndo ou pausada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timer: Option<Timer>,
    /// Focos completos desde a última pausa longa.
    pub streak: u32,
    /// A fase que a tela sugere começar.
    pub next: Phase,
}

impl Clock {
    /// Começa uma fase. A tarefa só fica ligada a um foco. Recusado
    /// quando já há uma fase, correndo ou pausada.
    pub fn start(
        &mut self,
        phase: Phase,
        task: Option<String>,
        settings: Settings,
        cycle: String,
        now: i64,
    ) -> Result<(), PomodoroError> {
        if self.timer.is_some() {
            return Err(PomodoroError::Running);
        }
        self.timer = Some(Timer {
            cycle,
            phase,
            task: task.filter(|_| phase == Phase::Focus),
            started_ms: now,
            length_min: settings.minutes(phase),
            paused_ms: 0,
            paused_at: None,
        });
        Ok(())
    }

    /// Pausa a fase; pausar a que já está pausada não muda nada.
    pub fn pause(&mut self, now: i64) -> Result<(), PomodoroError> {
        let timer = self.timer.as_mut().ok_or(PomodoroError::Idle)?;
        if timer.paused_at.is_none() {
            // Nunca antes do começo, para o tempo corrido não ficar
            // negativo se o relógio do sistema voltou.
            timer.paused_at = Some(now.max(timer.started_ms));
        }
        Ok(())
    }

    /// Continua a fase pausada; continuar a que corre não muda nada.
    pub fn resume(&mut self, now: i64) -> Result<(), PomodoroError> {
        let timer = self.timer.as_mut().ok_or(PomodoroError::Idle)?;
        if let Some(at) = timer.paused_at.take() {
            timer.paused_ms = timer
                .paused_ms
                .max(0)
                .saturating_add(now.saturating_sub(at).max(0));
        }
        Ok(())
    }

    /// Para a fase antes do fim. Um foco parado devolve os minutos
    /// inteiros já focados (se houve ao menos um), como foco incompleto:
    /// conta no tempo gasto da tarefa, não na série. Depois de parar, a
    /// sugestão é foco; parar a pausa longa também zera a série.
    pub fn stop(&mut self, now: i64) -> Option<Focused> {
        let timer = self.timer.take()?;
        self.next = Phase::Focus;
        match timer.phase {
            Phase::Focus => {
                let minutes = u32::try_from(timer.elapsed_ms(now) / MINUTE_MS).unwrap_or(u32::MAX);
                (minutes > 0).then(|| Focused {
                    ended_ms: timer.paused_at.unwrap_or(now).max(timer.started_ms),
                    cycle: timer.cycle,
                    task: timer.task,
                    minutes,
                    full: false,
                })
            }
            Phase::Short => None,
            Phase::Long => {
                self.streak = 0;
                None
            }
        }
    }

    /// Confere se a fase chegou ao fim e, se chegou, a encerra. Uma fase
    /// pausada nunca acaba. Um foco completo soma um à série e sugere a
    /// pausa longa a cada `long_every` focos (a curta nos outros); uma
    /// pausa sugere foco, e a longa zera a série. O foco devolvido leva o
    /// instante real do fim, mesmo quando a conferência vem depois (o app
    /// estava fechado).
    pub fn settle(&mut self, settings: Settings, now: i64) -> Option<Finished> {
        let timer = self.timer.as_ref()?;
        if timer.paused_at.is_some() || timer.left_ms(now) > 0 {
            return None;
        }
        let timer = self.timer.take()?;
        let focused = match timer.phase {
            Phase::Focus => {
                self.streak = self.streak.saturating_add(1);
                self.next = if self.streak >= settings.clamped().long_every {
                    Phase::Long
                } else {
                    Phase::Short
                };
                Some(Focused {
                    ended_ms: timer.ends_ms(),
                    cycle: timer.cycle,
                    task: timer.task,
                    minutes: timer.length_min,
                    full: true,
                })
            }
            Phase::Short => {
                self.next = Phase::Focus;
                None
            }
            Phase::Long => {
                self.next = Phase::Focus;
                self.streak = 0;
                None
            }
        };
        Some(Finished {
            phase: timer.phase,
            focused,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_day as d;

    /// 2026-12-08 12:00 UTC, um instante qualquer para começar.
    const T0: i64 = 1_796_731_200_000;
    const MIN: i64 = MINUTE_MS;

    fn started(phase: Phase, task: Option<&str>) -> Clock {
        let mut clock = Clock::default();
        clock
            .start(
                phase,
                task.map(str::to_owned),
                Settings::default(),
                "c1".into(),
                T0,
            )
            .unwrap();
        clock
    }

    #[test]
    fn settings_are_clamped_into_their_ranges() {
        let wild = Settings {
            focus_min: 0,
            short_min: 999,
            long_min: 0,
            long_every: 1,
        };
        assert_eq!(
            wild.clamped(),
            Settings {
                focus_min: 1,
                short_min: 60,
                long_min: 1,
                long_every: 2
            }
        );
        assert_eq!(wild.minutes(Phase::Short), 60);
        // Um campo que falta fica com o padrão; um que sobra é ignorado.
        let read: Settings = serde_json::from_str(r#"{"focus_min":50,"cor":1}"#).unwrap();
        assert_eq!(read.focus_min, 50);
        assert_eq!(read.short_min, 5);
    }

    #[test]
    fn a_focus_counts_down_from_moments_not_ticks() {
        let mut clock = started(Phase::Focus, Some("t1"));
        let timer = clock.timer.clone().unwrap();
        assert_eq!(timer.length_min, 25);
        assert_eq!(timer.left_ms(T0 + 10 * MIN), 15 * MIN);
        // Nada acaba antes da hora.
        assert_eq!(clock.settle(Settings::default(), T0 + 24 * MIN), None);
        // O relógio do sistema voltou: o tempo corrido não fica negativo.
        assert_eq!(timer.left_ms(T0 - 60 * MIN), 25 * MIN);
        // Conferido horas depois (o app estava fechado), registra uma vez
        // só, com o instante real do fim.
        let done = clock
            .settle(Settings::default(), T0 + 5 * 60 * MIN)
            .unwrap();
        assert_eq!(done.phase, Phase::Focus);
        let focused = done.focused.unwrap();
        assert_eq!(focused.minutes, 25);
        assert!(focused.full);
        assert_eq!(focused.task.as_deref(), Some("t1"));
        assert_eq!(focused.ended_ms, T0 + 25 * MIN);
        assert_eq!(clock.timer, None);
        assert_eq!(clock.settle(Settings::default(), T0 + 6 * 60 * MIN), None);
        assert_eq!((clock.streak, clock.next), (1, Phase::Short));
    }

    #[test]
    fn a_pause_freezes_what_is_left() {
        let mut clock = started(Phase::Focus, None);
        clock.pause(T0 + 10 * MIN).unwrap();
        // Pausar de novo não muda o instante da pausa.
        clock.pause(T0 + 20 * MIN).unwrap();
        let left = |c: &Clock, now| c.timer.as_ref().unwrap().left_ms(now);
        assert_eq!(left(&clock, T0 + 60 * MIN), 15 * MIN);
        // Pausada, nunca acaba.
        assert_eq!(clock.settle(Settings::default(), T0 + 10_000 * MIN), None);
        clock.resume(T0 + 40 * MIN).unwrap();
        clock.resume(T0 + 41 * MIN).unwrap();
        assert_eq!(left(&clock, T0 + 45 * MIN), 10 * MIN);
        let done = clock.settle(Settings::default(), T0 + 55 * MIN).unwrap();
        // O fim real descontou os 30 minutos pausados.
        assert_eq!(done.focused.unwrap().ended_ms, T0 + 55 * MIN);
    }

    #[test]
    fn only_one_phase_at_a_time() {
        let mut clock = started(Phase::Short, Some("t1"));
        // Uma pausa não leva tarefa.
        assert_eq!(clock.timer.as_ref().unwrap().task, None);
        assert_eq!(
            clock.start(Phase::Focus, None, Settings::default(), "c2".into(), T0),
            Err(PomodoroError::Running)
        );
        let mut idle = Clock::default();
        assert_eq!(idle.pause(T0), Err(PomodoroError::Idle));
        assert_eq!(idle.resume(T0), Err(PomodoroError::Idle));
        assert_eq!(idle.stop(T0), None);
    }

    #[test]
    fn the_long_break_comes_every_few_focuses_and_resets_the_streak() {
        let settings = Settings {
            long_every: 2,
            ..Settings::default()
        };
        let mut clock = Clock::default();
        let mut now = T0;
        let mut run = |clock: &mut Clock, phase: Phase| {
            clock
                .start(phase, None, settings, format!("c{now}"), now)
                .unwrap();
            now += 200 * MIN;
            clock.settle(settings, now).unwrap();
        };
        run(&mut clock, Phase::Focus);
        assert_eq!(clock.next, Phase::Short);
        run(&mut clock, Phase::Short);
        assert_eq!(clock.next, Phase::Focus);
        run(&mut clock, Phase::Focus);
        assert_eq!((clock.streak, clock.next), (2, Phase::Long));
        run(&mut clock, Phase::Long);
        assert_eq!((clock.streak, clock.next), (0, Phase::Focus));
    }

    #[test]
    fn stopping_a_focus_keeps_the_whole_minutes_but_not_the_streak() {
        let mut clock = started(Phase::Focus, Some("t1"));
        // Menos de um minuto: nada a registrar.
        let mut early = clock.clone();
        assert_eq!(early.stop(T0 + 59_000), None);
        let focused = clock.stop(T0 + 12 * MIN + 59_000).unwrap();
        assert_eq!(focused.minutes, 12);
        assert!(!focused.full);
        assert_eq!(focused.ended_ms, T0 + 12 * MIN + 59_000);
        assert_eq!(
            (clock.streak, clock.next, clock.timer),
            (0, Phase::Focus, None)
        );
        // Parado durante uma pausa, conta até o instante da pausa.
        let mut paused = started(Phase::Focus, None);
        paused.pause(T0 + 3 * MIN).unwrap();
        let focused = paused.stop(T0 + 50 * MIN).unwrap();
        assert_eq!((focused.minutes, focused.ended_ms), (3, T0 + 3 * MIN));
    }

    #[test]
    fn stopping_the_long_break_resets_the_streak() {
        let mut clock = started(Phase::Long, None);
        clock.streak = 4;
        assert_eq!(clock.stop(T0 + MIN), None);
        assert_eq!((clock.streak, clock.next), (0, Phase::Focus));
        let mut short = started(Phase::Short, None);
        short.streak = 2;
        short.stop(T0 + MIN);
        assert_eq!((short.streak, short.next), (2, Phase::Focus));
    }

    #[test]
    fn a_record_falls_on_the_local_day_it_ended() {
        let focused = Focused {
            cycle: "c1".into(),
            task: None,
            minutes: 25,
            full: true,
            // 2026-12-08 01:00 UTC: ainda dia 7 em Brasília.
            ended_ms: T0 - 11 * 60 * MIN,
        };
        assert_eq!(focused.record(-180).day, d(2026, 12, 7));
        assert_eq!(focused.record(0).day, d(2026, 12, 8));
        let json = serde_json::to_string(&focused.record(0)).unwrap();
        assert_eq!(json, r#"{"day":"2026-12-08","min":25,"full":true}"#);
    }

    #[test]
    fn a_damaged_timer_never_counts_backwards_or_overflows() {
        let timer = Timer {
            cycle: "c".into(),
            phase: Phase::Focus,
            task: None,
            started_ms: i64::MAX,
            length_min: u32::MAX,
            paused_ms: -5,
            paused_at: Some(i64::MIN),
        };
        assert_eq!(timer.elapsed_ms(0), 0);
        assert!(timer.left_ms(i64::MAX) > 0);
        let kept: Clock = serde_json::from_str(r#"{"streak":3}"#).unwrap();
        assert_eq!(
            (kept.streak, kept.next, kept.timer),
            (3, Phase::Focus, None)
        );
    }
}
