//! Closing a LIVE position and settling it on REAL fills and fees.
//!
//! The upcoming real-money test exists to measure execution against the
//! Sentinel ledger, so the trade record must carry what Binance executed, not
//! the tick price the app saw when it decided: the exit is the volume-weighted
//! price over every closing fill (partial legs included) and the fee is the
//! commission Binance charged. When fills cannot be fetched the record falls
//! back to the order responses / trigger levels and says so with a note.

use tauri::{AppHandle, Manager};

use crate::exchange::providers::binance_fills::{summarize_fills, FillSummary};
use crate::exchange::providers::binance_parse::OrderFill;
use crate::exchange::ExchangeManager;
use crate::signal::model::Direction;
use crate::store::model::TradeRecord;
use crate::vault::VaultManager;

use super::super::model::{OpenPosition, FUTURES_FEE_RATE};
use super::super::BotManager;
use super::live::{
    EXIT_KEY_RESET_BOOK_CLOSE, NOTE_DIRECTION_MISMATCH, NOTE_FEE_NOT_USDT, NOTE_FILLS_UNAVAILABLE,
    NOTE_KEY_REPLACED_HELD, SKIP_CLOSE_FAILED, SKIP_VAULT_LOCKED,
};
use super::now_ms;
use super::pnl::{LEDGER_FUNDING_PCT, LEDGER_ROUND_TRIP_PCT};
use super::reconcile::{
    exchange_state, infer_exit_reason, order_allowed_after_reset, reference_exit, vault_reset_at, ExchangeSide,
};

/// A closed position's stop or take-profit could not be cancelled (L3).
pub const NOTE_LEFTOVER_ORDERS: &str = "liveLeftoverOrders";

/// Slack before `opened_at` for the fill query: the app's clock stamps the
/// position before the order round trip, and local clocks drift from
/// Binance's. The entry order id then trims the window exactly.
const FILL_WINDOW_SLACK_MS: u64 = 60_000;

/// What the round trip really was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settlement {
    pub entry: f64,
    pub exit: f64,
    pub qty: f64,
    pub commission_usdt: Option<f64>,
    /// Funding received (+) or paid (-) over the hold, USDT; None = not read.
    pub funding_usdt: Option<f64>,
    /// The exit is an executed price (fills or our own order's response),
    /// not a trigger level standing in for one.
    pub exit_is_fill: bool,
}

pub fn settlement_from_summary(s: &FillSummary) -> Settlement {
    Settlement {
        entry: s.entry_price,
        exit: s.exit_price,
        qty: s.exit_qty,
        commission_usdt: s.commission_usdt,
        funding_usdt: None,
        exit_is_fill: true,
    }
}

/// Without fills: the entry order's own average, the exchange-reduced partial
/// leg blended in by quantity, and `final_exit` for the remainder.
pub fn fallback_settlement(pos: &OpenPosition, final_exit: f64, exit_is_fill: bool) -> Settlement {
    let partial = pos
        .partial_price
        .filter(|_| pos.partial_qty > 0.0 && pos.partial_qty < pos.qty);
    let exit = match partial {
        Some(p) => (p * pos.partial_qty + final_exit * (pos.qty - pos.partial_qty)) / pos.qty,
        None => final_exit,
    };
    Settlement {
        entry: pos.entry,
        exit,
        qty: pos.qty,
        commission_usdt: None,
        funding_usdt: None,
        exit_is_fill,
    }
}

