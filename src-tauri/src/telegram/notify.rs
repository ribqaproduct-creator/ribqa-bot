//! What the notifier sends, as pure functions over a snapshot of real
//! sources: closed signal trades (store `trades`), closed DCA / Grid cycles
//! (store `strategy_cycles`; a Live cycle with its exchange result from
//! `strategy_live_fills`), the bot desk's failure notes, the daily loss
//! stop, the strategy portfolio breaker and ended DCA / Grid bots.
//!
//! Every line states only what its source row says. A pass returns the events
//! plus the cursors to commit once they were sent; nothing here talks to the
//! network or the database.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::bot::model::SkipNote;
use crate::exchange::foreign_fill::ForeignFill;
use crate::store::model::TradeRecord;
use crate::store::strategy::ClosedCycleRow;

/// The in-app alert categories (src/app/alerts.ts) that have a real source
/// on the Rust side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    KillSwitch,
    BotError,
    StopLoss,
    DealClosed,
}

/// The user's per-category choice. All on by default.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Categories {
    pub kill_switch: bool,
    pub bot_error: bool,
    pub stop_loss: bool,
    pub deal_closed: bool,
}

impl Default for Categories {
    fn default() -> Self {
        Self { kill_switch: true, bot_error: true, stop_loss: true, deal_closed: true }
    }
}

impl Categories {
    fn on(&self, c: Category) -> bool {
        match c {
            Category::KillSwitch => self.kill_switch,
            Category::BotError => self.bot_error,
            Category::StopLoss => self.stop_loss,
            Category::DealClosed => self.deal_closed,
        }
    }

    /// An event goes out when ANY of its categories is on (a stop-loss close
    /// is both "stop loss" and "deal closed").
    pub fn allows(&self, cats: &[Category]) -> bool {
        cats.iter().any(|c| self.on(*c))
    }
}

/// Persisted read positions: what was already reported.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Cursors {
    /// Highest `trades.id` reported (ids only grow).
    pub trade_id: i64,
    /// Newest cycle `closed_at` reported (see `Watch::seen_cycles`).
    pub cycle_closed_at: u64,
    /// Newest failure note time reported (UNIX ms).
    pub skip_at_ms: u64,
    /// Newest foreign-trade alarm reported (`detected_ms`).
    pub foreign_at_ms: u64,
    /// Live cycles that closed at or before this count as reported. Set
    /// when notifications start; None in rows from before 0.4.0, whose
    /// first pass takes every Live cycle there is as reported (no backlog).
    /// Not written while unset, so an older row reads back unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_floor: Option<u64>,
    /// `bot_id:seq` of the Live cycles reported since. A Live cycle waits
    /// for its exchange result, so it can go out after a newer one: a time
    /// cursor cannot say which were sent, this list does (pruned to the
    /// cycles still in the read window).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_sent: Vec<String>,
    /// `bot_id:seq` of the Live cycles whose message said the exchange
    /// result was pending: once it is read, one "result synced" line goes
    /// out and the key leaves this list (pruned to the read window).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_pending: Vec<String>,
}

/// In-memory edge detectors. Seeded from the first snapshot, so a state that
/// already held when the app started (a trip from this morning) is not sent
/// again after a restart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Watch {
    pub seeded: bool,
    pub kill: bool,
    pub breaker: bool,
    pub dead: HashSet<String>,
    /// `bot_id:seq` of the cycles in the current window already accounted
    /// for. A cycle is persisted when its bot's bar walk reaches it, so a
    /// later write can carry an earlier `closed_at`; a key set catches it
    /// where a time cursor alone would not.
    pub seen_cycles: HashSet<String>,
    /// Live cycles waiting for their exchange result: key -> when this
    /// process first saw them closed (UNIX ms). See `REAL_SYNC_GRACE_MS`.
    pub held: HashMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeadBot {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub live: bool,
    pub reason: Option<String>,
}

/// The exchange side of a Live cycle (strategy_live `RealCycle`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RealSide {
    /// The cycle's real fills net to zero: its real position is closed.
    pub closed: bool,
    /// Cash flow of the real fills less the 0.05% taker fee estimate (USDT).
    pub net_usdt: f64,
}

/// A closed cycle of a Live bot: the simulated close (the decision book, at
/// the bot's full size) and what the mirror did on the exchange for it.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveCycle {
    pub row: ClosedCycleRow,
    /// None: the mirror recorded no fill for this cycle.
    pub real: Option<RealSide>,
}

/// How long a Live cycle's message waits for the exchange result after this
/// process first saw the simulated close; then it goes out saying the result
/// is pending. `REAL_SYNC_GRACE_MS` in src/lib/cycleResult.ts.
pub const REAL_SYNC_GRACE_MS: u64 = 10 * 60_000;

/// Everything one pass reads.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub now_ms: u64,
    /// Real money is in play on the desk (live build and a live bot or
    /// position). Labels the events that have no mode of their own.
    pub desk_live: bool,
    /// Newest first (store order).
    pub trades: Vec<TradeRecord>,
    /// Paper cycles, newest first.
    pub cycles: Vec<ClosedCycleRow>,
    /// Live cycles, newest first: the bot is on real money, or the mirror
    /// recorded a fill for the cycle.
    pub live_cycles: Vec<LiveCycle>,
    /// The TESTNET build: the exchange result is the test network's.
    pub testnet: bool,
    /// (bot id, cycle seq) of the stop-loss exits that paused their bot and
    /// were not resumed yet (`StrategyBot::stop_pause`).
    pub paused: HashSet<(String, u32)>,
    pub skips: Vec<SkipNote>,
    pub kill_tripped: bool,
    pub daily_loss_pct: f64,
    pub breaker_tripped: bool,
    pub breaker_dd_pct: f64,
    pub dead: Vec<DeadBot>,
    /// Unacknowledged fills on the Binance account this app did not make.
    pub foreign: Vec<ForeignFill>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub cats: Vec<Category>,
    pub live: bool,
    pub at: u64,
    pub text: String,
}

