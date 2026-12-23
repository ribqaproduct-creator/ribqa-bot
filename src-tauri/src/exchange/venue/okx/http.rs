//! The one OKX transport: sign, send, classify. Everything the OKX order path
//! sends goes through `Transport::private` or `Transport::public`, so the
//! host, the clock, the holds and the error vocabulary live in one place.
//!
//! What it owns (docs-v5, read 8 Dec 2026):
//! - **Host.** One base per transport, from `endpoints::okx_rest_base()`
//!   (the global hosts only). Demo trading is the same host plus the header
//!   `x-simulated-trading: 1`, sent only by a demo transport.
//! - **Server time.** Signed requests carry OKX's clock (offset from
//!   `GET /api/v5/public/time`). A 50102 "Timestamp request expired" is
//!   refused at the authentication step, before the request is processed,
//!   so the clock is resynced and the request signed again once, for every
//!   class (see docs/okx.md, "Deviations").
//! - **expTime.** Place and amend orders carry the `expTime` header the
//!   caller computed from OKX's clock: an order OKX reads after that time is
//!   dropped (50037), so a lost reply can be judged after the deadline.
//! - **Holds.** HTTP 429 and 50011 put this transport on hold for a while;
//!   protective calls (stop placement, amend, cancel, reads of a stop,
//!   reduce-only closes) still go out. 50061 (account order rate) holds new
//!   openings only. Same rule as the Binance transport (audit M1).
//! - **Unknown outcomes.** Never connected = `NetworkUnavailable`. Anything
//!   after the request left (timeout, reset, HTTP 5xx, 50001, 50004, 50013,
//!   50026, 51054, an unreadable answer) = `Unknown`: it may have executed.
//! - **Per-order codes.** A single-order answer's `sCode` wins over the
//!   top-level `code` ("1" = the operation failed, see sCode).

use std::future::Future;
use std::sync::Mutex;

use serde_json::Value;

use crate::exchange::model::BinanceKeyCheckError as E;
use crate::exchange::providers::binance_http::{hold_refuses, retry_after_ms, RequestClass};

use super::sign::{iso_ms, sign};

/// How far ahead an order's `expTime` is set. Long enough for a slow link,
/// short enough that a lost entry is judged within seconds.
pub const EXP_WINDOW_MS: u64 = 5_000;
/// Hold after a 429 / 50011 without Retry-After. OKX's limits count per 2 s.
const RATE_LIMIT_HOLD_MS: u64 = 2_000;
/// Hold on new openings after 50061 (account order rate, per 2 s).
const ORDER_LIMIT_HOLD_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireMethod {
    Get,
    Post,
}

impl WireMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            WireMethod::Get => "GET",
            WireMethod::Post => "POST",
        }
    }
}

/// One request as it leaves the app (recorded by the test wire).
#[derive(Debug, Clone)]
pub struct WireRequest {
    pub method: WireMethod,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

impl WireRequest {
    #[cfg_attr(not(test), allow(dead_code))] // the tests read headers back
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct WireReply {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: String,
}

/// Why no reply came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireFail {
    /// Never connected: nothing reached OKX.
    Connect,
    /// Sent (or possibly sent), then timed out or broke.
    AfterSend,
}

/// The network and the clock under the transport: reqwest in the app, a
/// scripted fake with virtual time in the tests.
pub trait Wire: Send + Sync {
    fn send(&self, req: WireRequest) -> impl Future<Output = Result<WireReply, WireFail>> + Send;
    /// The local clock, ms.
    fn local_ms(&self) -> u64;
    fn sleep(&self, ms: u64) -> impl Future<Output = ()> + Send;
}

/// reqwest behind `Wire`.
pub struct HttpWire {
    pub client: reqwest::Client,
}

impl Wire for HttpWire {
    fn send(&self, req: WireRequest) -> impl Future<Output = Result<WireReply, WireFail>> + Send {
        let client = self.client.clone();
        async move {
            let mut b = match req.method {
                WireMethod::Get => client.get(&req.url),
                WireMethod::Post => client.post(&req.url).body(req.body.clone()),
            };
            for (k, v) in &req.headers {
                b = b.header(*k, v);
            }
            let res = match b.send().await {
                Ok(r) => r,
                Err(e) if e.is_connect() => return Err(WireFail::Connect),
                Err(_) => return Err(WireFail::AfterSend),
            };
            let status = res.status().as_u16();
            let retry_after = res.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(str::to_string);
            let body = res.text().await.map_err(|_| WireFail::AfterSend)?;
            Ok(WireReply { status, retry_after, body })
        }
    }