/// The persisted record of a live trade. `unlevered_net_pct` stays on the
/// ledger's scale: real move − real fees − real funding as % of entry
/// notional; funding that could not be read is the ledger's assumption there,
/// 0 in quote, and flagged (`funding_missing`). Unknown fees fall back to the
/// ledger's 0.10 round trip there, and to the desk's taker model in quote.
pub fn live_trade_record(
    pos: &OpenPosition,
    s: &Settlement,
    reason: &str,
    closed_at: u64,
) -> TradeRecord {
    let long = pos.direction == Direction::Long;
    let sign = if long { 1.0 } else { -1.0 };
    let notional = s.entry * s.qty;
    let move_pct = if s.entry > 0.0 {
        sign * (s.exit - s.entry) / s.entry * 100.0
    } else {
        0.0
    };
    let fee_pct = match s.commission_usdt {
        Some(c) if notional > 0.0 => c / notional * 100.0,
        _ => LEDGER_ROUND_TRIP_PCT,
    };
    let funding = match s.funding_usdt {
        Some(f) if notional > 0.0 => -f / notional * 100.0,
        _ => sign * LEDGER_FUNDING_PCT,
    };
    let fees_quote = s
        .commission_usdt
        .unwrap_or(notional * 2.0 * FUTURES_FEE_RATE);
    let pnl_quote = sign * (s.exit - s.entry) * s.qty - fees_quote + s.funding_usdt.unwrap_or(0.0);
    TradeRecord {
        id: 0,
        signal_id: pos.signal_id.clone(),
        bot_kind: pos.bot_kind.as_str().to_string(),
        exchange_id: pos.exchange_id.clone(),
        symbol: pos.symbol.clone(),
        direction: pos.direction,
        entry: s.entry,
        exit: s.exit,
        leverage: pos.leverage,
        capital: pos.capital,
        pnl_pct: if pos.capital > 0.0 {
            pnl_quote / pos.capital * 100.0
        } else {
            0.0
        },
        pnl_quote,
        exit_reason: reason.to_string(),
        fr_at_open: pos.fr_at_open,
        ld_at_open: pos.ld_at_open,
        opened_at: pos.opened_at,
        closed_at,
        unlevered_net_pct: Some(move_pct - fee_pct - funding),
        live: true,
        fill_entry: Some(s.entry),
        fill_exit: s.exit_is_fill.then_some(s.exit),
        commission_usdt: s.commission_usdt,
        sizing_mode: pos.sizing_mode.as_str().to_string(),
        risk_pct: pos.risk_pct,
        // The REAL notional at the fill, not the planned one.
        notional_usdt: Some(notional),
        effective_leverage: (pos.capital > 0.0).then(|| notional / pos.capital),
        risk_capped: pos.risk_capped,
        pnl_usdt: pnl_quote,
        pnl_pct_of_capital: if pos.capital > 0.0 {
            pnl_quote / pos.capital * 100.0
        } else {
            0.0
        },
        // Only a veto close carried a reason; the desktop app has none since
        // v0.4 (no signal stream).
        veto_reason_code: None,
        veto_reason_text: None,
        tp_target: Some(pos.tp_target.clone()),
        tp_fallback_from: pos.tp_fallback_from.clone(),
        manual: pos.manual,
        recalc: None,
        funding_pct: s.funding_usdt.filter(|_| pos.capital > 0.0).map(|f| if f == 0.0 { 0.0 } else { -f / pos.capital * 100.0 }),
        funding_missing: s.funding_usdt.is_none(),
    }
}

/// The record of a held position the user closed in the app only
/// (`EXIT_KEY_RESET_BOOK_CLOSE`): nothing was sent to the exchange, so no
/// fill exists and no exit price is known. The row books flat (exit =
/// entry, P&L 0, no fee) with no fill and no unlevered figure, so no total
/// counts a result that was never measured.
pub fn key_reset_book_record(pos: &OpenPosition, closed_at: u64) -> TradeRecord {
    let s = Settlement { entry: pos.entry, exit: pos.entry, qty: pos.qty, commission_usdt: None, funding_usdt: None, exit_is_fill: false };
    TradeRecord {
        pnl_pct: 0.0,
        pnl_quote: 0.0,
        pnl_usdt: 0.0,
        pnl_pct_of_capital: 0.0,
        unlevered_net_pct: None,
        funding_missing: false,
        fill_entry: None,
        fill_exit: None,
        commission_usdt: None,
        ..live_trade_record(pos, &s, EXIT_KEY_RESET_BOOK_CLOSE, closed_at)
    }
}

