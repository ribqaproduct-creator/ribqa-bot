//! What a closed real DCA / Grid cycle really cost: the fills, commission
//! and funding Binance charged, read back once per cycle and stored beside
//! the mirror's own fill record (`strategy_live_fills`).
//!
//! Until a cycle is settled its result uses the fill prices the app saw and a
//! 0.05% taker estimate, and says so. Read-only: nothing here sends an order.

use std::collections::{HashMap, HashSet};

use tauri::{AppHandle, Manager};

use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_requests::Side;
use crate::exchange::ExchangeManager;
use crate::store::StoreManager;
use crate::vault::VaultManager;

/// Fees and funding rows reach Binance's lists a little after the fill.
pub const SETTLE_AFTER_MS: u64 = 2 * 60_000;
/// Binance keeps income history for three months.
const INCOME_KEPT_MS: u64 = 88 * 86_400_000;
/// The app records a fill just after it happened.
const BEFORE_FIRST_MS: u64 = 60_000;
const AFTER_LAST_MS: u64 = 5_000;
/// Reads of one cycle before its estimate is kept for good.
const MAX_TRIES: u32 = 3;
/// Between two settlements: at most one cycle a minute, so a first start
/// after the update never spends the request limit on old cycles.
const EVERY_MS: u64 = 60_000;
/// Taker fee the estimate uses.
pub const TAKER_EST: f64 = 0.0005;

/// One settled cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct Costs {
    /// Cash flow of the exchange's own fills, before costs (USDT).
    pub gross: f64,
    /// Commission charged in USDT, plus the estimate for the fills charged in
    /// another asset.
    pub fees: f64,
    /// The asset other than USDT some commission was charged in (BNB); its
    /// part of `fees` is an estimate.
    pub fee_asset: Option<String>,
    /// Funding received (positive) or paid (negative), USDT.
    pub funding: f64,
}

impl Costs {
    pub fn net(&self) -> f64 {
        self.gross - self.fees + self.funding
    }
}

pub fn ensure_table(c: &rusqlite::Connection) -> Result<(), String> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS strategy_live_costs (
            bot_id TEXT NOT NULL,
            seq INTEGER NOT NULL,
            tries INTEGER NOT NULL DEFAULT 0,
            settled INTEGER NOT NULL DEFAULT 0,
            gross REAL NOT NULL DEFAULT 0,
            fees REAL NOT NULL DEFAULT 0,
            fee_asset TEXT,
            funding REAL NOT NULL DEFAULT 0,
            PRIMARY KEY (bot_id, seq)
        );",
    )
    .map_err(|e| e.to_string())
}

/// Every settled cycle, by bot (all bots when None).
pub fn settled(c: &rusqlite::Connection, bot_id: Option<&str>) -> Result<HashMap<(String, u32), Costs>, String> {
    ensure_table(c)?;
    let mut st = c
        .prepare("SELECT bot_id, seq, gross, fees, fee_asset, funding FROM strategy_live_costs WHERE settled = 1 AND (?1 IS NULL OR bot_id = ?1)")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([bot_id], |r| {
            Ok(((r.get(0)?, r.get(1)?), Costs { gross: r.get(2)?, fees: r.get(3)?, fee_asset: r.get(4)?, funding: r.get(5)? }))
        })
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    Ok(rows)
}

/// A closed cycle still to settle, from the app's own fills.
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub bot_id: String,
    pub seq: u32,
    /// First order the app sent in the cycle, when its id is known.
    pub first_order: Option<i64>,
    pub first_ms: u64,
    pub last_ms: u64,
    /// Sum of the absolute quantities the app recorded.
    pub traded_qty: f64,
}

/// One recorded fill: bot, seq, ts, order id, signed quantity.
pub type FillKey = (String, u32, u64, i64, f64);

/// Pure: the newest closed cycle that is old enough to read, young enough for
/// Binance's history, and not in `done`.
pub fn next_due(rows: &[FillKey], done: &HashSet<(String, u32)>, now: u64) -> Option<Due> {
    let mut per: HashMap<(&str, u32), (Due, f64)> = HashMap::new();
    for (bot, seq, ts, order, q) in rows {
        let e = per.entry((bot.as_str(), *seq)).or_insert_with(|| {
            let d = Due { bot_id: bot.clone(), seq: *seq, first_order: (*order > 0).then_some(*order), first_ms: *ts, last_ms: 0, traded_qty: 0.0 };
            (d, 0.0)
        });
        e.0.last_ms = e.0.last_ms.max(*ts);
        e.0.traded_qty += q.abs();
        e.1 += q;
    }
    per.into_values()
        .filter(|(d, net)| {
            net.abs() < 1e-9
                && d.traded_qty > 0.0
                && now >= d.last_ms.saturating_add(SETTLE_AFTER_MS)
                && d.first_ms.saturating_add(INCOME_KEPT_MS) > now
                && !done.contains(&(d.bot_id.clone(), d.seq))
        })
        .map(|(d, _)| d)
        .max_by_key(|d| d.last_ms)
}

