//! The vault's idle budget: how long the decrypted keys are allowed to stay in
//! memory after the last time the vault was actually USED.
//!
//! Keys must not outlive the idle budget: the desk is designed to run
//! unattended for days, and one password entry must not leave the keys
//! decrypted until the process exits.
//!
//! Two decisions are worth defending here:
//!
//! **The clock is injected.** A 30-minute timer that can only be tested by
//! waiting 30 minutes is a timer that is never tested. `Clock` has exactly one
//! method, so the test double is three lines and the production implementation
//! is three lines.
//!
//! **Two clocks, and the larger step counts.** `Instant` never goes backwards,
//! but on macOS it stands still while the computer sleeps: a laptop closed for
//! the night woke up with the budget unspent. `SystemTime` counts the sleep,
//! but it jumps when NTP or the user corrects it. So idle time is summed step
//! by step (the watchdog looks every minute), each step taking whichever clock
//! moved further. A clock set back adds nothing by itself and the monotonic
//! clock carries on; it never gives time back. A clock set forward can lock
//! early, which is the safe side.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The two millisecond sources, together so injecting them is cheap.
///
/// `Send + Sync` because the timer lives inside Tauri-managed state, which is
/// shared across the command threads and the watchdog task.
pub trait Clock: Send + Sync {
    /// Milliseconds since some fixed origin. Must never decrease.
    fn now_ms(&self) -> u64;
    /// Wall-clock milliseconds: counts sleep, may jump either way.
    fn wall_ms(&self) -> u64;
}

/// Production clock: `Instant` deltas from process start, and `SystemTime`.
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        // Saturates rather than wraps; a u64 of milliseconds is ~584 million
        // years, so the cast is a formality either way.
        self.origin.elapsed().as_millis().min(u64::MAX as u128) as u64
    }

    fn wall_ms(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }
}

/// Idle time since the last use, summed up to the last look at the clocks.
#[derive(Clone, Copy)]
struct Idle {
    ms: u64,
    mono: u64,
    wall: u64,
}

/// Tracks when the vault was last used and whether the budget is spent.
///
/// It deliberately knows nothing about sessions, credentials or Tauri: it holds
/// one idle time and one budget. The decision of what counts as a "use", and
/// what happens when the budget is spent, belongs to `VaultManager`.
pub struct IdleTimer {
    /// Settable from the UI (Settings → exchange keys → auto-lock), so it sits
    /// behind its own lock; the expiry rule reads it on every check. Zero:
    /// the user chose never to lock, so nothing expires.
    budget: Mutex<Duration>,
    clock: Box<dyn Clock>,
    /// `None` means "nothing to expire" — the vault is locked or was never
    /// unlocked. Distinguishing that from "used at time 0" matters: a locked
    /// vault with a stale stamp would read as permanently expired, and the
    /// watchdog would spend every tick re-locking an already locked vault.
    idle: Mutex<Option<Idle>>,
}

impl IdleTimer {
    pub fn new(budget: Duration, clock: Box<dyn Clock>) -> Self {
        Self {
            budget: Mutex::new(budget),
            clock,
            idle: Mutex::new(None),
        }
    }

    /// The configured timer: budget from the environment, system clocks.
    pub fn from_config() -> Self {
        Self::new(
            Duration::from_secs(crate::app::endpoints::vault_idle_minutes() * 60),
            Box::new(SystemClock::new()),
        )
    }

    /// Records a use. Resets the budget from now.
    pub fn touch(&self) {
        *self.idle.lock().expect("idle mutex") = Some(Idle { ms: 0, mono: self.clock.now_ms(), wall: self.clock.wall_ms() });
    }

    /// Forgets the last use — the vault is locked, there is nothing to expire.
    pub fn clear(&self) {
        *self.idle.lock().expect("idle mutex") = None;
    }

    /// True when the budget has been spent since the last recorded use.
    ///
    /// False when nothing was ever recorded, so a locked vault is never
    /// "expired" — it is already in the state expiry would produce.
    pub fn expired(&self) -> bool {
        let budget = self.budget();
        let mut guard = self.idle.lock().expect("idle mutex");
        let Some(idle) = guard.as_mut() else { return false };
        // Summed even while the budget is "never": a time chosen later counts
        // from the last use.
        let (mono, wall) = (self.clock.now_ms(), self.clock.wall_ms());
        // Saturating: a clock behind its last reading adds nothing.
        idle.ms = idle.ms.saturating_add(mono.saturating_sub(idle.mono).max(wall.saturating_sub(idle.wall)));
        (idle.mono, idle.wall) = (mono, wall);
        !budget.is_zero() && idle.ms >= budget.as_millis() as u64
    }

    /// The budget in whole minutes, for the UI to state.
    ///
    /// The user is told the number the backend actually enforces rather than a
    /// literal repeated in a translation file, so a changed `.env` cannot leave
    /// the panel advertising a timeout that is not in force.
    pub fn budget_minutes(&self) -> u64 {
        self.budget().as_secs() / 60
    }