/// Up to this many events go out one message each; more become one message.
pub const BATCH_OVER: usize = 5;
const APP: &str = "ribqa bot";

pub fn mode(live: bool) -> &'static str {
    if live {
        "LIVE"
    } else {
        "Paper"
    }
}

/// The first line of every message: the app and the money it is about.
pub fn header(live: bool) -> String {
    format!("{APP} · {}", mode(live))
}

fn cycle_key(c: &ClosedCycleRow) -> String {
    format!("{}:{}", c.bot_id, c.seq)
}

/// The keys a first pass (or a reset) takes as already reported.
fn seeded_cycles(s: &Snapshot, cur: &Cursors) -> HashSet<String> {
    let paper = s
        .cycles
        .iter()
        .filter(|c| c.closed_at <= cur.cycle_closed_at || cur.live_sent.contains(&cycle_key(c)))
        .map(cycle_key);
    let live = s
        .live_cycles
        .iter()
        .map(|l| &l.row)
        .filter(|c| cur.live_floor.is_none_or(|f| c.closed_at <= f) || cur.live_sent.contains(&cycle_key(c)))
        .map(cycle_key);
    paper.chain(live).collect()
}

/// Cursors and watch at "now": everything that exists is treated as seen, so
/// turning notifications on never sends a backlog.
pub fn reset(s: &Snapshot) -> (Cursors, Watch) {
    let cursors = Cursors {
        trade_id: s.trades.iter().map(|t| t.id).max().unwrap_or(0),
        cycle_closed_at: s.cycles.iter().map(|c| c.closed_at).max().unwrap_or(0),
        skip_at_ms: s.now_ms,
        foreign_at_ms: s.now_ms,
        live_floor: Some(s.live_cycles.iter().map(|l| l.row.closed_at).max().unwrap_or(0)),
        live_sent: Vec::new(),
        live_pending: Vec::new(),
    };
    let watch = Watch {
        seeded: true,
        kill: s.kill_tripped,
        breaker: s.breaker_tripped,
        dead: s.dead.iter().map(|d| d.id.clone()).collect(),
        seen_cycles: s.cycles.iter().chain(s.live_cycles.iter().map(|l| &l.row)).map(cycle_key).collect(),
        held: HashMap::new(),
    };
    (cursors, watch)
}

