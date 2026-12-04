//! Test doubles shared by the modules' own tests.

use std::ops::ControlFlow;
use std::sync::Mutex;

use crate::{AskError, Ended, Llm, Result};

/// Where a reply's text goes, as [`Llm::complete`] takes it.
type Sink<'a> = &'a mut dyn FnMut(&str) -> ControlFlow<()>;
/// Whether the caller still wants the reply, as [`Llm::complete`] takes it.
type KeepGoing<'a> = &'a dyn Fn() -> bool;

/// A model that answers each call with the next reply in the list, and
/// keeps what it was asked and the budget of each long call. It stops
/// with [`AskError::Cancelled`] when told to stop or when the sink breaks.
pub(crate) struct Replies {
    left: Mutex<Vec<String>>,
    /// What each call was asked: (system, user).
    pub(crate) asked: Mutex<Vec<(String, String)>>,
    /// The `max_tokens` of each [`Llm::complete_long`] call.
    pub(crate) budgets: Mutex<Vec<u64>>,
    /// Which replies, by place, end as cut off for length.
    cut: Vec<bool>,
}

impl Replies {
    /// Replies that all end whole.
    pub(crate) fn new(replies: &[&str]) -> Self {
        Self::cut_at(replies, &[])
    }

    /// Replies where `cut[n]` says the n-th one ran out of room.
    pub(crate) fn cut_at(replies: &[&str], cut: &[bool]) -> Self {
        let mut left: Vec<String> = replies.iter().map(|r| (*r).to_owned()).collect();
        left.reverse();
        Self {
            left: Mutex::new(left),
            asked: Mutex::new(Vec::new()),
            budgets: Mutex::new(Vec::new()),
            cut: cut.to_vec(),
        }
    }

    /// The user side of each call, in order.
    pub(crate) fn users(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|(_, user)| user.clone())
            .collect()
    }
}

impl Llm for Replies {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: Sink<'_>,
        keep_going: KeepGoing<'_>,
    ) -> Result<()> {
        self.asked
            .lock()
            .unwrap()
            .push((system.to_owned(), user.to_owned()));
        if !keep_going() {
            return Err(AskError::Cancelled);
        }
        let reply = self.left.lock().unwrap().pop().expect("one reply per call");
        if sink(&reply).is_break() {
            return Err(AskError::Cancelled);
        }
        Ok(())
    }

    fn complete_long(
        &self,
        max_tokens: u64,
        system: &str,
        user: &str,
        sink: Sink<'_>,
        keep_going: KeepGoing<'_>,
    ) -> Result<Ended> {
        self.budgets.lock().unwrap().push(max_tokens);
        self.complete(system, user, sink, keep_going)?;
        let n = self.asked.lock().unwrap().len() - 1;
        Ok(if self.cut.get(n).copied().unwrap_or(false) {
            Ended::Cut
        } else {
            Ended::Whole
        })
    }
}
