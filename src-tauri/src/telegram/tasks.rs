//! The two background loops (notifier, update poller) and their glue to the
//! real desk. Decisions live in `notify` and `route`; this file only reads
//! state, sends, and commits.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aleph_desk_link::DeskControl;
use aleph_link::{BotSelector, DeskStatus};
use tauri::{AppHandle, Manager};

use super::api::{Update, LONG_POLL_SECS};
use super::notify::{self, DeadBot, LiveCycle, RealSide, Snapshot};
use crate::store::strategy::ClosedCycleRow;
use super::official::{self, Drained};
use super::{route, read_token, BotToken, Cmd, Route, Target, TelegramManager, SETTINGS_KEY};
use crate::app::keychain::OsKeychain;
use crate::membership::MembershipManager;
use crate::tvlink::api::{with_session, ApiError};
use crate::bot::model::LIVE_TRADING_ENABLED;
use crate::bot::strategy::model::BotRunState;
use crate::bot::strategy::StrategyManager;
use crate::bot::BotManager;
use crate::link::DeskBridge;
use crate::risk::RiskManager;
use crate::store::StoreManager;

const NOTIFY_EVERY: Duration = Duration::from_secs(30);
const IDLE_POLL: Duration = Duration::from_secs(3);
const POLL_RETRY: Duration = Duration::from_secs(10);
const MIN_SEND_GAP_MS: u64 = 1_100;

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Loads the token and the settings, then starts both loops for the life of
/// the process. They idle until the user sets Telegram up.
pub fn spawn(app: &AppHandle) {
    load(app);
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(NOTIFY_EVERY).await;
            notify_pass(&a).await;
        }
    });
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            if !poll_once(&a).await {
                tokio::time::sleep(IDLE_POLL).await;
            }
        }
    });
}

/// What the stored Telegram row gave (pure): the settings, or why they are
/// unusable.
pub(crate) enum StoredSettings {
    Fine(super::Settings),
    /// The row exists and does not parse: its text, to keep a copy of.
    Unreadable(String),
    /// The store could not be read: nothing to copy, nothing to trust.
    ReadFailed,
}

/// `raw`: Ok(None) = nothing saved, Err = the store read failed.
pub(crate) fn parse_settings(raw: Result<Option<String>, String>) -> StoredSettings {
    match raw {
        Ok(None) => StoredSettings::Fine(super::Settings::default()),
        Ok(Some(body)) => match serde_json::from_str(&body) {
            Ok(s) => StoredSettings::Fine(s),
            Err(_) => StoredSettings::Unreadable(body),
        },
        Err(_) => StoredSettings::ReadFailed,
    }
}

/// Meta key an unreadable Telegram row is copied to.
pub(crate) fn unreadable_key(now_ms: u64) -> String {
    format!("{SETTINGS_KEY}.unreadable.{now_ms}")
}

fn load(app: &AppHandle) {
    let token = read_token(&OsKeychain);
    let mgr = app.state::<TelegramManager>();
    let dir = app.path().app_data_dir().ok();
    let raw = match &dir {
        Some(d) => app.state::<StoreManager>().get_meta(d, SETTINGS_KEY),
        None => Err("appDataDirUnavailable".to_string()),
    };
    // An unreadable row is never replaced by the defaults (that would unlink
    // the chat without a word): its text is copied first, the panel says so,
    // and nothing is saved over it until the user sets Telegram up again.
    // The DCA / Grid real-money state is kept the same way.
    let (mut settings, unreadable) = match parse_settings(raw) {
        StoredSettings::Fine(s) => (s, None),
        StoredSettings::Unreadable(body) => {
            let key = unreadable_key(now_ms());
            let kept = dir.as_ref().is_some_and(|d| app.state::<StoreManager>().set_meta(d, &key, &body).is_ok());
            (super::Settings::default(), Some(if kept { key } else { String::new() }))
        }
        StoredSettings::ReadFailed => (super::Settings::default(), Some(String::new())),
    };
    if unreadable.is_some() {
        mgr.hold_unreadable.store(true, std::sync::atomic::Ordering::SeqCst);
        app.state::<BotManager>().push_skip("—", "telegramSettingsUnreadable", unreadable.clone().filter(|k| !k.is_empty()));
    } else if settings.migrate(token.is_some()) {
        // Rows from before modes: own bot when a token is kept, else official.
        let _ = save_settings(app, &settings);
    }
    let mut g = mgr.lock();
    g.token = token;
    g.settings = settings;
    g.settings_unreadable = unreadable;
    g.loaded = true;
}

