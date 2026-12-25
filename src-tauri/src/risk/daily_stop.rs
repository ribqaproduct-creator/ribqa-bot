//! What the daily stop judges right now, for the screens that show the room
//! left. Read-only, and built from the engine's own functions
//! (`bot::engine::kill_switch_phase`): the same scope choice, the same
//! start-of-day balance and the same limit, so the figure on screen is the
//! one that trips. The wallet is the last one the engine read; this command
//! never calls an exchange.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::RiskManager;
use crate::bot::engine::{daily_stop_balance, live_mode_active};
use crate::bot::BotManager;
use crate::store::StoreManager;

/// The trades one daily stop counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DailyStopScope {
    Real,
    Simulated,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyStopView {
    /// The one scope judged now: real trades while a Live bot runs or a real
    /// position is open, simulated trades otherwise. Never both.
    pub scope: DailyStopScope,
    /// Today's realized net result of that scope, USDT.
    pub today_pnl: f64,
    /// The stop in force, % of `balance`.
    pub limit_pct: f64,
    /// Balance at the start of the day. None = no wallet was read yet, so the
    /// engine cannot judge the stop either.
    pub balance: Option<f64>,
    /// The loss that trips the stop, USDT.
    pub limit: Option<f64>,
    /// What can still be lost before it trips, USDT (>= 0).
    pub room: Option<f64>,
}

/// The view of one scope (pure).
pub fn view(live_mode: bool, last_wallet: Option<f64>, declared: f64, today_pnl: f64, limit_pct: f64) -> DailyStopView {
    // The engine skips a balance of zero or less: no stop to show then.
    let balance = daily_stop_balance(live_mode, None, last_wallet, declared, today_pnl).filter(|b| *b > 0.0);
    let limit = balance.map(|b| b * limit_pct / 100.0);
    DailyStopView {
        scope: if live_mode { DailyStopScope::Real } else { DailyStopScope::Simulated },
        today_pnl,
        limit_pct,
        balance,
        limit,
        room: limit.map(|l| (l + today_pnl).max(0.0)),
    }
}

#[tauri::command]
pub fn risk_daily_stop(
    app: AppHandle,
    risk: State<RiskManager>,
    bots: State<BotManager>,
    store: State<StoreManager>,
) -> Result<DailyStopView, String> {
    let dir = app.path().app_data_dir().map_err(|_| "appDataDirUnavailable".to_string())?;
    let live_mode = live_mode_active(&bots);
    let today_pnl = store.stats_for(&dir, live_mode)?.today_pnl_quote;
    let last_wallet = bots.cached_equity().map(|(value, _)| value);
    Ok(view(live_mode, last_wallet, risk.balance(), today_pnl, risk.effective_daily_loss_pct()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_uses_the_declared_balance_and_ignores_the_wallet() {
        let v = view(false, Some(200.0), 1000.0, -5.0, 2.0);
        assert_eq!(v.scope, DailyStopScope::Simulated);
        assert_eq!((v.balance, v.limit, v.room), (Some(1000.0), Some(20.0), Some(15.0)));
    }

    #[test]
    fn real_uses_the_wallet_at_the_start_of_the_day() {
        // 195 now after losing 5 today: 200 at the start, 2% = 4, already past.
        let v = view(true, Some(195.0), 1000.0, -5.0, 2.0);
        assert_eq!(v.scope, DailyStopScope::Real);
        assert_eq!((v.balance, v.limit, v.room), (Some(200.0), Some(4.0), Some(0.0)));
    }

    #[test]
    fn a_gain_adds_to_the_room() {
        assert_eq!(view(false, None, 1000.0, 10.0, 2.0).room, Some(30.0));
    }

    #[test]
    fn real_without_a_wallet_has_no_limit_and_never_borrows_the_declared_balance() {
        let v = view(true, None, 1000.0, -5.0, 2.0);
        assert_eq!((v.balance, v.limit, v.room), (None, None, None));
        assert_eq!(v.today_pnl, -5.0);
    }

    /// The room reaches zero exactly where the engine trips.
    #[test]
    fn zero_room_is_the_engines_own_trip_line() {
        for today in [-19.99, -20.0, -20.01] {
            let trips = today <= -(1000.0 * 2.0 / 100.0);
            assert_eq!(view(false, None, 1000.0, today, 2.0).room == Some(0.0), trips, "{today}");
        }
    }

    #[test]
    fn serializes_as_the_screen_reads_it() {
        let v = serde_json::to_value(view(true, None, 1000.0, 0.0, 2.0)).unwrap();
        assert_eq!(v["scope"], "real");
        assert_eq!(v["todayPnl"], 0.0);
        assert!(v["room"].is_null());
    }
}