/// One pass: the events since `cur`, and the cursors / watch after them.
pub fn pass(s: &Snapshot, cur: &Cursors, watch: &Watch) -> (Vec<Event>, Cursors, Watch) {
    let mut w = watch.clone();
    if !w.seeded {
        // First pass of this process: transitions start from what holds now;
        // cycles at or before the persisted cursor, and the Live cycles
        // already sent, count as reported.
        w = Watch {
            seeded: true,
            kill: s.kill_tripped,
            breaker: s.breaker_tripped,
            dead: s.dead.iter().map(|d| d.id.clone()).collect(),
            seen_cycles: seeded_cycles(s, cur),
            held: HashMap::new(),
        };
    }
    let mut next = cur.clone();
    if next.live_floor.is_none() {
        // A row from before 0.4.0: the Live cycles there are now were taken
        // as reported above; later ones are new.
        next.live_floor = Some(s.live_cycles.iter().map(|l| l.row.closed_at).max().unwrap_or(0));
    }
    let mut out = Vec::new();

    if s.kill_tripped && !w.kill {
        out.push(Event {
            cats: vec![Category::KillSwitch],
            live: s.desk_live,
            at: s.now_ms,
            text: format!(
                "Daily loss stop tripped (limit {}%). TradingView and Pine bots stopped until the next UTC day.",
                num(s.daily_loss_pct)
            ),
        });
    }
    w.kill = s.kill_tripped;
    if s.breaker_tripped && !w.breaker {
        out.push(Event {
            cats: vec![Category::KillSwitch],
            live: s.desk_live,
            at: s.now_ms,
            text: format!(
                "Portfolio breaker tripped (drawdown limit {}% of budget). DCA/Grid bots stopped.",
                num(s.breaker_dd_pct)
            ),
        });
    }
    w.breaker = s.breaker_tripped;

    // Fills this app did not make: always real money, always loud.
    let fresh: Vec<&ForeignFill> = s.foreign.iter().filter(|f| f.detected_ms > cur.foreign_at_ms).collect();
    if let Some(at) = fresh.iter().map(|f| f.detected_ms).max() {
        next.foreign_at_ms = at;
        out.push(Event { cats: vec![Category::KillSwitch], live: true, at, text: foreign_text(&fresh) });
    }

    for d in &s.dead {
        if w.dead.insert(d.id.clone()) {
            let why = d.reason.as_deref().map(exit_label).map(|r| format!(": {r}")).unwrap_or_default();
            out.push(Event {
                cats: vec![Category::BotError],
                live: d.live,
                at: s.now_ms,
                text: format!("{} bot \"{}\" ended{why}.", kind_label(&d.kind), d.name),
            });
        }
    }
    // A bot that left the dead state (archived, edited) may die again later.
    let dead_now: HashSet<&str> = s.dead.iter().map(|d| d.id.as_str()).collect();
    w.dead.retain(|id| dead_now.contains(id.as_str()));

    // Failure notes since the cursor, one event per reason.
    let mut groups: Vec<(&str, Vec<&SkipNote>)> = Vec::new();
    for n in s.skips.iter().filter(|n| n.at_ms > cur.skip_at_ms && is_bot_failure(&n.reason)) {
        match groups.iter_mut().find(|(r, _)| *r == n.reason) {
            Some((_, v)) => v.push(n),
            None => groups.push((n.reason.as_str(), vec![n])),
        }
        next.skip_at_ms = next.skip_at_ms.max(n.at_ms);
    }
    for (reason, notes) in groups {
        let latest = notes.iter().max_by_key(|n| n.at_ms).expect("non-empty group");
        let mut text = format!("Bot error: {reason}");
        if !latest.symbol.is_empty() && latest.symbol != "—" {
            text.push_str(&format!(" · {}", latest.symbol));
        }
        if notes.len() > 1 {
            text.push_str(&format!(" · {} times", notes.len()));
        }
        if let Some(d) = latest.detail.as_deref().filter(|d| !d.is_empty()) {
            text.push_str(&format!(" · {d}"));
        }
        out.push(Event {
            cats: vec![Category::BotError],
            live: reason.starts_with("live") || reason == "untrackedExchangePosition" || s.desk_live,
            at: latest.at_ms,
            text,
        });
    }

    for t in s.trades.iter().filter(|t| t.id > cur.trade_id) {
        next.trade_id = next.trade_id.max(t.id);
        let mut cats = vec![Category::DealClosed];
        if t.exit_reason == "sl" {
            cats.push(Category::StopLoss);
        }
        out.push(Event { cats, live: t.live, at: t.closed_at, text: trade_text(t) });
    }

    for c in &s.cycles {
        if !w.seen_cycles.insert(cycle_key(c)) {
            continue;
        }
        next.cycle_closed_at = next.cycle_closed_at.max(c.closed_at);
        let mut cats = vec![Category::DealClosed];
        if c.exit_reason.as_deref().is_some_and(is_cycle_stop) {
            cats.push(Category::StopLoss);
        }
        let paused = s.paused.contains(&(c.bot_id.clone(), c.seq));
        out.push(Event { cats, live: false, at: c.closed_at, text: cycle_text(c, paused) });
    }

    // Live cycles go out once, when the exchange result is known; past the
    // grace they go out saying it is pending, never with a simulated figure
    // in its place.
    for l in &s.live_cycles {
        let key = cycle_key(&l.row);
        if w.seen_cycles.contains(&key) {
            // Its message said "pending sync" and the result is in now: one
            // follow-up with the real figure.
            if let Some(r) = l.real.filter(|r| r.closed) {
                if let Some(i) = next.live_pending.iter().position(|k| *k == key) {
                    next.live_pending.remove(i);
                    out.push(Event {
                        cats: cycle_cats(&l.row),
                        live: true,
                        at: s.now_ms,
                        text: synced_text(&l.row, r, s.testnet),
                    });
                }
            }
            continue;
        }
        if !l.real.is_some_and(|r| r.closed) {
            let since = *w.held.entry(key.clone()).or_insert(s.now_ms);
            if s.now_ms.saturating_sub(since) < REAL_SYNC_GRACE_MS {
                continue;
            }
        }
        w.held.remove(&key);
        w.seen_cycles.insert(key.clone());
        if l.real.is_some_and(|r| !r.closed) {
            next.live_pending.push(key.clone());
        }
        next.live_sent.push(key);
        let c = &l.row;
        let paused = s.paused.contains(&(c.bot_id.clone(), c.seq));
        out.push(Event { cats: cycle_cats(c), live: true, at: c.closed_at, text: live_cycle_text(l, paused, s.testnet) });
    }

    // Keys that left the window cannot come back into it.
    let window: HashSet<String> = s.cycles.iter().chain(s.live_cycles.iter().map(|l| &l.row)).map(cycle_key).collect();
    w.seen_cycles.retain(|k| window.contains(k));
    w.held.retain(|k, _| window.contains(k));
    next.live_sent.retain(|k| window.contains(k));
    next.live_pending.retain(|k| window.contains(k));

    out.sort_by_key(|e| e.at);
    (out, next, w)
}

/// `isBotFailure` in src/lib/skipNotes.ts: a failure of the bot itself, not
/// a filter decision.
pub fn is_bot_failure(reason: &str) -> bool {
    (reason.starts_with("live")
        && ["Failed", "Unprotected", "Unconfirmed", "Mismatch", "Unavailable"]
            .iter()
            .any(|s| reason.ends_with(s)))
        || matches!(
            reason,
            "untrackedExchangePosition"
                | "storeWriteFailed"
                | "storeReadFailed"
                | "enginePassFailed"
                | "restoreRowUnreadable"
                | "restoreLiveBlocked"
                | "restoreConfigInvalid"
        )
}

/// A closed cycle's categories: "deal closed", and "stop loss" for a stop exit.
fn cycle_cats(c: &ClosedCycleRow) -> Vec<Category> {
    let mut cats = vec![Category::DealClosed];
    if c.exit_reason.as_deref().is_some_and(is_cycle_stop) {
        cats.push(Category::StopLoss);
    }
    cats
}

/// `CYCLE_STOP_EXITS` in src/app/alerts.ts.
fn is_cycle_stop(reason: &str) -> bool {
    matches!(reason, "sl" | "liq" | "stop" | "ddstop" | "portfolioDd" | "dailyStop")
}

fn exit_label(code: &str) -> &str {
    match code {
        "tp" => "take profit",
        "sl" => "stop loss",
        "breakeven" => "breakeven",
        "horizon" | "timeout" => "time limit",
        "max_loss" => "max loss",
        "dailyStop" => "daily loss stop",
        "remoteKill" => "remote close",
        "manual" => "closed by hand",
        "trigger" => "the bot's close trigger",
        "exchangeClosed" => "closed on the exchange",
        "keyResetBookClose" => "closed in the app only (vault reset, nothing sent to the exchange)",
        "veto" => "ribqa.com veto",
        "liq" => "liquidation",
        "stop" => "grid stop-out",
        "ddstop" => "drawdown stop",
        "portfolioDd" => "portfolio breaker",
        "trail" => "trailing take profit",
        "gridTp" => "grid take profit",
        "sizeDown" => "orders below the minimum",
        other => other,
    }
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "dca" => "DCA",
        "grid" => "Grid",
        other => other,
    }
}