/// Error while an unreadable saved row is held (see `load`).
pub(crate) const SETTINGS_HELD: &str = "tgSettingsUnreadable";

pub(crate) fn save_settings(app: &AppHandle, settings: &super::Settings) -> Result<(), String> {
    if app.state::<TelegramManager>().hold_unreadable.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(SETTINGS_HELD.to_string());
    }
    let dir = app.path().app_data_dir().map_err(|_| "appDataDirUnavailable".to_string())?;
    let body = serde_json::to_string(settings).map_err(|_| "storeWriteFailed".to_string())?;
    app.state::<StoreManager>().set_meta(&dir, SETTINGS_KEY, &body)
}

/// Real money is in play on the desk (the phone link's rule).
pub(crate) fn desk_live(app: &AppHandle) -> bool {
    LIVE_TRADING_ENABLED && crate::bot::strategy_live::live_exposure(app)
}

/// Everything a pass reads, from the store and the managers.
pub(crate) fn snapshot(app: &AppHandle) -> Result<Snapshot, String> {
    let dir = app.path().app_data_dir().map_err(|_| "appDataDirUnavailable".to_string())?;
    let store = app.state::<StoreManager>();
    let trades = store.list_trades(&dir, 200)?;
    // Paper cycles apart from Live ones: a Live bot's simulated cycles are
    // its decision book, not the money it made; its message carries the
    // exchange result (`notify::live_cycle_text`).
    let live_ids = if LIVE_TRADING_ENABLED {
        crate::bot::strategy_live::stored_live_ids(app).unwrap_or_default()
    } else {
        Default::default()
    };
    let (cycles, live_cycles) = store.strategy(&dir, |c| closed_cycles(c, &live_ids))?;
    let bots = app.state::<BotManager>();
    let strategy = app.state::<StrategyManager>();
    let dead = strategy
        .bots()
        .into_iter()
        .filter(|b| b.state == BotRunState::Dead && b.archived_at.is_none())
        .map(|b| DeadBot {
            live: live_ids.contains(&b.id),
            id: b.id.clone(),
            name: b.cfg.name.clone(),
            kind: b.cfg.kind().as_str().to_string(),
            reason: b.dead_reason.map(|r| r.as_str().to_string()),
        })
        .collect();
    let paused = strategy.bots().into_iter().filter_map(|b| b.stop_pause.map(|p| (b.id, p.seq))).collect();
    Ok(Snapshot {
        now_ms: now_ms(),
        desk_live: desk_live(app),
        trades,
        cycles,
        live_cycles,
        testnet: crate::app::endpoints::testnet_identity(),
        paused,
        skips: bots.status().recent_skips,
        kill_tripped: bots.kill_switch_tripped(),
        daily_loss_pct: app.state::<RiskManager>().effective_daily_loss_pct(),
        breaker_tripped: strategy.portfolio_tripped(),
        breaker_dd_pct: strategy.risk().portfolio_dd_pct,
        dead,
        foreign: app.state::<crate::app::foreign_fill::ForeignFillManager>().alarms(),
    })
}

/// How many closed cycles of each kind (Paper, Live) a pass reads.
const CYCLE_WINDOW: u32 = 100;

/// A closed cycle is Live when its bot is on real money now or the mirror
/// recorded a real fill for it (`isLiveCycle` in src/lib/cycleResult.ts):
/// a bot back on Paper keeps its real history.
pub(crate) fn is_live_cycle(live_ids: &HashSet<String>, mirrored: &HashSet<(String, u32)>, bot_id: &str, seq: u32) -> bool {
    live_ids.contains(bot_id) || mirrored.contains(&(bot_id.to_string(), seq))
}

