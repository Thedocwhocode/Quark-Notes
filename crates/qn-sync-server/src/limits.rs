//! Anti-automation: per-IP ceilings on what costs the server work or
//! creates state, and per-account ceilings on what an account keeps and
//! sends ([`Quotas`], phase 14, deliverable 1).
//!
//! The login itself cannot be guessed (it is a signature over a fresh
//! nonce), so these limits are not about passwords. They stop one address
//! from opening connections in a loop, from trying forged logins forever
//! and from minting accounts in bulk. Same idea as the `ACCOUNT_RATE_LIMITS`
//! of MedGap and Vaga Zero: a count per key inside a time window.
//!
//! The counters live in memory, in the one server process a database has
//! (see `PgRepo::claim_sole_writer`). Servers kept apart, each with its own
//! database, count on their own; put the edge (Cloudflare, the proxy) in
//! front for the global view.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use qn_sync_proto::{AccountId, MAX_FRAME, QuotaLimit};

/// A ceiling: at most `max` events per `window`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub max: u32,
    pub window: Duration,
}

impl Rate {
    /// At most `max` events a minute.
    pub const fn per_minute(max: u32) -> Self {
        Self {
            max,
            window: Duration::from_secs(60),
        }
    }

    /// At most `max` events in each window of `minutes` minutes.
    pub const fn per_minutes(max: u32, minutes: u64) -> Self {
        Self {
            max,
            window: Duration::from_secs(minutes * 60),
        }
    }
}

/// The ceilings the server enforces. The defaults leave room for a whole
/// office or campus behind one NAT, and they are code, not environment:
/// a typo in a deploy cannot switch them off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// WebSocket handshakes per address.
    pub connections: Rate,
    /// Logins that fail the signature check, per address. Past it, the
    /// address cannot open new connections until the window ends.
    pub failed_logins: Rate,
    /// New accounts per address.
    pub new_accounts: Rate,
    /// Link lookups (`FetchHeader`) per address, across connections.
    pub header_fetches: Rate,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: Rate::per_minute(120),
            failed_logins: Rate::per_minutes(10, 15),
            new_accounts: Rate::per_minutes(20, 60),
            header_fetches: Rate::per_minutes(30, 15),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    Connection,
    FailedLogin,
    NewAccount,
    HeaderFetch,
}

struct Window {
    start: Instant,
    count: u32,
}

/// Past this many live counters, ended windows get swept out.
const SWEEP_AT: usize = 100_000;
/// At most one sweep per this long, so a flood of addresses cannot make
/// every handshake walk the whole map while holding the lock.
const SWEEP_EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Counters {
    map: HashMap<(Scope, IpAddr), Window>,
    last_sweep: Option<Instant>,
}

/// Fixed-window counters keyed by (scope, address).
pub(crate) struct Limiter {
    limits: Limits,
    windows: Mutex<Counters>,
}

impl Limiter {
    /// A limiter with these limits and no events counted yet.
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            limits,
            windows: Mutex::new(Counters::default()),
        }
    }

    /// The limit for one scope.
    fn rate(&self, scope: Scope) -> Rate {
        match scope {
            Scope::Connection => self.limits.connections,
            Scope::FailedLogin => self.limits.failed_logins,
            Scope::NewAccount => self.limits.new_accounts,
            Scope::HeaderFetch => self.limits.header_fetches,
        }
    }

    /// Counts one event; false when it goes over the ceiling (the event
    /// should be refused). Refused events are counted too, so hammering
    /// does not reopen the door early.
    pub(crate) fn hit(&self, scope: Scope, ip: IpAddr) -> bool {
        self.hit_at(scope, ip, Instant::now())
    }

    /// True while the address is over the ceiling, without counting.
    pub(crate) fn blocked(&self, scope: Scope, ip: IpAddr) -> bool {
        let rate = self.rate(scope);
        let now = Instant::now();
        let counters = self
            .windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        counters
            .map
            .get(&(scope, ip))
            .is_some_and(|w| now.duration_since(w.start) < rate.window && w.count >= rate.max)
    }

    /// [`Limiter::hit`] at the instant `now`. Once many addresses are counted, ended
    /// windows are swept out, at most once every `SWEEP_EVERY`.
    fn hit_at(&self, scope: Scope, ip: IpAddr, now: Instant) -> bool {
        let rate = self.rate(scope);
        let mut guard = self
            .windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let counters = &mut *guard;
        let due = counters
            .last_sweep
            .is_none_or(|t| now.duration_since(t) >= SWEEP_EVERY);
        if counters.map.len() > SWEEP_AT && due {
            // Many addresses: drop the windows that already ended.
            counters
                .map
                .retain(|(s, _), w| now.duration_since(w.start) < self.rate(*s).window);
            counters.last_sweep = Some(now);
        }
        let w = counters.map.entry((scope, ip)).or_insert(Window {
            start: now,
            count: 0,
        });
        if now.duration_since(w.start) >= rate.window {
            w.start = now;
            w.count = 0;
        }
        w.count = w.count.saturating_add(1);
        w.count <= rate.max
    }
}

