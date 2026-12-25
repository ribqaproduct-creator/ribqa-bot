//! Reconciliation: the exchange is the truth for LIVE positions.
//!
//! A stop or take-profit that fires on Binance while the app is closed used
//! to be invisible: the book kept the position until its OWN price condition
//! triggered, then recorded an exit that never happened at that price (or
//! never happened at all, if price came back). At startup and every 60s this
//! reads the account; a live book position whose symbol is flat on the
//! exchange is settled on real fills with the reason taken from which
//! protective order fired.
//!
//! Exposure the book does not know is NEVER touched when it may be the
//! user's own manual trade: it is only surfaced. The one exception is
//! exposure provably opened by this app's own entry (its client id, see
//! `attribute_position`): that is resolved from its in-flight record
//! (`inflight`: adopted with its stop or flattened), or flattened.

use std::sync::atomic::{AtomicU64, Ordering};

use tauri::{AppHandle, Manager};

use crate::exchange::providers::binance_parse::RecentOrder;
use crate::exchange::providers::binance_requests::{entry_client_id, ENTRY_CLIENT_PREFIX};
use crate::exchange::{venue_order_client_id, ExchangeManager};
use crate::signal::model::Direction;
use crate::vault::VaultManager;

use super::super::model::{BotKind, OpenPosition};
use super::super::BotManager;
use super::live::{
    self, live_trading_allowed,
    EXIT_EXCHANGE_CLOSED, NOTE_DIRECTION_MISMATCH, NOTE_RECONCILE_FAILED, NOTE_UNPROTECTED,
    NOTE_KEY_REPLACED, NOTE_UNTRACKED, SKIP_VAULT_LOCKED,
};
use super::{book, inflight, live_close, live_price, now_ms, protect_check};

pub const RECONCILE_INTERVAL_MS: u64 = 60_000;
/// An untracked position the app's own entry opened before a vault reset
/// (a held row closed in the book only, its position still open): never
/// adopted, protected or closed. Said once per symbol; the user closes it.
pub const NOTE_KEY_RESET_UNTRACKED: &str = "liveKeyResetUntracked";
/// An entry of ours that filled after it was finalized as failed, with no
/// record left to protect it by: flattened.
pub const NOTE_OWN_ENTRY_FLATTENED: &str = "liveOwnEntryFlattened";
/// 0 = never ran, so the first tick after startup reconciles immediately.
static LAST_RECONCILE_MS: AtomicU64 = AtomicU64::new(0);

/// The exchange's side of one book position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeSide {
    /// Holds exposure in the book's direction.
    Open,
    /// Nothing on the symbol: the position closed on the exchange.
    Flat,
    /// Exposure in the OPPOSITE direction — not ours to touch.
    Mismatch,
}

/// `amt` is Binance's signed positionAmt (long > 0, short < 0; None = no row).
pub fn exchange_state(long: bool, amt: Option<f64>) -> ExchangeSide {
    match amt {
        None => ExchangeSide::Flat,
        Some(0.0) => ExchangeSide::Flat,
        Some(a) if (a > 0.0) == long => ExchangeSide::Open,
        Some(_) => ExchangeSide::Mismatch,
    }
}

/// Which exit the exchange made. A fired TP is "tp"; a fired stop is
/// "breakeven" once it had been moved to entry, "sl" otherwise; flat with
/// neither fired (manual close, liquidation, a cancelled order) is
/// "exchangeClosed" — never guessed as a ledger exit.
pub fn infer_exit_reason(
    stop_fired: bool,
    tp_fired: bool,
    stop_at_breakeven: bool,
) -> &'static str {
    match (tp_fired, stop_fired, stop_at_breakeven) {
        (true, _, _) => "tp",
        (false, true, true) => "breakeven",
        (false, true, false) => "sl",
        _ => EXIT_EXCHANGE_CLOSED,
    }
}

/// The trigger level standing in for the exit when fills are unavailable.
pub fn reference_exit(pos: &OpenPosition, reason: &str) -> Option<f64> {
    match reason {
        "tp" => Some(pos.tp),
        "sl" => Some(pos.sl),
        "breakeven" => Some(pos.entry),
        _ => None,
    }
}

