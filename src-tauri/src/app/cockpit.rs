//! Cockpit checks: on-demand connectivity + health probes behind the UI's two
//! "cockpit" buttons: one for the connected exchange, one for the ribqa.com
//! server. Unlike the passive health strip, these actively hit the endpoints
//! and report the concrete result.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;

use crate::exchange::ExchangeManager;
use crate::membership::MembershipManager;

const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// One cockpit probe result. `detail` is a stable code (`code|detail`) the UI
/// localizes under `errors.*`, never prose.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub ok: bool,
    pub latency_ms: Option<u32>,
    pub detail: String,
}

/// Probes the connected exchange's public market endpoint (reachability +
/// latency) via the shared exchange status path.
#[tauri::command]
pub async fn cockpit_exchange(
    exchange: State<'_, ExchangeManager>,
    exchange_id: String,
) -> Result<PingResult, String> {
    let status = exchange.status(&exchange_id, "BTCUSDT").await;
    Ok(PingResult {
        ok: status.healthy,
        latency_ms: status.latency_ms,
        detail: if status.healthy {
            "cockpitReachable".into()
        } else {
            "cockpitUnreachable".into()
        },
    })
}

/// Probes the ribqa.com server: reachable (`/health`) → signed in → the
/// account read (`/api/v1/billing/status`, the call that opens the desk).
/// It no longer asks for a signal-stream ticket: the signals were retired in
/// 0.3.24, and a ticket refusal would have reported a working server as
/// broken.
#[tauri::command]
pub async fn cockpit_server(
    membership: State<'_, MembershipManager>,
) -> Result<PingResult, String> {
    let base = membership.base_url();
    let token = membership.access_token();
    let client = reqwest::Client::builder()
        .timeout(PROBE_TIMEOUT)
        .build()
        .map_err(|_| "probeClientUnavailable".to_string())?;
    let started = Instant::now();

    // 1. Reachability.
    let health_ok = client
        .get(format!("{base}/health"))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);
    if !health_ok {
        return Ok(PingResult {
            ok: false,
            latency_ms: None,
            // Names the host it actually tried, not a constant. A user who
            // pointed the desk somewhere else deserves to see WHERE it failed.
            detail: format!("cockpitHostUnreachable|{}", crate::app::endpoints::api_base()),
        });
    }

    // 2. Signed in? Without an account the server's own answer is the
    // result: paper needs nothing more.
    let Some(token) = token else {
        return Ok(PingResult {
            ok: true,
            latency_ms: Some(started.elapsed().as_millis() as u32),
            detail: "cockpitNotSignedIn".into(),
        });
    };

    // 3. The account read the desk itself depends on.
    let account = client
        .get(format!("{base}/api/v1/billing/status"))
        .bearer_auth(&token)
        .send()
        .await;
    let latency = Some(started.elapsed().as_millis() as u32);
    Ok(account_result(account.map(|r| r.status().as_u16()).ok(), latency))
}

/// The verdict of the account read (pure): its HTTP status, or None when the
/// request itself failed.
fn account_result(status: Option<u16>, latency_ms: Option<u32>) -> PingResult {
    match status {
        Some(code) if (200..300).contains(&code) => PingResult {
            ok: true,
            latency_ms,
            detail: "cockpitSignedIn".into(),
        },
        Some(code) => PingResult {
            ok: false,
            latency_ms,
            detail: format!("cockpitAccountFailed|{code}"),
        },
        None => PingResult {
            ok: false,
            latency_ms,
            detail: "cockpitAccountNetwork".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_read_decides_the_server_pill() {
        let ok = account_result(Some(200), Some(40));
        assert!(ok.ok);
        assert_eq!(ok.detail, "cockpitSignedIn");
        let refused = account_result(Some(401), Some(40));
        assert!(!refused.ok);
        assert_eq!(refused.detail, "cockpitAccountFailed|401");
        let net = account_result(None, Some(40));
        assert!(!net.ok);
        assert_eq!(net.detail, "cockpitAccountNetwork");
    }

    #[test]
    fn the_probe_never_asks_for_a_stream_ticket() {
        let src = include_str!("cockpit.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        assert!(!code.contains(&["stream", "/ticket"].concat()));
        assert!(code.contains("/api/v1/billing/status"));
    }
}