/// One gibibyte, for the ceilings below.
const GIB: u64 = 1024 * 1024 * 1024;
/// One mebibyte.
const MIB: u64 = 1024 * 1024;

/// An item this size or smaller is small: an edit, a change of the folder
/// list. Small items get the room past each ceiling that [`Quotas`] gives
/// them; pieces of files (1 MiB each) do not. The same line the apps use
/// to decide what to pause. Envelopes (invites, at most 128 KiB each) are
/// not stored in an account's documents: they count in the sender's day
/// but are never refused for it, nor for these ceilings. What bounds them
/// is what may wait (`EnvelopeCaps` in `conn.rs`): 1 000 per recipient's
/// inbox and 512 MiB per sender over all inboxes. The per-address limits
/// do not cover them.
pub use qn_sync_proto::SMALL_ITEM;

/// Ceilings per account, checked before anything is written (phase 14,
/// deliverable 1). Per-address limits stop one address from hammering the
/// server; these stop one account from filling its disk or using it as free
/// hosting for other people's files, whichever addresses it comes from.
///
/// The defaults are in code; the binary (`main.rs`) can change the three
/// ceilings from `QN_QUOTA_STORAGE_MIB`, `QN_QUOTA_ITEMS` and
/// `QN_QUOTA_DAILY_MIB`, refusing to start on a value that is not a number,
/// so a typo in a deploy cannot switch them off silently.
///
/// > Analogy: a locker at the gym. Each member gets one locker of a given
/// > size (storage), a given number of hooks (items) and may bring in so
/// > many bags a day (daily). The desk never opens a bag; it only weighs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quotas {
    /// Bytes kept in the logs of the documents an account owns.
    pub stored: u64,
    /// Items those logs hold.
    pub items: u64,
    /// Bytes an account may send in one day.
    pub daily: u64,
    /// How far past `stored` a small item may still go: an account that
    /// is full can still edit and delete notes (a deletion first changes
    /// the folder list, which is a small item) and so free space.
    pub stored_grace: u64,
    /// How far past `items` a small item may still go.
    pub items_grace: u64,
    /// How far past `daily` a small item may still go.
    pub daily_grace: u64,
    /// How much the owner's own folder list (the manifest) may keep in its
    /// own log, whatever the account keeps, for small changes. Deleting a
    /// note or a file first changes that list, and the server is only
    /// asked to free the note's space once the change is in: without this
    /// room an account past its ceilings (one that already held more when
    /// the ceilings came in, too) could never delete anything. It counts
    /// the list's own log, not the account, so it holds however full the
    /// account is; the app folds the list often, which keeps that log far
    /// below it. Bounded, so the list cannot become a way around the
    /// ceilings: this is room for the list's own log, not a ceiling on the
    /// account. An account that is already past its ceilings (lowered
    /// ceilings, or the recount of protocol 12) still takes small changes
    /// of its list while that log fits, and their bytes add to its total.
    pub manifest_grace: u64,
    /// How many items the folder list's own log may hold that way.
    pub manifest_items_grace: u64,
}

impl Default for Quotas {
    /// 5 GiB and a million items stored, 2 GiB sent a day, with room past
    /// each for small items and room of its own for the folder list.
    fn default() -> Self {
        Self {
            stored: 5 * GIB,
            items: 1_000_000,
            daily: 2 * GIB,
            stored_grace: 64 * MIB,
            items_grace: 20_000,
            daily_grace: 128 * MIB,
            manifest_grace: 256 * MIB,
            manifest_items_grace: 100_000,
        }
    }
}

/// The ceilings that apply to one item: up to [`Quotas`] for a large item,
/// and with the grace on top for a small one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceiling {
    /// Most bytes the owner's documents may hold with the item in.
    pub bytes: u64,
    /// Most items they may hold with it in.
    pub items: u64,
    /// Past those, the item still goes in if the log of its own document
    /// keeps at most these bytes and items with it in: the room of the
    /// owner's folder list ([`Quotas::manifest_grace`]). `None` for every
    /// other item.
    pub own_log: Option<(u64, u64)>,
}

