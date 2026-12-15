//! The terms acceptance shown once per app version: the user confirms the
//! website's Terms, Privacy Policy and risk notice (opened through
//! `open_help_link`), and the version they accepted is stored in the local
//! database (`meta.terms_accepted`). A new version asks again.
//!
//! It never blocks managing money: the screen leaves the header's
//! "Stop all live" and the Positions page reachable (AppShell), and nothing
//! in the engine reads this flag.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::store::StoreManager;

const META_KEY: &str = "terms_accepted";

/// What was accepted, as stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acceptance {
    pub version: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermsStatus {
    /// The running app's version accepted.
    pub accepted: bool,
    /// The version accepted last, if any (an update shows the screen again).
    pub accepted_version: Option<String>,
}

/// The status for the stored body and the running version (pure). A body
/// that does not parse counts as not accepted: the screen shows again.
pub fn status_of(body: Option<&str>, version: &str) -> TermsStatus {
    let prev = body.and_then(|b| serde_json::from_str::<Acceptance>(b).ok());
    TermsStatus {
        accepted: prev.as_ref().is_some_and(|a| a.version == version),
        accepted_version: prev.map(|a| a.version),
    }
}

fn version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub fn terms_status(app: AppHandle) -> Result<TermsStatus, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let body = app.state::<StoreManager>().get_meta(&dir, META_KEY)?;
    Ok(status_of(body.as_deref(), &version(&app)))
}

/// Records the acceptance for the running version.
#[tauri::command]
pub fn terms_accept(app: AppHandle) -> Result<TermsStatus, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let v = version(&app);
    let body = serde_json::to_string(&Acceptance { version: v.clone(), at_ms: crate::bot::engine::now_ms() })
        .map_err(|e| e.to_string())?;
    app.state::<StoreManager>().set_meta(&dir, META_KEY, &body)?;
    Ok(status_of(Some(&body), &v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_shows_until_this_version_is_accepted() {
        let never = status_of(None, "0.3.24");
        assert!(!never.accepted);
        assert_eq!(never.accepted_version, None);

        let body = r#"{"version":"0.3.24","atMs":1795500000000}"#;
        let now = status_of(Some(body), "0.3.24");
        assert!(now.accepted);

        let updated = status_of(Some(body), "0.3.25");
        assert!(!updated.accepted, "a new version asks again");
        assert_eq!(updated.accepted_version.as_deref(), Some("0.3.24"));

        assert!(!status_of(Some("not json"), "0.3.24").accepted, "unreadable counts as not accepted");
    }
}
