//! Scripted-wire tests of the OKX order path (plan section 6). Nothing here
//! reaches the network: the wire answers from a script, and its clock is
//! virtual (a `sleep` moves it).

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::http::{Transport, Wire, WireFail, WireMethod, WireReply, WireRequest};
use super::rules::fixtures::LIVE;
use super::*;
use crate::vault::model::{CredentialPermission, KeyType};

const BASE: &str = "https://openapi.okx.com";
const T0: u64 = 1_796_687_166_000;

type Handler = dyn Fn(&Call) -> Result<WireReply, WireFail> + Send + Sync;

/// One request as the script sees it.
pub struct Call {
    pub method: WireMethod,
    pub path: String,
    pub query: String,
    pub body: Value,
    pub now: u64,
}

impl Call {
    fn q(&self, k: &str) -> Option<&str> {
        self.query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|r| r.strip_prefix('=')))
    }
}

struct Inner {
    now: AtomicU64,
    log: Mutex<Vec<WireRequest>>,
    handler: Box<Handler>,
}

#[derive(Clone)]
struct Fake(Arc<Inner>);

impl Wire for Fake {
    fn send(&self, req: WireRequest) -> impl Future<Output = Result<WireReply, WireFail>> + Send {
        let rest = req.url.strip_prefix(BASE).unwrap_or(&req.url).to_string();
        let (path, query) = rest.split_once('?').map_or((rest.clone(), String::new()), |(p, q)| (p.to_string(), q.to_string()));
        let call = Call { method: req.method, path, query, body: serde_json::from_str(&req.body).unwrap_or(Value::Null), now: self.0.now.load(Ordering::SeqCst) };
        self.0.log.lock().unwrap().push(req);
        let out = (self.0.handler)(&call);
        async move { out }
    }
    fn local_ms(&self) -> u64 {
        self.0.now.load(Ordering::SeqCst)
    }
    fn sleep(&self, ms: u64) -> impl Future<Output = ()> + Send {
        self.0.now.fetch_add(ms, Ordering::SeqCst);
        async {}
    }
}

fn ok(data: Value) -> Result<WireReply, WireFail> {
    Ok(WireReply { status: 200, retry_after: None, body: json!({"code": "0", "msg": "", "data": data}).to_string() })
}

fn fail(code: &str, msg: &str) -> Result<WireReply, WireFail> {
    Ok(WireReply { status: 200, retry_after: None, body: json!({"code": code, "msg": msg, "data": []}).to_string() })
}

fn item_fail(code: &str, msg: &str) -> Result<WireReply, WireFail> {
    Ok(WireReply { status: 200, retry_after: None, body: json!({"code": "1", "msg": "", "data": [{"sCode": code, "sMsg": msg}]}).to_string() })
}

fn status(code: u16, body: &str) -> Result<WireReply, WireFail> {
    Ok(WireReply { status: code, retry_after: None, body: body.to_string() })
}

fn good_config() -> Value {
    json!([{"acctLv": "2", "posMode": "net_mode", "kycLv": "2", "perm": "read_only,trade", "ip": ""}])
}

/// Answers every call the order path makes on a quiet account; the test's
/// own script goes first and returns None to fall through to these.
fn defaults(c: &Call) -> Result<WireReply, WireFail> {
    match c.path.as_str() {
        "/api/v5/public/time" => ok(json!([{"ts": c.now.to_string()}])),
        "/api/v5/public/instruments" => {
            let v: Value = serde_json::from_str(LIVE).unwrap();
            ok(v["data"].clone())
        }
        "/api/v5/account/config" => ok(good_config()),
        "/api/v5/account/positions" | "/api/v5/trade/orders-pending" | "/api/v5/trade/orders-algo-pending" => ok(json!([])),
        "/api/v5/account/balance" => ok(json!([{"details": [{"ccy": "USDT", "cashBal": "1000", "availBal": "1000", "upl": "0"}]}])),
        other => panic!("unscripted call {other}?{}", c.query),
    }
}

fn harness_demo(demo: bool, script: impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync + 'static) -> (OkxCore<Fake>, Fake) {
    let fake = Fake(Arc::new(Inner {
        now: AtomicU64::new(T0),
        log: Mutex::new(Vec::new()),
        handler: Box::new(move |c| script(c).unwrap_or_else(|| defaults(c))),
    }));
    (OkxCore::new(Transport::new(fake.clone(), BASE, demo)), fake)
}

fn harness(script: impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync + 'static) -> (OkxCore<Fake>, Fake) {
    harness_demo(false, script)
}

fn cred(region: Option<&str>) -> ExchangeCredential {
    ExchangeCredential {
        exchange_id: "okx".into(),
        label: "main".into(),
        api_key: "k".into(),
        api_secret: "s".into(),
        passphrase: Some("  pass phrase ".into()),
        permission: CredentialPermission::TradeOnly,
        added_at: 0,
        updated_at: None,
        key_type: KeyType::default(),
        exchange_created_at: None,
        ip_restricted: None,
        region: region.map(str::to_string),
    }
}

fn global() -> ExchangeCredential {
    cred(Some("global"))
}

impl Fake {
    fn sent(&self) -> Vec<WireRequest> {
        self.0.log.lock().unwrap().clone()
    }
    fn posts(&self, path: &str) -> Vec<Value> {
        self.sent()
            .into_iter()
            .filter(|r| r.method == WireMethod::Post && r.url == format!("{BASE}{path}"))
            .map(|r| serde_json::from_str(&r.body).unwrap())
            .collect()
    }
    fn count(&self, path: &str) -> usize {
        self.sent().iter().filter(|r| r.url.split('?').next() == Some(&format!("{BASE}{path}"))).count()
    }
}

