//! Settings → Exchange keys → Venues: "Run testnet check". TESTNET build
//! only; the run itself refuses any venue whose client is not on its test
//! network (`super::run`).

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::report::{self, DryRunReport};
use super::{LiveVenue, SYMBOL};
use crate::bot::strategy_live::StrategyLiveManager;
use crate::exchange::orders::{dry_run_venues, is_dry_run_venue};
use crate::exchange::ExchangeManager;
use crate::vault::VaultManager;

/// One run at a time, app-wide.
static RUNNING: AtomicBool = AtomicBool::new(false);

struct Busy;

impl Busy {
    fn take() -> Option<Self> {
        RUNNING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

fn reports_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_data_dir().map(|d| d.join("venue-dryrun")).map_err(|e| format!("dryRunSaveFailed|{e}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DryRunStatus {
    /// The "Run testnet check" button exists only in the TESTNET build.
    pub available: bool,
    pub running: bool,
    /// The latest report of each dry-run venue that has one.
    pub reports: Vec<DryRunReport>,
}

/// Pure: why a run may not start, or None.
pub fn refusal(testnet_build: bool, venue: &str, busy: bool, symbol_in_use: bool) -> Option<String> {
    if !testnet_build {
        return Some("dryRunTestnetOnly".into());
    }
    if !is_dry_run_venue(venue) {
        return Some(format!("dryRunNoOrderVenue|{venue}"));
    }
    if busy {
        return Some("dryRunBusy".into());
    }
    if symbol_in_use {
        return Some(format!("dryRunSymbolInUse|{SYMBOL}"));
    }
    None
}

#[tauri::command]
pub fn venue_dryrun_status(app: AppHandle) -> Result<DryRunStatus, String> {
    let available = crate::app::endpoints::is_testnet_build();
    let mut reports = Vec::new();
    if available {
        if let Ok(dir) = reports_dir(&app) {
            reports = dry_run_venues().filter_map(|v| report::load_latest(&dir, v)).collect();
        }
    }
    Ok(DryRunStatus { available, running: RUNNING.load(Ordering::SeqCst), reports })
}

#[tauri::command]
pub async fn venue_dryrun_run(
    app: AppHandle,
    vault: State<'_, VaultManager>,
    exchange: State<'_, ExchangeManager>,
    venue: String,
) -> Result<DryRunReport, String> {
    // A live DCA / Grid bot of this app on the same venue and symbol would
    // read the run's position as its own mismatch: refused.
    let in_use = app
        .state::<StrategyLiveManager>()
        .snapshot()
        .values()
        .any(|st| st.enabled && st.venue() == venue && st.symbol.as_deref() == Some(SYMBOL));
    if let Some(why) = refusal(crate::app::endpoints::is_testnet_build(), &venue, RUNNING.load(Ordering::SeqCst), in_use) {
        return Err(why);
    }
    let _busy = Busy::take().ok_or_else(|| "dryRunBusy".to_string())?;
    let cred = vault.credential(&venue).ok_or_else(|| "noVaultedKey".to_string())?;
    let live = LiveVenue { exchange: &exchange, cred: &cred };
    let mut out = super::run(&live, env!("CARGO_PKG_VERSION")).await?;
    let secrets: Vec<&str> = [Some(cred.api_key.as_str()), Some(cred.api_secret.as_str()), cred.passphrase.as_deref()].into_iter().flatten().collect();
    out.redact(&secrets);
    let dir = reports_dir(&app)?;
    report::save(&dir, &out).map_err(|e| format!("dryRunSaveFailed|{e}"))?;
    Ok(out)
}

/// The plain text summary of `venue`'s latest report (the report view's
/// copy button and the release notes take this text).
#[tauri::command]
pub fn venue_dryrun_summary(app: AppHandle, venue: String) -> Result<String, String> {
    let dir = reports_dir(&app)?;
    report::load_latest(&dir, &venue).map(|r| r.summary()).ok_or_else(|| "dryRunNoReport".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_starts_only_in_the_testnet_build_on_an_order_venue() {
        assert_eq!(refusal(false, "okx", false, false).as_deref(), Some("dryRunTestnetOnly"));
        assert_eq!(refusal(true, "binance", false, false).as_deref(), Some("dryRunNoOrderVenue|binance"), "Binance passed with its own harness");
        assert_eq!(refusal(true, "htx", false, false).as_deref(), Some("dryRunNoOrderVenue|htx"), "paper venue");
        assert_eq!(refusal(true, "okx", true, false).as_deref(), Some("dryRunBusy"));
        assert_eq!(refusal(true, "okx", false, true).as_deref(), Some("dryRunSymbolInUse|BTCUSDT"));
        for v in dry_run_venues() {
            assert_eq!(refusal(true, v, false, false), None, "{v}");
        }
    }

    #[test]
    fn one_run_at_a_time() {
        let a = Busy::take().expect("first");
        assert!(Busy::take().is_none());
        drop(a);
        assert!(Busy::take().is_some());
    }
}
