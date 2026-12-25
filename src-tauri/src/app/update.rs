//! Signed self-update (desktop): check the feed pinned in tauri.conf.json and,
//! on the user's word, download, verify and install the new version.
//!
//! These two commands are the only path to the updater plugin; the webview
//! gets no updater permission of its own. The plugin verifies every download
//! against the public key in tauri.conf.json before installing it.

use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// What the feed offers, if anything newer than the running build.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current: String,
    pub available: Option<AvailableUpdate>,
    /// This build does not update itself (the TESTNET identity): the feed is
    /// never read and nothing is offered.
    pub off: bool,
}

/// The public feed ships the normal build under the normal identity.
/// Offered to the TESTNET build, its installer would replace the normal app
/// and close the testnet one, so that build never reads the feed.
pub fn updates_off(identifier: &str) -> bool {
    identifier.ends_with(".testnet")
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: Option<String>,
    /// Publication date from the feed, UNIX ms.
    pub date_ms: Option<i64>,
}

/// Download progress for the install, `app:update-progress`.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// The word the UI sends with an install; a stray IPC call cannot restart
/// the desk into a new version on its own.
pub const UPDATE_CONFIRMATION: &str = "UPDATE";

/// A real entry stayed between its order and its booking past the wait:
/// the install did not run; trying again in a moment works.
pub const UPDATE_ENTRY_IN_FLIGHT: &str = "updateEntryInFlight";

/// The feed is a few KB: no answer within this is no answer.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// A download that brings no byte for this long has stopped. There is no
/// limit on the whole download: a slow line may take as long as it needs.
const STALL_LIMIT: Duration = Duration::from_secs(60);
pub const UPDATE_STALLED: &str = "updateDownloadStalled";

/// Runs `work` until it ends, or returns None once `last` (the time of the
/// last byte) is `limit` old. `work` is dropped then, which closes its
/// connection.
async fn until_stalled<T>(work: impl Future<Output = T>, last: &Mutex<tokio::time::Instant>, limit: Duration) -> Option<T> {
    tokio::pin!(work);
    loop {
        let deadline = *last.lock().expect("download clock") + limit;
        match tokio::time::timeout_at(deadline, &mut work).await {
            Ok(out) => return Some(out),
            Err(_) if *last.lock().expect("download clock") + limit <= tokio::time::Instant::now() => return None,
            // Bytes came in the meantime: the deadline moved.
            Err(_) => {}
        }
    }
}

#[tauri::command]
pub async fn app_check_update(app: AppHandle) -> Result<UpdateCheck, String> {
    if updates_off(&app.config().identifier) {
        return Ok(UpdateCheck { current: app.package_info().version.to_string(), available: None, off: true });
    }
    check(&app).await
}

/// Why an install may not run (pure): the typed word, and the TESTNET
/// identity, which never installs the public feed's build.
///
/// No real-money check: since 0.3.19 the feed ships the one build every
/// install runs (`LIVE_TRADING_ENABLED` is always on, lib.rs), so an update
/// can no longer put a paper build over a Live install. Installing restarts
/// the app like any restart: Live bots come back stopped until their typed
/// LIVE, real positions stay under their exchange stops and are managed
/// again on the next start.
pub fn install_refusal(identifier: &str, confirmation: &str) -> Option<String> {
    if confirmation.trim() != UPDATE_CONFIRMATION {
        return Some(format!("updateConfirmRequired|{UPDATE_CONFIRMATION}"));
    }
    if updates_off(identifier) {
        return Some("updateOffTestnet".to_string());
    }
    None
}

#[tauri::command]
pub async fn app_install_update(app: AppHandle, confirmation: String) -> Result<(), String> {
    if let Some(refusal) = install_refusal(&app.config().identifier, &confirmation) {
        return Err(refusal);
    }
    install(&app).await
}

#[cfg(desktop)]
async fn check(app: &AppHandle) -> Result<UpdateCheck, String> {
    use tauri_plugin_updater::UpdaterExt;
    let current = app.package_info().version.to_string();
    let updater = app.updater_builder().timeout(CHECK_TIMEOUT).build().map_err(|e| format!("updateCheckFailed|{e}"))?;
    let found = updater.check().await.map_err(|e| format!("updateCheckFailed|{e}"))?;
    Ok(UpdateCheck {
        current,
        off: false,
        available: found.map(|u| AvailableUpdate {
            version: u.version.clone(),
            notes: u.body.clone(),
            date_ms: u.date.map(|d| d.unix_timestamp() * 1000),
        }),
    })
}