fn block<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

/// An accepted order whose fill reads `filled` on its first read.
fn order_ok(c: &Call) -> Option<Result<WireReply, WireFail>> {
    match c.path.as_str() {
        "/api/v5/trade/order" if c.method == WireMethod::Post => {
            Some(ok(json!([{"ordId": "501", "clOrdId": c.body["clOrdId"], "sCode": "0", "sMsg": ""}])))
        }
        "/api/v5/trade/order" => Some(ok(json!([{"ordId": "501", "clOrdId": c.q("clOrdId"), "state": "filled", "accFillSz": "0.1", "avgPx": "47590"}]))),
        _ => None,
    }
}

// ---- transport ------------------------------------------------------------

#[test]
fn t6_errors_are_classed_by_whether_the_request_left() {
    let (core, _) = harness(|c| match c.path.as_str() {
        "/api/v5/account/balance" => Some(Err(WireFail::Connect)),
        "/api/v5/account/positions" => Some(Err(WireFail::AfterSend)),
        "/api/v5/trade/orders-pending" => Some(status(503, "")),
        "/api/v5/trade/orders-history" => Some(fail("50004", "timeout")),
        "/api/v5/trade/fills-history" => Some(status(429, r#"{"code":"50013","msg":"busy","data":[]}"#)),
        "/api/v5/account/bills-archive" => Some(fail("50026", "system error")),
        _ => None,
    });
    let c = global();
    block(async {
        assert_eq!(core.futures_account(&c).await.unwrap_err(), E::NetworkUnavailable, "never connected");
        assert_eq!(core.positions(&c, None).await.unwrap_err(), E::Unknown, "broke after sending");
        assert_eq!(core.open_order_count(&c, "BTCUSDT").await.unwrap_err(), E::Unknown, "HTTP 503");
        assert_eq!(core.recent_orders(&c, "BTCUSDT").await.unwrap_err(), E::Unknown, "50004");
        assert_eq!(core.user_trades(&c, "BTCUSDT", T0).await.unwrap_err(), E::Unknown, "50013");
        assert_eq!(core.funding_usdt(&c, "BTCUSDT", T0).await.unwrap_err(), E::Unknown, "50026");
    });
}

// 50102 is refused at authentication, before the request is processed: the
// clock is resynced and the request signed again once, for every class
// (deviation from the plan's "reads only", docs/okx.md).
#[test]
fn t6_an_expired_timestamp_resyncs_and_signs_once_more() {
    let hits = Arc::new(AtomicU64::new(0));
    let h = hits.clone();
    let (core, wire) = harness(move |c| match c.path.as_str() {
        "/api/v5/account/config" if h.fetch_add(1, Ordering::SeqCst) == 0 => Some(status(401, r#"{"code":"50102","msg":"Timestamp request expired","data":[]}"#)),
        _ => None,
    });
    block(async {
        assert!(core.hedge_mode(&global()).await.is_ok());
    });
    assert_eq!(wire.count("/api/v5/account/config"), 2);
    assert_eq!(wire.count("/api/v5/public/time"), 2, "first sync, then the resync");
    let (core, _) = harness(|c| (c.path == "/api/v5/account/config").then(|| status(401, r#"{"code":"50102","msg":"x","data":[]}"#)));
    block(async {
        assert!(matches!(core.hedge_mode(&global()).await, Err(E::Rejected { code: 50102, .. })), "twice: give up");
    });
}

#[test]
fn t7_exp_time_rides_on_place_and_amend_only() {
    let (core, wire) = harness(|c| order_ok(c).or_else(|| match c.path.as_str() {
        "/api/v5/trade/order-algo" if c.method == WireMethod::Post => Some(ok(json!([{"algoId": "9", "sCode": "0"}]))),
        "/api/v5/trade/order-algo" => Some(ok(json!([{"algoId": "9", "algoClOrdId": c.q("algoClOrdId"), "ordType": "conditional", "state": "live", "slTriggerPx": "46000", "closeFraction": "1"}]))),
        "/api/v5/trade/amend-algos" => Some(ok(json!([{"algoId": "9", "sCode": "0"}]))),
        _ => None,
    }));
    let c = global();
    block(async {
        core.open_market(&c, "BTCUSDT", true, 0.001, "ae5ded71932335436cba179bd2b5f8e87e").await.unwrap();
        let id = core.place_protective(&c, "BTCUSDT", true, Protective::Stop, 46_000.0).await.unwrap();
        let _ = core.move_stop(&c, "BTCUSDT", id, 46_000.0).await;
    });
    for r in wire.sent() {
        let exp = r.header("expTime");
        let path = r.url.strip_prefix(BASE).unwrap().split('?').next().unwrap().to_string();
        let wants = r.method == WireMethod::Post && (path == "/api/v5/trade/order" || path == "/api/v5/trade/amend-algos");
        assert_eq!(exp.is_some(), wants, "{} {path}", r.method.as_str());
        if let Some(exp) = exp {
            let exp: u64 = exp.parse().unwrap();
            assert!(exp > T0 && exp <= T0 + 5_000 + 2_000, "within 5 s of OKX's clock: {exp}");
        }
    }
}

#[test]
fn t8_the_demo_header_goes_only_with_a_demo_client() {
    for demo in [false, true] {
        let (core, wire) = harness_demo(demo, |_| None);
        block(async {
            core.symbol_rules("BTCUSDT").await.unwrap();
            core.hedge_mode(&global()).await.unwrap();
        });
        for r in wire.sent() {
            assert_eq!(r.header("x-simulated-trading"), demo.then_some("1"), "{}", r.url);
            assert!(r.url.starts_with(BASE));
        }
    }
}

#[test]
fn signed_requests_carry_the_passphrase_as_typed() {
    let (core, wire) = harness(|_| None);
    block(async { core.hedge_mode(&global()).await.unwrap() });
    let r = wire.sent().into_iter().find(|r| r.url.contains("/account/config")).unwrap();
    assert_eq!(r.header("OK-ACCESS-PASSPHRASE"), Some("  pass phrase "), "G18: never trimmed");
    assert_eq!(r.header("OK-ACCESS-KEY"), Some("k"));
    assert!(r.header("OK-ACCESS-SIGN").is_some_and(|s| s.ends_with('=')));
    assert_eq!(r.header("OK-ACCESS-TIMESTAMP"), Some("2026-12-07T23:46:06.000Z"));
    let mut no_pass = global();
    no_pass.passphrase = None;
    let (core, _) = harness(|_| None);
    assert!(matches!(block(core.hedge_mode(&no_pass)), Err(E::InvalidCredentials { .. })));
}

#[test]
fn t9_a_rate_limit_hold_never_blocks_closes_or_stops() {
    let limited = Arc::new(AtomicU64::new(1));
    let l = limited.clone();
    let (core, wire) = harness(move |c| {
        if c.path == "/api/v5/account/positions" && l.swap(0, Ordering::SeqCst) == 1 {
            return Some(Ok(WireReply { status: 429, retry_after: None, body: r#"{"code":"50011","msg":"Rate limit reached","data":[]}"#.into() }));
        }
        order_ok(c)
    });
    let c = global();
    block(async {
        assert_eq!(core.positions(&c, None).await.unwrap_err(), E::RateLimited);
        // On hold: a new opening waits, without being sent.
        assert_eq!(core.open_market(&c, "BTCUSDT", true, 0.001, "aeopen").await.unwrap_err(), E::RateLimited);
        assert_eq!(wire.posts("/api/v5/trade/order").len(), 0);
        // A reduce-only close still goes out.
        let fill = core.reduce_market(&c, "BTCUSDT", true, 0.001).await.unwrap();
        assert_eq!(fill.executed_qty, 0.001);
        assert_eq!(wire.posts("/api/v5/trade/order").len(), 1);
    });
}

#[test]
fn t9_the_account_order_limit_holds_openings_only() {
    let first = Arc::new(AtomicU64::new(1));
    let f = first.clone();
    let (core, wire) = harness(move |c| {
        if c.path == "/api/v5/trade/order" && c.method == WireMethod::Post && f.swap(0, Ordering::SeqCst) == 1 {
            return Some(item_fail("50061", "order rate"));
        }
        order_ok(c)
    });
    let c = global();
    block(async {
        assert_eq!(core.open_market(&c, "BTCUSDT", true, 0.001, "aeone").await.unwrap_err(), E::RateLimited);
        assert_eq!(core.open_market(&c, "BTCUSDT", true, 0.001, "aetwo").await.unwrap_err(), E::RateLimited, "held, not sent");
        assert!(core.reduce_market(&c, "BTCUSDT", true, 0.001).await.is_ok());
        assert!(core.hedge_mode(&c).await.is_ok(), "reads go on");
    });
    assert_eq!(wire.posts("/api/v5/trade/order").len(), 2);
}

// ---- account -------------------------------------------------------------

#[test]
fn t10_the_preflight_gates_every_entry() {
    let (core, wire) = harness(|c| (c.path == "/api/v5/account/config").then(|| ok(json!([{"acctLv": "3", "posMode": "net_mode", "kycLv": "2", "perm": "read_only,trade", "ip": ""}]))));
    let err = block(core.set_isolated(&global(), "BTCUSDT")).unwrap_err();
    assert_eq!(err, E::Rejected { code: CODE_PREFLIGHT, msg: "okxNeedsFuturesMode".into() });
    let err = block(core.open_market(&global(), "BTCUSDT", true, 0.001, "aex")).unwrap_err();
    assert_eq!(err, E::Rejected { code: CODE_PREFLIGHT, msg: "okxNeedsFuturesMode".into() });
    assert_eq!(wire.posts("/api/v5/trade/order").len(), 0);
    assert_eq!(wire.count("/api/v5/account/config"), 1, "cached");
    let facts = block(core.key_check(&global())).unwrap();
    assert_eq!(facts.refusal, Some("okxNeedsFuturesMode"));
    assert!(!facts.ip_restricted);
}

#[test]
fn regions_other_than_global_never_send_an_entry() {
    for region in [Some("eea"), Some("us_au"), Some("tr"), Some("global_tr"), None] {
        let (core, wire) = harness(order_ok);
        let err = block(core.open_market(&cred(region), "BTCUSDT", true, 0.001, "aex")).unwrap_err();
        assert!(matches!(err, E::Rejected { code: CODE_REGION, .. }), "{region:?}: {err:?}");
        assert!(wire.posts("/api/v5/trade/order").is_empty());
        // Closing is never refused by region.
        assert!(block(core.reduce_market(&cred(region), "BTCUSDT", true, 0.001)).is_ok());
    }
}

#[test]
fn t11_leverage_above_the_instrument_maximum_is_refused_before_sending() {
    let (core, wire) = harness(|c| (c.path == "/api/v5/account/set-leverage").then(|| ok(json!([{"lever": "100"}]))));
    let c = global();
    // A-USDT-SWAP: 10x at most (live, 7 Dec 2026).
    assert!(matches!(block(core.set_leverage(&c, "AUSDT", 11)), Err(E::Rejected { code: 59102, .. })));
    assert!(wire.posts("/api/v5/account/set-leverage").is_empty());
    block(core.set_leverage(&c, "BTCUSDT", 100)).unwrap();
    let sent = wire.posts("/api/v5/account/set-leverage");
    assert_eq!(sent, [json!({"instId": "BTC-USDT-SWAP", "lever": "100", "mgnMode": "isolated"})], "no posSide in net mode");
}

#[test]
fn an_entry_that_opens_cross_is_closed_and_live_stops() {
    let (core, wire) = harness(|c| {
        if c.path == "/api/v5/account/positions" {
            return Some(ok(json!([{"instId": "BTC-USDT-SWAP", "pos": "0.1", "avgPx": "47590", "upl": "0", "mgnMode": "cross", "posSide": "net"}])));
        }
        order_ok(c)
    });
    let c = global();
    let err = block(core.open_market(&c, "BTCUSDT", true, 0.001, "aeiso")).unwrap_err();
    assert!(matches!(err, E::Rejected { code: CODE_ISOLATED_REFUSED, .. }), "{err:?}");
    let posts = wire.posts("/api/v5/trade/order");
    assert_eq!(posts.len(), 2, "the entry, then its close");
    assert_eq!(posts[1]["reduceOnly"], json!(true));
    assert!(core.isolated_refused());
    assert_eq!(live_refusal(&c, core.isolated_refused()).as_deref(), Some("okxIsolatedRefused"));
    assert!(matches!(block(core.set_isolated(&c, "ETHUSDT")), Err(E::Rejected { code: CODE_ISOLATED_REFUSED, .. })));
    assert_eq!(live_refusal(&c, false), None);
}

// ---- entries and closes ------------------------------------------------------

/// The entry's reply is lost (sent, then broke).
fn lost_entry(found: &'static str) -> impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync {
    move |c| match c.path.as_str() {
        "/api/v5/trade/order" if c.method == WireMethod::Post => Some(Err(WireFail::AfterSend)),
        "/api/v5/trade/order" => Some(match found {
            "filled" => ok(json!([{"ordId": "777", "clOrdId": c.q("clOrdId"), "state": "filled", "accFillSz": "0.1", "avgPx": "47600"}])),
            _ => fail("51603", "Order does not exist"),
        }),
        _ => None,
    }
}

#[test]
fn t12_a_lost_entry_is_looked_up_after_its_deadline_and_never_resent() {
    let (core, wire) = harness(lost_entry("filled"));
    let fill = block(core.open_market(&global(), "BTCUSDT", true, 0.001, "ae5ded71932335436cba179bd2b5f8e87e")).unwrap();
    assert_eq!((fill.order_id, fill.avg_price, fill.executed_qty), (777, 47_600.0, 0.001));
    assert_eq!(wire.posts("/api/v5/trade/order").len(), 1, "never sent again");
    let exp: u64 = wire.sent().iter().find_map(|r| r.header("expTime").map(|e| e.parse().unwrap())).unwrap();
    assert!(wire.0.now.load(Ordering::SeqCst) > exp, "looked up only after expTime");

    let (core, wire) = harness(lost_entry("missing"));
    let err = block(core.open_market(&global(), "BTCUSDT", true, 0.001, "ae5ded71932335436cba179bd2b5f8e87e")).unwrap_err();
    assert!(matches!(err, E::Rejected { code: 50037, .. }), "unknown to OKX after the deadline = never placed: {err:?}");
    assert_eq!(wire.posts("/api/v5/trade/order").len(), 1);
}

#[test]
fn t12_does_not_exist_is_a_verdict_only_after_the_deadline() {
    use crate::bot::engine::live::{unknown_entry_lookup, Lookup};
    let (core, wire) = harness(lost_entry("missing"));
    let c = global();
    let id = "ae5ded71932335436cba179bd2b5f8e87e";
    // The send itself is judged after the deadline; rewind to just after the
    // send to see the lookup the engine makes meanwhile.
    let _ = block(core.open_market(&c, "BTCUSDT", true, 0.001, id));
    let exp: u64 = wire.sent().iter().find_map(|r| r.header("expTime").map(|e| e.parse().unwrap())).unwrap();
    wire.0.now.store(exp - 1_000, Ordering::SeqCst);
    let before = block(core.order_by_client_id(&c, "BTCUSDT", id));
    assert!(matches!(before, Err(E::Rejected { code: -2013, .. })));
    assert_eq!(unknown_entry_lookup(before), Lookup::LookAgain, "before expTime: look again");
    wire.0.now.store(exp + 10_000, Ordering::SeqCst);
    let after = block(core.order_by_client_id(&c, "BTCUSDT", id));
    assert_eq!(after.as_ref().unwrap().status, "EXPIRED");
    assert_eq!(unknown_entry_lookup(after), Lookup::Failed, "after expTime: never placed");
    // Found filled: the fill.
    let (core, _) = harness(lost_entry("filled"));
    assert!(matches!(unknown_entry_lookup(block(core.order_by_client_id(&c, "BTCUSDT", id))), Lookup::Filled(_)));
    // An id from before a restart has no deadline here: still "look again"
    // (the engine then reads the position, which it uses when present).
    let (core, _) = harness(lost_entry("missing"));
    assert_eq!(unknown_entry_lookup(block(core.order_by_client_id(&c, "BTCUSDT", id))), Lookup::LookAgain);
}

#[test]
fn t13_every_order_carries_our_client_id() {
    let (core, wire) = harness(order_ok);
    let c = global();
    block(async {
        core.open_market(&c, "BTCUSDT", true, 0.001, "ae5ded71932335436cba179bd2b5f8e87e").await.unwrap();
        core.reduce_market(&c, "BTCUSDT", true, 0.0005).await.unwrap();
        core.reduce_market(&c, "BTCUSDT", true, 0.0005).await.unwrap();
    });
    let posts = wire.posts("/api/v5/trade/order");
    assert_eq!(posts[0]["clOrdId"], json!("ae5ded71932335436cba179bd2b5f8e8"), "the engine's id as OKX stores it");
    assert_eq!(posts[0]["tdMode"], json!("isolated"));
    assert!(posts[0].get("reduceOnly").is_none());
    let ids: Vec<String> = posts.iter().map(|p| p["clOrdId"].as_str().unwrap().to_string()).collect();
    for (p, id) in posts.iter().zip(&ids) {
        assert!(id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric()), "{id}");
        assert!(p.get("tag").is_none(), "no broker tag");
    }
    assert!(ids[1].starts_with("ar") && ids[2].starts_with("ar") && ids[1] != ids[2], "each close its own id");
    assert_eq!(posts[1]["reduceOnly"], json!(true));
    assert_eq!(client_id_for(ClientIdForm::Alnum32, &ids[0]), ids[0], "idempotent");
}

#[test]
fn t14_a_close_larger_than_the_position_closes_what_is_there() {
    let (core, wire) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/order" if c.method == WireMethod::Post && c.body["sz"] == json!("0.2") => {
            Some(item_fail("51169", "Order failed because you don't have any positions in this direction"))
        }
        "/api/v5/account/positions" => Some(ok(json!([{"instId": "BTC-USDT-SWAP", "pos": "0.05", "avgPx": "47590", "upl": "0", "mgnMode": "isolated", "posSide": "net"}]))),
        _ => order_ok(c),
    });
    block(core.reduce_market(&global(), "BTCUSDT", true, 0.002)).unwrap();
    let sizes: Vec<Value> = wire.posts("/api/v5/trade/order").iter().map(|p| p["sz"].clone()).collect();
    assert_eq!(sizes, [json!("0.2"), json!("0.05")]);
}

#[test]
fn t15_a_close_above_the_market_maximum_goes_in_parts() {
    let (core, wire) = harness(order_ok);
    // BTC maxMktSz 35,000 contracts = 350 BTC; close 400 BTC.
    block(core.reduce_market_all(&global(), "BTCUSDT", true, 400.0)).unwrap();
    let sizes: Vec<Value> = wire.posts("/api/v5/trade/order").iter().map(|p| p["sz"].clone()).collect();
    assert_eq!(sizes, [json!("35000"), json!("5000")]);
}

// ---- protection ---------------------------------------------------------------

/// An algo book: placements recorded and read back as OKX would show them.
fn algo_book(state: &'static str) -> impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync {
    let book: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    move |c| {
        let mut b = book.lock().unwrap();
        match c.path.as_str() {
            "/api/v5/trade/order-algo" if c.method == WireMethod::Post => {
                let mut row = c.body.clone();
                row["algoId"] = json!(format!("{}", 900 + b.len()));
                row["state"] = json!(state);
                b.push(row);
                Some(ok(json!([{"algoId": "900", "sCode": "0"}])))
            }
            "/api/v5/trade/order-algo" => {
                let cl = c.q("algoClOrdId").unwrap_or_default();
                match b.iter().find(|r| r["algoClOrdId"] == json!(cl)) {
                    Some(r) => Some(ok(json!([r]))),
                    None => Some(fail("51603", "Order does not exist")),
                }
            }
            "/api/v5/trade/amend-algos" => {
                let cl = c.body["algoClOrdId"].clone();
                if let Some(r) = b.iter_mut().find(|r| r["algoClOrdId"] == cl) {
                    if let Some(px) = c.body.get("newSlTriggerPx") {
                        r["slTriggerPx"] = px.clone();
                    }
                }
                Some(ok(json!([{"sCode": "0"}])))
            }
            _ => None,
        }
    }
}

#[test]
fn t16_t17_stop_and_take_profit_are_one_full_position_algo() {
    let (core, wire) = harness(algo_book("live"));
    let c = global();
    let (stop, tp) = block(core.place_protection_pair(&c, "BTCUSDT", true, 46_000.04, 49_000.06)).unwrap();
    assert_eq!(tp, stop + 1);
    assert_eq!(stop % 10, 0);
    let algos = wire.posts("/api/v5/trade/order-algo");
    assert_eq!(algos.len(), 1, "never two closeFraction algos for one position");
    let a = &algos[0];
    assert_eq!(a["ordType"], json!("oco"));
    assert_eq!(a["side"], json!("sell"));
    assert_eq!((&a["closeFraction"], &a["reduceOnly"], &a["cxlOnClosePos"]), (&json!("1"), &json!(true), &json!(true)));
    assert_eq!((&a["slTriggerPx"], &a["tpTriggerPx"]), (&json!("46000"), &json!("49000.1")), "printed at the tick");
    assert_eq!((&a["slOrdPx"], &a["tpOrdPx"]), (&json!("-1"), &json!("-1")), "market execution");
    assert_eq!((&a["slTriggerPxType"], &a["tpTriggerPxType"]), (&json!("last"), &json!("last")), "owner: last price");
    assert_eq!(a["tdMode"], json!("isolated"));
    assert!(a.get("sz").is_none());
    assert_eq!(a["algoClOrdId"], json!(algo_cl(stop)));
    assert_eq!(block(core.algo_status(&c, "BTCUSDT", stop)).unwrap(), "NEW");
    assert_eq!(block(core.algo_status(&c, "BTCUSDT", tp)).unwrap(), "NEW");
    // The stop alone is a conditional algo, same flags.
    let id = block(core.place_protective(&c, "BTCUSDT", false, Protective::Stop, 49_500.0)).unwrap();
    let a = &wire.posts("/api/v5/trade/order-algo")[1];
    assert_eq!((&a["ordType"], &a["side"], &a["cxlOnClosePos"]), (&json!("conditional"), &json!("buy"), &json!(true)));
    assert_ne!(id, stop);
    // A take-profit alone is not placed beside the stop (51088 by design).
    assert!(matches!(block(core.place_protective(&c, "BTCUSDT", true, Protective::TakeProfit, 49_000.0)), Err(E::Rejected { code: 51088, .. })));
}

#[test]
fn an_algo_that_does_not_read_back_live_is_not_a_stop() {
    let (core, _) = harness(algo_book("order_failed"));
    let err = block(core.place_protective(&global(), "BTCUSDT", true, Protective::Stop, 46_000.0)).unwrap_err();
    assert!(matches!(err, E::Rejected { .. }), "{err:?}");
}

#[test]
fn t18_an_order_failed_algo_reads_failed_and_the_engine_flattens() {
    use crate::bot::engine::protect_check::{protective_state, ProtectiveState};
    let (core, _) = harness(|c| (c.path == "/api/v5/trade/order-algo").then(|| {
        ok(json!([{"algoId": "1", "algoClOrdId": c.q("algoClOrdId"), "ordType": "conditional", "state": "order_failed", "slTriggerPx": "46000", "actualSide": "sl", "failCode": "51008"}]))
    }));
    let st = block(core.algo_status(&global(), "BTCUSDT", 17_966_871_660_000));
    assert_eq!(st.as_deref(), Ok("FAILED"));
    assert_eq!(protective_state(&st), ProtectiveState::Failed, "the stop fired and did not close: no protection");
    assert!(crate::bot::strategy_live::stop_gone("FAILED"), "the strategy bots read it as gone too");
}

#[test]
fn the_51088_path_moves_our_own_algo_and_leaves_a_foreign_one() {
    let ours_cl = "ap17966871650000";
    let (core, wire) = harness(move |c| match c.path.as_str() {
        "/api/v5/trade/order-algo" if c.method == WireMethod::Post => Some(item_fail("51088", "You can only place 1 TP/SL order to close an entire position")),
        "/api/v5/trade/orders-algo-pending" if c.q("ordType") == Some("conditional,oco") => {
            Some(ok(json!([{"algoId": "5", "algoClOrdId": ours_cl, "instId": "BTC-USDT-SWAP", "ordType": "conditional", "state": "live", "slTriggerPx": "46000", "closeFraction": "1"}])))
        }
        "/api/v5/trade/amend-algos" => Some(ok(json!([{"sCode": "0"}]))),
        "/api/v5/trade/order-algo" => Some(ok(json!([{"algoId": "5", "algoClOrdId": ours_cl, "ordType": "conditional", "state": "live", "slTriggerPx": "45500", "closeFraction": "1"}]))),
        _ => None,
    });
    let id = block(core.place_protective(&global(), "BTCUSDT", true, Protective::Stop, 45_500.0)).unwrap();
    assert_eq!(id, 17_966_871_650_000, "ours: moved, its id kept");
    assert_eq!(wire.posts("/api/v5/trade/amend-algos")[0]["newSlTriggerPx"], json!("45500"));

    let (core, wire) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/order-algo" if c.method == WireMethod::Post => Some(item_fail("51088", "You can only place 1 TP/SL order to close an entire position")),
        "/api/v5/trade/orders-algo-pending" if c.q("ordType") == Some("conditional,oco") => {
            Some(ok(json!([{"algoId": "6", "algoClOrdId": "", "instId": "BTC-USDT-SWAP", "ordType": "conditional", "state": "live", "slTriggerPx": "44000", "closeFraction": "1"}])))
        }
        _ => None,
    });
    let err = block(core.place_protective(&global(), "BTCUSDT", true, Protective::Stop, 45_500.0)).unwrap_err();
    assert!(matches!(err, E::Rejected { code: 51088, .. }), "{err:?}");
    assert!(wire.posts("/api/v5/trade/amend-algos").is_empty(), "the user's own algo is not touched");
}

#[test]
fn t20_a_breakeven_amend_counts_only_at_the_new_level() {
    // Refused, but the level is already there: success.
    let (core, _) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/amend-algos" => Some(item_fail("51000", "Parameter newSlTriggerPx error")),
        "/api/v5/trade/order-algo" => Some(ok(json!([{"algoId": "5", "algoClOrdId": c.q("algoClOrdId"), "ordType": "oco", "state": "live", "slTriggerPx": "47590", "tpTriggerPx": "49000"}]))),
        _ => None,
    });
    assert_eq!(block(core.move_stop(&global(), "BTCUSDT", 170, 47_590.0)), Ok(170));
    // Refused, still at the old level: the error.
    let (core, _) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/amend-algos" => Some(item_fail("51000", "Parameter newSlTriggerPx error")),
        "/api/v5/trade/order-algo" => Some(ok(json!([{"algoId": "5", "algoClOrdId": c.q("algoClOrdId"), "ordType": "oco", "state": "live", "slTriggerPx": "46000", "tpTriggerPx": "49000"}]))),
        _ => None,
    });
    assert!(matches!(block(core.move_stop(&global(), "BTCUSDT", 170, 47_590.0)), Err(E::Rejected { code: 51000, .. })));
    // Accepted: the same algo, the same id.
    let (core, wire) = harness(algo_book("live"));
    let id = block(core.place_protective(&global(), "BTCUSDT", true, Protective::Stop, 46_000.0)).unwrap();
    assert_eq!(block(core.move_stop(&global(), "BTCUSDT", id, 47_590.0)), Ok(id));
    assert_eq!(wire.posts("/api/v5/trade/amend-algos")[0]["algoClOrdId"], json!(algo_cl(id)));
}

