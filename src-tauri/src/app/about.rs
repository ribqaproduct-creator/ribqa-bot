//! Settings, About: what this installation is, and the few places it may send
//! the user outside the app.
//!
//! The webview has no opener permission (capabilities/default.json grants
//! `core:default` only), so it cannot open an arbitrary URL or path. These
//! commands open a fixed list instead: the ribqa.com user guide, account and
//! legal pages (derived from the configured API base, like every other host),
//! the public source and licence, the support address, and this app's own
//! data folder.

use serde::{Deserialize, Serialize};
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    /// "windows", "macos", "linux".
    pub os: String,
    /// "x86_64", "aarch64".
    pub arch: String,
    pub tauri: String,
    /// The WebView runtime's version; None when the platform does not say.
    pub webview: Option<String>,
    /// Compiled with the `live` feature: real orders are possible after the
    /// per-bot opt-in.
    pub live_build: bool,
    /// The bundle identifier: the TESTNET build has its own.
    pub identifier: String,
    /// Where the vault, the database and the bot state live.
    pub data_dir: Option<String>,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        tauri: tauri::VERSION.to_string(),
        webview: tauri::webview_version().ok(),
        live_build: cfg!(feature = "live"),
        identifier: app.config().identifier.clone(),
        data_dir: app.path().app_data_dir().ok().map(|d| d.display().to_string()),
    }
}

/// The places About may open. Anything else is not representable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HelpLink {
    /// The user guide on the ribqa.com site this desk talks to.
    UserGuide,
    /// The account pages on that site: profile and password, billing, API keys.
    WebAccount,
    WebBilling,
    WebApiKeys,
    /// The site's sign-up and password reset pages (the sign-in dialog).
    Register,
    ForgotPassword,
    /// The site's chart page (the Pine bot's "Open on chart"; nothing is sent with it).
    Chart,
    /// The site's Terms of Use, Privacy Policy and its trading risk notice
    /// (a section of the Terms), linked from the terms acceptance screen.
    Terms,
    Privacy,
    RiskNotice,
    Source,
    Releases,
    Licence,
    Support,
    Security,
}

pub const REPO_URL: &str = "https://github.com/ribqaproduct-creator/ribqa-bot";
pub const LICENCE_URL: &str = "https://polyformproject.org/licenses/perimeter/1.0.1";
pub const SUPPORT_EMAIL: &str = "support@ribqa.com";

/// The URL for a link, given the configured API base (https://ribqa.com).
pub fn help_url(link: HelpLink, api_base: &str) -> String {
    match link {
        HelpLink::UserGuide => format!("{}/edge", api_base.trim_end_matches('/')),
        HelpLink::WebAccount => format!("{}/account", api_base.trim_end_matches('/')),
        HelpLink::WebBilling => format!("{}/account/billing", api_base.trim_end_matches('/')),
        HelpLink::WebApiKeys => format!("{}/account/api-keys", api_base.trim_end_matches('/')),
        HelpLink::Register => format!("{}/register", api_base.trim_end_matches('/')),
        HelpLink::ForgotPassword => format!("{}/forgot-password", api_base.trim_end_matches('/')),
        HelpLink::Chart => format!("{}/chart", api_base.trim_end_matches('/')),
        HelpLink::Terms => format!("{}/terms", api_base.trim_end_matches('/')),
        HelpLink::Privacy => format!("{}/privacy", api_base.trim_end_matches('/')),
        HelpLink::RiskNotice => format!("{}/terms#risk", api_base.trim_end_matches('/')),
        HelpLink::Source => REPO_URL.to_string(),
        HelpLink::Releases => format!("{REPO_URL}/releases"),
        HelpLink::Licence => LICENCE_URL.to_string(),
        HelpLink::Support => format!("mailto:{SUPPORT_EMAIL}"),
        HelpLink::Security => format!("mailto:{SUPPORT_EMAIL}?subject=security"),
    }
}

#[tauri::command]
pub fn open_help_link(app: tauri::AppHandle, link: HelpLink) -> Result<(), String> {
    let url = help_url(link, &crate::app::endpoints::api_base());
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Opens the app's data folder in the file manager.
#[tauri::command]
pub fn open_data_dir(app: tauri::AppHandle) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_guide_follows_the_configured_deployment() {
        assert_eq!(help_url(HelpLink::UserGuide, "https://ribqa.com"), "https://ribqa.com/edge");
        assert_eq!(help_url(HelpLink::UserGuide, "https://staging.example.com/"), "https://staging.example.com/edge");
        assert_eq!(help_url(HelpLink::WebAccount, "https://ribqa.com"), "https://ribqa.com/account");
        assert_eq!(help_url(HelpLink::WebBilling, "https://ribqa.com/"), "https://ribqa.com/account/billing");
        assert_eq!(help_url(HelpLink::WebApiKeys, "https://ribqa.com"), "https://ribqa.com/account/api-keys");
        assert_eq!(help_url(HelpLink::Register, "https://ribqa.com/"), "https://ribqa.com/register");
        assert_eq!(help_url(HelpLink::ForgotPassword, "https://ribqa.com"), "https://ribqa.com/forgot-password");
        assert_eq!(help_url(HelpLink::Chart, "https://ribqa.com/"), "https://ribqa.com/chart");
        assert_eq!(help_url(HelpLink::Terms, "https://ribqa.com"), "https://ribqa.com/terms");
        assert_eq!(help_url(HelpLink::Privacy, "https://ribqa.com/"), "https://ribqa.com/privacy");
        assert_eq!(help_url(HelpLink::RiskNotice, "https://ribqa.com"), "https://ribqa.com/terms#risk");
    }

    #[test]
    fn fixed_links_are_the_public_ones() {
        assert_eq!(help_url(HelpLink::Source, "x"), "https://github.com/ribqaproduct-creator/ribqa-bot");
        assert_eq!(help_url(HelpLink::Releases, "x"), "https://github.com/ribqaproduct-creator/ribqa-bot/releases");
        assert_eq!(help_url(HelpLink::Support, "x"), "mailto:support@ribqa.com");
        assert_eq!(help_url(HelpLink::Security, "x"), "mailto:support@ribqa.com?subject=security");
    }

    #[test]
    fn an_unknown_link_does_not_deserialize() {
        assert!(serde_json::from_str::<HelpLink>("\"userGuide\"").is_ok());
        assert!(serde_json::from_str::<HelpLink>("\"https://evil.example\"").is_err());
    }
}