impl Quotas {
    /// The storage ceilings for an item of `len` bytes.
    pub(crate) fn ceiling(&self, len: usize) -> Ceiling {
        if len <= SMALL_ITEM {
            Ceiling {
                bytes: self.stored.saturating_add(self.stored_grace),
                items: self.items.saturating_add(self.items_grace),
                own_log: None,
            }
        } else {
            Ceiling {
                bytes: self.stored,
                items: self.items,
                own_log: None,
            }
        }
    }

    /// The storage ceilings for an item of `len` bytes going to the owner's
    /// own folder list: a small one may also use the list's own room
    /// ([`Quotas::manifest_grace`]), however full the account is; a large
    /// one is held like any other.
    pub(crate) fn manifest_ceiling(&self, len: usize) -> Ceiling {
        let c = self.ceiling(len);
        if len > SMALL_ITEM {
            return c;
        }
        Ceiling {
            own_log: Some((self.manifest_grace, self.manifest_items_grace)),
            ..c
        }
    }

    /// Checks that each ceiling takes at least the largest item the server
    /// accepts ([`MAX_FRAME`], 16 MiB) and at least one item: below that, an
    /// item could never fit, not even on an empty account or a new day, and
    /// the apps would wait for room that never comes. The binary refuses
    /// to start on such values (`main.rs`).
    pub fn check(&self) -> Result<(), String> {
        let least = MAX_FRAME as u64;
        if self.stored < least || self.daily < least {
            return Err(format!(
                "QN_QUOTA_STORAGE_MIB and QN_QUOTA_DAILY_MIB must be at least {} (the largest item the server accepts)",
                least / MIB
            ));
        }
        if self.items == 0 {
            return Err("QN_QUOTA_ITEMS must be at least 1".into());
        }
        Ok(())
    }

    /// The daily ceiling for an item of `len` bytes.
    fn daily_for(&self, len: usize) -> u64 {
        if len <= SMALL_ITEM {
            self.daily.saturating_add(self.daily_grace)
        } else {
            self.daily
        }
    }
}

/// How long an account's day lasts: what it sent counts until then.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// What [`DailyBudget::take`] reserved: the bytes and the day they were
/// counted in, so giving them back after that day ended takes nothing off
/// the new one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taken {
    start: Instant,
    len: u64,
}

/// One account's day: when it began and the bytes sent since.
struct Day {
    start: Instant,
    sent: u64,
}

#[derive(Default)]
struct Days {
    map: HashMap<AccountId, Day>,
    last_sweep: Option<Instant>,
}

/// The bytes each account sent in its current day, against
/// [`Quotas::daily`]. A fixed window per account: the day starts with the
/// first push after the last one ended. In memory, like the per-address
/// counters, in the one server process a database has; a restart starts
/// every day again, which costs at most one more day's worth.
pub(crate) struct DailyBudget {
    quotas: Quotas,
    days: Mutex<Days>,
}

impl DailyBudget {
    /// A budget with these ceilings and nothing sent yet.
    pub(crate) fn new(quotas: Quotas) -> Self {
        Self {
            quotas,
            days: Mutex::new(Days::default()),
        }
    }

    /// Reserves `len` bytes of `account`'s day for an item about to be
    /// stored; `None` (nothing reserved) when it would pass the ceiling for
    /// its size. Give the bytes back ([`DailyBudget::give_back`]) if the
    /// item is then not stored, or was there already.
    pub(crate) fn take(&self, account: AccountId, len: usize) -> Option<Taken> {
        self.take_at(account, len, Instant::now(), true)
            .map(|start| Taken {
                start,
                len: len as u64,
            })
    }

    /// Counts `len` bytes without a ceiling: for what is never refused for
    /// space (key epochs, folds that free space, envelopes to other
    /// accounts), which still uses the day.
    pub(crate) fn count(&self, account: AccountId, len: usize) {
        self.take_at(account, len, Instant::now(), false);
    }

    /// Gives back bytes [`DailyBudget::take`] reserved for an item that was
    /// not stored after all. Nothing happens if that day ended meanwhile:
    /// the bytes were counted in a day that no longer limits anything.
    pub(crate) fn give_back(&self, account: AccountId, taken: Taken) {
        let mut days = self.lock();
        if let Some(d) = days.map.get_mut(&account)
            && d.start == taken.start
        {
            d.sent = d.sent.saturating_sub(taken.len);
        }
    }

    /// What `account` sent in its current day, and how long until it ends.
    pub(crate) fn used(&self, account: AccountId) -> (u64, Duration) {
        let now = Instant::now();
        let days = self.lock();
        match days.map.get(&account) {
            Some(d) if now.duration_since(d.start) < DAY => {
                (d.sent, DAY.saturating_sub(now.duration_since(d.start)))
            }
            _ => (0, DAY),
        }
    }

