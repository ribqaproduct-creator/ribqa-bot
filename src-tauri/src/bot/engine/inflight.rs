//! In-flight real entries (audit H2, 7 Dec 2026).
//!
//! A real entry is a market order, then its exchange stop and take-profit,
//! then the book row. A quit, crash or update restart between the fill and
//! the booking used to leave a real position with no stop and no row: the
//! next start knew nothing about it, and reconcile reported it at most as a
//! stranger's (an `aemanual*` client id is not a Sentinel signal id).
//!
//! Now every real entry writes a record BEFORE its market order goes out
//! (`begin`), and deletes it once the position is booked or provably never
//! existed (`InflightGuard::finish`). The record holds the venue, symbol,
//! side, client id, the planned position (its stop and take-profit) and the
//! levels to put at the fill. It is written atomically (temp file, then
//! rename) into the app data dir, next to `edge.db`. No record on disk, no
//! order: a write that fails refuses the entry.
//!
//! A record left behind is resolved (`resolve_records`) as soon as the key
//! is unlocked, whatever bots are armed, every few seconds until it is gone:
//! the entry's client id is looked up, and the account read.
//!   - filled and the position is still open: protected through the normal
//!     entry's path (`live::protect_fill`) and booked on its bot, or
//!     flattened when it cannot be protected, and the user is told;
//!   - filled and already flat: dropped, said once;
//!   - never filled (rejected, cancelled, or still unknown to Binance two
//!     minutes after it was sent): dropped;
//!   - no verdict yet (network, locked vault, rate limit): kept.
//!
//! While any entry is in flight, an update install and a window close wait
//! for it (`wait_idle`, at most `CLOSE_WAIT`), and no new entry starts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::exchange::model::BinanceKeyCheckError as E;
use crate::exchange::providers::binance_parse::{OrderFill, OrderState};
use crate::exchange::ExchangeManager;
use crate::signal::model::{Direction, Signal};
use crate::telegram::notify::Category;

use super::super::model::{BotKind, OpenPosition, TakeProfitTarget, TradeMode};
use super::super::BotManager;
use super::live::{self, Lookup};
use super::reconcile::{self, exchange_state, ExchangeSide};
use super::tv_trade::{apply_fill, NOT_FOUND_FINAL_MS};
use super::user_trade::{self, Level, TradeRequest};
use super::{book, now_ms};

/// The records' file in the app data dir.
pub const FILE_NAME: &str = "inflight-entries.json";
const TMP_NAME: &str = "inflight-entries.json.tmp";
/// The longest an update install or a window close waits for entries in
/// flight to be booked.
pub const CLOSE_WAIT: Duration = Duration::from_secs(10);
/// Between resolver passes while records exist.
pub const RESOLVE_EVERY: Duration = Duration::from_secs(5);

/// Refusals and notes.
pub const SKIP_APP_CLOSING: &str = "liveAppClosing";
pub const SKIP_RECORD_WRITE_FAILED: &str = "liveInflightWriteFailed";
pub const NOTE_ADOPTED: &str = "liveInflightAdopted";
pub const NOTE_FLATTENED: &str = "liveInflightFlattened";
pub const NOTE_CLOSED_MEANWHILE: &str = "liveInflightClosedMeanwhile";
pub const NOTE_UNREADABLE: &str = "liveInflightUnreadable";

/// One real entry between its market order and its booking.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InflightEntry {
    pub venue: String,
    pub symbol: String,
    pub long: bool,
    /// The entry order's client id (`entry_client_id(planned.signal_id)`).
    pub client_id: String,
    /// The intended stop and take-profit (prices, as planned before the fill).
    pub sl: f64,
    pub tp: f64,
    /// The position as planned: bot, signal id, leverage, capital, levels.
    pub planned: OpenPosition,
    /// Levels to put at the fill (TradingView / Pine percent levels). None:
    /// the planned prices are used as they are.
    pub levels: Option<(Level, Level)>,
    /// When the record was written (app clock, ms).
    pub at_ms: u64,
}

