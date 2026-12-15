//! The 60 s check that each open real position still has its exchange
//! protection (audit M7, 7 Dec 2026). A stop the user cancelled in the
//! Binance app, or one Binance expired, used to go unnoticed until the
//! position settled: the panel showed a stop that did not exist.
//!
//! Run from reconcile for every live book position that is open on the
//! exchange (signal, TradingView, Pine, manual): its stop's algo order is
//! read; gone, it is placed again at the level it sat at; that failing, the
//! position is flattened and the user told. A take-profit that is gone is
//! placed again; that failing only says so (the stop still protects, the
//! app-side exit still runs).

use tauri::{AppHandle, Manager};

use crate::exchange::model::BinanceKeyCheckError as E;
use crate::exchange::providers::binance_parse::algo_fired;
use crate::exchange::providers::binance_requests::Protective;
use crate::exchange::providers::binance_rules::quantize_price;
use crate::exchange::ExchangeManager;
use crate::signal::model::Direction;
use crate::telegram::notify::Category;
use crate::vault::model::ExchangeCredential;

use super::super::model::OpenPosition;
use super::super::BotManager;
use super::live::{self, NOTE_TP_FAILED, NOTE_UNPROTECTED};
use super::{book, live_close, live_price};

pub const NOTE_STOP_REPLACED: &str = "liveStopReplaced";
pub const NOTE_STOP_LOST_FLATTENED: &str = "liveStopLostFlattened";
pub const NOTE_TP_REPLACED: &str = "liveTakeProfitReplaced";

/// What the exchange says about one protective order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectiveState {
    /// Working (`NEW`).
    Alive,
    /// Fired or firing: the position is closing on its own.
    Fired,
    /// Cancelled, expired, rejected, or unknown to Binance: no protection.
    Gone,
    /// No verdict (network, rate limit, an unexpected status): left alone.
    Unknown,
}

/// Reads one `algo_status` answer (pure). `-2013` comes after the read's
/// own retries (`bn_algo_status`); Binance's docs: an algo order cancelled
/// or expired without a fill is no longer found after 3 days, any after 90.
pub fn protective_state(res: &Result<String, E>) -> ProtectiveState {
    match res {
        Ok(s) if s == "NEW" => ProtectiveState::Alive,
        Ok(s) if algo_fired(s) => ProtectiveState::Fired,
        Ok(s) if matches!(s.as_str(), "CANCELED" | "CANCELLED" | "EXPIRED" | "REJECTED") => ProtectiveState::Gone,
        Ok(_) => ProtectiveState::Unknown,
        Err(E::Rejected { code: -2013, .. }) => ProtectiveState::Gone,
        Err(_) => ProtectiveState::Unknown,
    }
}

/// The level the stop sat at (pure): the fill entry once moved to
/// breakeven, the position's stop otherwise.
pub fn stop_level(pos: &OpenPosition) -> f64 {
    if pos.stop_at_breakeven {
        pos.entry
    } else {
        pos.sl
    }
}

/// A position younger than this is not checked yet: its entry just placed
/// the stop (and Binance can take a moment to show a new algo order).
pub const MIN_AGE_MS: u64 = 60_000;

/// Whether this pass checks `pos` at `now_ms` (pure): a live position the
/// book holds protected (an unprotected one is flattened by the book every
/// tick), past its first minute.
pub fn checked(pos: &OpenPosition, now_ms: u64) -> bool {
    pos.is_live() && !pos.unprotected && now_ms.saturating_sub(pos.opened_at) >= MIN_AGE_MS
}

/// Checks the protection of `positions` (live, open on `cred`'s venue,
/// none held by a vault reset). Each under the close claim.
pub async fn check_all(app: &AppHandle, cred: &ExchangeCredential, positions: &[OpenPosition]) {
    let bots = app.state::<BotManager>();
    let now = super::now_ms();
    for pos in positions.iter().filter(|p| checked(p, now)) {
        if !bots.claim_open(&pos.signal_id, pos.bot_kind) {
            continue; // a close is acting on it right now
        }
        check_one(app, cred, pos).await;
        bots.closing.release(&pos.signal_id, pos.bot_kind);
    }
}