/// Pure: the cycle's own trades out of the symbol's trades in its window.
/// They start at the first order the app sent and must net to zero over the
/// quantity the app recorded; anything else (a trade by hand in between, a
/// cut page) is None, and the estimate stays.
pub fn cost_of(due: &Due, trades: &[UserTrade]) -> Option<(f64, f64, Option<String>)> {
    let mut sorted: Vec<&UserTrade> = trades.iter().collect();
    sorted.sort_by_key(|t| (t.time, t.id));
    let from = match due.first_order {
        Some(id) => sorted.iter().position(|t| t.order_id == id)?,
        None => sorted.iter().position(|t| t.time + AFTER_LAST_MS >= due.first_ms)?,
    };
    let (mut net, mut qty, mut gross, mut fees, mut other) = (0.0, 0.0, 0.0, 0.0, None);
    for t in &sorted[from..] {
        let signed = if t.side == Side::Buy { t.qty } else { -t.qty };
        net += signed;
        qty += t.qty;
        gross -= signed * t.price;
        if t.commission_asset == "USDT" || t.commission == 0.0 {
            fees += t.commission;
        } else {
            fees += t.qty * t.price * TAKER_EST;
            other = Some(t.commission_asset.clone());
        }
    }
    let tolerance = due.traded_qty * 1e-6;
    (net.abs() <= tolerance && (qty - due.traded_qty).abs() <= tolerance).then_some((gross, fees, other))
}

fn dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok()
}

fn find_due(app: &AppHandle, now: u64) -> Option<Due> {
    let d = dir(app)?;
    app.state::<StoreManager>()
        .strategy(&d, |c| {
            super::strategy_live::ensure_table(c)?;
            ensure_table(c)?;
            let done: HashSet<(String, u32)> = c
                .prepare("SELECT bot_id, seq FROM strategy_live_costs WHERE settled = 1 OR tries >= ?1")
                .and_then(|mut st| st.query_map([MAX_TRIES], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
                .map_err(|e| e.to_string())?;
            let rows: Vec<FillKey> = c
                .prepare("SELECT bot_id, seq, ts, COALESCE(order_id, 0), signed_qty FROM strategy_live_fills ORDER BY id")
                .and_then(|mut st| {
                    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?.max(0) as u64, r.get(3)?, r.get(4)?)))?.collect()
                })
                .map_err(|e| e.to_string())?;
            Ok(next_due(&rows, &done, now))
        })
        .ok()
        .flatten()
}