/// (Paper cycles, Live cycles with their exchange side), newest first. A
/// build without the real-money path reads every cycle as Paper, as before.
fn closed_cycles(c: &rusqlite::Connection, live_ids: &HashSet<String>) -> Result<(Vec<ClosedCycleRow>, Vec<LiveCycle>), String> {
    use crate::bot::strategy_live::{mirrored_cycles, real_cycles_of};
    use crate::store::strategy::recent_closed_cycles_where;
    if !LIVE_TRADING_ENABLED {
        return Ok((recent_closed_cycles_where(c, CYCLE_WINDOW, |_| true)?, Vec::new()));
    }
    let mirrored = mirrored_cycles(c)?;
    let paper = recent_closed_cycles_where(c, CYCLE_WINDOW, |r| !is_live_cycle(live_ids, &mirrored, &r.bot_id, r.seq))?;
    let live_rows = recent_closed_cycles_where(c, CYCLE_WINDOW, |r| is_live_cycle(live_ids, &mirrored, &r.bot_id, r.seq))?;
    let mut seqs: HashMap<&str, HashSet<u32>> = HashMap::new();
    for r in &live_rows {
        seqs.entry(r.bot_id.as_str()).or_default().insert(r.seq);
    }
    let mut real: HashMap<(String, u32), RealSide> = HashMap::new();
    for (bot, s) in &seqs {
        for rc in real_cycles_of(c, bot, s)? {
            real.insert(((*bot).to_string(), rc.seq), RealSide { closed: rc.closed, net_usdt: rc.net_usdt });
        }
    }
    let live = live_rows
        .into_iter()
        .map(|row| {
            let real = real.get(&(row.bot_id.clone(), row.seq)).copied();
            LiveCycle { row, real }
        })
        .collect();
    Ok((paper, live))
}

/// Sets the cursors to "now" (no backlog) and starts a new generation.
pub(crate) fn reset_cursors(app: &AppHandle, inner: &mut super::Inner) -> Result<(), String> {
    let snap = snapshot(app)?;
    let (cursors, watch) = notify::reset(&snap);
    inner.settings.cursors = cursors;
    inner.watch = watch;
    inner.generation += 1;
    Ok(())
}

pub(crate) fn set_error(app: &AppHandle, code: &str, from_poll: bool) {
    app.state::<TelegramManager>().lock().last_error = Some((code.to_string(), from_poll));
}

/// One message, at most one a second.
pub(crate) async fn send(app: &AppHandle, token: &BotToken, chat: i64, text: &str) -> Result<(), String> {
    let mgr = app.state::<TelegramManager>();
    let mut last = mgr.send_gate.lock().await;
    let wait = (*last + MIN_SEND_GAP_MS).saturating_sub(now_ms());
    if wait > 0 {
        tokio::time::sleep(Duration::from_millis(wait)).await;
    }
    let r = mgr.api.send_message(token, chat, text).await;
    *last = now_ms();
    drop(last);
    let mut g = mgr.lock();
    match &r {
        Ok(()) => {
            g.last_sent_at = Some(now_ms());
            if g.last_error.as_ref().is_some_and(|(_, poll)| !poll) {
                g.last_error = None;
            }
        }
        Err(e) => g.last_error = Some((e.clone(), false)),
    }
    r
}

async fn notify_pass(app: &AppHandle) {
    let mgr = app.state::<TelegramManager>();
    let target = mgr.lock().active();
    let (token, chat) = match target {
        Some(Target::Own(token, chat)) => (token, chat),
        Some(Target::Official) => return official_pass(app).await,
        None => return,
    };
    let snap = match snapshot(app) {
        Ok(s) => s,
        Err(e) => return set_error(app, &e, false),
    };
    let (events, cursors, watch, categories, generation) = {
        let g = mgr.lock();
        let (events, cursors, watch) = notify::pass(&snap, &g.settings.cursors, &g.watch);
        (events, cursors, watch, g.settings.categories, g.generation)
    };
    let wanted: Vec<_> = events.into_iter().filter(|e| categories.allows(&e.cats)).collect();
    let mut first_failed = false;
    for (i, text) in notify::compose(&wanted).iter().enumerate() {
        if send(app, &token, chat, text).await.is_err() {
            // Nothing went out: keep the cursors and try again next pass.
            // A later failure keeps what was sent from going out twice.
            first_failed = i == 0;
            break;
        }
    }
    if first_failed {
        return;
    }
    let mut g = mgr.lock();
    if g.generation != generation || g.active().is_none() {
        return;
    }
    let changed = g.settings.cursors != cursors;
    g.settings.cursors = cursors;
    g.watch = watch;
    if changed {
        let settings = g.settings.clone();
        drop(g);
        if let Err(e) = save_settings(app, &settings) {
            set_error(app, &e, false);
        }
    }
}

