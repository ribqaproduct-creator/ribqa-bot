//! The one Hyperliquid transport: `POST /info` (unsigned reads) and
//! `POST /exchange` (signed actions). Everything the Hyperliquid order path
//! sends goes through here, so the host, the nonce, the holds and the error
//! vocabulary live in one place. The wire is OKX's (`okx::http::Wire`):
//! reqwest in the app, a scripted fake with virtual time in the tests.
//!
//! What it owns (docs read 15 Dec 2026,
//! https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api):
//! - **Host.** One base per transport: `api.hyperliquid.xyz` (mainnet) or
//!   `api.hyperliquid-testnet.xyz` (testnet). The signature's source byte
//!   follows the host ("a" mainnet, "b" testnet), so a testnet signature is
//!   worthless on mainnet and the other way round.
//! - **Nonce.** Per signer, the exchange keeps the 100 highest nonces; a new
//!   one must be above the smallest of them, never reused, and within
//!   (now - 2 days, now + 1 day). Ours is the local time in ms, raised to
//!   last + 1 when two actions share a millisecond, and never allowed to run
//!   more than `NONCE_AHEAD_MAX_MS` ahead of the clock (the call waits). An
//!   app restart takes longer than that, so the first nonce after a restart
//!   is above every nonce of the previous run: restart-safe with nothing
//!   stored.
//! - **expiresAfter.** Orders carry it (ms): an action the exchange reads
//!   after that time is rejected, so a lost reply can be judged once it has
//!   passed (M8).
//! - **Holds.** HTTP 429 or "Too many cumulative requests" holds this
//!   transport; protective calls (stop placed, moved, cancelled or read,
//!   reduce-only closes) still go out. Same rule as Binance and OKX.
//! - **Unknown outcomes.** Never connected = `NetworkUnavailable`. Anything
//!   after the request left (timeout, reset, HTTP 5xx, an unreadable answer)
//!   = `Unknown`: it may have executed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::exchange::model::BinanceKeyCheckError as E;
use crate::exchange::providers::binance_http::{hold_refuses, retry_after_ms, RequestClass};
use crate::exchange::venue::okx::http::{Wire, WireFail, WireMethod, WireRequest};

use super::sign::{sign_l1_action, Mp};

/// How far ahead an order's `expiresAfter` is set.
pub const EXP_WINDOW_MS: u64 = 5_000;
/// How far the nonce may run ahead of the local clock before a call waits.
pub const NONCE_AHEAD_MAX_MS: u64 = 1_000;
/// Hold after a rate limit without Retry-After.
const RATE_LIMIT_HOLD_MS: u64 = 10_000;

pub const MAINNET_BASE: &str = "https://api.hyperliquid.xyz";
pub const TESTNET_BASE: &str = "https://api.hyperliquid-testnet.xyz";

/// The doc's answer for a cancel of an order that is not resting (the
/// fakes send it; `err_of` matches it case-insensitively).
#[cfg(test)]
pub const GONE_MSG: &str = "Order was never placed, already canceled, or filled.";

/// What one reply means (pure, `read_reply`).
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Data(Value),
    Fail(E),
    /// 429 / too many requests: hold everything but protective calls.
    Hold,
}

/// A Hyperliquid error text on the engine's vocabulary (pure). The texts
/// are the docs' and ccxt 4.5.85's (`exceptions.broad`); anything else is
/// a plain refusal with the text kept.
pub fn err_of(msg: &str) -> E {
    let m = msg.to_ascii_lowercase();
    let rej = |code: i64| E::Rejected { code, msg: msg.to_string() };
    if m.contains("never placed, already canceled, or filled") || m.contains("unknown oid") {
        // The engine's "no such order".
        rej(-2013)
    } else if m.contains("user or api wallet") && m.contains("does not exist") {
        E::InvalidCredentials { code: 0, msg: msg.to_string() }
    } else if m.contains("minimum value of") {
        // Binance's -4164: below the minimum order value.
        rej(-4164)
    } else if m.contains("insufficient margin") {
        rej(-2019)
    } else if m.contains("reduce only order would increase position") {
        rej(-2022)
    } else if m.contains("invalid tp/sl price") {
        // Would fire at once (Binance's -2021).
        rej(-2021)
    } else {
        rej(0)
    }
}

fn rate_limited(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    m.contains("too many cumulative requests") || m.contains("rate limit")
}