/// What one account snapshot means for the book.
#[derive(Debug, Default, PartialEq)]
pub struct ReconcilePlan {
    /// Signal ids of live positions that are flat on the exchange.
    pub closed: Vec<String>,
    /// Symbols held in the opposite direction.
    pub mismatched: Vec<String>,
    /// Exchange symbols no live book position accounts for.
    pub untracked: Vec<String>,
}

/// `exchange` = (symbol, signed positionAmt) for every non-zero position.
///
/// A plan is not an order: this reads `live` as the book records it, and the
/// master-switch gate (`is_live()`) sits on the paths that actually send —
/// `reconcile_phase` below, and the close/manage branches in book.rs.
pub fn plan_reconcile(book: &[OpenPosition], exchange: &[(String, f64)]) -> ReconcilePlan {
    let mut plan = ReconcilePlan::default();
    for pos in book.iter().filter(|p| p.live) {
        let amt = exchange
            .iter()
            .find(|(s, _)| *s == pos.symbol)
            .map(|(_, a)| *a);
        match exchange_state(pos.direction == Direction::Long, amt) {
            ExchangeSide::Open => {}
            ExchangeSide::Flat => plan.closed.push(pos.signal_id.clone()),
            ExchangeSide::Mismatch => plan.mismatched.push(pos.symbol.clone()),
        }
    }
    plan.untracked = exchange
        .iter()
        .filter(|(s, a)| *a != 0.0 && !book.iter().any(|p| p.live && p.symbol == *s))
        .map(|(s, _)| s.clone())
        .collect();
    plan
}

/// `plan_reconcile` for ONE venue's account snapshot: only the book
/// positions that sit on `venue` are judged. A position is never marked flat
/// from another venue's account (a Binance position is absent from every
/// Bybit snapshot, and was settled as closed while still open).
pub fn plan_reconcile_on(venue: &str, book: &[OpenPosition], exchange: &[(String, f64)]) -> ReconcilePlan {
    let mine: Vec<OpenPosition> = book.iter().filter(|p| p.exchange_id == venue).cloned().collect();
    plan_reconcile(&mine, exchange)
}

/// The venues one reconcile pass reads: every venue a live book position
/// sits on, plus the live bot's own venue (lost entries of its own may sit
/// there), in that order, each once.
pub fn reconcile_venues(bot_venue: Option<&str>, book: &[OpenPosition]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let held = book.iter().filter(|p| p.live).map(|p| p.exchange_id.as_str());
    for v in held.chain(bot_venue) {
        if !out.iter().any(|o| o == v) {
            out.push(v.to_string());
        }
    }
    out
}

/// The flat positions of `plan` this pass may settle, each under the close
/// claim (the caller releases it). One already claimed — a veto or a remote
/// kill closing it right now — is left to that close: settling it here too
/// recorded the same real round trip twice.
/// Meta key: when a vault was reset while live positions were in the book
/// (ms). Written by `vault_reset`; read on every reconcile pass.
pub const VAULT_RESET_LIVE_META: &str = "vault_reset_live_at";

/// The flat positions the app must not close by itself: opened before the
/// vault was reset, so the key reading the account may be another account's.
/// The user closes them in Positions & orders after checking the exchange.
pub fn held_by_key_reset(positions: &[OpenPosition], plan: &ReconcilePlan, reset_at: u64) -> Vec<String> {
    positions
        .iter()
        .filter(|p| plan.closed.contains(&p.signal_id) && opened_before_reset(p.opened_at, reset_at))
        .map(|p| p.signal_id.clone())
        .collect()
}

/// A position opened at or before a vault reset made while live (`reset_at`
/// ms, 0 = none): the key now stored may be another account's.
pub fn opened_before_reset(opened_at: u64, reset_at: u64) -> bool {
    reset_at > 0 && opened_at <= reset_at
}

/// Whether any exchange call may be made for this live position. A
/// position opened before a vault reset gets none: with another account
/// behind the new key, a stop, target, veto or trigger close (and the
/// user's own Close too) would cancel that account's orders or flatten its
/// position. The user's Close closes the app's record only
/// (`book::close_now`, `EXIT_KEY_RESET_BOOK_CLOSE`).
pub fn order_allowed_after_reset(opened_at: u64, reset_at: u64) -> bool {
    !opened_before_reset(opened_at, reset_at)
}