    fn local_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    fn sleep(&self, ms: u64) -> impl Future<Output = ()> + Send {
        tokio::time::sleep(std::time::Duration::from_millis(ms))
    }
}

/// The key material one signed request needs.
pub struct Keys<'a> {
    pub api_key: &'a str,
    pub secret: &'a str,
    pub passphrase: &'a str,
}

#[derive(Default)]
struct State {
    offset_ms: i64,
    synced: bool,
    hold_until: u64,
    order_hold_until: u64,
}

pub struct Transport<W: Wire> {
    pub wire: W,
    pub base: String,
    pub demo: bool,
    st: Mutex<State>,
}

/// What one reply means (pure, `read_reply`).
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Data(Vec<Value>),
    Fail(E),
    /// 429 / 50011: hold everything but protective calls.
    Hold,
    /// 50061: hold new openings.
    OrderHold,
    /// 50102: resync the clock and sign again.
    Resync,
}

/// An OKX code (top-level or per order) on the engine's vocabulary (pure).
/// "Order does not exist" reads as Binance's -2013, which the engine
/// already treats as gone.
pub fn code_error(code: i64, msg: &str) -> E {
    match code {
        50001 | 50004 | 50013 | 50026 | 51054 => E::Unknown,
        50011 => E::RateLimited,
        50100 | 50101 | 50103 | 50104 | 50105 | 50106 | 50107 | 50110 | 50111 | 50112 | 50113 | 50114 | 50119 | 50120 => {
            E::InvalidCredentials { code, msg: msg.to_string() }
        }
        51603 => E::Rejected { code: -2013, msg: format!("51603: {msg}") },
        _ => E::Rejected { code, msg: msg.to_string() },
    }
}