    /// The counters, even if a thread panicked holding them: they are
    /// plain numbers, never half written.
    fn lock(&self) -> std::sync::MutexGuard<'_, Days> {
        self.days
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// [`DailyBudget::take`] at the instant `now`; with `check` false the
    /// bytes are counted whatever the ceiling. Gives back when the day they
    /// were counted in began, or `None` if they were refused. Days that
    /// ended are swept out as in [`Limiter`], at most once every
    /// `SWEEP_EVERY`.
    fn take_at(
        &self,
        account: AccountId,
        len: usize,
        now: Instant,
        check: bool,
    ) -> Option<Instant> {
        let ceiling = self.quotas.daily_for(len);
        let mut guard = self.lock();
        let days = &mut *guard;
        let due = days
            .last_sweep
            .is_none_or(|t| now.duration_since(t) >= SWEEP_EVERY);
        if days.map.len() > SWEEP_AT && due {
            days.map.retain(|_, d| now.duration_since(d.start) < DAY);
            days.last_sweep = Some(now);
        }
        let d = days.map.entry(account).or_insert(Day {
            start: now,
            sent: 0,
        });
        if now.duration_since(d.start) >= DAY {
            d.start = now;
            d.sent = 0;
        }
        let after = d.sent.saturating_add(len as u64);
        if check && after > ceiling {
            return None;
        }
        d.sent = after;
        Some(d.start)
    }
}