/// The reset marker from the store (0 when absent or unreadable as a time).
pub fn vault_reset_at(app: &AppHandle) -> u64 {
    app.path()
        .app_data_dir()
        .ok()
        .and_then(|d| app.state::<crate::store::StoreManager>().get_meta(&d, VAULT_RESET_LIVE_META).ok().flatten())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn claim_flat(
    bots: &BotManager,
    positions: &[OpenPosition],
    plan: &ReconcilePlan,
) -> Vec<OpenPosition> {
    positions
        .iter()
        .filter(|p| plan.closed.contains(&p.signal_id))
        .filter(|p| bots.claim_open(&p.signal_id, p.bot_kind))
        .cloned()
        .collect()
}

// ---- Untracked exchange positions: ours or the user's? ----
//
// An entry whose outcome stayed unknown is finalized as failed when Binance
// cannot show the order yet; if it then fills, the position is real, carries
// no stop, and no book row. Every entry this app sends carries a
// deterministic client id (`entry_client_id`: "ae" + the signal id), so the
// symbol's order history tells our own entries from the user's trades.

/// This app's entry that opened an exchange position the book does not hold.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnEntry {
    pub client_id: String,
    pub order_id: i64,
    pub avg_price: f64,
    pub qty: f64,
    /// The order's updateTime (ms); 0 when Binance did not send it.
    pub filled_at: u64,
}

/// Whether `cid` is one of this app's entry client ids: the "ae" prefix and
/// either an id in `known` (a signal still in the buffer, or an in-flight
/// entry record's: `aemanualtv…`, `aemanualpine…`) or the shape every Sentinel
/// id takes (a UUID: 32 lowercase hex characters once the dashes go). The
/// ccxt venues store the id cut to 32 characters (`venue_client_id`), which
/// leaves 30 of the UUID's hex characters.
pub fn is_own_client_id(cid: &str, known: &[String]) -> bool {
    let Some(body) = cid.strip_prefix(ENTRY_CLIENT_PREFIX) else {
        return false;
    };
    let uuid_shape = matches!(body.len(), 30 | 32)
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    uuid_shape || known.iter().any(|k| k == cid)
}

/// The client id the entry for `signal_id` carries in `exchange_id`'s order
/// history: what `open_live_with` sent, as that venue stores it.
pub fn own_entry_id(exchange_id: &str, signal_id: &str) -> String {
    venue_order_client_id(exchange_id, &entry_client_id(signal_id))
}

/// Attributes an untracked position (`amt` = signed positionAmt) to our own
/// entry. The symbol's LATEST filled order must be an opening order of ours
/// on the position's side, for exactly the position's size: any later fill
/// (the user adding, reducing or flipping) makes the position not purely
/// ours, and it is then reported, never touched.
pub fn attribute_position(amt: f64, orders: &[RecentOrder], known: &[String]) -> Option<OwnEntry> {
    if !amt.is_finite() || amt == 0.0 {
        return None;
    }
    let long = amt > 0.0;
    let latest = orders
        .iter()
        .filter(|o| o.executed_qty > 0.0)
        .max_by_key(|o| (o.update_time, o.order_id))?;
    let opening = !latest.reducing && latest.buy == long;
    let size_matches = (latest.executed_qty - amt.abs()).abs() <= 1e-9 * amt.abs().max(1.0);
    let ours = is_own_client_id(&latest.client_order_id, known);
    (opening && size_matches && ours && latest.avg_price > 0.0).then(|| OwnEntry {
        client_id: latest.client_order_id.clone(),
        order_id: latest.order_id,
        avg_price: latest.avg_price,
        qty: latest.executed_qty,
        filled_at: latest.update_time,
    })
}

/// An own entry filled at or before a vault reset made while live (`reset_at`
/// ms, 0 = none) gets no order from reconcile. A fill without a time counts
/// as before the reset.
pub fn untracked_held_by_reset(own: &OwnEntry, reset_at: u64) -> bool {
    opened_before_reset(own.filled_at, reset_at)
}

