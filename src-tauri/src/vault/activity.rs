//! A local, value-free record of what was done to the vault's keys: when,
//! which action, which exchange and key label. Never a key, secret,
//! passphrase or password. Kept in the app's own database (meta table), not
//! in the vault file, so a vault reset is recorded too. Capped at `CAP`
//! entries, newest first. Shown in Settings → Exchange keys.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const META: &str = "vault_activity_log";
/// Entries kept; the oldest go first.
pub const CAP: usize = 200;

/// What was done. The UI words each one (`vault.activity.action.*`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VaultAction {
    Add,
    Replace,
    Rename,
    Remove,
    Recheck,
    Reveal,
    RevealRefused,
    PasswordChange,
    Reset,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VaultEvent {
    /// UNIX ms.
    pub at: u64,
    pub action: VaultAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A rename's former label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// Pure: `e` in front, at most `CAP` kept.
pub fn pushed(mut list: Vec<VaultEvent>, e: VaultEvent) -> Vec<VaultEvent> {
    list.insert(0, e);
    list.truncate(CAP);
    list
}

/// Pure: the stored log; an unreadable one reads as empty (it is a record,
/// not a control: nothing depends on it).
pub fn parse(raw: Option<&str>) -> Vec<VaultEvent> {
    raw.and_then(|r| serde_json::from_str(r).ok()).unwrap_or_default()
}

fn read(app: &AppHandle) -> Vec<VaultEvent> {
    let Ok(dir) = app.path().app_data_dir() else { return Vec::new() };
    let raw = app.state::<crate::store::StoreManager>().get_meta(&dir, META).ok().flatten();
    parse(raw.as_deref())
}

/// Appends one entry. Best effort: a failed write never fails the action.
pub fn record(app: &AppHandle, action: VaultAction, exchange: Option<&str>, label: Option<&str>, from: Option<&str>) {
    let Ok(dir) = app.path().app_data_dir() else { return };
    let e = VaultEvent {
        at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
        action,
        exchange: exchange.map(str::to_string),
        label: label.map(str::to_string),
        from: from.map(str::to_string),
    };
    let list = pushed(read(app), e);
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = app.state::<crate::store::StoreManager>().set_meta(&dir, META, &json);
    }
}

/// The log, newest first.
#[tauri::command]
pub fn vault_activity(app: AppHandle) -> Vec<VaultEvent> {
    read(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(at: u64) -> VaultEvent {
        VaultEvent { at, action: VaultAction::Reveal, exchange: Some("binance".into()), label: Some("main".into()), from: None }
    }

    #[test]
    fn newest_first_and_capped() {
        let mut list = Vec::new();
        for at in 0..(CAP as u64 + 5) {
            list = pushed(list, ev(at));
        }
        assert_eq!(list.len(), CAP);
        assert_eq!(list[0].at, CAP as u64 + 4);
        assert_eq!(list[CAP - 1].at, 5);
    }

    #[test]
    fn an_entry_holds_names_only() {
        let j = serde_json::to_string(&ev(1)).unwrap();
        assert_eq!(j, r#"{"at":1,"action":"reveal","exchange":"binance","label":"main"}"#);
        let fields: serde_json::Value = serde_json::from_str(&j).unwrap();
        let keys: Vec<&String> = fields.as_object().unwrap().keys().collect();
        for k in keys {
            assert!(["at", "action", "exchange", "label", "from"].contains(&k.as_str()), "{k}");
        }
        assert_eq!(parse(Some(&format!("[{j}]"))), vec![ev(1)]);
        assert_eq!(parse(Some("garbage")), vec![]);
        assert_eq!(parse(None), vec![]);
    }
}