#[cfg(desktop)]
async fn install(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater_builder().timeout(CHECK_TIMEOUT).build().map_err(|e| format!("updateCheckFailed|{e}"))?;
    let Some(update) = updater.check().await.map_err(|e| format!("updateCheckFailed|{e}"))? else {
        return Err("updateNone".to_string());
    };
    let mut downloaded: u64 = 0;
    let progress = app.clone();
    // Downloaded (and verified) first; installed only once no real entry is
    // between its market order and its booking (audit H2): new entries stop
    // and the install waits for those in flight, at most `CLOSE_WAIT`.
    let last = Mutex::new(tokio::time::Instant::now());
    let download = update.download(
        |chunk, total| {
            downloaded += chunk as u64;
            *last.lock().expect("download clock") = tokio::time::Instant::now();
            let _ = progress.emit("app:update-progress", UpdateProgress { downloaded, total });
        },
        || {},
    );
    let bytes = until_stalled(download, &last, STALL_LIMIT)
        .await
        .ok_or_else(|| UPDATE_STALLED.to_string())?
        .map_err(|e| format!("updateInstallFailed|{e}"))?;
    if !crate::bot::engine::inflight::wait_idle(crate::bot::engine::inflight::CLOSE_WAIT).await {
        crate::bot::engine::inflight::reopen();
        return Err(UPDATE_ENTRY_IN_FLIGHT.to_string());
    }
    // Just before the install: a copy of the database, the settings file and
    // the vault (app/backup.rs). No backup, no install. Not earlier: only the
    // newest few are kept, so a download that kept failing used to push the
    // good ones out.
    let from = app.package_info().version.to_string();
    if let Err(e) = crate::app::backup::take_now(app, crate::app::backup::Reason::Update { from, to: update.version.clone() }) {
        crate::bot::engine::inflight::reopen();
        return Err(format!("updateBackupFailed|{e}"));
    }
    if let Err(e) = update.install(bytes) {
        crate::bot::engine::inflight::reopen();
        return Err(format!("updateInstallFailed|{e}"));
    }
    // Reached on macOS (and Linux): there the plugin swaps the .app bundle
    // in place and the app restarts into it. On Windows this line is never
    // reached: `install` starts the NSIS installer and exits
    // the process itself (std::process::exit), and the installer starts the
    // new version. (`install` here; `download_and_install` is the two in one.)
    app.restart();
}

#[cfg(not(desktop))]
async fn check(app: &AppHandle) -> Result<UpdateCheck, String> {
    Ok(UpdateCheck { current: app.package_info().version.to_string(), available: None, off: false })
}

#[cfg(not(desktop))]
async fn install(_app: &AppHandle) -> Result<(), String> {
    Err("updateNone".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_testnet_identity_skips_the_public_feed() {
        assert!(updates_off("com.sentinelaleph.edge.testnet"));
        assert!(!updates_off("com.sentinelaleph.edge"));
    }

    #[test]
    fn the_backup_is_taken_after_the_verified_download_and_before_the_install() {
        let src = include_str!("update.rs");
        let body = &src[src.find("async fn install(app: &AppHandle)").unwrap()..src.find("app.restart();").unwrap()];
        let at = |s: &str| body.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(at("update.download(") < at("wait_idle("));
        assert!(at("wait_idle(") < at("backup::take_now("));
        assert!(at("backup::take_now(") < at("update.install(bytes)"));
    }

    #[test]
    fn a_download_ends_only_when_no_byte_comes_for_the_limit() {
        use tokio::time::{sleep, Instant};
        let limit = Duration::from_millis(300);
        tauri::async_runtime::block_on(async {
            // Slow, but alive: longer than the limit in all.
            let last = Mutex::new(Instant::now());
            let slow = async {
                for _ in 0..8 {
                    sleep(Duration::from_millis(60)).await;
                    *last.lock().unwrap() = Instant::now();
                }
                7
            };
            assert_eq!(until_stalled(slow, &last, limit).await, Some(7));
            let last = Mutex::new(Instant::now());
            assert_eq!(until_stalled(std::future::pending::<u8>(), &last, limit).await, None);
        });
    }
}