/// A number without trailing zeros (3, 2.5).
fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn signed(v: f64) -> String {
    let s = format!("{v:+.2}");
    if s == "-0.00" {
        "+0.00".into()
    } else {
        s
    }
}

pub fn trade_text(t: &TradeRecord) -> String {
    let side = if t.bot_kind == "spot" { "spot".to_string() } else { format!("{} {}", t.bot_kind, t.direction.as_str()) };
    format!(
        "Trade closed: {} {side} · {} · net {}% ({} USDT)",
        t.symbol,
        exit_label(&t.exit_reason),
        signed(t.pnl_pct),
        signed(t.pnl_quote)
    )
}

/// Up to this many foreign fills are listed one per line.
const FOREIGN_LINES: usize = 5;

pub fn foreign_text(fills: &[&ForeignFill]) -> String {
    let mut text = format!(
        "{} on your Binance account that this app did not make.",
        if fills.len() == 1 { "A trade".to_string() } else { format!("{} trades", fills.len()) }
    );
    for f in fills.iter().take(FOREIGN_LINES) {
        let what = if f.side.is_empty() {
            String::new()
        } else {
            format!(" {} {} @ {}", f.side, num_plain(f.qty), num_plain(f.price))
        };
        text.push_str(&format!("
{}{what} (trade {})", f.symbol, f.trade_id));
    }
    if fills.len() > FOREIGN_LINES {
        text.push_str(&format!("
… and {} more", fills.len() - FOREIGN_LINES));
    }
    text.push_str(
        "
New entries stopped on every bot. Open positions untouched.
Not you: delete this API key on Binance now. You: press \"That was me\" on the Risk page.",
    );
    text
}

/// A quantity or price as Binance writes it (up to 8 decimals, no padding).
fn num_plain(v: f64) -> String {
    let s = format!("{v:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `paused`: this exit paused the bot (not every sl/stop exit does: a halted
/// or ended bot, or one already resumed, gets no Resume line).
pub fn cycle_text(c: &ClosedCycleRow, paused: bool) -> String {
    let why = c.exit_reason.as_deref().map(exit_label).unwrap_or("closed");
    let pct = c.pnl_pct_budget.map(|p| format!(", {}% of budget", signed(p))).unwrap_or_default();
    let paused = if paused { " · bot paused, press Resume to continue" } else { "" };
    format!(
        "{} cycle #{} closed: \"{}\" {} {} · {why} · net {} USDT{pct}{paused}",
        kind_label(&c.kind),
        c.seq,
        c.bot_name,
        c.symbol,
        c.side,
        signed(c.pnl_quote)
    )
}

/// A Live cycle: the exchange result first ("(testnet)" in the TESTNET
/// build), fees estimated, then the app's full-size simulation, marked as
/// the app's (the same words as `strategy.closed.*` in the UI).
pub fn live_cycle_text(l: &LiveCycle, paused: bool, testnet: bool) -> String {
    let c = &l.row;
    let why = c.exit_reason.as_deref().map(exit_label).unwrap_or("closed");
    let real = match l.real {
        Some(r) if r.closed => format!(
            "net {} USDT ({}), fees estimated",
            signed(r.net_usdt),
            if testnet { "testnet" } else { "real" }
        ),
        Some(_) => "exchange result pending sync".to_string(),
        None => "no exchange order in this cycle".to_string(),
    };
    let paused = if paused { " · bot paused, press Resume to continue" } else { "" };
    format!(
        "{} cycle #{} closed: \"{}\" {} {} · {why} · {real} · app's full-size simulation {} USDT{paused}",
        kind_label(&c.kind),
        c.seq,
        c.bot_name,
        c.symbol,
        c.side,
        signed(c.pnl_quote)
    )
}

/// The follow-up of a Live cycle whose message said "pending sync": the
/// exchange result, read back since.
pub fn synced_text(c: &ClosedCycleRow, r: RealSide, testnet: bool) -> String {
    format!(
        "{} cycle #{} result synced: \"{}\" {} · net {} USDT ({}), fees estimated",
        kind_label(&c.kind),
        c.seq,
        c.bot_name,
        c.symbol,
        signed(r.net_usdt),
        if testnet { "testnet" } else { "real" }
    )
}

/// The messages for one pass: one per event, or a single summary message
/// when there are more than `BATCH_OVER`.
pub fn compose(events: &[Event]) -> Vec<String> {
    if events.len() <= BATCH_OVER {
        return events.iter().map(|e| format!("{}\n{}", header(e.live), e.text)).collect();
    }
    let mut msg = format!("{APP} · {} events", events.len());
    for e in events {
        msg.push_str(&format!("\n{} · {}", mode(e.live), e.text));
    }
    vec![msg]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::model::Direction;

    fn trade(id: i64, reason: &str, live: bool) -> TradeRecord {
        TradeRecord {
            id,
            signal_id: format!("s{id}"),
            bot_kind: "futures".into(),
            exchange_id: "binance".into(),
            symbol: "BTCUSDT".into(),
            direction: Direction::Long,
            entry: 100.0,
            exit: 99.0,
            leverage: 3,
            capital: 100.0,
            pnl_pct: -1.25,
            pnl_quote: -3.1,
            exit_reason: reason.into(),
            fr_at_open: None,
            ld_at_open: None,
            opened_at: 1,
            closed_at: 1_000 + id as u64,
            unlevered_net_pct: None,
            live,
            fill_entry: None,
            fill_exit: None,
            commission_usdt: None,
            sizing_mode: "fixed".into(),
            risk_pct: None,
            notional_usdt: None,
            effective_leverage: None,
            risk_capped: false,
            pnl_usdt: -3.1,
            pnl_pct_of_capital: -1.25,
            veto_reason_code: None,
            veto_reason_text: None,
            tp_target: None,
            tp_fallback_from: None,
            manual: false,
            recalc: None,
            funding_pct: None,
            funding_missing: false,
        }
    }

    fn cycle(bot: &str, seq: u32, closed_at: u64, reason: &str) -> ClosedCycleRow {
        ClosedCycleRow {
            bot_id: bot.into(),
            bot_name: "Night DCA".into(),
            kind: "dca".into(),
            market: "spot".into(),
            symbol: "ETHUSDT".into(),
            side: "long".into(),
            seq,
            opened_at: 0,
            closed_at,
            exit_reason: Some(reason.into()),
            pnl_quote: 1.2,
            pnl_pct_budget: Some(0.6),
            archived: false,
        }
    }

    fn skip(at_ms: u64, reason: &str) -> SkipNote {
        SkipNote { at_ms, symbol: "SOLUSDT".into(), reason: reason.into(), detail: None }
    }

    #[test]
    fn turning_on_sends_no_backlog() {
        let s = Snapshot {
            now_ms: 5_000,
            trades: vec![trade(9, "tp", false), trade(8, "sl", false)],
            cycles: vec![cycle("a", 2, 4_000, "tp")],
            skips: vec![skip(4_500, "liveOrderFailed")],
            kill_tripped: true,
            dead: vec![DeadBot { id: "d".into(), name: "x".into(), kind: "grid".into(), live: false, reason: None }],
            ..Default::default()
        };
        let (cur, w) = reset(&s);
        assert_eq!(
            cur,
            Cursors {
                trade_id: 9,
                cycle_closed_at: 4_000,
                skip_at_ms: 5_000,
                foreign_at_ms: 5_000,
                live_floor: Some(0),
                live_sent: Vec::new(),
                live_pending: Vec::new()
            }
        );
        let (events, next, _) = pass(&s, &cur, &w);
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(next, cur);
    }

    #[test]
    fn new_rows_after_the_cursor_are_reported_once() {
        let mut s = Snapshot { now_ms: 5_000, trades: vec![trade(9, "tp", false)], ..Default::default() };
        let (cur, w) = reset(&s);
        s.now_ms = 6_000;
        s.trades.insert(0, trade(10, "sl", true));
        s.cycles = vec![cycle("a", 1, 5_500, "liq")];
        s.skips = vec![skip(5_600, "liveSlFailed"), skip(5_700, "liveSlFailed"), skip(5_800, "capitalCap")];
        let (events, next, w2) = pass(&s, &cur, &w);
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(next.trade_id, 10);
        assert_eq!(next.skip_at_ms, 5_700, "a filter note does not move the failure cursor");
        let trade_ev = events.iter().find(|e| e.text.starts_with("Trade closed")).unwrap();
        assert_eq!(trade_ev.cats, vec![Category::DealClosed, Category::StopLoss]);
        assert!(trade_ev.live);
        let cyc = events.iter().find(|e| e.text.starts_with("DCA cycle")).unwrap();
        assert_eq!(cyc.cats, vec![Category::DealClosed, Category::StopLoss], "liquidation is a stop exit");
        assert!(!cyc.live);
        let err = events.iter().find(|e| e.text.starts_with("Bot error")).unwrap();
        assert_eq!(err.text, "Bot error: liveSlFailed · SOLUSDT · 2 times");
        assert!(err.live);
        // The same snapshot again: nothing new.
        let (again, _, _) = pass(&s, &next, &w2);
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn a_cycle_written_late_with_an_earlier_close_is_still_reported() {
        let mut s = Snapshot { cycles: vec![cycle("a", 1, 9_000, "tp")], ..Default::default() };
        let (cur, w) = reset(&s);
        s.cycles.push(cycle("b", 4, 8_000, "tp"));
        let (events, next, _) = pass(&s, &cur, &w);
        assert_eq!(events.len(), 1);
        assert_eq!(next.cycle_closed_at, 9_000);
    }

    #[test]
    fn after_a_restart_cycles_up_to_the_cursor_are_not_resent() {
        let s = Snapshot { cycles: vec![cycle("a", 2, 9_000, "tp"), cycle("a", 1, 7_000, "tp")], ..Default::default() };
        let cur = Cursors { cycle_closed_at: 7_000, ..Default::default() };
        let (events, _, w) = pass(&s, &cur, &Watch::default());
        assert_eq!(events.len(), 1);
        assert!(events[0].text.contains("#2"));
        assert!(w.seeded);
    }

    #[test]
    fn trips_are_sent_on_the_transition_only() {
        let mut s = Snapshot { daily_loss_pct: 3.0, breaker_dd_pct: 12.5, ..Default::default() };
        let (cur, w) = reset(&s);
        s.kill_tripped = true;
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].text, "Daily loss stop tripped (limit 3%). TradingView and Pine bots stopped until the next UTC day.");
        assert_eq!(ev[0].cats, vec![Category::KillSwitch]);
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert!(ev.is_empty(), "still tripped: not sent again");
        s.breaker_tripped = true;
        let (ev, _, _) = pass(&s, &cur, &w);
        assert_eq!(ev[0].text, "Portfolio breaker tripped (drawdown limit 12.5% of budget). DCA/Grid bots stopped.");
    }

    #[test]
    fn a_foreign_trade_is_sent_once_as_a_kill_switch_event() {
        let f = |trade_id, detected_ms| ForeignFill {
            symbol: "XUSDT".into(),
            trade_id,
            order_id: 9,
            side: "BUY".into(),
            qty: 50_000.0,
            price: 0.0123,
            time_ms: 1,
            detected_ms,
        };
        let mut s = Snapshot { now_ms: 1_000, ..Default::default() };
        let (cur, w) = reset(&s);
        s.foreign = vec![f(4, 900)];
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert!(ev.is_empty(), "noticed before notifications were on: no backlog");
        s.foreign.push(f(5, 2_000));
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].cats, vec![Category::KillSwitch]);
        assert!(ev[0].live);
        assert!(ev[0].text.starts_with("A trade on your Binance account that this app did not make."), "{}", ev[0].text);
        assert!(ev[0].text.contains("XUSDT BUY 50000 @ 0.0123 (trade 5)"), "{}", ev[0].text);
        assert!(ev[0].text.contains("New entries stopped on every bot. Open positions untouched."));
        assert!(!ev[0].text.contains("trade 4"));
        let (ev, _, _) = pass(&s, &cur, &w);
        assert!(ev.is_empty(), "sent once");
        assert!(!Categories { kill_switch: false, ..Default::default() }.allows(&[Category::KillSwitch]));
    }

    #[test]
    fn a_trip_that_held_at_startup_is_not_sent() {
        let s = Snapshot { kill_tripped: true, breaker_tripped: true, ..Default::default() };
        let (ev, _, _) = pass(&s, &Cursors::default(), &Watch::default());
        assert!(ev.is_empty());
    }

    #[test]
    fn an_ended_bot_is_reported_once() {
        let mut s = Snapshot::default();
        let (cur, w) = reset(&s);
        s.dead = vec![DeadBot { id: "g1".into(), name: "Range".into(), kind: "grid".into(), live: false, reason: Some("liq".into()) }];
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev[0].text, "Grid bot \"Range\" ended: liquidation.");
        assert_eq!(ev[0].cats, vec![Category::BotError]);
        let (ev, _, _) = pass(&s, &cur, &w);
        assert!(ev.is_empty());
    }

    #[test]
    fn failure_reasons_match_the_ui_rule() {
        for r in ["liveOrderFailed", "liveSlUnprotected", "liveFillsUnavailable", "untrackedExchangePosition", "storeWriteFailed", "restoreConfigInvalid"] {
            assert!(is_bot_failure(r), "{r}");
        }
        for r in ["capitalCap", "maxPositions", "comboFilter", "liveEntry", "botNotResumed"] {
            assert!(!is_bot_failure(r), "{r}");
        }
    }

    #[test]
    fn categories_filter_events() {
        let mut c = Categories::default();
        assert!(c.allows(&[Category::DealClosed]));
        c.deal_closed = false;
        assert!(!c.allows(&[Category::DealClosed]));
        assert!(c.allows(&[Category::DealClosed, Category::StopLoss]), "a stop-loss close still goes out");
        c.stop_loss = false;
        assert!(!c.allows(&[Category::DealClosed, Category::StopLoss]));
        assert!(c.allows(&[Category::KillSwitch]));
    }

    #[test]
    fn messages_name_the_app_and_the_money() {
        let t = trade(1, "sl", false);
        assert_eq!(trade_text(&t), "Trade closed: BTCUSDT futures long · stop loss · net -1.25% (-3.10 USDT)");
        let ev = |live| Event { cats: vec![Category::DealClosed], live, at: 0, text: "x".into() };
        assert_eq!(compose(&[ev(false)]), vec!["ribqa bot · Paper\nx".to_string()]);
        assert_eq!(compose(&[ev(true)]), vec!["ribqa bot · LIVE\nx".to_string()]);
        assert_eq!(
            cycle_text(&cycle("a", 3, 0, "tp"), false),
            "DCA cycle #3 closed: \"Night DCA\" ETHUSDT long · take profit · net +1.20 USDT, +0.60% of budget"
        );
        assert!(cycle_text(&cycle("a", 4, 0, "sl"), true).ends_with(" · stop loss · net +1.20 USDT, +0.60% of budget · bot paused, press Resume to continue"));
        assert!(!cycle_text(&cycle("a", 5, 0, "stop"), false).contains("Resume"), "a halted or resumed bot: no Resume line");
        // The line follows the bot's pause, not the exit reason.
        let mut s = Snapshot { cycles: vec![cycle("a", 7, 5, "sl"), cycle("b", 2, 5, "sl")], ..Default::default() };
        s.paused.insert(("a".into(), 7));
        let (ev, _, _) = pass(&s, &Cursors::default(), &Watch::default());
        let texts: Vec<&str> = ev.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts.iter().filter(|t| t.contains("press Resume")).count(), 1, "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("#7") && t.contains("press Resume")));
        let mut spot = trade(2, "tp", false);
        spot.bot_kind = "spot".into();
        assert!(trade_text(&spot).starts_with("Trade closed: BTCUSDT spot · take profit"));
    }

    fn live(bot: &str, seq: u32, closed_at: u64, reason: &str, real: Option<RealSide>) -> LiveCycle {
        let mut row = cycle(bot, seq, closed_at, reason);
        row.bot_name = "SOL pilot".into();
        row.symbol = "SOLUSDT".into();
        row.market = "futures".into();
        row.pnl_quote = 5.2;
        row.pnl_pct_budget = Some(2.6);
        LiveCycle { row, real }
    }

    const WIN: Option<RealSide> = Some(RealSide { closed: true, net_usdt: 0.518 });
    const OPEN: Option<RealSide> = Some(RealSide { closed: false, net_usdt: 0.0 });

    /// Owner's decision, 14 Dec 2026: a Live cycle close goes to Telegram,
    /// the exchange result first and the simulation named as the app's.
    #[test]
    fn a_live_cycle_close_is_sent_with_the_exchange_result_first() {
        let mut s = Snapshot { now_ms: 1_000, ..Default::default() };
        let (cur, w) = reset(&s);
        s.live_cycles = vec![live("L", 3, 900, "tp", WIN)];
        s.cycles = vec![cycle("p", 1, 950, "tp")];
        let (ev, next, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 2, "{ev:?}");
        let l = ev.iter().find(|e| e.live).expect("the Live cycle goes out");
        assert_eq!(
            l.text,
            "DCA cycle #3 closed: \"SOL pilot\" SOLUSDT long · take profit · net +0.52 USDT (real), fees estimated · app's full-size simulation +5.20 USDT"
        );
        assert_eq!(l.cats, vec![Category::DealClosed]);
        assert_eq!(compose(std::slice::from_ref(l))[0], format!("ribqa bot · LIVE\n{}", l.text));
        let p = ev.iter().find(|e| !e.live).expect("Paper unchanged");
        assert_eq!(p.text, cycle_text(&s.cycles[0], false));
        assert_eq!(next.live_sent, vec!["L:3".to_string()]);
        assert_eq!(next.cycle_closed_at, 950, "the Paper cursor moves on Paper cycles only");
        let (again, _, _) = pass(&s, &next, &w);
        assert!(again.is_empty(), "sent once: {again:?}");
    }

    #[test]
    fn a_live_stop_loss_says_the_bot_paused_and_the_testnet_build_says_testnet() {
        let loss = Some(RealSide { closed: true, net_usdt: -1.234 });
        let mut s = Snapshot { live_cycles: vec![live("L", 4, 5, "sl", loss)], testnet: true, ..Default::default() };
        s.paused.insert(("L".into(), 4));
        let (ev, _, _) = pass(&s, &Cursors { live_floor: Some(0), ..Default::default() }, &Watch::default());
        assert_eq!(ev.len(), 1);
        assert_eq!(
            ev[0].text,
            "DCA cycle #4 closed: \"SOL pilot\" SOLUSDT long · stop loss · net -1.23 USDT (testnet), fees estimated · app's full-size simulation +5.20 USDT · bot paused, press Resume to continue"
        );
        assert_eq!(ev[0].cats, vec![Category::DealClosed, Category::StopLoss], "follows the stop-loss toggle too");
        assert!(ev[0].live);
        let man = live("L", 5, 5, "manual", WIN);
        assert!(live_cycle_text(&man, false, false).contains(" · closed by hand · net +0.52 USDT (real), fees estimated · "));
        let liq = live("L", 6, 5, "liq", WIN);
        assert!(live_cycle_text(&liq, false, false).contains(" · liquidation · "));
    }

    /// The message waits for the exchange result; past the grace it says
    /// the result is pending, never a simulated figure as the money.
    #[test]
    fn a_live_cycle_waits_for_its_exchange_result_then_says_pending() {
        let mut s = Snapshot { now_ms: 10_000, ..Default::default() };
        let (cur, w) = reset(&s);
        s.live_cycles = vec![live("L", 7, 9_000, "tp", OPEN), live("M", 2, 9_000, "tp", None)];
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert!(ev.is_empty(), "held for the exchange result: {ev:?}");
        s.now_ms += REAL_SYNC_GRACE_MS - 1;
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert!(ev.is_empty(), "still within the grace");
        s.now_ms += 1;
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 2, "{ev:?}");
        let pending = ev.iter().find(|e| e.text.contains("#7")).unwrap();
        assert_eq!(
            pending.text,
            "DCA cycle #7 closed: \"SOL pilot\" SOLUSDT long · take profit · exchange result pending sync · app's full-size simulation +5.20 USDT"
        );
        let none = ev.iter().find(|e| e.text.contains("#2")).unwrap();
        assert!(none.text.contains(" · no exchange order in this cycle · app's full-size simulation +5.20 USDT"), "{}", none.text);
        assert_eq!(cur.live_pending, vec!["L:7".to_string()], "only the cycle with an open real side waits for a follow-up");
        // The result syncs later: exactly one follow-up.
        s.live_cycles[0].real = WIN;
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!(ev[0].text, "DCA cycle #7 result synced: \"SOL pilot\" SOLUSDT · net +0.52 USDT (real), fees estimated");
        assert_eq!(ev[0].cats, vec![Category::DealClosed]);
        assert!(ev[0].live);
        assert!(cur.live_pending.is_empty());
        assert!(pass(&s, &cur, &w).0.is_empty(), "sent once");
        assert!(pass(&s, &cur, &Watch::default()).0.is_empty(), "also after a restart");
    }

    #[test]
    fn a_pending_live_cycle_synced_after_a_restart_gets_one_follow_up() {
        let mut s = Snapshot { now_ms: 10_000, testnet: true, ..Default::default() };
        let (cur, w) = reset(&s);
        s.live_cycles = vec![live("L", 9, 9_000, "sl", OPEN)];
        let (_, cur, w) = pass(&s, &cur, &w);
        s.now_ms += REAL_SYNC_GRACE_MS;
        let (ev, cur, _) = pass(&s, &cur, &w);
        assert!(ev[0].text.contains("exchange result pending sync"));
        let stored: Cursors = serde_json::from_str(&serde_json::to_string(&cur).unwrap()).unwrap();
        // Restart, still unsynced: nothing.
        let (ev, cur, w) = pass(&s, &stored, &Watch::default());
        assert!(ev.is_empty(), "{ev:?}");
        s.live_cycles[0].real = Some(RealSide { closed: true, net_usdt: -2.5 });
        let (ev, cur, _) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!(ev[0].text, "DCA cycle #9 result synced: \"SOL pilot\" SOLUSDT · net -2.50 USDT (testnet), fees estimated");
        assert_eq!(ev[0].cats, vec![Category::DealClosed, Category::StopLoss]);
        let stored: Cursors = serde_json::from_str(&serde_json::to_string(&cur).unwrap()).unwrap();
        assert!(pass(&s, &stored, &Watch::default()).0.is_empty(), "one follow-up across restarts");
    }

    #[test]
    fn a_pending_live_cycle_that_never_syncs_gets_no_follow_up() {
        let mut s = Snapshot { now_ms: 10_000, ..Default::default() };
        let (cur, w) = reset(&s);
        s.live_cycles = vec![live("L", 3, 9_000, "tp", OPEN)];
        let (_, mut cur, mut w) = pass(&s, &cur, &w);
        s.now_ms += REAL_SYNC_GRACE_MS;
        let (ev, c2, w2) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        (cur, w) = (c2, w2);
        for _ in 0..5 {
            s.now_ms += REAL_SYNC_GRACE_MS;
            let (ev, c2, w2) = pass(&s, &cur, &w);
            assert!(ev.is_empty(), "{ev:?}");
            (cur, w) = (c2, w2);
        }
        // An old row (no pending list) whose cycle syncs: no follow-up backlog.
        let old: Cursors = serde_json::from_str(r#"{"liveFloor":0,"liveSent":["L:3"]}"#).unwrap();
        s.live_cycles[0].real = WIN;
        assert!(pass(&s, &old, &Watch::default()).0.is_empty());
        // The cycle leaves the read window: its key goes too.
        s.live_cycles.clear();
        assert!(pass(&s, &cur, &w).1.live_pending.is_empty());
    }

    #[test]
    fn a_live_cycle_synced_within_the_grace_goes_out_with_the_real_result() {
        let mut s = Snapshot { now_ms: 10_000, ..Default::default() };
        let (cur, w) = reset(&s);
        s.live_cycles = vec![live("L", 8, 9_500, "tp", OPEN)];
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert!(ev.is_empty());
        s.now_ms += 60_000;
        s.live_cycles[0].real = WIN;
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        assert!(ev[0].text.contains("net +0.52 USDT (real), fees estimated") && !ev[0].text.contains("pending"), "{}", ev[0].text);
        s.now_ms += REAL_SYNC_GRACE_MS;
        assert!(pass(&s, &cur, &w).0.is_empty(), "no pending line after the real one");
    }

    /// A restart (cursors from the store, a fresh watch) sends no Live
    /// cycle twice, and a cycle still waiting at the restart still goes out.
    #[test]
    fn after_a_restart_live_cycles_are_not_resent_and_a_waiting_one_still_goes_out() {
        let mut s = Snapshot { now_ms: 10_000, ..Default::default() };
        let (cur, w) = reset(&s);
        // #1 waits (older close), #2 is known and goes out first.
        s.live_cycles = vec![live("L", 2, 9_800, "tp", WIN), live("L", 1, 9_700, "sl", OPEN)];
        let (ev, cur, _) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        assert!(ev[0].text.contains("#2"));
        let stored: Cursors = serde_json::from_str(&serde_json::to_string(&cur).unwrap()).unwrap();
        assert_eq!(stored, cur);
        // Restart: the same snapshot sends nothing new.
        let (ev, cur, w) = pass(&s, &stored, &Watch::default());
        assert!(ev.is_empty(), "{ev:?}");
        // #1 syncs after the restart: it goes out, once.
        s.live_cycles[1].real = Some(RealSide { closed: true, net_usdt: -0.4 });
        let (ev, cur, w) = pass(&s, &cur, &w);
        assert_eq!(ev.len(), 1);
        assert!(ev[0].text.contains("#1") && ev[0].text.contains("net -0.40 USDT (real)"), "{}", ev[0].text);
        let (ev, cur, _) = pass(&s, &cur, &w);
        assert!(ev.is_empty());
        let (ev, _, _) = pass(&s, &cur, &Watch::default());
        assert!(ev.is_empty(), "nor after a second restart");
    }

    #[test]
    fn turning_on_or_upgrading_sends_no_live_backlog() {
        let s = Snapshot { now_ms: 10_000, live_cycles: vec![live("L", 1, 9_000, "tp", WIN)], ..Default::default() };
        let (cur, w) = reset(&s);
        assert!(pass(&s, &cur, &w).0.is_empty());
        // A row saved before 0.4.0 has no Live fields.
        let old: Cursors = serde_json::from_str(r#"{"tradeId":7,"cycleClosedAt":0,"skipAtMs":0,"foreignAtMs":0}"#).unwrap();
        assert_eq!(old.live_floor, None);
        let (ev, next, w) = pass(&s, &old, &Watch::default());
        assert!(ev.is_empty(), "{ev:?}");
        assert_eq!(next.live_floor, Some(9_000));
        let mut s2 = s.clone();
        s2.live_cycles.insert(0, live("L", 2, 9_500, "tp", WIN));
        assert_eq!(pass(&s2, &next, &w).0.len(), 1, "a later Live cycle is new");
        assert_eq!(pass(&s2, &next, &Watch::default()).0.len(), 1, "also after a restart");
    }

    #[test]
    fn more_than_five_events_become_one_message() {
        let evs: Vec<Event> = (0..7)
            .map(|i| Event { cats: vec![Category::DealClosed], live: i == 0, at: i, text: format!("e{i}") })
            .collect();
        let msgs = compose(&evs);
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].starts_with("ribqa bot · 7 events\nLIVE · e0\nPaper · e1"));
        assert_eq!(compose(&evs[..5]).len(), 5);
    }
}
