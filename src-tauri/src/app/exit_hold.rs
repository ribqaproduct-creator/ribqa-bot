//! The window close and the user's quit wait for a real entry between its
//! market order and its booking (audit H2): at most
//! `inflight::CLOSE_WAIT`, then the app closes whatever happens (a record
//! left on disk is resolved at the next start). New entries stop meanwhile.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::bot::engine::inflight;

/// Set once a wait ended: the close it held now goes through.
static RELEASED: AtomicBool = AtomicBool::new(false);

/// Whether a close must wait (pure).
pub fn should_hold(released: bool, in_flight: usize) -> bool {
    !released && in_flight > 0
}

/// Whether this close request is held now.
pub fn hold_close() -> bool {
    should_hold(RELEASED.load(Ordering::SeqCst), inflight::in_flight())
}

/// Waits for the entries in flight (bounded), then lets the close through.
pub async fn wait() {
    let _ = inflight::wait_idle(inflight::CLOSE_WAIT).await;
    RELEASED.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_waits_only_for_an_entry_in_flight_and_only_once() {
        assert!(!should_hold(false, 0), "nothing in flight: closes at once");
        assert!(should_hold(false, 1));
        assert!(!should_hold(true, 1), "the bounded wait ended: closes even if one is still out");
        assert_eq!(inflight::CLOSE_WAIT, std::time::Duration::from_secs(10));
    }
}