#[test]
fn cancelling_the_take_profit_of_a_pair_keeps_the_stop() {
    let (core, wire) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/order-algo" => Some(ok(json!([{"algoId": "5", "algoClOrdId": c.q("algoClOrdId"), "ordType": "oco", "state": "live", "slTriggerPx": "46000", "tpTriggerPx": "49000"}]))),
        "/api/v5/trade/amend-algos" | "/api/v5/trade/cancel-algos" => Some(ok(json!([{"sCode": "0"}]))),
        _ => None,
    });
    let _ = block(core.cancel_protective(&global(), "BTCUSDT", 171));
    assert!(wire.posts("/api/v5/trade/cancel-algos").is_empty(), "the stop stays");
    assert_eq!(wire.posts("/api/v5/trade/amend-algos")[0]["newTpTriggerPx"], json!("0"));
    block(core.cancel_protective(&global(), "BTCUSDT", 170)).unwrap();
    assert_eq!(wire.posts("/api/v5/trade/cancel-algos"), [json!([{"instId": "BTC-USDT-SWAP", "algoId": "5"}])]);
    // Gone already: settled the way the engine expects.
    let (core, _) = harness(|c| (c.path == "/api/v5/trade/order-algo").then(|| fail("51603", "Order does not exist")));
    let gone = block(core.cancel_protective(&global(), "BTCUSDT", 170));
    assert!(crate::bot::engine::live_close::leftover_settled(&gone));
}