/// Which ceiling a stored use passes: storage before items, as the person
/// reads it ("out of space" says more than "too many items").
pub(crate) fn passed(used: (u64, u64), ceiling: Ceiling) -> Option<QuotaLimit> {
    if used.0 > ceiling.bytes {
        Some(QuotaLimit::Storage)
    } else if used.1 > ceiling.items {
        Some(QuotaLimit::Items)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_per_address_and_resets_after_the_window() {
        let l = Limiter::new(Limits {
            connections: Rate::per_minute(2),
            ..Limits::default()
        });
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();
        let t0 = Instant::now();
        assert!(l.hit_at(Scope::Connection, a, t0));
        assert!(l.hit_at(Scope::Connection, a, t0));
        assert!(!l.hit_at(Scope::Connection, a, t0), "third in the minute");
        assert!(l.hit_at(Scope::Connection, b, t0), "another address");
        assert!(
            l.hit_at(Scope::Connection, a, t0 + Duration::from_secs(61)),
            "new window"
        );
    }

    #[test]
    fn scopes_do_not_share_a_counter() {
        let l = Limiter::new(Limits {
            failed_logins: Rate::per_minute(1),
            ..Limits::default()
        });
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        assert!(l.hit(Scope::FailedLogin, a));
        assert!(!l.blocked(Scope::Connection, a));
        assert!(l.blocked(Scope::FailedLogin, a));
    }

    #[test]
    fn a_flood_of_addresses_is_swept_at_most_once_per_interval() {
        let l = Limiter::new(Limits::default());
        let t0 = Instant::now();
        let addr = |i: u32| IpAddr::from(std::net::Ipv6Addr::from(u128::from(i)));
        for i in 0..=SWEEP_AT as u32 {
            l.hit_at(Scope::Connection, addr(i), t0);
        }
        let last_sweep = || l.windows.lock().unwrap().last_sweep;
        l.hit_at(Scope::Connection, addr(0), t0 + Duration::from_secs(1));
        assert_eq!(last_sweep(), Some(t0 + Duration::from_secs(1)));
        // Still flooded a second later: no second walk of the map yet.
        l.hit_at(Scope::Connection, addr(0), t0 + Duration::from_secs(2));
        assert_eq!(last_sweep(), Some(t0 + Duration::from_secs(1)));
        // Once the windows end and the interval passes, they are dropped.
        let later = t0 + Duration::from_secs(120);
        l.hit_at(Scope::Connection, addr(0), later);
        assert_eq!(last_sweep(), Some(later));
        assert!(l.windows.lock().unwrap().map.len() < 10);
    }

    /// Small ceilings for the tests: 100 000 bytes a day, 10 000 more for
    /// small items.
    fn tiny() -> Quotas {
        Quotas {
            daily: 100_000,
            daily_grace: 10_000,
            ..Quotas::default()
        }
    }

    /// Each account has its own day, which starts again from nothing.
    #[test]
    fn the_day_counts_per_account_and_starts_again() {
        let b = DailyBudget::new(tiny());
        let (a, c) = (qn_sync_proto::Fixed([1; 16]), qn_sync_proto::Fixed([2; 16]));
        let t0 = Instant::now();
        let big = SMALL_ITEM + 1;
        assert!(b.take_at(a, big, t0, true).is_some());
        assert!(
            b.take_at(a, 100_000, t0, true).is_none(),
            "past the day's ceiling"
        );
        assert!(b.take_at(c, big, t0, true).is_some(), "another account");
        assert!(
            b.take_at(a, 100_000 - 1, t0 + DAY, true).is_some(),
            "a new day starts from 0"
        );
    }

    /// Bytes reserved in a day that has since ended are not taken off the
    /// new day when given back.
    #[test]
    fn bytes_given_back_after_the_day_turned_leave_the_new_day_alone() {
        let b = DailyBudget::new(tiny());
        let a = qn_sync_proto::Fixed([1; 16]);
        let t0 = Instant::now();
        let start = b.take_at(a, 50_000, t0, true).unwrap();
        b.take_at(a, 30_000, t0 + DAY, true).unwrap();
        b.give_back(a, Taken { start, len: 50_000 });
        // A large item (no grace) that fits only if the 30 000 were lost.
        assert!(
            b.take_at(a, 70_001, t0 + DAY, true).is_none(),
            "the new day still holds its 30 000 bytes"
        );
    }

    /// Small items fit in the day's grace once large ones stop, and bytes
    /// given back make room again.
    #[test]
    fn small_items_get_the_grace_and_given_back_bytes_return() {
        let b = DailyBudget::new(tiny());
        let a = qn_sync_proto::Fixed([1; 16]);
        let t0 = Instant::now();
        // Fill the day with large items up to the ceiling itself.
        assert!(b.take_at(a, 70_000, t0, true).is_some());
        assert!(
            b.take_at(a, SMALL_ITEM + 1, t0, true).is_none(),
            "a large item stops"
        );
        // A small one still fits in the grace, and so does a second.
        assert!(b.take_at(a, 30_000, t0, true).is_some());
        let start = b.take_at(a, 10_000, t0, true).expect("in the grace");
        assert!(
            b.take_at(a, 1, t0, true).is_none(),
            "the grace is used up too"
        );
        b.give_back(a, Taken { start, len: 10_000 });
        assert!(
            b.take_at(a, 10_000, t0, true).is_some(),
            "given back, room again"
        );
        // Counting without a check always goes in, and stays counted.
        b.take_at(a, 5, t0, false);
        assert!(b.take_at(a, 1, t0, true).is_none());
    }

    /// Small items get the grace, large ones the plain ceiling, small
    /// changes of the folder list the room of the list's own log on top
    /// (and nothing else does); storage is named first.
    #[test]
    fn ceilings_tell_small_items_from_large_ones() {
        let q = Quotas::default();
        assert_eq!(
            q.manifest_ceiling(SMALL_ITEM),
            Ceiling {
                own_log: Some((q.manifest_grace, q.manifest_items_grace)),
                ..q.ceiling(SMALL_ITEM)
            }
        );
        assert_eq!(q.ceiling(SMALL_ITEM).own_log, None);
        assert_eq!(
            q.manifest_ceiling(SMALL_ITEM + 1),
            q.ceiling(SMALL_ITEM + 1)
        );
        assert_eq!(q.ceiling(SMALL_ITEM).bytes, q.stored + q.stored_grace);
        assert_eq!(q.ceiling(SMALL_ITEM).items, q.items + q.items_grace);
        assert_eq!(
            q.ceiling(SMALL_ITEM + 1),
            Ceiling {
                bytes: q.stored,
                items: q.items,
                own_log: None,
            }
        );
        let c = Ceiling {
            bytes: 10,
            items: 2,
            own_log: None,
        };
        assert_eq!(passed((11, 3), c), Some(QuotaLimit::Storage));
        assert_eq!(passed((10, 3), c), Some(QuotaLimit::Items));
        assert_eq!(passed((10, 2), c), None);
    }
    /// CodeRabbit on PR 91: a ceiling smaller than the largest item would
    /// keep the apps waiting for room that never comes, so the binary
    /// refuses it; the defaults pass.
    #[test]
    fn ceilings_below_one_item_are_refused() {
        assert!(Quotas::default().check().is_ok());
        let small_day = Quotas {
            daily: MIB,
            ..Quotas::default()
        };
        assert!(small_day.check().unwrap_err().contains("at least 16"));
        let small_store = Quotas {
            stored: 15 * MIB,
            ..Quotas::default()
        };
        assert!(small_store.check().is_err());
        let no_items = Quotas {
            items: 0,
            ..Quotas::default()
        };
        assert!(no_items.check().is_err());
    }
}
