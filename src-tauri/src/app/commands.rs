//! Top-level Tauri commands that compose subsystem state (vault, membership,
//! exchange, the ribqa.com server) into the health snapshot. Each subsystem owns its own
//! command module; this file holds only the app-level surface so `lib.rs`
//! stays a thin composition root.

use tauri::{AppHandle, Manager, State};

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::app::health::{
    ExchangeHealth, HealthLevel, HealthSnapshot, MembershipState, ServerHealth, VaultState as HealthVaultState,
};
use crate::bot::model::{BotConfig, BotKind};
use crate::bot::BotManager;
use crate::exchange::model::{ExchangeInfo, ExchangeStatus};
use crate::exchange::ExchangeManager;
use crate::market::MarketManager;
use crate::membership::model::MembershipHealth;
use crate::membership::MembershipManager;
use crate::vault::model::VaultState;
use crate::vault::VaultManager;

/// Returns a health snapshot: vault, membership, the exchanges in use, the
/// ribqa.com server and the BTC pulse, each read live.
#[tauri::command]
pub async fn get_health_snapshot(
    app: AppHandle,
    vault: State<'_, VaultManager>,
    membership: State<'_, MembershipManager>,
    exchange: State<'_, ExchangeManager>,
    market: State<'_, MarketManager>,
    bots: State<'_, BotManager>,
) -> Result<HealthSnapshot, String> {
    let mut snapshot = HealthSnapshot::unknown();

    if let Ok(dir) = app.path().app_data_dir() {
        snapshot.vault = map_vault(vault.status(&dir.join("vault.edge")).state);
    }
    snapshot.membership = map_membership(membership.health_state());

    let used = used_exchanges(
        &BotKind::ALL.iter().filter_map(|k| bots.config_for(*k)).collect::<Vec<_>>(),
        bots.positions_snapshot().into_iter().map(|p| p.exchange_id),
        vault.keyed_quiet(),
    );
    let read = exchange.statuses(&used, "BTCUSDT").await;
    snapshot.exchanges = {
        let mut doubts = exchange_doubts().lock().expect("exchange doubts");
        read.into_iter()
            .map(|(info, status)| {
                let row = exchange_row(&info, &status);
                settle_exchange(doubts.entry(info.id).or_default(), row, Instant::now())
            })
            .collect()
    };
    snapshot.server = server_health(&membership.base_url()).await;

    // BTC macro pulse (Sentinel). On a feed error the BTC pulse stays empty;
    // nothing is synthesized.
    if let Ok(btc) = market.btc(&membership.base_url()).await {
        snapshot.btc.trend = btc.trend;
        snapshot.btc.strength = btc.trend_strength;
        snapshot.btc.phase = btc.market_phase;
        snapshot.btc.price = btc.price;
        snapshot.btc.change_pct = btc.change_pct;
    }

    Ok(snapshot)
}

/// App/build info surfaced in the UI footer.
#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn map_vault(state: VaultState) -> HealthVaultState {
    match state {
        VaultState::Absent => HealthVaultState::Absent,
        VaultState::Locked => HealthVaultState::Locked,
        VaultState::Unlocked => HealthVaultState::Unlocked,
    }
}

fn map_membership(state: MembershipHealth) -> MembershipState {
    match state {
        MembershipHealth::Active => MembershipState::Active,
        MembershipHealth::Expiring => MembershipState::Expiring,
        MembershipHealth::Inactive => MembershipState::Inactive,
        MembershipHealth::Unknown => MembershipState::Unknown,
    }
}

/// The exchanges the app reads prices from or holds a key for (pure). Binance
/// always: DCA and Grid bots price on it. A catalog venue nobody uses is not
/// asked, so its outage never shows as a fault here (owner's testnet, 25 Dec
/// 2026: a red dot over 17 sources while every bot ran on Binance).
fn used_exchanges(configs: &[BotConfig], open: impl Iterator<Item = String>, keyed: Vec<String>) -> HashSet<String> {
    let configured = configs.iter().filter(|c| !c.kind.is_retired_signal_bot()).map(|c| c.exchange_id.clone());
    std::iter::once("binance".to_string()).chain(configured).chain(open).chain(keyed).collect()
}

/// Per exchange: the last good row, and since when it is in doubt.
type Doubt = (Option<ExchangeHealth>, Option<Instant>);

/// Past the status cache (6 s), so the second failure is a second answer.
const EXCHANGE_DOUBT: Duration = Duration::from_secs(7);

fn exchange_doubts() -> &'static Mutex<HashMap<String, Doubt>> {
    static DOUBTS: OnceLock<Mutex<HashMap<String, Doubt>>> = OnceLock::new();
    DOUBTS.get_or_init(Default::default)
}

/// One lost answer keeps the last good row; a venue still silent after
/// `EXCHANGE_DOUBT` is Down (pure but for `state`).
fn settle_exchange(state: &mut Doubt, row: ExchangeHealth, now: Instant) -> ExchangeHealth {
    if matches!(row.level, HealthLevel::Ok) {
        *state = (Some(row.clone()), None);
        return row;
    }
    let since = *state.1.get_or_insert(now);
    match &state.0 {
        Some(good) if now.duration_since(since) < EXCHANGE_DOUBT => good.clone(),
        _ => row,
    }
}

fn exchange_row(info: &ExchangeInfo, status: &ExchangeStatus) -> ExchangeHealth {
    ExchangeHealth {
        id: info.id.clone(),
        name: info.name.clone(),
        level: if status.healthy {
            HealthLevel::Ok
        } else {
            HealthLevel::Down
        },
        latency_ms: status.latency_ms,
    }
}