fn store(app: &AppHandle, due: &Due, costs: Option<&Costs>) {
    let Some(d) = dir(app) else { return };
    let _ = app.state::<StoreManager>().strategy(&d, |c| {
        ensure_table(c)?;
        let none = Costs { gross: 0.0, fees: 0.0, fee_asset: None, funding: 0.0 };
        let k = costs.unwrap_or(&none);
        c.execute(
            "INSERT INTO strategy_live_costs(bot_id, seq, tries, settled, gross, fees, fee_asset, funding) VALUES (?1,?2,1,?3,?4,?5,?6,?7)
             ON CONFLICT(bot_id, seq) DO UPDATE SET tries = tries + 1, settled = ?3, gross = ?4, fees = ?5, fee_asset = ?6, funding = ?7",
            rusqlite::params![due.bot_id, due.seq, costs.is_some(), k.gross, k.fees, k.fee_asset, k.funding],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    });
}

static LAST_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Settles at most one closed cycle. Called at the end of a mirror pass,
/// after the orders. A cycle that began before a vault reset is left alone:
/// the key in the vault may be another account's.
pub async fn settle_next(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let now = crate::bot::engine::now_ms();
    if now.saturating_sub(LAST_MS.load(Ordering::Relaxed)) < EVERY_MS {
        return;
    }
    LAST_MS.store(now, Ordering::Relaxed);
    let Some(due) = find_due(app, now) else { return };
    let reset_at = crate::bot::engine::reconcile::vault_reset_at(app);
    let state = app.state::<super::strategy_live::StrategyLiveManager>().get(&due.bot_id);
    let Some((symbol, venue)) = state.and_then(|s| Some((s.symbol.clone()?, s.venue().to_string()))) else {
        return store_unreadable(app, &due);
    };
    if venue != "binance" || crate::bot::engine::reconcile::opened_before_reset(due.first_ms, reset_at) {
        return store_unreadable(app, &due);
    }
    // Background read: it must not count as the user being active.
    let Some(cred) = app.state::<VaultManager>().credential_quiet(&venue) else { return };
    let exchange = app.state::<ExchangeManager>();
    let (from, to) = (due.first_ms.saturating_sub(BEFORE_FIRST_MS), due.last_ms + AFTER_LAST_MS);
    // A failed read is tried again later; only an answer that does not match
    // counts as a try.
    let Ok(trades) = exchange.user_trades_between(&cred, &symbol, from, to).await else { return };
    let Some((gross, fees, fee_asset)) = cost_of(&due, &trades) else {
        return store(app, &due, None);
    };
    let Ok(funding) = exchange.funding_between(&cred, &symbol, from, to).await else { return };
    store(app, &due, Some(&Costs { gross, fees, fee_asset, funding }));
}

/// Never readable with this key or venue: the estimate is final.
fn store_unreadable(app: &AppHandle, due: &Due) {
    for _ in 0..MAX_TRIES {
        store(app, due, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: i64, order_id: i64, side: Side, price: f64, qty: f64, commission: f64, asset: &str, time: u64) -> UserTrade {
        UserTrade { id, order_id, side, price, qty, commission, commission_asset: asset.into(), time }
    }
    fn due() -> Due {
        Due { bot_id: "b".into(), seq: 2, first_order: Some(10), first_ms: 100_000, last_ms: 500_000, traded_qty: 4.0 }
    }

    // A real cycle's result is what Binance charged: its own fill prices and
    // commission, and never the previous cycle's close in the same minute.
    #[test]
    fn a_cycle_costs_what_its_own_trades_say() {
        let trades = [
            t(1, 9, Side::Sell, 99.0, 1.0, 0.05, "USDT", 60_000),
            t(2, 10, Side::Buy, 100.0, 1.0, 0.04, "USDT", 99_500),
            t(3, 11, Side::Buy, 90.0, 1.0, 0.036, "USDT", 200_000),
            t(4, 12, Side::Sell, 96.0, 2.0, 0.0768, "USDT", 499_000),
        ];
        let (gross, fees, other) = cost_of(&due(), &trades).unwrap();
        assert!((gross - 2.0).abs() < 1e-9);
        assert!((fees - 0.1528).abs() < 1e-9);
        assert_eq!(other, None);
        let c = Costs { gross, fees, fee_asset: None, funding: -0.1 };
        assert!((c.net() - 1.7472).abs() < 1e-9);
    }

    #[test]
    fn a_trade_by_hand_or_a_cut_list_keeps_the_estimate() {
        let open = t(2, 10, Side::Buy, 100.0, 2.0, 0.1, "USDT", 99_500);
        let close = t(4, 12, Side::Sell, 96.0, 2.0, 0.1, "USDT", 499_000);
        assert!(cost_of(&due(), &[open.clone(), close.clone()]).is_some());
        assert_eq!(cost_of(&due(), std::slice::from_ref(&open)), None, "not flat");
        let by_hand = [t(3, 77, Side::Buy, 95.0, 1.0, 0.0, "USDT", 300_000), t(5, 78, Side::Sell, 97.0, 1.0, 0.0, "USDT", 310_000)];
        assert_eq!(cost_of(&due(), &[vec![open, close], by_hand.to_vec()].concat()), None, "more was traded than the app sent");
        assert_eq!(cost_of(&due(), &[]), None);
    }

    #[test]
    fn a_bnb_fee_is_named_and_estimated() {
        let trades = [t(2, 10, Side::Buy, 100.0, 2.0, 0.0001, "BNB", 99_500), t(4, 12, Side::Sell, 100.0, 2.0, 0.1, "USDT", 499_000)];
        let (_, fees, other) = cost_of(&due(), &trades).unwrap();
        assert_eq!(other.as_deref(), Some("BNB"));
        assert!((fees - 0.2).abs() < 1e-9);
    }

    #[test]
    fn only_closed_cycles_binance_still_knows_are_read() {
        let day = 86_400_000u64;
        let now = 200 * day;
        let row = |seq: u32, ts: u64, q: f64| ("b".to_string(), seq, ts, 5, q);
        let rows = [
            row(1, now - 120 * day, 1.0),
            row(1, now - 119 * day, -1.0),
            row(2, now - 3 * day, 1.0),
            row(2, now - 2 * day, -1.0),
            row(3, now - day, 1.0),
            row(3, now - 1_000, -1.0),
            row(4, now - 500_000, 1.0),
        ];
        let d = next_due(&rows, &HashSet::new(), now).unwrap();
        assert_eq!((d.seq, d.traded_qty, d.first_order), (2, 2.0, Some(5)), "1 is too old, 3 too fresh, 4 open");
        assert_eq!(next_due(&rows, &HashSet::from([("b".to_string(), 2)]), now), None);
        assert_eq!(next_due(&rows, &HashSet::new(), now + SETTLE_AFTER_MS).unwrap().seq, 3);
    }

    #[test]
    fn a_settled_cycle_is_read_back() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        assert!(settled(&c, None).unwrap().is_empty());
        c.execute_batch(
            "INSERT INTO strategy_live_costs VALUES ('b', 1, 1, 1, 5.0, 1.0, 'BNB', -0.5);
             INSERT INTO strategy_live_costs VALUES ('b', 2, 3, 0, 0, 0, NULL, 0);",
        )
        .unwrap();
        let all = settled(&c, Some("b")).unwrap();
        assert_eq!(all.len(), 1, "a cycle that could not be read keeps its estimate");
        assert!((all[&("b".to_string(), 1)].net() - 3.5).abs() < 1e-9);
        assert!(settled(&c, Some("x")).unwrap().is_empty());
    }
}