    fn budget(&self) -> Duration {
        *self.budget.lock().expect("idle mutex")
    }

    /// A new budget, counted from the last use already recorded: shortening
    /// it on a vault idle for longer than the new budget locks it on the next
    /// check, which is the safe reading of "lock after N minutes".
    pub fn set_budget(&self, budget: Duration) {
        *self.budget.lock().expect("idle mutex") = budget;
    }
}

/// A clock the test drives by hand, so the 30-minute budget is exercised in
/// microseconds. Shared handle: the timer owns one clone, the test keeps
/// another and advances it.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct TestClock {
    ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Wall-clock offset from `ms`: grows in sleep, moves when it is set.
    shift: std::sync::Arc<std::sync::atomic::AtomicI64>,
}

#[cfg(test)]
impl TestClock {
    pub(crate) fn advance(&self, ms: u64) {
        self.ms.fetch_add(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// The wall clock alone moves: macOS sleep, or the clock was set.
    pub(crate) fn shift_wall(&self, ms: i64) {
        self.shift.fetch_add(ms, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        self.ms.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn wall_ms(&self) -> u64 {
        const EPOCH: u64 = 1_790_000_000_000;
        (EPOCH + self.now_ms()).saturating_add_signed(self.shift.load(std::sync::atomic::Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timer(budget_ms: u64) -> (IdleTimer, TestClock) {
        let clock = TestClock::default();
        (
            IdleTimer::new(Duration::from_millis(budget_ms), Box::new(clock.clone())),
            clock,
        )
    }

    #[test]
    fn a_timer_that_was_never_touched_is_not_expired() {
        // Otherwise every watchdog tick would try to re-lock a vault that has
        // never been unlocked.
        let (t, clock) = timer(1_000);
        clock.advance(10_000);
        assert!(!t.expired());
    }

    #[test]
    fn the_budget_expires_exactly_at_the_boundary() {
        let (t, clock) = timer(1_000);
        t.touch();
        clock.advance(999);
        assert!(!t.expired(), "one millisecond short must still be alive");
        clock.advance(1);
        assert!(
            t.expired(),
            "the budget is spent at the boundary, not after it"
        );
    }

    #[test]
    fn a_use_inside_the_budget_defers_expiry() {
        // This is the whole point of the design: idle means NOT USED, not
        // "unlocked a while ago".
        let (t, clock) = timer(1_000);
        t.touch();
        clock.advance(900);
        t.touch();
        clock.advance(900);
        assert!(!t.expired());
        clock.advance(100);
        assert!(t.expired());
    }

    #[test]
    fn sleep_the_monotonic_clock_missed_counts() {
        let (t, clock) = timer(30 * 60_000);
        t.touch();
        clock.advance(60_000);
        assert!(!t.expired());
        clock.shift_wall(8 * 3_600_000);
        assert!(t.expired(), "a night asleep spends the budget");
    }

    #[test]
    fn a_clock_set_back_neither_locks_nor_buys_time() {
        let (t, clock) = timer(10_000);
        t.touch();
        clock.advance(4_000);
        clock.shift_wall(-5 * 3_600_000);
        assert!(!t.expired(), "not locked by the correction");
        clock.advance(5_999);
        assert!(!t.expired());
        clock.advance(1);
        assert!(t.expired(), "the budget did not grow either");
        // Sleep after the correction still counts in full.
        t.touch();
        clock.shift_wall(-3_600_000);
        assert!(!t.expired());
        clock.shift_wall(10_000);
        assert!(t.expired());
    }

    #[test]
    fn clearing_puts_the_timer_back_to_having_nothing_to_expire() {
        let (t, clock) = timer(1_000);
        t.touch();
        clock.advance(5_000);
        assert!(t.expired());
        t.clear();
        assert!(!t.expired());
    }

    #[test]
    fn a_shorter_budget_applies_to_the_running_session() {
        let (t, clock) = timer(10_000);
        t.touch();
        clock.advance(2_000);
        assert!(!t.expired());
        t.set_budget(Duration::from_millis(1_000));
        assert!(t.expired(), "idle past the new budget locks now");
    }

    #[test]
    fn a_zero_budget_never_expires_and_a_new_one_counts_from_the_last_use() {
        let (t, clock) = timer(0);
        t.touch();
        clock.advance(90 * 24 * 3_600_000);
        assert!(!t.expired(), "the user chose never to lock");
        t.set_budget(Duration::from_secs(60));
        assert!(t.expired(), "choosing a time again applies at once");
    }

    #[test]
    fn the_budget_is_reported_in_whole_minutes() {
        let t = IdleTimer::new(Duration::from_secs(30 * 60), Box::new(TestClock::default()));
        assert_eq!(t.budget_minutes(), 30);
    }
}