impl InflightEntry {
    pub fn new(planned: &OpenPosition, client_id: String, levels: Option<(Level, Level)>, at_ms: u64) -> Self {
        Self {
            venue: planned.exchange_id.clone(),
            symbol: planned.symbol.clone(),
            long: planned.direction == Direction::Long,
            client_id,
            sl: planned.sl,
            tp: planned.tp,
            planned: planned.clone(),
            levels,
            at_ms,
        }
    }
}

// ---- The file ----

/// Serializes every read-modify-write of the file in this process.
static FILE_LOCK: Mutex<()> = Mutex::new(());

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

/// Whether any record exists (a cheap check for the loops).
pub fn has_records_in(dir: &Path) -> bool {
    path_in(dir).exists()
}

/// Every record. No file = none. An unreadable file is an error, never an
/// empty list: a record that cannot be read may still be a real position.
pub fn load(dir: &Path) -> Result<Vec<InflightEntry>, String> {
    match std::fs::read(path_in(dir)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Replaces the file with `entries` atomically: written to a temp file,
/// flushed to disk, then renamed over the old one (a crash leaves the old
/// file or the new one, never half of one). No entries: the file goes.
fn store(dir: &Path, entries: &[InflightEntry]) -> Result<(), String> {
    let target = path_in(dir);
    if entries.is_empty() {
        return match std::fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
    let tmp = dir.join(TMP_NAME);
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(&body).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
}

/// Adds (or replaces, by client id) one record.
pub fn add(dir: &Path, entry: &InflightEntry) -> Result<(), String> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut all = load(dir)?;
    all.retain(|e| e.client_id != entry.client_id);
    all.push(entry.clone());
    store(dir, &all)
}

/// Removes the record of `client_id` (none: nothing to do).
pub fn remove(dir: &Path, client_id: &str) -> Result<(), String> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut all = load(dir)?;
    let before = all.len();
    all.retain(|e| e.client_id != client_id);
    if all.len() == before {
        return Ok(());
    }
    store(dir, &all)
}

// ---- The gate: entries in flight in this process ----

/// Client ids of the entries this process is sending right now.
static ACTIVE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Set while an update install or a window close waits: no new entry.
static CLOSING: AtomicBool = AtomicBool::new(false);

fn active() -> std::sync::MutexGuard<'static, Vec<String>> {
    ACTIVE.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn in_flight() -> usize {
    active().len()
}

pub fn is_active(client_id: &str) -> bool {
    active().iter().any(|c| c == client_id)
}

pub fn closing() -> bool {
    CLOSING.load(Ordering::SeqCst)
}

/// Lets new entries start again (an install that failed).
pub fn reopen() {
    CLOSING.store(false, Ordering::SeqCst);
}

/// Stops new entries and waits until none is in flight, at most `limit`.
/// True = idle. The gate stays closed: the caller reopens it if it stays.
pub async fn wait_idle(limit: Duration) -> bool {
    CLOSING.store(true, Ordering::SeqCst);
    let until = std::time::Instant::now() + limit;
    loop {
        if in_flight() == 0 {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// An entry in flight: its record is on disk and its client id counted.
/// Dropping the guard un-counts it and KEEPS the record (the resolver then
/// decides); `finish` deletes the record too.
pub struct InflightGuard {
    client_id: String,
    dir: PathBuf,
}

impl InflightGuard {
    /// The position is booked, or no order exists: the record goes.
    pub fn finish(self, bots: &BotManager) {
        if let Err(e) = remove(&self.dir, &self.client_id) {
            bots.push_skip("—", "storeWriteFailed", Some(e));
        }
    }
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        active().retain(|c| c != &self.client_id);
    }
}

/// `begin` against `dir` (pure apart from the file; tested).
pub fn begin_in(dir: &Path, entry: &InflightEntry) -> Result<InflightGuard, &'static str> {
    if closing() {
        return Err(SKIP_APP_CLOSING);
    }
    // Counted before the write: a close that starts now waits for it.
    active().push(entry.client_id.clone());
    let guard = InflightGuard { client_id: entry.client_id.clone(), dir: dir.to_path_buf() };
    if add(dir, entry).is_err() {
        return Err(SKIP_RECORD_WRITE_FAILED);
    }
    Ok(guard)
}

/// Writes the record of a real entry about to be sent. Err = nothing may be
/// sent (the app is closing, or the record could not be written).
pub fn begin(app: &AppHandle, entry: &InflightEntry) -> Result<InflightGuard, &'static str> {
    let dir = app.path().app_data_dir().map_err(|_| SKIP_RECORD_WRITE_FAILED)?;
    begin_in(&dir, entry)
}

pub fn has_records(app: &AppHandle) -> bool {
    app.path().app_data_dir().is_ok_and(|d| has_records_in(&d))
}

/// The venues of every record (reconcile reads their accounts).
pub fn record_venues(app: &AppHandle) -> Vec<String> {
    let Ok(dir) = app.path().app_data_dir() else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for e in load(&dir).unwrap_or_default() {
        if !out.contains(&e.venue) {
            out.push(e.venue);
        }
    }
    out
}

/// The records on `venue` (reconcile tells our own `aemanual*` entries
/// from the user's trades by them).
pub fn records_on(app: &AppHandle, venue: &str) -> Vec<InflightEntry> {
    let Ok(dir) = app.path().app_data_dir() else {
        return Vec::new();
    };
    load(&dir).unwrap_or_default().into_iter().filter(|e| e.venue == venue).collect()
}

// ---- Resolution ----

/// What one record comes to.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    /// No verdict yet: kept, looked at again.
    Wait,
    /// Nothing to track: the record goes, with an optional note.
    Drop(Option<&'static str>),
    /// Filled and still open: protect it and book it.
    Adopt(OrderFill),
}

/// The decision for one record (pure). `lookup` is the client-id lookup,
/// `account_amt` the account read: None = unreadable, Some(None) = no
/// position on the symbol, Some(Some(amt)) = Binance's signed positionAmt.
pub fn plan_resolution(long: bool, lookup: Result<OrderState, E>, account_amt: Option<Option<f64>>, age_ms: u64) -> Resolution {
    let not_found = matches!(&lookup, Err(E::Rejected { code: -2013, .. }));
    let Some(amt) = account_amt else {
        return Resolution::Wait;
    };
    match live::unknown_entry_lookup(lookup) {
        Lookup::Filled(fill) => match exchange_state(long, amt) {
            ExchangeSide::Open => Resolution::Adopt(fill),
            ExchangeSide::Flat => Resolution::Drop(Some(NOTE_CLOSED_MEANWHILE)),
            // Opposite exposure is not ours to touch; reconcile reports it.
            ExchangeSide::Mismatch => Resolution::Drop(Some(live::NOTE_DIRECTION_MISMATCH)),
        },
        Lookup::Failed => Resolution::Drop(None),
        // Still unknown to Binance this long after it was sent: it never
        // reached the exchange (the entry path's own rule).
        Lookup::LookAgain if not_found && age_ms >= NOT_FOUND_FINAL_MS => Resolution::Drop(None),
        Lookup::LookAgain => Resolution::Wait,
    }
}

/// The signal the adopted position is protected with (pure): the planned
/// levels, or the record's levels put at the real fill. Err = the fill made
/// those levels unusable (the position is flattened).
pub fn adoption_signal(entry: &InflightEntry, fill: &OrderFill) -> Result<Signal, String> {
    let p = &entry.planned;
    let mut sig = user_trade::synthetic_signal(
        &TradeRequest {
            kind: p.bot_kind,
            symbol: p.symbol.clone(),
            direction: p.direction,
            notional_usdt: Some(p.notional_usdt),
            take_profit: p.tp,
            stop_loss: p.sl,
            mode: TradeMode::Live,
            confirmation: None,
            confirmed_margin_usdt: None,
        },
        &p.symbol,
        fill.avg_price,
        now_ms(),
        p.signal_id.clone(),
    );
    if let Some(levels) = entry.levels {
        let fee = user_trade::round_trip_fee(p.bot_kind);
        let (tp, sl) = live::levels_after_fill(p.direction, fill.avg_price, levels, p.leverage.max(1), fee)?;
        (sig.tp, sig.sl) = (vec![tp], sl);
    }
    Ok(sig)
}

/// The book row of an adopted entry (pure).
pub fn adopted_row(entry: &InflightEntry, fill: &OrderFill, stop_algo_id: Option<i64>, tp_algo_id: Option<i64>, tp: f64, sl: f64) -> OpenPosition {
    let mut pos = entry.planned.clone();
    apply_fill(&mut pos, fill.avg_price, fill.executed_qty, Some(fill.order_id).filter(|id| *id > 0), stop_algo_id, tp_algo_id, tp, sl);
    pos
}

/// One resolver at a time, shared with the entry paths' own late-fill
/// lookups (`user_entry::resolve_pending`): a position is booked once.
pub static RESOLVE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Resolves every record not in flight in this process.
pub async fn resolve_records(app: &AppHandle) {
    let Ok(dir) = app.path().app_data_dir() else {
        return;
    };
    if !has_records_in(&dir) {
        return;
    }
    let _one = RESOLVE_LOCK.lock().await;
    let bots = app.state::<BotManager>();
    let records = match load(&dir) {
        Ok(r) => r,
        Err(e) => {
            bots.skip_once(BotKind::Futures, "inflight", "—", NOTE_UNREADABLE, Some(e));
            return;
        }
    };
    for rec in records.iter().filter(|r| !is_active(&r.client_id)) {
        resolve_one(app, &dir, rec).await;
    }
}

/// Whether a record predates the last vault reset (pure): dropped with a
/// note, never looked up, protected or flattened.
pub fn held_by_reset(rec: &InflightEntry, reset_at: u64) -> bool {
    reconcile::opened_before_reset(rec.at_ms, reset_at)
}

async fn resolve_one(app: &AppHandle, dir: &Path, rec: &InflightEntry) {
    let bots = app.state::<BotManager>();
    let kind = rec.planned.bot_kind;
    if bots.has_position(&rec.planned.signal_id, kind) {
        let _ = remove(dir, &rec.client_id);
        return;
    }
    // Written before a vault reset: the key may now be another account's,
    // so no exchange call is made for it (as reconcile holds such rows).
    if held_by_reset(rec, reconcile::vault_reset_at(app)) {
        if remove(dir, &rec.client_id).is_ok() {
            bots.push_skip(&rec.symbol, reconcile::NOTE_KEY_RESET_UNTRACKED, None);
        }
        return;
    }
    // Locked vault: the record waits for the key.
    let Some(cred) = app.state::<crate::vault::VaultManager>().credential(&rec.venue) else {
        return;
    };
    let exchange = app.state::<ExchangeManager>();
    let lookup = exchange.order_by_client_id(&cred, &rec.symbol, &rec.client_id).await;
    let account = exchange.futures_account(&cred).await;
    let amt = account.ok().map(|a| a.positions.iter().find(|p| p.symbol == rec.symbol).map(|p| p.position_amt));
    match plan_resolution(rec.long, lookup, amt, now_ms().saturating_sub(rec.at_ms)) {
        Resolution::Wait => {}
        Resolution::Drop(note) => {
            if remove(dir, &rec.client_id).is_ok() {
                if let Some(n) = note {
                    bots.push_skip(&rec.symbol, n, None);
                }
            }
        }
        Resolution::Adopt(fill) => adopt(app, dir, &cred, rec, fill).await,
    }
}

async fn adopt(app: &AppHandle, dir: &Path, cred: &crate::vault::model::ExchangeCredential, rec: &InflightEntry, fill: OrderFill) {
    let bots = app.state::<BotManager>();
    let exchange = app.state::<ExchangeManager>();
    let symbol = rec.symbol.as_str();
    let Ok(rules) = exchange.symbol_rules(cred, symbol).await else {
        return; // retried on the next pass
    };
    let sig = match adoption_signal(rec, &fill) {
        Ok(s) => s,
        Err(_) => {
            // The fill made its levels unusable: never held with a stop on
            // the wrong side. Booked flagged unprotected when the flatten
            // does not confirm (the book flattens it every tick).
            if live::flatten_confirmed(&exchange, cred, symbol, rec.long, fill.executed_qty).await {
                tell(app, symbol, NOTE_FLATTENED).await;
            } else {
                let pos = adopted_row(rec, &fill, None, None, rec.tp, rec.sl);
                book::open_position(app, pos);
                bots.push_skip(symbol, live::NOTE_UNPROTECTED, None);
                bots.ensure_loop(app.clone());
            }
            let _ = remove(dir, &rec.client_id);
            return;
        }
    };
    // A half-finished earlier adoption (stop placed, booking lost) would make
    // a second closePosition stop fail. The entry refused a symbol with open
    // orders, so what sits there now is this entry's own.
    let _ = exchange.cancel_symbol_orders(cred, symbol).await;
    match live::protect_fill(&exchange, &bots, cred, &sig, TakeProfitTarget::Tp1, &fill, fill.avg_price, rules.tick).await {
        Ok(p) => {
            let pos = adopted_row(rec, &fill, p.stop_algo_id, p.tp_algo_id, p.tp.tp, sig.sl);
            book::open_position(app, pos);
            bots.pilot_used_saved(app, rec.planned.bot_kind);
            bots.ensure_loop(app.clone());
            tell(app, symbol, NOTE_ADOPTED).await;
        }
        // The stop failed and the emergency flatten confirmed flat.
        Err(_) => tell(app, symbol, NOTE_FLATTENED).await,
    }
    let _ = remove(dir, &rec.client_id);
}

/// A note on the desk and a Telegram line (real money).
async fn tell(app: &AppHandle, symbol: &str, note: &str) {
    app.state::<BotManager>().push_skip(symbol, note, None);
    let line = match note {
        NOTE_ADOPTED => format!("ribqa bot: an entry on {symbol} sent before the app closed did fill; it now has its exchange stop."),
        _ => format!("ribqa bot: an entry on {symbol} sent before the app closed did fill and could not be protected; it was closed at market."),
    };
    crate::telegram::send_line_for(app, Category::BotError, &line, true).await;
}

/// The resolver loop for the life of the process: records left by the last
/// run are resolved as soon as the key is unlocked, armed bots or not.
pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            resolve_records(&app).await;
            tokio::time::sleep(RESOLVE_EVERY).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::engine::test_fixtures::{position, signal};

    fn temp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("aleph-inflight-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn record(id: &str, levels: Option<(Level, Level)>) -> InflightEntry {
        let mut p = position(&signal("long", 100.0, 110.0, 95.0), None);
        p.symbol = "SOLUSDT".into();
        p.signal_id = format!("manual-tv-{id}");
        p.bot_kind = BotKind::Tradingview;
        p.leverage = 3;
        InflightEntry::new(&p, format!("aemanualtv{id}"), levels, 1_000)
    }

    fn filled(qty: f64) -> Result<OrderState, E> {
        Ok(OrderState { status: "FILLED".into(), fill: Some(OrderFill { order_id: 77, avg_price: 101.0, executed_qty: qty }) })
    }

    #[test]
    fn a_record_written_before_a_vault_reset_is_never_resolved_on_the_exchange() {
        let rec = record("a", None); // at_ms 1_000
        assert!(held_by_reset(&rec, 2_000));
        assert!(held_by_reset(&rec, 1_000), "the reset's millisecond");
        assert!(!held_by_reset(&rec, 999), "written after the reset");
        assert!(!held_by_reset(&rec, 0), "no reset");
        let src = include_str!("inflight.rs");
        let body = &src[src.find("async fn resolve_one(").unwrap()..src.find("async fn adopt(").unwrap()];
        let hold = body.find("held_by_reset(rec, reconcile::vault_reset_at(app))").unwrap();
        for call in ["order_by_client_id(", "futures_account(", "adopt("] {
            assert!(hold < body.find(call).unwrap(), "{call} before the hold");
        }
    }

    /// Reconcile knows an `aemanual…` entry only through its record: the id
    /// has no UUID shape, so without the record the filled position reads
    /// as the user's own and is only reported.
    #[test]
    fn reconcile_recognises_a_manual_entry_through_its_record() {
        use crate::exchange::providers::binance_parse::RecentOrder;
        use crate::exchange::providers::binance_requests::entry_client_id;
        let mut p = position(&signal("long", 100.0, 110.0, 95.0), None);
        p.signal_id = "manual-1765000000000-00000abc".into();
        p.bot_kind = BotKind::Tradingview;
        let rec = InflightEntry::new(&p, entry_client_id(&p.signal_id), None, 1_000);
        let cid = reconcile::own_entry_id("binance", &rec.planned.signal_id);
        assert_eq!(cid, rec.client_id, "the id the order carries is the record's");
        assert!(cid.starts_with("aemanual"));
        let order = RecentOrder { order_id: 9, client_order_id: cid.clone(), buy: true, status: "FILLED".into(), avg_price: 101.0, executed_qty: 2.0, reducing: false, update_time: 5_000 };
        assert!(!reconcile::is_own_client_id(&cid, &[]), "no record: not provably ours");
        assert!(reconcile::attribute_position(2.0, std::slice::from_ref(&order), &[]).is_none());
        let known = vec![reconcile::own_entry_id("binance", &rec.planned.signal_id)];
        assert!(reconcile::is_own_client_id(&cid, &known));
        let own = reconcile::attribute_position(2.0, &[order], &known).expect("attributed through the record");
        assert_eq!((own.order_id, own.qty), (9, 2.0));
    }

    #[test]
    fn the_record_is_written_atomically_and_removed_by_client_id() {
        let dir = temp_dir();
        assert!(!has_records_in(&dir));
        assert!(load(&dir).unwrap().is_empty());
        let (a, b) = (record("a", None), record("b", Some((Level::Pct(3.0), Level::Pct(1.5)))));
        add(&dir, &a).unwrap();
        add(&dir, &b).unwrap();
        add(&dir, &a).unwrap(); // replaced, not doubled
        assert!(!dir.join(TMP_NAME).exists(), "the temp file is renamed away");
        let all = load(&dir).unwrap();
        assert_eq!(all.len(), 2);
        let json = |e: &InflightEntry| serde_json::to_string(e).unwrap();
        let by_id = |id: &str| all.iter().find(|e| e.client_id == id).unwrap();
        assert_eq!(json(by_id("aemanualtvb")), json(&b), "venue, symbol, side, client id, levels and time survive a restart");
        assert_eq!(json(by_id("aemanualtva")), json(&a));
        remove(&dir, "aemanualtva").unwrap();
        remove(&dir, "unknown").unwrap();
        let left = load(&dir).unwrap();
        assert_eq!((left.len(), left[0].client_id.as_str()), (1, "aemanualtvb"));
        remove(&dir, "aemanualtvb").unwrap();
        assert!(!has_records_in(&dir), "no records: no file");
        // An unreadable file is never read as "no records".
        std::fs::write(path_in(&dir), b"{not json").unwrap();
        assert!(load(&dir).is_err());
        assert!(add(&dir, &a).is_err(), "and refuses the next entry instead of overwriting it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_is_counted_until_its_guard_goes_and_its_record_until_it_is_booked() {
        let dir = temp_dir();
        let rec = record("g1", None);
        let guard = begin_in(&dir, &rec).unwrap();
        assert!(is_active("aemanualtvg1") && has_records_in(&dir));
        drop(guard);
        assert!(!is_active("aemanualtvg1"));
        assert!(has_records_in(&dir), "dropped without booking: the record stays for the resolver");
        let guard = begin_in(&dir, &rec).unwrap();
        guard.finish(&BotManager::new());
        assert!(!has_records_in(&dir) && !is_active("aemanualtvg1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_left_by_a_crash_is_adopted_when_its_position_exists_and_dropped_when_nothing_filled() {
        // Filled, position still open on the exchange: protect and book.
        assert_eq!(
            plan_resolution(true, filled(0.5), Some(Some(0.5)), 30_000),
            Resolution::Adopt(OrderFill { order_id: 77, avg_price: 101.0, executed_qty: 0.5 })
        );
        // Filled, already flat (the user closed it): nothing to track.
        assert_eq!(plan_resolution(true, filled(0.5), Some(None), 30_000), Resolution::Drop(Some(NOTE_CLOSED_MEANWHILE)));
        assert_eq!(plan_resolution(true, filled(0.5), Some(Some(-0.5)), 30_000), Resolution::Drop(Some(live::NOTE_DIRECTION_MISMATCH)));
        // Never filled.
        let state = |s: &str| Ok(OrderState { status: s.into(), fill: None });
        assert_eq!(plan_resolution(true, state("EXPIRED"), Some(None), 30_000), Resolution::Drop(None));
        let missing = || Err(E::Rejected { code: -2013, msg: "Order does not exist.".into() });
        assert_eq!(plan_resolution(true, missing(), Some(None), NOT_FOUND_FINAL_MS), Resolution::Drop(None), "never reached Binance");
        // No verdict: kept.
        assert_eq!(plan_resolution(true, missing(), Some(None), 5_000), Resolution::Wait, "may still be in Binance's pipeline");
        assert_eq!(plan_resolution(true, state("NEW"), Some(None), 30_000), Resolution::Wait);
        assert_eq!(plan_resolution(true, Err(E::NetworkUnavailable), Some(None), 10 * NOT_FOUND_FINAL_MS), Resolution::Wait);
        assert_eq!(plan_resolution(true, filled(0.5), None, 30_000), Resolution::Wait, "account unreadable");
    }

    #[test]
    fn the_adopted_position_is_booked_with_its_stop_at_the_fill() {
        let dir = temp_dir();
        let rec = record("ad", Some((Level::Pct(3.0), Level::Pct(1.5))));
        add(&dir, &rec).unwrap();
        let fill = OrderFill { order_id: 77, avg_price: 101.0, executed_qty: 0.5 };
        let sig = adoption_signal(&rec, &fill).unwrap();
        assert!((sig.sl - 99.485).abs() < 1e-9 && (sig.tp[0] - 104.03).abs() < 1e-9, "percent levels put at the real fill");
        assert_eq!(sig.id, rec.planned.signal_id, "booked on the entry's own id");
        let pos = adopted_row(&rec, &fill, Some(11), Some(12), sig.tp[0], sig.sl);
        assert!(pos.live && !pos.unprotected);
        assert_eq!((pos.entry, pos.qty, pos.stop_algo_id, pos.tp_algo_id), (101.0, 0.5, Some(11), Some(12)));
        assert_eq!((pos.bot_kind, pos.entry_order_id), (BotKind::Tradingview, Some(77)));
        remove(&dir, &rec.client_id).unwrap();
        assert!(!has_records_in(&dir), "booked: the record goes");
        // Without a stop it is booked flagged unprotected (the book flattens it).
        assert!(adopted_row(&rec, &fill, None, None, 104.0, 99.0).unprotected);
        // Price levels the fill slipped through cannot protect it: flattened.
        let bad = record("bad", Some((Level::Price(110.0), Level::Price(101.5))));
        assert!(adoption_signal(&bad, &fill).is_err());
        // No levels: the planned prices.
        let plain = adoption_signal(&record("p", None), &fill).unwrap();
        assert_eq!((plain.tp[0], plain.sl), (110.0, 95.0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