/// Reads an `/exchange` reply (pure). `{"status":"ok","response":…}` is the
/// response; `{"status":"err","response":"<text>"}` is refused before
/// anything was done. Per-order errors are inside the response
/// (`first_status`).
pub fn read_reply(status: u16, body: &str) -> Verdict {
    if status == 429 {
        return Verdict::Hold;
    }
    if status >= 500 {
        return Verdict::Fail(E::Unknown);
    }
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        // A 200 we cannot read may have executed.
        return Verdict::Fail(if status == 200 { E::Unknown } else { E::Rejected { code: 0, msg: format!("HTTP {status}") } });
    };
    match v.get("status").and_then(Value::as_str) {
        Some("ok") => Verdict::Data(v.get("response").cloned().unwrap_or(Value::Null)),
        Some("err") => {
            let msg = v.get("response").map(|r| r.as_str().map_or_else(|| r.to_string(), str::to_string)).unwrap_or_default();
            if rate_limited(&msg) {
                Verdict::Hold
            } else {
                Verdict::Fail(err_of(&msg))
            }
        }
        _ if status == 200 => Verdict::Fail(E::Unknown),
        _ => Verdict::Fail(E::Rejected { code: 0, msg: format!("HTTP {status}") }),
    }
}

/// The first per-order status of an order / cancel / modify response:
/// `{"resting":…}`, `{"filled":…}`, `"success"`, or `{"error": text}`.
pub fn first_status(resp: &Value) -> Result<Value, E> {
    let st = resp.pointer("/data/statuses/0").cloned();
    match st {
        Some(s) => match s.get("error").and_then(Value::as_str) {
            Some(msg) => Err(err_of(msg)),
            None => Ok(s),
        },
        // `{"type":"default"}` (updateLeverage, modify): accepted.
        None => Ok(resp.clone()),
    }
}

#[derive(Default)]
struct State {
    hold_until: u64,
}

pub struct Transport<W: Wire> {
    pub wire: W,
    pub base: String,
    /// The signature's network ("a" mainnet / "b" testnet), from the base.
    pub mainnet: bool,
    st: Mutex<State>,
    last_nonce: AtomicU64,
}

/// Whether `base` is Hyperliquid's mainnet: anything but the testnet host
/// signs as mainnet. The dry run refuses any base but the testnet host
/// (`ccxt::testnet_endpoint_check`).
pub fn is_mainnet(base: &str) -> bool {
    !base.to_ascii_lowercase().contains("hyperliquid-testnet.xyz")
}

