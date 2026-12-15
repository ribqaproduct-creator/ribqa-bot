//! Top-level Tauri commands that compose subsystem state (vault, membership,
//! exchange, the ribqa.com server) into the health snapshot. Each subsystem owns its own
//! command module; this file holds only the app-level surface so `lib.rs`
//! stays a thin composition root.

use tauri::{AppHandle, Manager, State};

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::app::health::{
    ExchangeHealth, HealthLevel, HealthSnapshot, MembershipState, ServerHealth, VaultState as HealthVaultState,
};
use crate::exchange::model::{ExchangeInfo, ExchangeStatus};
use crate::exchange::ExchangeManager;
use crate::market::MarketManager;
use crate::membership::model::MembershipHealth;
use crate::membership::MembershipManager;
use crate::vault::model::VaultState;
use crate::vault::VaultManager;

/// Returns a health snapshot: vault, membership, every catalog exchange, the
/// ribqa.com server and the BTC pulse, each read live.
#[tauri::command]
pub async fn get_health_snapshot(
    app: AppHandle,
    vault: State<'_, VaultManager>,
    membership: State<'_, MembershipManager>,
    exchange: State<'_, ExchangeManager>,
    market: State<'_, MarketManager>,
) -> Result<HealthSnapshot, String> {
    let mut snapshot = HealthSnapshot::unknown();

    if let Ok(dir) = app.path().app_data_dir() {
        snapshot.vault = map_vault(vault.status(&dir.join("vault.edge")).state);
    }
    snapshot.membership = map_membership(membership.health_state());

    // Every catalog exchange, live and concurrent.
    snapshot.exchanges = exchange
        .all_status("BTCUSDT")
        .await
        .into_iter()
        .map(|(info, status)| exchange_row(&info, &status))
        .collect();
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

fn server_cache() -> &'static Mutex<Option<(Instant, ServerHealth)>> {
    static CACHE: Mutex<Option<(Instant, ServerHealth)>> = Mutex::new(None);
    &CACHE
}

/// The ribqa.com server's `/health`: reachable and answering 2xx is Ok, any
/// other answer or no answer is Down. No sign-in needed.
async fn server_health(base: &str) -> ServerHealth {
    if let Some((at, h)) = server_cache().lock().expect("server cache").clone() {
        if at.elapsed() < SERVER_PROBE_EVERY {
            return h;
        }
    }
    let started = Instant::now();
    let status = match reqwest::Client::builder().timeout(SERVER_PROBE_TIMEOUT).build() {
        Ok(client) => client.get(format!("{base}/health")).send().await.ok().map(|r| r.status().as_u16()),
        Err(_) => None,
    };
    let h = server_reading(status, started.elapsed().as_millis() as u32);
    *server_cache().lock().expect("server cache") = Some((Instant::now(), h.clone()));
    h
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