/// The official bot's pass: the same events, handed to the outbox. Lines
/// own their place there, so the cursors move as soon as they are queued.
/// Signed out pauses the bot; signing in again starts from "now".
async fn official_pass(app: &AppHandle) {
    let mgr = app.state::<TelegramManager>();
    let signed_in = app.state::<MembershipManager>().access_token().is_some();
    enum Gate {
        Go,
        Paused { newly: bool },
        Resumed(Option<super::Settings>),
    }
    let gate = {
        let mut g = mgr.lock();
        g.official_signed_in = Some(signed_in);
        if !signed_in {
            let newly = !g.official_paused;
            g.official_paused = true;
            g.official_queued = 0;
            Gate::Paused { newly }
        } else if g.official_paused {
            g.official_paused = false;
            // What happened while signed out is not sent as a backlog.
            match reset_cursors(app, &mut g) {
                Ok(()) => Gate::Resumed(Some(g.settings.clone())),
                Err(e) => {
                    g.last_error = Some((e, false));
                    Gate::Resumed(None)
                }
            }
        } else {
            Gate::Go
        }
    };
    match gate {
        Gate::Go => {}
        Gate::Paused { newly } => {
            if newly {
                let mut ob = mgr.outbox.lock().await;
                ob.clear();
                let _ = ob.take_dropped();
            }
            return;
        }
        Gate::Resumed(settings) => {
            if let Some(settings) = settings {
                if let Err(e) = save_settings(app, &settings) {
                    set_error(app, &e, false);
                }
            }
            return;
        }
    }
    let snap = match snapshot(app) {
        Ok(s) => s,
        Err(e) => return set_error(app, &e, false),
    };
    let (lines, save) = {
        let mut g = mgr.lock();
        let (events, cursors, watch) = notify::pass(&snap, &g.settings.cursors, &g.watch);
        let categories = g.settings.categories;
        let wanted: Vec<_> = events.into_iter().filter(|e| categories.allows(&e.cats)).collect();
        let changed = g.settings.cursors != cursors;
        g.settings.cursors = cursors;
        g.watch = watch;
        (notify::compose(&wanted), changed.then(|| g.settings.clone()))
    };
    if let Some(settings) = save {
        if let Err(e) = save_settings(app, &settings) {
            set_error(app, &e, false);
        }
    }
    queue_official(app, lines).await;
}

/// Queues lines for the official bot and sends what can go now.
pub(crate) async fn queue_official(app: &AppHandle, lines: Vec<String>) {
    let mgr = app.state::<TelegramManager>();
    {
        let mut ob = mgr.outbox.lock().await;
        for l in lines {
            ob.push(l, now_ms());
        }
    }
    drain_official(app).await;
}

/// One relay send: the send gate, the session (one refresh after a 401),
/// signed out as `tgSignedOut`.
pub(crate) async fn official_send(mgr: &TelegramManager, membership: &MembershipManager, text: &str) -> Result<(), ApiError> {
    let base = membership.base_url();
    let mut last = mgr.send_gate.lock().await;
    let wait = (*last + MIN_SEND_GAP_MS).saturating_sub(now_ms());
    if wait > 0 {
        tokio::time::sleep(Duration::from_millis(wait)).await;
    }
    let r = with_session(membership, |token| {
        let base = base.as_str();
        async move { mgr.official.send(base, &token, text).await }
    })
    .await;
    *last = now_ms();
    r.map_err(official_code)
}

/// The session layer's "signed out" in this module's words.
pub(crate) fn official_code(e: ApiError) -> ApiError {
    match e {
        ApiError::Code(c) if c == crate::tvlink::api::SIGNED_OUT => ApiError::Code(official::SIGNED_OUT.into()),
        e => e,
    }
}