impl<W: Wire> Transport<W> {
    pub fn new(wire: W, base: &str) -> Self {
        let base = base.trim_end_matches('/').to_string();
        Self { wire, mainnet: is_mainnet(&base), base, st: Mutex::new(State::default()), last_nonce: AtomicU64::new(0) }
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn now(&self) -> u64 {
        self.wire.local_ms()
    }

    /// The next nonce: max(now, last + 1); waits while that would be more
    /// than `NONCE_AHEAD_MAX_MS` ahead of the clock.
    pub async fn next_nonce(&self) -> u64 {
        loop {
            let now = self.wire.local_ms();
            let cur = self.last_nonce.load(Ordering::SeqCst);
            let next = now.max(cur + 1);
            if next > now + NONCE_AHEAD_MAX_MS {
                self.wire.sleep(next - now - NONCE_AHEAD_MAX_MS).await;
                continue;
            }
            if self.last_nonce.compare_exchange(cur, next, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                return next;
            }
        }
    }

    pub fn expires_after(&self) -> u64 {
        self.wire.local_ms() + EXP_WINDOW_MS
    }

    fn request(&self, path: &str, body: String) -> WireRequest {
        WireRequest {
            method: WireMethod::Post,
            url: format!("{}{path}", self.base),
            headers: vec![("Content-Type", "application/json".to_string())],
            body,
        }
    }

    fn refused(&self, class: RequestClass) -> bool {
        hold_refuses(class, self.wire.local_ms(), self.st().hold_until, 0, 0)
    }

    fn hold(&self, retry: Option<&str>) {
        let until = self.wire.local_ms() + retry_after_ms(retry).unwrap_or(RATE_LIMIT_HOLD_MS);
        let mut st = self.st();
        st.hold_until = st.hold_until.max(until);
    }

    /// One `/info` read. `class` decides whether a hold refuses it (a stop
    /// read is protective).
    pub async fn info(&self, body: &Value, class: RequestClass) -> Result<Value, E> {
        if self.refused(class) {
            return Err(E::RateLimited);
        }
        let reply = match self.wire.send(self.request("/info", body.to_string())).await {
            Ok(r) => r,
            Err(WireFail::Connect) => return Err(E::NetworkUnavailable),
            Err(WireFail::AfterSend) => return Err(E::Unknown),
        };
        if reply.status == 429 {
            self.hold(reply.retry_after.as_deref());
            return Err(E::RateLimited);
        }
        if reply.status >= 500 {
            return Err(E::Unknown);
        }
        if reply.status != 200 {
            return Err(E::Rejected { code: 0, msg: format!("HTTP {}: {}", reply.status, reply.body.chars().take(200).collect::<String>()) });
        }
        serde_json::from_str(&reply.body).map_err(|_| E::Unknown)
    }

    /// One signed `/exchange` action. `key` is the API wallet's key; nothing
    /// about it leaves this call but the signature.
    pub async fn exchange(&self, key: &k256::ecdsa::SigningKey, action: &Mp, class: RequestClass, expires: Option<u64>) -> Result<Value, E> {
        if self.refused(class) {
            return Err(E::RateLimited);
        }
        let nonce = self.next_nonce().await;
        let sig = sign_l1_action(key, action, nonce, expires, self.mainnet);
        let mut body = json!({
            "action": action.to_json(),
            "nonce": nonce,
            "signature": sig.to_json(),
            "vaultAddress": Value::Null,
        });
        if let Some(e) = expires {
            body["expiresAfter"] = json!(e);
        }
        let reply = match self.wire.send(self.request("/exchange", body.to_string())).await {
            Ok(r) => r,
            Err(WireFail::Connect) => return Err(E::NetworkUnavailable),
            Err(WireFail::AfterSend) => return Err(E::Unknown),
        };
        match read_reply(reply.status, &reply.body) {
            Verdict::Data(d) => Ok(d),
            Verdict::Fail(e) => Err(e),
            Verdict::Hold => {
                self.hold(reply.retry_after.as_deref());
                Err(E::RateLimited)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_map_onto_the_engines_vocabulary() {
        let ok = r#"{"status":"ok","response":{"type":"order","data":{"statuses":[{"resting":{"oid":77738308}}]}}}"#;
        let Verdict::Data(d) = read_reply(200, ok) else { panic!() };
        assert_eq!(first_status(&d).unwrap()["resting"]["oid"], 77738308);
        // A per-order error (docs' example) is the order's verdict.
        let item = r#"{"status":"ok","response":{"type":"order","data":{"statuses":[{"error":"Order must have minimum value of $10."}]}}}"#;
        let Verdict::Data(d) = read_reply(200, item) else { panic!() };
        assert!(matches!(first_status(&d), Err(E::Rejected { code: -4164, .. })));
        let gone = r#"{"status":"ok","response":{"type":"cancel","data":{"statuses":[{"error":"Order was never placed, already canceled, or filled."}]}}}"#;
        let Verdict::Data(d) = read_reply(200, gone) else { panic!() };
        assert!(matches!(first_status(&d), Err(E::Rejected { code: -2013, .. })));
        let cancelled = r#"{"status":"ok","response":{"type":"cancel","data":{"statuses":["success"]}}}"#;
        let Verdict::Data(d) = read_reply(200, cancelled) else { panic!() };
        assert_eq!(first_status(&d).unwrap(), "success");
        let lev = r#"{"status":"ok","response":{"type":"default"}}"#;
        assert!(matches!(read_reply(200, lev), Verdict::Data(_)));
        // Refused before anything happened.
        let bad_key = r#"{"status":"err","response":"User or API Wallet 0x0123456789abcdef0123456789abcdef01234567 does not exist."}"#;
        assert!(matches!(read_reply(200, bad_key), Verdict::Fail(E::InvalidCredentials { .. })));
        assert_eq!(read_reply(200, r#"{"status":"err","response":"Too many cumulative requests sent"}"#), Verdict::Hold);
        assert_eq!(read_reply(429, ""), Verdict::Hold);
        assert_eq!(read_reply(500, "<html>"), Verdict::Fail(E::Unknown));
        assert_eq!(read_reply(502, ""), Verdict::Fail(E::Unknown));
        assert_eq!(read_reply(200, "not json"), Verdict::Fail(E::Unknown), "an unreadable 200 may have executed");
        assert!(matches!(read_reply(400, "bad"), Verdict::Fail(E::Rejected { .. })));
        assert!(matches!(err_of("Insufficient margin to place order."), E::Rejected { code: -2019, .. }));
        assert!(matches!(err_of("Reduce only order would increase position."), E::Rejected { code: -2022, .. }));
        assert!(matches!(err_of("Invalid TP/SL price."), E::Rejected { code: -2021, .. }));
        assert!(matches!(err_of("Price must be divisible by tick size."), E::Rejected { code: 0, .. }));
    }

    #[test]
    fn the_signature_network_follows_the_host() {
        assert!(is_mainnet(MAINNET_BASE));
        assert!(!is_mainnet(TESTNET_BASE));
        assert!(!is_mainnet("https://API.hyperliquid-testnet.xyz/"));
    }
}