// ---- open orders, sweep, reconcile ---------------------------------------------

#[test]
fn a_protected_okx_position_never_reads_as_no_open_order() {
    // The app's stop is a conditional (or, with a take-profit, oco) algo with
    // closeFraction=1; it rests only in orders-algo-pending, never in
    // orders-pending.
    for ord_type in ["conditional", "oco"] {
        let (core, _) = harness(move |c| match c.path.as_str() {
            "/api/v5/trade/orders-algo-pending" if c.q("ordType") == Some("conditional,oco") => Some(ok(json!([
                {"algoId": "5", "algoClOrdId": "as17966871660001", "instId": "BTC-USDT-SWAP", "ordType": ord_type, "state": "live", "slTriggerPx": "46000", "slTriggerPxType": "last", "closeFraction": "1"}
            ]))),
            _ => None,
        });
        assert_eq!(block(core.open_order_count(&global(), "BTCUSDT")).unwrap(), 1, "{ord_type}");
    }
}

#[test]
fn the_sweep_cancels_orders_and_algos_in_batches() {
    let swept = Arc::new(AtomicU64::new(0));
    let s = swept.clone();
    let (core, wire) = harness(move |c| match c.path.as_str() {
        "/api/v5/trade/orders-pending" if s.load(Ordering::SeqCst) == 0 => Some(ok(json!([{"ordId": "1"}, {"ordId": "2"}]))),
        "/api/v5/trade/orders-algo-pending" if s.load(Ordering::SeqCst) == 0 && c.q("ordType") == Some("conditional,oco") => {
            Some(ok(Value::Array((0..12).map(|i| json!({"algoId": i.to_string(), "algoClOrdId": "", "ordType": "conditional", "state": "live"})).collect())))
        }
        "/api/v5/trade/cancel-batch-orders" => Some(ok(json!([]))),
        "/api/v5/trade/cancel-algos" => {
            s.store(1, Ordering::SeqCst);
            Some(ok(json!([])))
        }
        _ => None,
    });
    assert_eq!(block(core.open_order_count(&global(), "BTCUSDT")).unwrap(), 14);
    block(core.cancel_symbol_orders(&global(), "BTCUSDT")).unwrap();
    let algo_batches = wire.posts("/api/v5/trade/cancel-algos");
    assert_eq!(algo_batches.iter().map(|b| b.as_array().unwrap().len()).collect::<Vec<_>>(), [10, 2]);
    assert_eq!(wire.posts("/api/v5/trade/cancel-batch-orders")[0].as_array().unwrap().len(), 2);
}