/// Sends the outbox and records the outcome for the panel.
pub(crate) async fn drain_official(app: &AppHandle) {
    let mgr = app.state::<TelegramManager>();
    let membership = app.state::<MembershipManager>();
    let (m, ms) = (mgr.inner(), membership.inner());
    let mut ob = mgr.outbox.lock().await;
    let (end, line_error) = official::drain(&mut ob, now_ms(), |text| async move { official_send(m, ms, &text).await }).await;
    let dropped = ob.take_dropped();
    let queued = ob.lines.len();
    drop(ob);
    let save = {
        let mut g = mgr.lock();
        g.official_queued = queued;
        let sent = match &end {
            Drained::Done { sent } | Drained::Held { sent, .. } | Drained::SignedOut { sent } | Drained::Disconnected { sent, .. } => *sent,
            Drained::Waiting => 0,
        };
        if sent > 0 {
            g.last_sent_at = Some(now_ms());
            g.official_unavailable = false;
            if g.last_error.as_ref().is_some_and(|(_, poll)| !poll) {
                g.last_error = None;
            }
        }
        let mut save = None;
        let code = match end {
            Drained::Done { .. } | Drained::Waiting => None,
            Drained::Held { code, .. } => {
                g.official_unavailable = code == official::UNAVAILABLE;
                Some(code)
            }
            Drained::SignedOut { .. } => {
                g.official_paused = true;
                g.official_signed_in = Some(false);
                None
            }
            Drained::Disconnected { code, .. } => {
                if code == official::BLOCKED {
                    g.official_blocked = true;
                } else {
                    g.clear_official();
                    save = Some(g.settings.clone());
                }
                Some(code)
            }
        };
        if let Some(c) = code.or(line_error).or(dropped) {
            g.last_error = Some((c, false));
        }
        save
    };
    if let Some(settings) = save {
        if let Err(e) = save_settings(app, &settings) {
            set_error(app, &e, false);
        }
    }
}

/// One `getUpdates` round. `false` when there was nothing to poll for.
async fn poll_once(app: &AppHandle) -> bool {
    let mgr = app.state::<TelegramManager>();
    let (token, offset) = {
        let g = mgr.lock();
        if !g.should_poll(now_ms()) {
            return false;
        }
        (g.token.clone().expect("should_poll needs a token"), g.settings.update_offset)
    };
    let updates = match mgr.api.get_updates(&token, offset, LONG_POLL_SECS).await {
        Ok(u) => u,
        Err(e) => {
            set_error(app, &e, true);
            tokio::time::sleep(POLL_RETRY).await;
            return true;
        }
    };
    {
        let mut g = mgr.lock();
        if g.last_error.as_ref().is_some_and(|(_, poll)| *poll) {
            g.last_error = None;
        }
    }
    let mut next = offset;
    for u in &updates {
        next = next.max(u.update_id + 1);
        handle(app, &token, u).await;
    }
    if next != offset {
        let settings = {
            let mut g = mgr.lock();
            // The token was replaced or removed meanwhile: the offset belongs
            // to the old bot.
            if g.token.as_ref() != Some(&token) {
                return true;
            }
            g.settings.update_offset = next;
            g.settings.clone()
        };
        if let Err(e) = save_settings(app, &settings) {
            set_error(app, &e, false);
        }
    }
    true
}

async fn handle(app: &AppHandle, token: &BotToken, u: &Update) {
    let Some(msg) = &u.message else {
        return;
    };
    let mgr = app.state::<TelegramManager>();
    let r = {
        let g = mgr.lock();
        // Read with a token that was replaced or removed meanwhile.
        if g.token.as_ref() != Some(token) {
            return;
        }
        route(msg, g.settings.chat_id, g.link.as_ref(), g.settings.commands_enabled, now_ms())
    };
    match r {
        Route::Ignore => {}
        Route::Link { chat_id, label } => {
            let settings = {
                let mut g = mgr.lock();
                g.settings.chat_id = Some(chat_id);
                g.settings.chat_label = label;
                g.settings.enabled = true;
                g.link = None;
                if let Err(e) = reset_cursors(app, &mut g) {
                    g.last_error = Some((e, false));
                }
                g.settings.clone()
            };
            if let Err(e) = save_settings(app, &settings) {
                set_error(app, &e, false);
            }
            let text = format!(
                "{}\nLinked to this chat. Notifications are on. Commands are {}.",
                notify::header(desk_live(app)),
                if settings.commands_enabled { "on" } else { "off" }
            );
            let _ = send(app, token, chat_id, &text).await;
        }
        Route::CommandsOff { chat_id } => {
            let text = format!(
                "{}\nCommands are off. Turn them on in Settings, Notifications, Telegram.",
                notify::header(desk_live(app))
            );
            let _ = send(app, token, chat_id, &text).await;
        }
        Route::Command { chat_id, cmd } => {
            let text = run_command(app, cmd).await;
            let _ = send(app, token, chat_id, &text).await;
        }
    }
}

