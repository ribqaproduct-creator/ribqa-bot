//! Tauri commands of the Assistant page. None returns the key.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use zeroize::Zeroize;

use super::openrouter::{self, ModelInfo, OpenRouter};
use super::prompt::{self, PromptVersion};
use super::tools::ToolData;
use super::{append, context, delete_key, mask_conversation, read_key, redact, write_key, ApiKey, AssistantManager, ChatEntry, Settings, CONVERSATION_KEY, MAX_MESSAGE_CHARS, SETTINGS_KEY};
use crate::app::keychain::OsKeychain;
use crate::bot::model::{BotConfig, BotKind, OpenPosition, TradeMode, LIVE_TRADING_ENABLED};
use crate::bot::strategy::model::StrategyParams;
use crate::bot::strategy::StrategyManager;
use crate::bot::BotManager;
use crate::store::StoreManager;

/// Where to get a key (opened by `assistant_open_keys_page`).
pub const KEYS_URL: &str = "https://openrouter.ai/keys";
const MODELS_TTL_MS: u64 = 3_600_000;

fn now_ms() -> u64 {
    crate::bot::engine::now_ms()
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|_| "appDataDirUnavailable".to_string())
}

/// The saved settings. A master prompt that is word for word an earlier
/// default moves to the current default here (and is saved so); a prompt
/// the user wrote is left alone (`PromptState::migrate`).
fn load_settings(app: &AppHandle) -> Settings {
    let mut s: Settings = dir(app)
        .ok()
        .and_then(|d| app.state::<StoreManager>().get_meta(&d, SETTINGS_KEY).ok().flatten())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if s.prompt.migrate() {
        // Best effort: an unsaved migration is simply done again next load.
        let _ = save_settings(app, &s);
    }
    s
}

fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let body = serde_json::to_string(s).map_err(|_| "storeWriteFailed".to_string())?;
    app.state::<StoreManager>().set_meta(&dir(app)?, SETTINGS_KEY, &body)
}

/// The saved conversation, secrets masked. A conversation saved before
/// masking existed (or with a key the masking now catches) is saved again
/// masked, so the pasted key leaves the database.
fn load_conversation(app: &AppHandle) -> Vec<ChatEntry> {
    let mut conv: Vec<ChatEntry> = dir(app)
        .ok()
        .and_then(|d| app.state::<StoreManager>().get_meta(&d, CONVERSATION_KEY).ok().flatten())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if mask_conversation(&mut conv) {
        // Best effort: if this write fails, the next load masks and tries again.
        let _ = save_conversation(app, &conv);
    }
    conv
}