#[test]
fn t21_reconcile_finds_our_entry_by_its_32_character_id() {
    use crate::bot::engine::reconcile::{is_own_client_id, own_entry_id};
    let sig = "5ded7193-2335-436c-ba17-9bd2b5f8e87e";
    let stored = own_entry_id("okx", sig);
    assert_eq!(stored, "ae5ded71932335436cba179bd2b5f8e8");
    assert!(is_own_client_id(&stored, &[]));
    let (core, _) = harness(move |c| match c.path.as_str() {
        "/api/v5/trade/orders-history" => Some(ok(json!([
            {"ordId": "2", "clOrdId": "ar1796687166000000", "side": "sell", "state": "filled", "avgPx": "47600", "accFillSz": "0.1", "reduceOnly": "true", "uTime": "1796687167000"},
            {"ordId": "1", "clOrdId": "ae5ded71932335436cba179bd2b5f8e8", "side": "buy", "state": "filled", "avgPx": "47590", "accFillSz": "0.1", "reduceOnly": "false", "uTime": "1796687166000"},
        ]))),
        _ => None,
    });
    let rows = block(core.recent_orders(&global(), "BTCUSDT")).unwrap();
    let ours = rows.iter().find(|o| o.client_order_id == stored).expect("found by the stored id");
    assert!(ours.buy && !ours.reducing && ours.status == "FILLED" && ours.executed_qty == 0.001);
    assert_eq!(rows.last().unwrap().client_order_id, "ar1796687166000000", "oldest first, like Binance");
}