/// `/status` and `/stop` through the phone link's own desk bridge.
async fn run_command(app: &AppHandle, cmd: Cmd) -> String {
    let live = desk_live(app);
    match cmd {
        Cmd::Status => status_text(live, &DeskBridge::new(app.clone()).status()),
        Cmd::Stop => {
            let mut bridge = DeskBridge::new(app.clone());
            match bridge.stop_opening(BotSelector::All).await {
                Ok(ack) | Err(ack) => {
                    let open = ack.params.get("open").copied();
                    stop_text(live, ack.code == aleph_link::ack_code::STOPPED, open)
                }
            }
        }
        Cmd::Help => help_text(live),
    }
}

pub(crate) fn status_text(live: bool, st: &DeskStatus) -> String {
    let bots = if st.bots_running.is_empty() {
        "0".to_string()
    } else {
        format!("{} ({})", st.bots_running.len(), st.bots_running.join(", "))
    };
    format!(
        "{}\nBots running: {bots}\nOpen positions: {}\nToday net: {:+.2}%\nDaily loss stop: {}",
        notify::header(live),
        st.open_positions,
        st.today_net_pct,
        if st.kill_switch_tripped { "tripped" } else { "not tripped" }
    )
}

pub(crate) fn stop_text(live: bool, stopped: bool, open: Option<i64>) -> String {
    if !stopped {
        return format!("{}\nStop failed. Check the app.", notify::header(live));
    }
    let open = open.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into());
    format!(
        "{}\nNew entries stopped on every bot (signal, DCA, Grid). Nothing was closed. Open positions still managed: {open}.",
        notify::header(live)
    )
}