pub fn is_due(last_ms: u64, now_ms: u64) -> bool {
    last_ms == 0 || now_ms.saturating_sub(last_ms) >= RECONCILE_INTERVAL_MS
}

/// Runs only when there is something live to reconcile: a live position, or
/// a bot for which `live_trading_allowed` holds. In this build neither can
/// exist, so the phase never touches the network.
pub async fn reconcile_phase(app: &AppHandle) {
    let bots = app.state::<BotManager>();
    let positions = bots.positions_snapshot();
    let armed_venue = |kind: BotKind| bots.config_for(kind).filter(|c| live_trading_allowed(c, kind)).map(|c| c.exchange_id);
    let tv_venue = armed_venue(BotKind::Tradingview);
    let pine_venue = armed_venue(BotKind::Pine);
    let live_bot = armed_venue(BotKind::Futures).is_some() || tv_venue.is_some() || pine_venue.is_some();
    // An in-flight entry record (H2) is real money too, armed bots or not.
    let records = inflight::has_records(app);
    if !live_bot && !records && !positions.iter().any(|p| p.is_live()) {
        return;
    }
    let now = now_ms();
    if !is_due(LAST_RECONCILE_MS.load(Ordering::Relaxed), now) {
        return;
    }
    // Stamped before the network call: a failing account read retries on
    // the interval, not every 4s tick.
    LAST_RECONCILE_MS.store(now, Ordering::Relaxed);

    // Each live position is reconciled against the account of the venue it
    // sits on; the live bot's own venue is read too (lost entries).
    let bot_venue = bots
        .config_for(BotKind::Futures)
        .filter(|c| live_trading_allowed(c, BotKind::Futures))
        .map(|c| c.exchange_id);
    let live_positions: Vec<OpenPosition> = positions.iter().filter(|p| p.is_live()).cloned().collect();
    let mut venues = reconcile_venues(bot_venue.as_deref(), &live_positions);
    // The armed TradingView bot's venue too: an alert entry whose outcome
    // was lost shows there as untracked exposure until tvlink's lookup
    // adopts it (it is never attributed to a Sentinel signal here).
    // The armed Pine bot's venue likewise (its lost entries are looked up
    // by client id in the Pine phase).
    let record_venues = if records { inflight::record_venues(app) } else { Vec::new() };
    for v in [tv_venue, pine_venue].into_iter().flatten().chain(record_venues) {
        if !venues.contains(&v) {
            venues.push(v);
        }
    }
    for venue in venues {
        reconcile_venue(app, &venue, &live_positions).await;
    }
}

/// One venue's pass: its account against the live book positions on it.
async fn reconcile_venue(app: &AppHandle, venue: &str, positions: &[OpenPosition]) {
    let bots = app.state::<BotManager>();
    let Some(cred) = app.state::<VaultManager>().credential(venue) else {
        for p in positions.iter().filter(|p| p.exchange_id == venue) {
            bots.skip_once(p.bot_kind, &p.signal_id, &p.symbol, SKIP_VAULT_LOCKED, None);
        }
        return;
    };
    let exchange = app.state::<ExchangeManager>();
    let Ok(account) = exchange.futures_account(&cred).await else {
        bots.push_skip("", NOTE_RECONCILE_FAILED, None);
        return;
    };
    let held: Vec<(String, f64)> = account
        .positions
        .iter()
        .map(|p| (p.symbol.clone(), p.position_amt))
        .collect();
    let mut plan = plan_reconcile_on(venue, positions, &held);
    let reset_at = vault_reset_at(app);
    let kept = held_by_key_reset(positions, &plan, reset_at);
    for p in positions.iter().filter(|p| kept.contains(&p.signal_id)) {
        bots.skip_once(p.bot_kind, &p.signal_id, &p.symbol, NOTE_KEY_REPLACED, None);
    }
    plan.closed.retain(|id| !kept.contains(id));

    for pos in claim_flat(&bots, positions, &plan) {
        let price = live_price(&exchange, &pos.exchange_id, &pos.symbol, pos.bot_kind)
            .await
            .unwrap_or(pos.entry);
        let record = live_close::settle_closed(app, &cred, &pos, price).await;
        book::close_with_record(app, &pos, &record);
        bots.closing.release(&pos.signal_id, pos.bot_kind);
    }
    // Every position still open here keeps its exchange stop (M7): gone, it
    // is placed again, or the position flattened. Never one held by a vault
    // reset (the key may be another account's).
    let open_here: Vec<OpenPosition> = positions
        .iter()
        .filter(|p| p.exchange_id == venue && !plan.closed.contains(&p.signal_id) && !kept.contains(&p.signal_id))
        .filter(|p| !plan.mismatched.contains(&p.symbol) && order_allowed_after_reset(p.opened_at, reset_at))
        .cloned()
        .collect();
    protect_check::check_all(app, &cred, &open_here).await;
    // Stops of closed positions that could not be cancelled (L3).
    live_close::retry_leftovers(app, &cred).await;
    // Deduplicated per symbol: an untouched foreign position must stay
    // visible without flooding the feed every minute.
    for symbol in &plan.mismatched {
        bots.skip_once(
            BotKind::Futures,
            &format!("exchange:{symbol}"),
            symbol,
            NOTE_DIRECTION_MISMATCH,
            None,
        );
    }
    // A live DCA / Grid bot's position is reconciled by its own mirror
    // (bot/strategy_live.rs), not reported here as a stranger's.
    for symbol in plan.untracked.iter().filter(|s| !crate::bot::strategy_live::owns_symbol(app, s)) {
        let amt = held
            .iter()
            .find(|(s, _)| s == symbol)
            .map_or(0.0, |(_, a)| *a);
        handle_untracked(app, &cred, symbol, amt).await;
    }
}