/// Saves the conversation with every message's secrets masked.
fn save_conversation(app: &AppHandle, conv: &[ChatEntry]) -> Result<(), String> {
    let mut conv = conv.to_vec();
    mask_conversation(&mut conv);
    let body = serde_json::to_string(&conv).map_err(|_| "storeWriteFailed".to_string())?;
    app.state::<StoreManager>().set_meta(&dir(app)?, CONVERSATION_KEY, &body)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantStatus {
    pub key_present: bool,
    pub model: Option<String>,
    pub prompt: String,
    pub prompt_is_default: bool,
    pub default_prompt: &'static str,
    /// The fixed rules sent before the master prompt (shown, not editable).
    pub guard: &'static str,
    pub prompt_version: &'static str,
    pub history: Vec<PromptVersion>,
    pub conversation: Vec<ChatEntry>,
    pub busy: bool,
    pub tool_names: Vec<&'static str>,
}

fn status(app: &AppHandle) -> AssistantStatus {
    let s = load_settings(app);
    AssistantStatus {
        key_present: read_key(&OsKeychain).is_some(),
        model: s.model,
        prompt_is_default: s.prompt.is_default(),
        prompt: s.prompt.text,
        default_prompt: prompt::DEFAULT_PROMPT,
        guard: prompt::GUARD,
        prompt_version: prompt::PROMPT_VERSION,
        history: s.prompt.history,
        conversation: load_conversation(app),
        busy: app.state::<AssistantManager>().busy.load(Ordering::SeqCst),
        tool_names: super::tools::TOOL_NAMES.to_vec(),
    }
}

#[tauri::command]
pub fn assistant_status(app: AppHandle) -> AssistantStatus {
    status(&app)
}

#[tauri::command]
pub fn assistant_set_key(app: AppHandle, mut key: String) -> Result<AssistantStatus, String> {
    let parsed = ApiKey::parse(&key);
    key.zeroize();
    let k = parsed?;
    write_key(&OsKeychain, &k)?;
    Ok(status(&app))
}

#[tauri::command]
pub fn assistant_remove_key(app: AppHandle) -> AssistantStatus {
    delete_key(&OsKeychain);
    status(&app)
}

#[tauri::command]
pub async fn assistant_models(mgr: State<'_, AssistantManager>, refresh: Option<bool>) -> Result<Vec<ModelInfo>, String> {
    let now = now_ms();
    if !refresh.unwrap_or(false) {
        if let Some((at, m)) = mgr.models.lock().expect("models cache").clone() {
            if now.saturating_sub(at) < MODELS_TTL_MS {
                return Ok(m);
            }
        }
    }
    let m = openrouter::fetch_models().await?;
    *mgr.models.lock().expect("models cache") = Some((now, m.clone()));
    Ok(m)
}

#[tauri::command]
pub fn assistant_set_model(app: AppHandle, model: String) -> Result<AssistantStatus, String> {
    let model = model.trim().to_string();
    let ok = !model.is_empty() && model.len() <= 200 && model.bytes().all(|b| b.is_ascii_graphic());
    if !ok {
        return Err("assistantModelInvalid".into());
    }
    let mut s = load_settings(&app);
    s.model = Some(model);
    save_settings(&app, &s)?;
    Ok(status(&app))
}

#[tauri::command]
pub fn assistant_save_prompt(app: AppHandle, text: String) -> Result<AssistantStatus, String> {
    let mut s = load_settings(&app);
    s.prompt.save(&text, now_ms())?;
    save_settings(&app, &s)?;
    Ok(status(&app))
}

#[tauri::command]
pub fn assistant_reset_prompt(app: AppHandle) -> Result<AssistantStatus, String> {
    let mut s = load_settings(&app);
    s.prompt.reset(now_ms());
    save_settings(&app, &s)?;
    Ok(status(&app))
}

#[tauri::command]
pub fn assistant_restore_prompt(app: AppHandle, saved_at_ms: u64) -> Result<AssistantStatus, String> {
    let mut s = load_settings(&app);
    s.prompt.restore(saved_at_ms, now_ms())?;
    save_settings(&app, &s)?;
    Ok(status(&app))
}

/// Refused while a reply is on its way: it is saved with the conversation it
/// was asked in, which would bring the deleted messages back.
#[tauri::command]
pub fn assistant_clear_conversation(app: AppHandle, mgr: State<'_, AssistantManager>) -> Result<AssistantStatus, String> {
    let turn = BusyGuard::take(mgr.inner())?;
    save_conversation(&app, &[])?;
    drop(turn);
    Ok(status(&app))
}

#[tauri::command]
pub fn assistant_open_keys_page(app: AppHandle) -> Result<(), String> {
    app.opener().open_url(KEYS_URL, None::<&str>).map_err(|_| "linkOpenFailed".to_string())
}

/// Clears `busy` however the turn ends.
struct BusyGuard<'a>(&'a AssistantManager);