fn int(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

/// Reads one reply (pure).
pub fn read_reply(status: u16, body: &str) -> Verdict {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let top = parsed.as_ref().and_then(|v| v.get("code")).and_then(int);
    let msg = parsed.as_ref().and_then(|v| v.get("msg")).and_then(Value::as_str).unwrap_or_default().to_string();
    let data: Vec<Value> = parsed.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
    // A single-order answer: its own sCode is the verdict.
    let item = (data.len() == 1).then(|| &data[0]).and_then(|d| {
        let s = d.get("sCode").and_then(int)?;
        (s != 0).then(|| (s, d.get("sMsg").and_then(Value::as_str).unwrap_or_default().to_string()))
    });
    let code = match (item, top) {
        (Some((s, m)), _) => Some((s, m)),
        (None, Some(0)) => None,
        (None, Some(c)) => Some((c, msg.clone())),
        (None, None) => {
            return match status {
                200 => Verdict::Fail(E::Unknown), // a 200 we cannot read: it may have executed
                429 => Verdict::Hold,
                s if s >= 500 => Verdict::Fail(E::Unknown),
                401 => Verdict::Fail(E::InvalidCredentials { code: 0, msg: "HTTP 401".into() }),
                s => Verdict::Fail(E::Rejected { code: 0, msg: format!("HTTP {s}") }),
            };
        }
    };
    match code {
        None if status == 200 => Verdict::Data(data),
        None => Verdict::Fail(if status >= 500 { E::Unknown } else { E::Rejected { code: 0, msg: format!("HTTP {status}") } }),
        Some((50102, _)) => Verdict::Resync,
        Some((50011, _)) => Verdict::Hold,
        Some((50061, _)) => Verdict::OrderHold,
        // 50013 "Systems are busy" arrives as HTTP 429 but may follow an
        // executed order: unknown, never a plain limit.
        Some((c, m)) => {
            if status == 429 && !matches!(c, 50013) {
                return Verdict::Hold;
            }
            if status >= 500 {
                return Verdict::Fail(E::Unknown);
            }
            Verdict::Fail(code_error(c, &m))
        }
    }
}

impl<W: Wire> Transport<W> {
    pub fn new(wire: W, base: &str, demo: bool) -> Self {
        Self { wire, base: base.trim_end_matches('/').to_string(), demo, st: Mutex::new(State::default()) }
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// OKX's clock as best known, ms.
    pub fn server_now(&self) -> u64 {
        let off = self.st().offset_ms;
        (self.wire.local_ms() as i64).saturating_add(off).max(0) as u64
    }

    /// The `expTime` for an order sent now (syncs the clock first if it
    /// never was).
    pub async fn exp_deadline(&self) -> u64 {
        if !self.st().synced {
            self.sync_clock().await;
        }
        self.server_now() + EXP_WINDOW_MS
    }

    pub async fn sync_clock(&self) {
        let before = self.wire.local_ms();
        let Ok(reply) = self.wire.send(self.request(WireMethod::Get, "/api/v5/public/time", "")).await else {
            return;
        };
        let after = self.wire.local_ms();
        if let Verdict::Data(d) = read_reply(reply.status, &reply.body) {
            if let Some(ts) = d.first().and_then(|r| r.get("ts")).and_then(int) {
                let mid = before / 2 + after / 2;
                let mut st = self.st();
                st.offset_ms = ts - mid as i64;
                st.synced = true;
            }
        }
    }

    fn request(&self, method: WireMethod, path_and_query: &str, body: &str) -> WireRequest {
        let mut headers = vec![("Content-Type", "application/json".to_string())];
        if self.demo {
            headers.push(("x-simulated-trading", "1".to_string()));
        }
        WireRequest { method, url: format!("{}{path_and_query}", self.base), headers, body: body.to_string() }
    }

    fn refused(&self, class: RequestClass) -> bool {
        let st = self.st();
        hold_refuses(class, self.wire.local_ms(), st.hold_until, 0, st.order_hold_until)
    }

    fn hold(&self, order_only: bool, retry: Option<&str>) {
        let until = self.wire.local_ms() + retry_after_ms(retry).unwrap_or(if order_only { ORDER_LIMIT_HOLD_MS } else { RATE_LIMIT_HOLD_MS });
        let mut st = self.st();
        let slot = if order_only { &mut st.order_hold_until } else { &mut st.hold_until };
        *slot = (*slot).max(until);
    }

    /// Unsigned GET (instruments, tickers, time). Same host and demo header.
    pub async fn public(&self, path_and_query: &str) -> Result<Vec<Value>, E> {
        let reply = match self.wire.send(self.request(WireMethod::Get, path_and_query, "")).await {
            Ok(r) => r,
            Err(_) => return Err(E::NetworkUnavailable), // a read: nothing executed either way
        };
        match read_reply(reply.status, &reply.body) {
            Verdict::Data(d) => Ok(d),
            Verdict::Fail(e) => Err(e),
            Verdict::Hold | Verdict::OrderHold => Err(E::RateLimited),
            Verdict::Resync => Err(E::Unknown),
        }
    }

    /// One signed request. `query` is `a=b&c=d` (GET) or empty; `body` the
    /// JSON a POST sends; `exp` the expTime header (place/amend only).
    pub async fn private(
        &self,
        keys: &Keys<'_>,
        method: WireMethod,
        path: &str,
        query: &str,
        body: Option<&Value>,
        class: RequestClass,
        exp: Option<u64>,
    ) -> Result<Vec<Value>, E> {
        if !self.st().synced {
            self.sync_clock().await;
        }
        let path_and_query = if query.is_empty() { path.to_string() } else { format!("{path}?{query}") };
        let body_text = body.map(Value::to_string).unwrap_or_default();
        for attempt in 0..2 {
            if self.refused(class) {
                return Err(E::RateLimited);
            }
            let ts = iso_ms(self.server_now());
            let mut req = self.request(method, &path_and_query, &body_text);
            req.headers.push(("OK-ACCESS-KEY", keys.api_key.to_string()));
            req.headers.push(("OK-ACCESS-SIGN", sign(keys.secret, &ts, method.as_str(), &path_and_query, &body_text)));
            req.headers.push(("OK-ACCESS-TIMESTAMP", ts));
            req.headers.push(("OK-ACCESS-PASSPHRASE", keys.passphrase.to_string()));
            if let Some(exp) = exp {
                req.headers.push(("expTime", exp.to_string()));
            }
            let reply = match self.wire.send(req).await {
                Ok(r) => r,
                Err(WireFail::Connect) => return Err(E::NetworkUnavailable),
                Err(WireFail::AfterSend) => return Err(E::Unknown),
            };
            match read_reply(reply.status, &reply.body) {
                Verdict::Data(d) => return Ok(d),
                Verdict::Fail(e) => return Err(e),
                Verdict::Hold => {
                    self.hold(false, reply.retry_after.as_deref());
                    return Err(E::RateLimited);
                }
                Verdict::OrderHold => {
                    self.hold(true, reply.retry_after.as_deref());
                    return Err(E::RateLimited);
                }
                Verdict::Resync if attempt == 0 => self.sync_clock().await,
                Verdict::Resync => {}
            }
        }
        Err(E::Rejected { code: 50102, msg: "timestamp expired after clock resync".into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_map_onto_the_engines_vocabulary() {
        let ok = r#"{"code":"0","msg":"","data":[{"ordId":"1","sCode":"0","sMsg":""}]}"#;
        assert!(matches!(read_reply(200, ok), Verdict::Data(d) if d.len() == 1));
        // T6: the per-order sCode wins over the top-level code.
        let item = r#"{"code":"1","msg":"Operation failed.","data":[{"sCode":"51008","sMsg":"Insufficient margin"}]}"#;
        assert_eq!(read_reply(200, item), Verdict::Fail(E::Rejected { code: 51008, msg: "Insufficient margin".into() }));
        for c in ["50001", "50004", "50026", "51054"] {
            let b = format!(r#"{{"code":"{c}","msg":"x","data":[]}}"#);
            assert_eq!(read_reply(200, &b), Verdict::Fail(E::Unknown), "{c}");
        }
        assert_eq!(read_reply(429, r#"{"code":"50013","msg":"Systems are busy","data":[]}"#), Verdict::Fail(E::Unknown), "busy may follow an executed order");
        assert_eq!(read_reply(429, r#"{"code":"50011","msg":"Rate limit reached","data":[]}"#), Verdict::Hold);
        assert_eq!(read_reply(200, r#"{"code":"50011","msg":"Rate limit reached","data":[]}"#), Verdict::Hold);
        assert_eq!(read_reply(429, ""), Verdict::Hold);
        assert_eq!(read_reply(200, r#"{"code":"50061","msg":"order rate","data":[]}"#), Verdict::OrderHold);
        assert_eq!(read_reply(401, r#"{"code":"50102","msg":"Timestamp request expired","data":[]}"#), Verdict::Resync);
        for c in ["50111", "50113", "50114", "50119", "50105", "50101", "50110"] {
            let b = format!(r#"{{"code":"{c}","msg":"x","data":[]}}"#);
            assert!(matches!(read_reply(401, &b), Verdict::Fail(E::InvalidCredentials { .. })), "{c}");
        }
        assert_eq!(read_reply(500, "<html>"), Verdict::Fail(E::Unknown));
        assert_eq!(read_reply(503, ""), Verdict::Fail(E::Unknown));
        assert_eq!(read_reply(200, "not json"), Verdict::Fail(E::Unknown), "an unreadable 200 may have executed");
        let gone = read_reply(200, r#"{"code":"51603","msg":"Order does not exist","data":[]}"#);
        assert!(matches!(gone, Verdict::Fail(E::Rejected { code: -2013, .. })), "{gone:?}");
        let gone_item = read_reply(200, r#"{"code":"1","msg":"","data":[{"sCode":"51603","sMsg":"Order does not exist"}]}"#);
        assert!(matches!(gone_item, Verdict::Fail(E::Rejected { code: -2013, .. })));
    }
}