async fn check_one(app: &AppHandle, cred: &ExchangeCredential, pos: &OpenPosition) {
    let bots = app.state::<BotManager>();
    let exchange = app.state::<ExchangeManager>();
    let symbol = pos.symbol.as_str();
    let long = pos.direction == Direction::Long;
    let stop = match pos.stop_algo_id {
        Some(id) => protective_state(&exchange.algo_status(cred, symbol, id).await),
        None => ProtectiveState::Gone,
    };
    let tp = match pos.tp_algo_id {
        Some(id) => protective_state(&exchange.algo_status(cred, symbol, id).await),
        None => ProtectiveState::Alive, // none placed: nothing to restore
    };
    if stop != ProtectiveState::Gone && tp != ProtectiveState::Gone {
        return;
    }
    let Ok(rules) = exchange.symbol_rules(cred, symbol).await else {
        return; // retried on the next pass
    };
    let mut next = pos.clone();
    if stop == ProtectiveState::Gone {
        let level = quantize_price(stop_level(pos), rules.tick);
        match exchange.place_protective(cred, symbol, long, Protective::Stop, level).await {
            Ok(id) => {
                next.stop_algo_id = Some(id);
                bots.push_skip(symbol, NOTE_STOP_REPLACED, None);
            }
            Err(_) => {
                // Before any flatten: one more read of the old stop. A stop
                // just placed can read "does not exist" for a moment, and a
                // second closePosition stop beside a working one is refused.
                let again = match pos.stop_algo_id {
                    Some(id) => protective_state(&exchange.algo_status(cred, symbol, id).await),
                    None => ProtectiveState::Gone,
                };
                if again != ProtectiveState::Gone {
                    return;
                }
                return lost_stop(app, cred, pos).await;
            }
        }
    }
    if tp == ProtectiveState::Gone {
        let level = quantize_price(pos.tp, rules.tick);
        match exchange.place_protective(cred, symbol, long, Protective::TakeProfit, level).await {
            Ok(id) => {
                next.tp_algo_id = Some(id);
                bots.push_skip(symbol, NOTE_TP_REPLACED, None);
            }
            Err(_) => {
                next.tp_algo_id = None;
                bots.push_skip(symbol, NOTE_TP_FAILED, None);
            }
        }
    }
    book::save_position(app, &next);
}

/// The stop is gone and could not be placed again: flattened at market.
/// Confirmed flat, the trade is settled now; not confirmed, the position
/// is flagged unprotected and the book flattens it every tick.
async fn lost_stop(app: &AppHandle, cred: &ExchangeCredential, pos: &OpenPosition) {
    let bots = app.state::<BotManager>();
    let exchange = app.state::<ExchangeManager>();
    let long = pos.direction == Direction::Long;
    let line = format!("ribqa bot: the exchange stop of the real {} position was missing and could not be placed again; closing it at market.", pos.symbol);
    crate::telegram::send_line_for(app, Category::BotError, &line, true).await;
    if live::flatten_confirmed(&exchange, cred, &pos.symbol, long, pos.qty).await {
        bots.push_skip(&pos.symbol, NOTE_STOP_LOST_FLATTENED, None);
        let price = live_price(&exchange, &pos.exchange_id, &pos.symbol, pos.bot_kind).await.unwrap_or(pos.entry);
        let record = live_close::settle_closed(app, cred, pos, price).await;
        book::close_with_record(app, pos, &record);
    } else {
        let mut bare = pos.clone();
        bare.stop_algo_id = None;
        bare.unprotected = true;
        book::save_position(app, &bare);
        bots.push_skip(&pos.symbol, NOTE_UNPROTECTED, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::engine::test_fixtures::{position, signal};

    #[test]
    fn a_missing_stop_reads_gone_and_a_working_or_fired_one_does_not() {
        let ok = |s: &str| Ok(s.to_string());
        assert_eq!(protective_state(&ok("NEW")), ProtectiveState::Alive);
        for s in ["CANCELED", "EXPIRED", "REJECTED"] {
            assert_eq!(protective_state(&ok(s)), ProtectiveState::Gone, "{s}");
        }
        for s in ["TRIGGERING", "TRIGGERED", "FINISHED"] {
            assert_eq!(protective_state(&ok(s)), ProtectiveState::Fired, "{s}: closing on its own, never placed twice");
        }
        assert_eq!(protective_state(&Err(E::Rejected { code: -2013, msg: "Order does not exist.".into() })), ProtectiveState::Gone);
        // No verdict is never "gone": a network error never places a second stop.
        assert_eq!(protective_state(&Err(E::NetworkUnavailable)), ProtectiveState::Unknown);
        assert_eq!(protective_state(&Err(E::RateLimited)), ProtectiveState::Unknown);
        assert_eq!(protective_state(&Err(E::Rejected { code: -1021, msg: String::new() })), ProtectiveState::Unknown);
        assert_eq!(protective_state(&ok("SOMETHING_NEW")), ProtectiveState::Unknown);
    }

    #[test]
    fn a_missing_stop_is_placed_again_at_the_level_it_sat_at() {
        let mut pos = position(&signal("long", 100.0, 110.0, 95.0), None);
        pos.live = true;
        pos.entry = 101.0;
        pos.stop_algo_id = Some(11);
        let now = pos.opened_at + MIN_AGE_MS;
        assert!(checked(&pos, now));
        assert!(!checked(&pos, now - 1), "its entry placed the stop a moment ago");
        assert_eq!(stop_level(&pos), 95.0);
        pos.stop_at_breakeven = true;
        assert_eq!(stop_level(&pos), 101.0, "moved to breakeven: re-placed at the entry");
        pos.unprotected = true;
        assert!(!checked(&pos, now), "the book flattens an unprotected one every tick");
        let paper = position(&signal("long", 100.0, 110.0, 95.0), None);
        assert!(!checked(&paper, now));
    }
}