pub(crate) fn help_text(live: bool) -> String {
    format!(
        "{}\n/status: bots running, open positions, today's net.\n/stop: stop new entries on every bot. Open positions stay open.",
        notify::header(live)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Owner's decision, 14 Dec 2026: Live bots' cycle closes reach
    /// Telegram. A cycle of a Live bot, or one the mirror traded on a bot
    /// back on Paper, is Live; every other cycle stays Paper.
    #[test]
    fn live_bots_cycles_are_read_as_live_and_paper_stays_paper() {
        let live_ids: HashSet<String> = ["L".to_string()].into();
        let mirrored: HashSet<(String, u32)> = [("P".to_string(), 4)].into();
        assert!(is_live_cycle(&live_ids, &mirrored, "L", 1));
        assert!(is_live_cycle(&live_ids, &mirrored, "P", 4), "a real fill makes the cycle Live");
        assert!(!is_live_cycle(&live_ids, &mirrored, "P", 5));
        assert!(!is_live_cycle(&live_ids, &mirrored, "Q", 4));
    }

    /// The store read: Paper and Live cycles apart, each Live one with the
    /// real result of its own fills (none while it has no fill).
    #[test]
    fn closed_cycles_split_paper_and_live_with_the_exchange_side() {
        use crate::bot::strategy::driver::tests::sample_bot;
        use crate::store::strategy::{migrate, save_bot};
        let c = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&c).unwrap();
        for id in ["L", "P"] {
            let mut b = sample_bot();
            b.id = id.into();
            save_bot(&c, &b, 1).unwrap();
        }
        let cycle = |bot: &str, seq: u32, closed_at: i64| {
            c.execute(
                "INSERT INTO strategy_cycles (bot_id, seq, opened_at, closed_at, exit_reason, anchor_price,
                    size_factor, realized_quote, fees_quote, funding_quote, pnl_pct_budget)
                 VALUES (?1, ?2, 0, ?3, 'tp', 100, 1, 5.0, 0.2, 0.0, 2.4)",
                rusqlite::params![bot, seq, closed_at],
            )
            .unwrap();
        };
        cycle("L", 1, 10);
        cycle("L", 2, 20);
        cycle("P", 1, 15);
        cycle("P", 2, 25);
        crate::bot::strategy_live::mirrored_cycles(&c).unwrap(); // creates the fills table
        let fill = |bot: &str, seq: u32, q: f64, p: f64| {
            c.execute(
                "INSERT INTO strategy_live_fills (bot_id, seq, ts, kind, signed_qty, price) VALUES (?1, ?2, 1, 'x', ?3, ?4)",
                rusqlite::params![bot, seq, q, p],
            )
            .unwrap();
        };
        fill("L", 1, 0.1, 100.0);
        fill("L", 1, -0.1, 110.0); // +1 gross
        fill("L", 2, 0.1, 100.0); // still open on the exchange
        let live_ids: HashSet<String> = ["L".to_string()].into();
        let (paper, live) = closed_cycles(&c, &live_ids).unwrap();
        if !LIVE_TRADING_ENABLED {
            assert_eq!(paper.len(), 4);
            assert!(live.is_empty());
            return;
        }
        assert_eq!(paper.iter().map(|r| (r.bot_id.as_str(), r.seq)).collect::<Vec<_>>(), vec![("P", 2), ("P", 1)]);
        assert_eq!(live.iter().map(|l| (l.row.bot_id.as_str(), l.row.seq)).collect::<Vec<_>>(), vec![("L", 2), ("L", 1)]);
        let won = live[1].real.expect("cycle 1 has fills");
        assert!(won.closed);
        assert!((won.net_usdt - (1.0 - (10.0 + 11.0) * 0.0005)).abs() < 1e-9, "{}", won.net_usdt);
        assert_eq!(live[0].real.map(|r| r.closed), Some(false));
        // Bot P back on Paper with a cycle the mirror traded: that one is Live.
        fill("P", 1, 0.1, 100.0);
        let (paper, live) = closed_cycles(&c, &live_ids).unwrap();
        assert_eq!(paper.iter().map(|r| r.seq).collect::<Vec<_>>(), vec![2]);
        assert!(live.iter().any(|l| l.row.bot_id == "P" && l.row.seq == 1));
    }

    // An unreadable saved row is never read as "not set up": the defaults it
    // would become unlink the chat silently. It is kept, and flagged.
    #[test]
    fn an_unreadable_telegram_row_is_kept_not_replaced_by_defaults() {
        let good = serde_json::to_string(&crate::telegram::Settings { enabled: true, chat_id: Some(42), ..Default::default() }).unwrap();
        match parse_settings(Ok(Some(good))) {
            StoredSettings::Fine(s) => assert_eq!((s.enabled, s.chat_id), (true, Some(42))),
            _ => panic!("a good row reads"),
        }
        assert!(matches!(parse_settings(Ok(None)), StoredSettings::Fine(_)), "nothing saved = not set up");
        match parse_settings(Ok(Some("{\"enabled\":tru".into()))) {
            StoredSettings::Unreadable(body) => assert_eq!(body, "{\"enabled\":tru", "the bytes to keep"),
            _ => panic!("a corrupt row is unreadable, not defaults"),
        }
        assert!(matches!(parse_settings(Err("storeReadFailed".into())), StoredSettings::ReadFailed));
        assert_eq!(unreadable_key(1_700), "telegram.settings.unreadable.1700");
        assert_ne!(unreadable_key(1_700), SETTINGS_KEY, "the copy never lands on the row itself");
    }

    #[test]
    fn status_reply_states_the_desk() {
        let st = DeskStatus {
            bots_running: vec!["futures".into(), "dca".into()],
            open_positions: 3,
            today_net_pct: 0.4249,
            skips_today: vec![],
            exposure_pct: 0.0,
            effective_bets: 0.0,
            kill_switch_tripped: false,
        };
        assert_eq!(
            status_text(false, &st),
            "ribqa bot · Paper\nBots running: 2 (futures, dca)\nOpen positions: 3\nToday net: +0.42%\nDaily loss stop: not tripped"
        );
        let idle = DeskStatus { bots_running: vec![], kill_switch_tripped: true, today_net_pct: -1.0, ..st };
        let t = status_text(true, &idle);
        assert!(t.starts_with("ribqa bot · LIVE\nBots running: 0\n") && t.ends_with("Today net: -1.00%\nDaily loss stop: tripped"), "{t}");
    }

    #[test]
    fn stop_reply_says_nothing_was_closed() {
        let t = stop_text(false, true, Some(2));
        assert!(t.contains("Nothing was closed") && t.ends_with("still managed: 2."), "{t}");
        assert!(stop_text(true, false, None).ends_with("Stop failed. Check the app."));
        assert!(help_text(false).contains("/status") && help_text(false).contains("/stop"));
    }
}