/// Flattens a live position the book decided to close (`reason` at
/// `book_price`). Re-reads the exchange first: if it is ALREADY flat, a
/// protective order fired and that — not the book's reason — is recorded.
/// Err = nothing recorded; the position stays in the book and retries.
pub async fn close_live(
    app: &AppHandle,
    pos: &OpenPosition,
    reason: &str,
    book_price: f64,
) -> Result<TradeRecord, &'static str> {
    // Before any exchange call: the key may be another account's.
    if !order_allowed_after_reset(pos.opened_at, vault_reset_at(app)) {
        return Err(NOTE_KEY_REPLACED_HELD);
    }
    let exchange = app.state::<ExchangeManager>();
    let Some(cred) = app.state::<VaultManager>().credential(&pos.exchange_id) else {
        return Err(SKIP_VAULT_LOCKED);
    };
    let account = exchange
        .futures_account(&cred)
        .await
        .map_err(|_| SKIP_CLOSE_FAILED)?;
    let amt = account
        .positions
        .iter()
        .find(|p| p.symbol == pos.symbol)
        .map(|p| p.position_amt);
    let long = pos.direction == Direction::Long;
    match exchange_state(long, amt) {
        ExchangeSide::Mismatch => Err(NOTE_DIRECTION_MISMATCH),
        ExchangeSide::Flat => Ok(settle_closed(app, &cred, pos, book_price).await),
        ExchangeSide::Open => {
            // Size from the exchange itself: step-compliant, and it is what
            // is actually held after any partial. Done only once the account
            // reads flat (a remainder gets one more reduce): a short fill used
            // to cancel the stop and book a close that left exposure behind.
            // Not flat = nothing recorded, the stop stays, the next tick retries.
            let size = amt.unwrap_or_default().abs();
            let fill = exchange
                .flatten(&cred, &pos.symbol, long, size)
                .await
                .map_err(|_| SKIP_CLOSE_FAILED)?;
            cancel_leftovers(app, &cred, pos).await;
            Ok(settle(app, &cred, pos, reason, fill.avg_price, true).await)
        }
    }
}

/// Settles a position the exchange already closed: which protective order
/// fired decides the reason; leftovers on the symbol are cancelled.
pub async fn settle_closed(
    app: &AppHandle,
    cred: &crate::vault::model::ExchangeCredential,
    pos: &OpenPosition,
    book_price: f64,
) -> TradeRecord {
    let exchange = app.state::<ExchangeManager>();
    let fired = |id: Option<i64>| {
        let exchange = &exchange;
        async move {
            match id {
                Some(id) => exchange
                    .algo_status(cred, &pos.symbol, id)
                    .await
                    .is_ok_and(|s| crate::exchange::providers::binance_parse::algo_fired(&s)),
                None => false,
            }
        }
    };
    let stop_fired = fired(pos.stop_algo_id).await;
    let tp_fired = fired(pos.tp_algo_id).await;
    let reason = infer_exit_reason(stop_fired, tp_fired, pos.stop_at_breakeven);
    cancel_leftovers(app, cred, pos).await;
    let exit = reference_exit(pos, reason).unwrap_or(book_price);
    settle(app, cred, pos, reason, exit, false).await
}

/// Books a real entry that was closed again at once for want of a usable stop:
/// it never reached the book, but it cost a round trip, which history and the
/// daily stop must count. `pos` is the planned position.
pub async fn book_flattened(app: &AppHandle, pos: &OpenPosition, fill: &OrderFill) {
    let Some(cred) = app.state::<crate::vault::VaultManager>().credential(&pos.exchange_id) else {
        app.state::<BotManager>().push_skip(&pos.symbol, NOTE_FILLS_UNAVAILABLE, None);
        return;
    };
    let pos = OpenPosition {
        live: true,
        entry: fill.avg_price,
        qty: fill.executed_qty,
        entry_order_id: Some(fill.order_id),
        ..pos.clone()
    };
    let record = settle(app, &cred, &pos, "unprotected", fill.avg_price, false).await;
    super::book::close_with_record(app, &pos, &record);
}

/// A closed position's leftover protective order (audit L3): its stop or
/// take-profit that could not be cancelled after the close. A closePosition
/// stop left on a flat symbol would act on the user's next position there.
/// Retried by id (never the whole symbol: the user's own orders placed since
/// stay) on every reconcile pass. Memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// The bot whose closed position left it (a delete waits for it).
    pub kind: crate::bot::model::BotKind,
    pub venue: String,
    pub symbol: String,
    pub algo_ids: Vec<i64>,
}

static LEFTOVERS: std::sync::Mutex<Vec<Leftover>> = std::sync::Mutex::new(Vec::new());

fn leftovers() -> std::sync::MutexGuard<'static, Vec<Leftover>> {
    LEFTOVERS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Leftover protective orders of `kind`'s closed positions still on the
/// exchange (memory only, as the retry list is).
pub fn leftovers_for(kind: crate::bot::model::BotKind) -> usize {
    leftovers().iter().filter(|l| l.kind == kind).map(|l| l.algo_ids.len().max(1)).sum()
}

/// Cancel attempts right after a close.
const CANCEL_ATTEMPTS: u32 = 3;