/// Reports an untracked position once per symbol (deduplicated: an untouched
/// foreign position must stay visible without flooding the feed).
fn report_untracked(bots: &BotManager, symbol: &str) {
    bots.skip_once(
        BotKind::Futures,
        &format!("exchange:{symbol}"),
        symbol,
        NOTE_UNTRACKED,
        None,
    );
}

/// One untracked exchange position: attributed by the symbol's order
/// history, then reported (not ours), resolved from its in-flight record, or
/// flattened.
/// An unreadable history is reported only: "cannot tell" is never "ours".
async fn handle_untracked(app: &AppHandle, cred: &crate::vault::model::ExchangeCredential, symbol: &str, amt: f64) {
    let bots = app.state::<BotManager>();
    let exchange = app.state::<ExchangeManager>();
    // Our own entries (TradingView, Pine, manual: `aemanual*`) are known by
    // their in-flight records (H2). No Sentinel signal opens a position any
    // more (v0.4 removed the signal stream).
    let records = inflight::records_on(app, &cred.exchange_id);
    let record_ids: Vec<String> = records.iter().map(|r| own_entry_id(&cred.exchange_id, &r.planned.signal_id)).collect();
    let known: Vec<String> = record_ids.clone();
    let own = match exchange.recent_orders(cred, symbol).await {
        Ok(orders) => attribute_position(amt, &orders, &known),
        Err(_) => None,
    };
    let Some(own) = own else {
        return report_untracked(&bots, symbol);
    };
    // An entry with a record is resolved from it (protected and booked on
    // its own bot, or flattened); still untracked after that, it is said.
    if record_ids.contains(&own.client_id) {
        inflight::resolve_records(app).await;
        if !bots.positions_snapshot().iter().any(|p| p.is_live() && p.symbol == symbol) {
            report_untracked(&bots, symbol);
        }
        return;
    }
    // Filled before a vault reset: no adoption, stop or close. The position
    // is the user's to close on the exchange.
    if untracked_held_by_reset(&own, vault_reset_at(app)) {
        bots.skip_once(BotKind::Futures, &format!("exchange:{symbol}"), symbol, NOTE_KEY_RESET_UNTRACKED, None);
        return;
    }
    // Ours with no record left to protect it by: flatten. A flatten that does
    // not confirm is said loudly and retried on the next reconcile pass.
    if live::flatten_confirmed(&exchange, cred, symbol, amt > 0.0, amt.abs()).await {
        bots.push_skip(symbol, NOTE_OWN_ENTRY_FLATTENED, None);
    } else {
        bots.push_skip(symbol, NOTE_UNPROTECTED, None);
    }
}