impl<'a> BusyGuard<'a> {
    fn take(mgr: &'a AssistantManager) -> Result<Self, String> {
        if mgr.busy.swap(true, Ordering::SeqCst) {
            return Err("assistantBusy".into());
        }
        Ok(Self(mgr))
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn assistant_send(app: AppHandle, mgr: State<'_, AssistantManager>, text: String) -> Result<AssistantStatus, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("assistantMessageEmpty".into());
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(format!("assistantMessageTooLong|{MAX_MESSAGE_CHARS}"));
    }
    // A pasted key goes neither to OpenRouter nor into the saved conversation.
    let text = redact::mask_secrets(&text);
    let key = read_key(&OsKeychain).ok_or("assistantNoKey")?;
    let settings = load_settings(&app);
    let model = settings.model.clone().ok_or("assistantNoModel")?;
    let _guard = BusyGuard::take(mgr.inner())?;

    let mut conv = load_conversation(&app);
    let history = context(&conv);
    let user = ChatEntry::user(&text, now_ms());
    let data = AppTools::gather(&app).await;
    let system = prompt::system_message(&settings.prompt.text);
    let turn = openrouter::run_turn(&OpenRouter { key, base: openrouter::BASE.into() }, &data, &model, &system, history, &text).await;
    let answer = match turn {
        Ok(r) => ChatEntry {
            role: "assistant".into(),
            text: r.text,
            at_ms: now_ms(),
            model: Some(r.model),
            usage: Some(r.usage),
            tools: r.tools,
            drafts: r.drafts,
            error: None,
            truncated: r.truncated,
        },
        Err(code) => ChatEntry {
            role: "assistant".into(),
            text: String::new(),
            at_ms: now_ms(),
            model: Some(model),
            usage: None,
            tools: vec![],
            drafts: vec![],
            error: Some(code),
            truncated: false,
        },
    };
    append(&mut conv, [user, answer]);
    save_conversation(&app, &conv)?;
    drop(_guard);
    Ok(status(&app))
}

/// The desk's data for one turn, read when the message is sent. Holds
/// handles and copies only: nothing here can change a bot or an order.
pub struct AppTools {
    app: AppHandle,
    byt: Value,
    risk: Value,
}

fn unavailable(code: &str) -> Value {
    json!({ "status": "unavailable", "reason": code })
}

impl AppTools {
    pub async fn gather(app: &AppHandle) -> Self {
        // "en": the English lines, without every locale's translations.
        let byt = match crate::app::before_you_trade::current(app, false, Some("en")).await {
            Ok(v) => json!({ "fetched_at_ms": v.fetched_at_ms, "stale": v.stale, "fetch_error": v.error, "payload": v.payload }),
            Err(e) => unavailable(&e),
        };
        let risk = match crate::riskview::riskview_get(app.clone(), None).await {
            Ok(s) => serde_json::to_value(s).unwrap_or_else(|_| unavailable("serialize")),
            Err(e) => unavailable(&e),
        };
        Self { app: app.clone(), byt, risk }
    }
}

fn to_json<T: Serialize>(r: Result<T, String>) -> Value {
    match r {
        Ok(v) => serde_json::to_value(v).unwrap_or_else(|_| unavailable("serialize")),
        Err(e) => unavailable(&e),
    }
}

/// A position bot as the model reads it: no signal-era fields.
fn bot_entry(cfg: Option<&BotConfig>, running: bool, pilot_left: u32) -> Value {
    match cfg {
        None => json!({ "saved": false }),
        Some(c) => json!({
            "saved": true,
            "running": running,
            "mode": if c.mode == TradeMode::Live { "live" } else { "paper" },
            "armed_this_session": c.live,
            "exchange_id": c.exchange_id,
            "max_positions": c.max_positions,
            "capital_per_position_usdt": c.capital,
            "leverage": c.leverage,
            "pilot_entries_left": pilot_left,
        }),
    }
}

/// An open position of a position bot (TradingView, Pine, a retired bot or
/// New trade), without the signal-era fields.
fn position_entry(p: &OpenPosition) -> Value {
    json!({
        "bot": p.bot_kind.as_str(),
        "retired_bot": p.bot_kind.is_retired_signal_bot(),
        "mode": if p.is_live() { "live" } else { "paper" },
        "exchange_id": p.exchange_id,
        "symbol": p.symbol,
        "side": p.direction,
        "entry": p.entry,
        "stop": p.sl,
        "target": p.tp,
        "leverage": p.leverage,
        "capital_usdt": p.capital,
        "notional_usdt": p.notional_usdt,
        "quantity": p.qty,
        "stop_on_exchange": p.stop_algo_id.is_some(),
        "unprotected": p.unprotected,
        "opened_at_ms": p.opened_at,
    })
}

/// Gate codes that read as a direction, as the gate's rule instead.
fn gate_code(code: &str) -> &str {
    match code {
        "btcDowntrend" => "btcCloseBelow50DayAverage",
        "btcTrendUnknown" => "btc50DayAverageNotRead",
        other => other,
    }
}

impl AppTools {
    /// The DCA and Grid bots: each view with its mode. A view's figures are
    /// the bot's simulated book; a Live bot's real fills are on its page.
    fn dca_grid_bots(&self) -> Vec<Value> {
        let live = if LIVE_TRADING_ENABLED { crate::bot::strategy_live::stored_live_ids(&self.app) } else { Some(Default::default()) };
        self.app
            .state::<StrategyManager>()
            .views()
            .into_iter()
            .filter_map(|v| {
                let mode = match &live {
                    Some(ids) if ids.contains(&v.id) => "live",
                    Some(_) => "paper",
                    None => "unknown",
                };
                let mut j = serde_json::to_value(&v).ok()?;
                if let Value::Object(m) = &mut j {
                    m.remove("paper");
                    m.insert("mode".into(), json!(mode));
                    m.insert("figures".into(), json!("simulated book"));
                    for k in ["heldBy", "pauseReason"] {
                        if let Some(Value::String(c)) = m.get(k) {
                            let c = gate_code(c).to_string();
                            m.insert(k.into(), json!(c));
                        }
                    }
                }
                Some(j)
            })
            .collect()
    }
}

impl ToolData for AppTools {
    fn bots(&self) -> Value {
        let s = self.app.state::<BotManager>().status();
        let open_on = |k: BotKind| s.open_positions.iter().filter(|p| p.bot_kind == k).count();
        let retired: Vec<Value> = [(BotKind::Futures, &s.futures), (BotKind::Spot, &s.spot), (BotKind::Pump, &s.pump)]
            .into_iter()
            .filter_map(|(k, c)| {
                c.as_ref().map(|c| {
                    json!({
                        "kind": k.as_str(),
                        "mode": if c.mode == TradeMode::Live { "live" } else { "paper" },
                        "open_positions": open_on(k),
                    })
                })
            })
            .collect();
        json!({
            "live_trading_build": s.live_trading_enabled,
            "daily_stop_tripped": s.kill_switch_tripped,
            "long_hold": match s.btc_regime.as_str() {
                "normal" => "off",
                "break" => "on: new long entries and cycles wait",
                _ => "not read: entries wait until it is",
            },
            "tradingview_bot": bot_entry(s.tradingview.as_ref(), s.tradingview_running, s.tradingview_pilot_left),
            "pine_bot": bot_entry(s.pine.as_ref(), s.pine_running, s.pine_pilot_left),
            "dca_grid_bots": self.dca_grid_bots(),
            "retired_bots": {
                "note": "Retired in an older version: they open nothing new; their open positions can still be closed.",
                "bots": retired,
            },
        })
    }