#[test]
fn fills_and_funding_are_read_and_paged() {
    let (core, wire) = harness(|c| match c.path.as_str() {
        "/api/v5/trade/fills-history" => Some(ok(json!([{"instId": "BTC-USDT-SWAP", "tradeId": "1", "ordId": "5", "side": "buy", "fillPx": "47590", "fillSz": "0.1", "fee": "-0.0238", "feeCcy": "USDT", "fillTime": "1796687166000", "billId": "77"}]))),
        "/api/v5/account/bills-archive" => Some(ok(json!([
            {"instId": "BTC-USDT-SWAP", "subType": "173", "pnl": "-0.02", "billId": "3"},
            {"instId": "BTC-USDT-SWAP", "subType": "174", "pnl": "0.005", "billId": "2"},
        ]))),
        _ => None,
    });
    let t = block(core.user_trades(&global(), "BTCUSDT", T0)).unwrap();
    assert_eq!(t.len(), 1);
    assert!((t[0].commission - 0.0238).abs() < 1e-12);
    let f = block(core.funding_usdt(&global(), "BTCUSDT", T0)).unwrap();
    assert!((f + 0.015).abs() < 1e-12);
    assert!(wire.sent().iter().any(|r| r.url.contains("fills-history?instType=SWAP&instId=BTC-USDT-SWAP&begin=")));
}

