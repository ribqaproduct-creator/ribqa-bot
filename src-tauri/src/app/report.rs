//! "Report a problem" (`send_report`): posts what the user wrote, and the
//! details they chose to include, to ribqa.com, which mails it to support.
//! Runs only on the user's click on Send, with the text the dialog showed.

use std::time::Duration;

use serde::Serialize;

use crate::assistant::redact::mask_secrets;

const PATH: &str = "/api/v1/app/reports";
/// The limits of the server (internal/handlers/app_reports.go).
const MIN_CHARS: usize = 10;
const MAX_CHARS: usize = 4000;
/// A run of letters and digits this long is an API key or secret.
const KEY_RUN: usize = 32;

fn url_on(base: &str) -> String {
    format!("{}{PATH}", base.trim_end_matches('/'))
}

#[derive(Debug, Serialize)]
struct Report<'a> {
    message: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    reply_to: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    details: &'a str,
}

/// A key-length run, or anything the Assistant would mask: UUID-style keys,
/// dashed tokens, the value next to "passphrase" or "secret".
fn has_key(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|run| run.len() >= KEY_RUN) || mask_secrets(text) != text
}

fn check(r: &Report) -> Result<(), String> {
    let n = r.message.chars().count();
    if !(MIN_CHARS..=MAX_CHARS).contains(&n) || r.details.chars().count() > MAX_CHARS {
        return Err("reportLength".into());
    }
    if has_key(r.message) || has_key(r.details) {
        return Err("reportHasKey".into());
    }
    Ok(())
}

fn outcome(status: u16) -> Result<(), String> {
    match status {
        200..=299 => Ok(()),
        400 => Err("reportRefused".into()),
        429 => Err("reportTooMany".into()),
        _ => Err("reportFailed".into()),
    }
}

#[tauri::command]
pub async fn send_report(message: String, reply_to: String, details: String) -> Result<(), String> {
    let report = Report { message: message.trim(), reply_to: reply_to.trim(), details: details.trim() };
    check(&report)?;
    let failed = |_| "reportFailed".to_string();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).build().map_err(failed)?;
    let resp = client.post(url_on(&super::endpoints::api_base())).json(&report).send().await.map_err(failed)?;
    outcome(resp.status().as_u16())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report<'a>(message: &'a str, details: &'a str) -> Report<'a> {
        Report { message, reply_to: "", details }
    }

    #[test]
    fn goes_to_the_configured_site() {
        assert_eq!(url_on("https://ribqa.com/"), "https://ribqa.com/api/v1/app/reports");
    }

    #[test]
    fn a_key_never_leaves_the_app() {
        let key = "aB3".repeat(21);
        assert_eq!(check(&report(&format!("it refuses {key}"), "")).unwrap_err(), "reportHasKey");
        assert_eq!(check(&report("it refuses my key", &key)).unwrap_err(), "reportHasKey");
        assert!(check(&report("The Summary card stays empty", "ribqa bot 0.4.3")).is_ok());
    }

    // Fake values. The length of a run alone let all of these through.
    #[test]
    fn a_uuid_key_a_dashed_token_or_a_passphrase_never_leaves_the_app() {
        for text in [
            "bitget says no to 0f1e2d3c-4b5a-6978-0f1e-2d3c4b5a6978",
            "I typed the passphrase: Fake!Pass99 and it failed",
            "my passphrase is purplehorsewagon",
            "secret=abcd1234 is what I entered",
            "token aB3x-Y9kQ-7mZ2-aB3x-Y9kQ-7mZ2-aB3x-Y9kQ",
            "şifre: Deneme123 kabul edilmedi",
        ] {
            assert_eq!(check(&report(text, "")).unwrap_err(), "reportHasKey", "{text}");
            assert_eq!(check(&report("it refuses my key", text)).unwrap_err(), "reportHasKey", "{text}");
        }
    }

    #[test]
    fn ordinary_problem_reports_pass() {
        let details = "ribqa bot 0.4.3\nBuild: Release\nSystem: Windows x64\nWebView2: 143.0.3650.96\nribqa.com API: https://ribqa.com\n\
            Relay: wss://ribqa.com/api/v1/relay\nBinance orders: https://fapi.binance.com (production)\nLanguage: pt-BR";
        for text in [
            "My DCA bot \"BTC long classic\" stopped on 24 Dec 2026 at 14:05 and shows binanceRefused|-2019: Margin is insufficient.",
            "ETHUSDT entry 3,412.55, stop 3,240.10, closed at 3,239.98. The app shows -5.04%.",
            "The exchange rejected the key for this request. (key \"main\" · -2015: Invalid API-key, IP, or permissions for action.)",
            "I added my API key and the page says the key is rejected. My password is correct.",
            "Vault password dialog: wrong password error although the password did not change",
            "See https://ribqa.com/guides/how-to-set-a-grid-bot-without-a-stop-loss-order and https://ribqa.com/downloads/aleph-edge/latest.json",
            "Grid 1000PEPEUSDT 0.01234 to 0.01456, 40 levels, order id 123456789012345678 not filled, HTTP 429",
            "Şifre ekranı açılmıyor, API anahtarı ekledim ama bot başlamadı (liveNeedsTradeKey)",
            "Le bot s'arrête; Der API-Key funktioniert nicht; no puedo guardar la passphrase de OKX",
        ] {
            assert_eq!(check(&report(text, details)), Ok(()), "{text}");
        }
    }

    #[test]
    fn length_is_counted_in_characters() {
        assert_eq!(check(&report("kısa", "")).unwrap_err(), "reportLength");
        assert!(check(&report(&"ş ".repeat(2000), "")).is_ok());
        assert_eq!(check(&report(&"ş ".repeat(2001), "")).unwrap_err(), "reportLength");
    }

    #[test]
    fn empty_fields_are_not_sent() {
        assert_eq!(serde_json::to_string(&report("hello there", "")).unwrap(), r#"{"message":"hello there"}"#);
    }

    #[test]
    fn only_an_accepted_report_counts_as_sent() {
        assert!(outcome(202).is_ok());
        assert_eq!(outcome(429).unwrap_err(), "reportTooMany");
        assert_eq!(outcome(400).unwrap_err(), "reportRefused");
        for s in [302, 404, 502, 503] {
            assert_eq!(outcome(s).unwrap_err(), "reportFailed");
        }
    }
}