/// The snapshot is polled every few seconds; the server is asked at most
/// this often and the last answer reused in between.
const SERVER_PROBE_EVERY: Duration = Duration::from_secs(15);
const SERVER_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

struct ServerProbe {
    at: Instant,
    /// What the screens show.
    shown: ServerHealth,
    /// The last probe failed while `shown` still says Ok.
    doubted: bool,
}

fn server_cache() -> &'static Mutex<Option<ServerProbe>> {
    static CACHE: Mutex<Option<ServerProbe>> = Mutex::new(None);
    &CACHE
}

/// The ribqa.com server's `/health`: reachable and answering 2xx is Ok, any
/// other answer or no answer is Down. One lost answer is asked again at the
/// next poll before the screens say Down. No sign-in needed.
async fn server_health(base: &str) -> ServerHealth {
    if let Some(p) = server_cache().lock().expect("server cache").as_ref() {
        if !p.doubted && p.at.elapsed() < SERVER_PROBE_EVERY {
            return p.shown.clone();
        }
    }
    let started = Instant::now();
    let status = match reqwest::Client::builder().timeout(SERVER_PROBE_TIMEOUT).build() {
        Ok(client) => client.get(format!("{base}/health")).send().await.ok().map(|r| r.status().as_u16()),
        Err(_) => None,
    };
    let read = server_reading(status, started.elapsed().as_millis() as u32);
    let mut cache = server_cache().lock().expect("server cache");
    let (shown, doubted) = settle_reading(cache.as_ref().map(|p| (&p.shown, p.doubted)), read);
    *cache = Some(ServerProbe { at: Instant::now(), shown: shown.clone(), doubted });
    shown
}

/// What the screens show after `read`, and whether it is in doubt (pure): the
/// first failure after an Ok keeps the Ok, the second in a row is Down.
fn settle_reading(before: Option<(&ServerHealth, bool)>, read: ServerHealth) -> (ServerHealth, bool) {
    match before {
        Some((shown, false)) if matches!(shown.level, HealthLevel::Ok) && !matches!(read.level, HealthLevel::Ok) => (shown.clone(), true),
        _ => (read, false),
    }
}

/// The reading for a `/health` HTTP status, or None when the request failed
/// (pure).
fn server_reading(status: Option<u16>, latency_ms: u32) -> ServerHealth {
    match status {
        Some(code) if (200..300).contains(&code) => ServerHealth { level: HealthLevel::Ok, latency_ms: Some(latency_ms) },
        _ => ServerHealth { level: HealthLevel::Down, latency_ms: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exchanges_in_use_are_asked() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        assert_eq!(used_exchanges(&[], std::iter::empty(), vec![]), ids(&["binance"]));
        let retired = BotConfig::new_default(BotKind::Futures, "bitso");
        let tv = BotConfig::new_default(BotKind::Tradingview, "bybit");
        let used = used_exchanges(&[retired, tv], ["gate".to_string()].into_iter(), vec!["okx".into(), "binance".into()]);
        assert_eq!(used, ids(&["binance", "bybit", "gate", "okx"]));
    }

    #[test]
    fn one_lost_exchange_answer_keeps_the_last_good_row() {
        let row = |level| ExchangeHealth { id: "binance".into(), name: "Binance".into(), level, latency_ms: Some(80) };
        let t0 = Instant::now();
        let mut s = Doubt::default();
        assert!(matches!(settle_exchange(&mut s, row(HealthLevel::Down), t0).level, HealthLevel::Down), "never seen Ok");
        assert!(matches!(settle_exchange(&mut s, row(HealthLevel::Ok), t0).level, HealthLevel::Ok));
        assert!(matches!(settle_exchange(&mut s, row(HealthLevel::Down), t0).level, HealthLevel::Ok));
        assert!(matches!(settle_exchange(&mut s, row(HealthLevel::Down), t0 + EXCHANGE_DOUBT).level, HealthLevel::Down));
    }

    #[test]
    fn one_lost_answer_is_asked_again_before_it_reads_down() {
        let ok = || server_reading(Some(200), 85);
        let down = || server_reading(None, 5000);
        let (h, doubted) = settle_reading(Some((&ok(), false)), down());
        assert!(matches!(h.level, HealthLevel::Ok) && doubted);
        let (h, doubted) = settle_reading(Some((&ok(), true)), down());
        assert!(matches!(h.level, HealthLevel::Down) && !doubted);
        let (h, doubted) = settle_reading(Some((&ok(), true)), ok());
        assert!(matches!(h.level, HealthLevel::Ok) && !doubted);
        assert!(matches!(settle_reading(None, down()).0.level, HealthLevel::Down));
    }

    #[test]
    fn the_server_reading_is_ok_only_on_a_2xx_health_answer() {
        let ok = server_reading(Some(200), 85);
        assert!(matches!(ok.level, HealthLevel::Ok));
        assert_eq!(ok.latency_ms, Some(85));
        for bad in [Some(503), Some(404), None] {
            let h = server_reading(bad, 85);
            assert!(matches!(h.level, HealthLevel::Down), "{bad:?}");
            assert_eq!(h.latency_ms, None, "no latency for a failed probe");
        }
    }
}

/// The endpoints and identity this desk uses, so the UI carries no host of
/// its own (rules in `app::endpoints`).
#[tauri::command]
pub fn get_endpoints(app: tauri::AppHandle) -> crate::app::endpoints::Endpoints {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    crate::app::endpoints::endpoints(&dir)
}