/// Clears the symbol's orders after a close, retried; failing that, says so
/// and keeps the position's own protective ids for the reconcile retry.
async fn cancel_leftovers(app: &AppHandle, cred: &crate::vault::model::ExchangeCredential, pos: &OpenPosition) {
    let exchange = app.state::<ExchangeManager>();
    for attempt in 0..CANCEL_ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(1_000)).await;
        }
        if exchange.cancel_symbol_orders(cred, &pos.symbol).await.is_ok() {
            return;
        }
    }
    let ids: Vec<i64> = [pos.stop_algo_id, pos.tp_algo_id].into_iter().flatten().collect();
    app.state::<BotManager>().push_skip(&pos.symbol, NOTE_LEFTOVER_ORDERS, None);
    if !ids.is_empty() {
        leftovers().push(Leftover { kind: pos.bot_kind, venue: pos.exchange_id.clone(), symbol: pos.symbol.clone(), algo_ids: ids });
    }
}

/// A cancel answer that settles one leftover id (pure): cancelled, or
/// Binance no longer knows it (fired, expired, already cancelled).
pub fn leftover_settled(res: &Result<(), crate::exchange::model::BinanceKeyCheckError>) -> bool {
    use crate::exchange::model::BinanceKeyCheckError as E;
    matches!(res, Ok(()) | Err(E::Rejected { code: -2011 | -2013, .. }))
}

/// Retries the leftover cancels on `cred`'s venue (from reconcile).
pub async fn retry_leftovers(app: &AppHandle, cred: &crate::vault::model::ExchangeCredential) {
    let mine: Vec<Leftover> = leftovers().iter().filter(|l| l.venue == cred.exchange_id).cloned().collect();
    if mine.is_empty() {
        return;
    }
    let exchange = app.state::<ExchangeManager>();
    for l in mine {
        let mut left = Vec::new();
        for id in &l.algo_ids {
            if !leftover_settled(&exchange.cancel_algo(cred, &l.symbol, *id).await) {
                left.push(*id);
            }
        }
        let mut g = leftovers();
        g.retain(|x| x != &l);
        if !left.is_empty() {
            g.push(Leftover { algo_ids: left, ..l });
        }
    }
}

/// Reads of the trade list after a close: its last fills can be missing for
/// a moment (F14). Bounded, so a close is never held up for long; after the
/// last one the record says its fills were unavailable.
const FILL_READS: u32 = 4;
const FILL_READ_PAUSE: std::time::Duration = std::time::Duration::from_millis(700);

async fn settle(
    app: &AppHandle,
    cred: &crate::vault::model::ExchangeCredential,
    pos: &OpenPosition,
    reason: &str,
    final_exit: f64,
    exit_is_fill: bool,
) -> TradeRecord {
    let bots = app.state::<BotManager>();
    let start = pos.opened_at.saturating_sub(FILL_WINDOW_SLACK_MS);
    let mut summary = None;
    for attempt in 1..=FILL_READS {
        summary = app
            .state::<ExchangeManager>()
            .user_trades(cred, &pos.symbol, start)
            .await
            .ok()
            .and_then(|trades| summarize_fills(&trades, pos.direction == Direction::Long, pos.entry_order_id));
        if summary.is_some() || attempt == FILL_READS {
            break;
        }
        tokio::time::sleep(FILL_READ_PAUSE).await;
    }
    let settlement = match summary {
        Some(s) => {
            if s.commission_usdt.is_none() {
                bots.push_skip(&pos.symbol, NOTE_FEE_NOT_USDT, None);
            }
            let funding = app.state::<ExchangeManager>().funding_between(cred, &pos.symbol, pos.opened_at, now_ms()).await;
            Settlement { funding_usdt: funding.ok(), ..settlement_from_summary(&s) }
        }
        None => {
            bots.push_skip(&pos.symbol, NOTE_FILLS_UNAVAILABLE, None);
            fallback_settlement(pos, final_exit, exit_is_fill)
        }
    };
    live_trade_record(pos, &settlement, reason, now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::model::BinanceKeyCheckError as E;

    // Audit L3: a stop that could not be cancelled after a close is retried
    // by id until Binance confirms it gone; a network error keeps it.
    #[test]
    fn a_leftover_is_kept_until_its_cancel_is_settled() {
        assert!(leftover_settled(&Ok(())));
        assert!(leftover_settled(&Err(E::Rejected { code: -2011, msg: "Unknown order sent.".into() })));
        assert!(leftover_settled(&Err(E::Rejected { code: -2013, msg: "Order does not exist.".into() })));
        assert!(!leftover_settled(&Err(E::NetworkUnavailable)));
        assert!(!leftover_settled(&Err(E::RateLimited)));
        assert!(!leftover_settled(&Err(E::Rejected { code: -1021, msg: String::new() })));
    }
}