#[test]
fn the_account_reads_in_base_coin() {
    let (core, _) = harness(|c| (c.path == "/api/v5/account/positions").then(|| {
        ok(json!([{"instId": "ETH-USDT-SWAP", "pos": "-3", "avgPx": "1450.7", "upl": "-0.4", "mgnMode": "isolated", "posSide": "net"}]))
    }));
    let acc = block(core.futures_account(&global())).unwrap();
    assert_eq!(acc.positions.len(), 1);
    assert_eq!((acc.positions[0].symbol.as_str(), acc.positions[0].position_amt), ("ETHUSDT", -0.3));
    assert!(!block(core.hedge_mode(&global())).unwrap());
}

#[test]
fn ids_are_unique_and_pairs_share_one_algo() {
    let (core, _) = harness(|_| None);
    let a = core.next_algo_id();
    let b = core.next_algo_id();
    assert!(b > a && a % 10 == 0 && b % 10 == 0);
    assert_eq!(algo_cl(a + 1), algo_cl(a));
    assert_eq!(algo_id_of(&algo_cl(a)), Some(a));
    assert!(algo_cl(a).len() <= 32);
    assert!(is_tp_leg(a + 1) && !is_tp_leg(a));
}

/// The venue dry run reads OKX through this client (0.4.1: ccxt's OKX
/// client is gone): price, position and the stop as OKX holds them.
#[test]
fn dry_run_read_backs_come_from_the_native_client() {
    let book = algo_book("live");
    let (core, wire) = harness(move |c| match c.path.as_str() {
        "/api/v5/public/mark-price" => {
            assert_eq!((c.q("instType"), c.q("instId")), (Some("SWAP"), Some("BTC-USDT-SWAP")));
            Some(ok(json!([{"instType": "SWAP", "instId": "BTC-USDT-SWAP", "markPx": "97012.3", "ts": "1"}])))
        }
        "/api/v5/account/positions" => Some(ok(json!([{"instId": "BTC-USDT-SWAP", "pos": "3", "avgPx": "97000", "upl": "0", "mgnMode": "isolated", "posSide": "net"}]))),
        _ => book(c),
    });
    let c = global();
    assert_eq!(block(core.last_price("BTCUSDT")).unwrap(), 97_012.3);
    let d = block(core.position_detail(&c, "BTCUSDT")).unwrap().unwrap();
    assert_eq!((d.contracts, d.contract_size, d.entry), (3.0, 0.01, 97_000.0));
    assert!((d.base - 0.03).abs() < 1e-12);
    assert_eq!(block(core.position_detail(&c, "ETHUSDT")).unwrap(), None);
    let id = block(core.place_protective(&c, "BTCUSDT", true, Protective::Stop, 95_000.0)).unwrap();
    let st = block(core.stop_detail(&c, "BTCUSDT", id)).unwrap().unwrap();
    assert_eq!((st.trigger, st.amount_base, st.closes_position, st.reduce_only), (95_000.0, None, true, true));
    assert_eq!(block(core.stop_detail(&c, "BTCUSDT", id + 1)).unwrap(), None, "no take-profit leg on a stop-only algo");
    assert_eq!(block(core.stop_detail(&c, "BTCUSDT", id + 10)).unwrap(), None, "no such algo");
    // Read-only: nothing but the stop placement was posted.
    assert_eq!(wire.sent().iter().filter(|r| r.method == WireMethod::Post).count(), 1);
}

#[test]
fn a_fired_or_cancelled_algo_is_no_stop_detail() {
    let a = |state: &str| parse::algos(&[json!({"algoId": "9", "algoClOrdId": "ap10", "state": state, "slTriggerPx": "95000", "closeFraction": "1"})]).remove(0);
    assert!(stop_detail_of(&a("live"), false).is_some());
    for state in ["effective", "canceled", "order_failed"] {
        assert_eq!(stop_detail_of(&a(state), false), None, "{state}");
    }
}