    fn positions(&self) -> Value {
        let s = self.app.state::<BotManager>().status();
        let position_bots: Vec<Value> = s.open_positions.iter().map(position_entry).collect();
        json!({ "position_bots": position_bots, "dca_grid_bots": self.dca_grid_bots() })
    }

    fn pnl(&self) -> Value {
        let Ok(d) = dir(&self.app) else { return unavailable("appDataDirUnavailable") };
        let store = self.app.state::<StoreManager>();
        let not_in_build = || json!({ "status": "not_in_this_build" });
        json!({
            "position_bots_paper": to_json(store.stats_for(&d, false)),
            "position_bots_live": if LIVE_TRADING_ENABLED { to_json(store.stats_for(&d, true)) } else { not_in_build() },
            "position_bots_paper_by_bot": to_json(store.stats_by_bot(&d, Some(false))),
            "position_bots_live_by_bot": if LIVE_TRADING_ENABLED { to_json(store.stats_by_bot(&d, Some(true))) } else { not_in_build() },
            "dca_grid_paper": to_json(crate::bot::strategy::commands::strategy_pnl(self.app.clone(), Some(10))),
            "note": "paper and live are separate; never add them. dca_grid_paper leaves out Live DCA and Grid bots; their real fills are on each bot's page."
        })
    }

    fn risk(&self) -> Value {
        self.risk.clone()
    }

    fn before_you_trade(&self) -> Value {
        // `tools::dispatch` cleans and wraps the payload inside this view.
        self.byt.clone()
    }

    fn presets(&self) -> Vec<(String, String)> {
        crate::bot::strategy::presets::all()
            .into_iter()
            // drafts open a new bot, so only offered templates
            .filter(|p| crate::bot::strategy::presets::replaced_by(p.id).is_none())
            .map(|p| {
                let kind = match p.config.params {
                    StrategyParams::Dca(_) => "dca",
                    StrategyParams::Grid(_) => "grid",
                };
                (p.id.to_string(), kind.to_string())
            })
            .collect()
    }

    fn history_stop_rules(&self) -> Vec<(String, String)> {
        // The same list the Presets page reads (its "previous stop rule" label).
        crate::bot::strategy::commands::strategy_presets()
            .unwrap_or_default()
            .into_iter()
            .map(|v| (v.preset.id.to_string(), v.history_stop_rule.to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_and_a_clear_exclude_each_other() {
        let mgr = AssistantManager::new();
        let turn = BusyGuard::take(&mgr).unwrap();
        assert_eq!(BusyGuard::take(&mgr).err().as_deref(), Some("assistantBusy"));
        drop(turn);
        assert!(BusyGuard::take(&mgr).is_ok());
        // Clear takes the same guard before it writes.
        let src = include_str!("commands.rs");
        let clear = &src[src.find("pub fn assistant_clear_conversation(").unwrap()..];
        assert!(clear.find("BusyGuard::take(").unwrap() < clear.find("save_conversation(").unwrap());
    }
}
