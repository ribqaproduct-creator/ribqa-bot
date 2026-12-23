//! Scripted-wire tests of the Hyperliquid order path. Nothing here reaches
//! the network: the wire answers from a script in the docs' shapes, and its
//! clock is virtual (a `sleep` moves it). No real key: the SDK's test key.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::http::{Transport, TESTNET_BASE};
use super::rules::fixtures::META;
use super::*;
use crate::exchange::venue::okx::http::{Wire, WireFail, WireReply, WireRequest};
use crate::vault::model::{CredentialPermission, KeyType};

const T0: u64 = 1_796_687_166_000;
/// The Python SDK's test key and its address.
const AGENT_KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";
const AGENT: &str = "0x14791697260e4c9a71f18484c9f997b308e59325";
const WALLET: &str = "0x1719884eb866cb12b2287399b15f7db5e7d775ea";

type Handler = dyn Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync;

/// One request as the script sees it: the path, the info type or the
/// action, and the virtual time.
pub struct Call {
    pub path: String,
    pub body: Value,
    pub now: u64,
}

impl Call {
    fn info(&self) -> Option<&str> {
        (self.path == "/info").then(|| self.body["type"].as_str()).flatten()
    }
    fn action(&self) -> Option<&str> {
        (self.path == "/exchange").then(|| self.body["action"]["type"].as_str()).flatten()
    }
}

struct Inner {
    now: AtomicU64,
    log: Mutex<Vec<(String, Value, u64)>>,
    handler: Box<Handler>,
}

#[derive(Clone)]
struct Fake(Arc<Inner>);

impl Wire for Fake {
    fn send(&self, req: WireRequest) -> impl Future<Output = Result<WireReply, WireFail>> + Send {
        let path = req.url.strip_prefix(TESTNET_BASE).unwrap_or(&req.url).to_string();
        let call = Call { path, body: serde_json::from_str(&req.body).unwrap_or(Value::Null), now: self.0.now.load(Ordering::SeqCst) };
        self.0.log.lock().unwrap().push((call.path.clone(), call.body.clone(), call.now));
        let out = (self.0.handler)(&call).unwrap_or_else(|| defaults(&call));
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

impl Fake {
    fn actions(&self, kind: &str) -> Vec<Value> {
        self.0.log.lock().unwrap().iter().filter(|(p, b, _)| p == "/exchange" && b["action"]["type"] == kind).map(|(_, b, _)| b.clone()).collect()
    }
    fn infos(&self, kind: &str) -> usize {
        self.0.log.lock().unwrap().iter().filter(|(p, b, _)| p == "/info" && b["type"] == kind).count()
    }
}

fn ok(v: Value) -> Option<Result<WireReply, WireFail>> {
    Some(Ok(WireReply { status: 200, retry_after: None, body: v.to_string() }))
}

fn statuses(kind: &str, st: Value) -> Option<Result<WireReply, WireFail>> {
    ok(json!({"status": "ok", "response": {"type": kind, "data": {"statuses": [st]}}}))
}

/// `orderStatus` of a resting positionTpsl stop (docs' shape).
fn stop_row(cloid: &str, trigger: &str, status: &str) -> Value {
    json!({"status": "order", "order": {"order": {
        "coin": "BTC", "side": "A", "limitPx": "85000", "sz": "0.0", "oid": 9001, "timestamp": T0,
        "triggerCondition": "Price below 95000", "isTrigger": true, "triggerPx": trigger, "children": [],
        "isPositionTpsl": true, "reduceOnly": true, "orderType": "Stop Market", "origSz": "0.0",
        "tif": null, "cloid": cloid
    }, "status": status, "statusTimestamp": T0}})
}

/// A quiet account on the testnet: an approved agent, no positions, no
/// orders.
fn defaults(c: &Call) -> Result<WireReply, WireFail> {
    let v = match c.info() {
        Some("metaAndAssetCtxs") => serde_json::from_str(META).unwrap(),
        Some("allMids") => json!({"BTC": "95000.0", "ETH": "3456.65"}),
        Some("userRole") if c.body["user"] == AGENT => json!({"role": "agent", "data": {"user": WALLET}}),
        Some("userRole") => json!({"role": "user"}),
        Some("extraAgents") => json!([{"name": "ribqa", "address": AGENT, "validUntil": T0 + 86_400_000}]),
        Some("clearinghouseState") => json!({"assetPositions": [], "marginSummary": {"accountValue": "1000.0"}, "withdrawable": "1000.0"}),
        Some("frontendOpenOrders") | Some("userFills") | Some("historicalOrders") | Some("userFillsByTime") => json!([]),
        Some("activeAssetData") => json!({"user": WALLET, "coin": "BTC", "leverage": {"type": "isolated", "value": 5}}),
        Some("orderStatus") => json!({"status": "unknownOid"}),
        _ => match c.action() {
            Some("updateLeverage") => json!({"status": "ok", "response": {"type": "default"}}),
            other => panic!("unscripted {} {:?} {}", c.path, other, c.body),
        },
    };
    Ok(WireReply { status: 200, retry_after: None, body: v.to_string() })
}

fn harness(script: impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync + 'static) -> (HlCore<Fake>, Fake) {
    let fake = Fake(Arc::new(Inner { now: AtomicU64::new(T0), log: Mutex::new(Vec::new()), handler: Box::new(script) }));
    (HlCore::new(Transport::new(fake.clone(), TESTNET_BASE)), fake)
}

fn cred_with(wallet: &str, key: &str) -> ExchangeCredential {
    ExchangeCredential {
        exchange_id: "hyperliquid".into(),
        label: "main".into(),
        api_key: wallet.into(),
        api_secret: key.into(),
        passphrase: None,
        permission: CredentialPermission::TradeOnly,
        added_at: 0,
        updated_at: None,
        key_type: KeyType::default(),
        exchange_created_at: None,
        ip_restricted: None,
        region: None,
    }
}

fn cred() -> ExchangeCredential {
    cred_with(WALLET, AGENT_KEY)
}

fn block<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

fn order_of(body: &Value) -> &Value {
    &body["action"]["orders"][0]
}

// ---- key ------------------------------------------------------------------

#[test]
fn an_approved_api_wallet_passes_the_key_check() {
    let (core, fake) = harness(|_| None);
    let f = block(core.key_check(&cred())).unwrap();
    assert_eq!(f, KeyFacts { agent: AGENT.into(), refusal: None });
    // Read-only: nothing was signed.
    assert!(fake.0.log.lock().unwrap().iter().all(|(p, _, _)| p == "/info"));
}

#[test]
fn the_key_check_refuses_what_must_not_trade() {
    // The wallet's own key: its address is the wallet.
    let (core, _) = harness(|_| None);
    assert_eq!(block(core.key_check(&cred_with(AGENT, AGENT_KEY))).unwrap().refusal, Some(MAIN_WALLET_KEY));
    // Some account's own key (role "user").
    let (core, _) = harness(|c| (c.info() == Some("userRole")).then(|| ok(json!({"role": "user"}))).flatten());
    assert_eq!(block(core.key_check(&cred())).unwrap().refusal, Some(MAIN_WALLET_KEY));
    // An agent of another account, or no agent at all.
    let (core, _) = harness(|c| {
        (c.info() == Some("userRole") && c.body["user"] == AGENT).then(|| ok(json!({"role": "agent", "data": {"user": "0x000000000000000000000000000000000000dead"}}))).flatten()
    });
    assert_eq!(block(core.key_check(&cred())).unwrap().refusal, Some(AGENT_NOT_APPROVED));
    let (core, _) = harness(|c| (c.info() == Some("userRole") && c.body["user"] == AGENT).then(|| ok(json!({"role": "missing"}))).flatten());
    assert_eq!(block(core.key_check(&cred())).unwrap().refusal, Some(AGENT_NOT_APPROVED));
    // Expired.
    let (core, _) = harness(|c| (c.info() == Some("extraAgents")).then(|| ok(json!([{"name": "x", "address": AGENT, "validUntil": T0 - 1}]))).flatten());
    assert_eq!(block(core.key_check(&cred())).unwrap().refusal, Some(AGENT_EXPIRED));
    // A vault or sub-account address.
    let (core, _) = harness(|c| (c.info() == Some("userRole") && c.body["user"] == WALLET).then(|| ok(json!({"role": "vault"}))).flatten());
    assert_eq!(block(core.key_check(&cred())).unwrap().refusal, Some(WALLET_NOT_USER));
    // Malformed, refused before anything is sent.
    let (core, fake) = harness(|_| None);
    assert_eq!(block(core.key_check(&cred_with("0x123", AGENT_KEY))).unwrap().refusal, Some(WALLET_MALFORMED));
    assert_eq!(block(core.key_check(&cred_with(WALLET, "not a key"))).unwrap().refusal, Some(KEY_MALFORMED));
    assert!(fake.0.log.lock().unwrap().is_empty());
    // An unreachable exchange is not a verdict.
    let (core, _) = harness(|_| Some(Err(WireFail::Connect)));
    assert_eq!(block(core.key_check(&cred())), Err(E::NetworkUnavailable));
}

#[test]
fn an_entry_is_refused_when_the_key_no_longer_checks() {
    let (core, fake) = harness(|c| (c.info() == Some("userRole") && c.body["user"] == AGENT).then(|| ok(json!({"role": "missing"}))).flatten());
    let r = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig1"));
    assert_eq!(r, Err(E::Rejected { code: CODE_PREFLIGHT, msg: AGENT_NOT_APPROVED.into() }));
    assert!(fake.actions("order").is_empty());
}

// ---- entries and M8 -----------------------------------------------------------

#[test]
fn an_entry_is_an_ioc_limit_through_the_mid_with_our_cloid_and_a_deadline() {
    let (core, fake) = harness(|c| match c.action() {
        Some("order") => statuses("order", json!({"filled": {"totalSz": "0.002", "avgPx": "95010.0", "oid": 77}})),
        _ => None,
    });
    let fill = block(core.open_market(&cred(), "BTCUSDT", true, 0.002109, "ae5ded71932335436cba179bd2b5f8e87e")).unwrap();
    assert_eq!(fill, OrderFill { order_id: 77, avg_price: 95010.0, executed_qty: 0.002 });
    let sent = fake.actions("order");
    assert_eq!(sent.len(), 1);
    let o = order_of(&sent[0]);
    assert_eq!(o["a"], 0, "BTC is asset 0");
    assert_eq!(o["b"], true);
    assert_eq!(o["p"], "99750", "mid 95000 + 5%, 5 significant figures");
    assert_eq!(o["s"], "0.0021", "szDecimals 5");
    assert_eq!(o["r"], false);
    assert_eq!(o["t"], json!({"limit": {"tif": "Ioc"}}));
    assert_eq!(o["c"], cloid_for("ae5ded71932335436cba179bd2b5f8e87e"));
    assert_eq!(sent[0]["action"]["grouping"], "na");
    assert_eq!(sent[0]["vaultAddress"], Value::Null);
    let exp = sent[0]["expiresAfter"].as_u64().unwrap();
    let nonce = sent[0]["nonce"].as_u64().unwrap();
    assert!(exp > nonce && exp <= nonce + http::EXP_WINDOW_MS + 5);
    // The signature recovers to the API wallet over exactly these bytes.
    let action = order_action(
        order_wire(0, true, "99750", "0.0021", false, ioc(), &cloid_for("ae5ded71932335436cba179bd2b5f8e87e")),
        "na",
    );
    let key = sign::signing_key(AGENT_KEY).unwrap();
    let want = sign::sign_l1_action(&key, &action, nonce, Some(exp), false);
    assert_eq!(sent[0]["signature"], want.to_json(), "testnet source \"b\", expiresAfter signed");
}

#[test]
fn a_connect_failure_before_sending_is_never_sent() {
    let (core, fake) = harness(|c| (c.path == "/exchange").then_some(Err(WireFail::Connect)));
    let r = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig2"));
    assert_eq!(r, Err(E::NetworkUnavailable));
    assert_eq!(fake.infos("orderStatus"), 0, "nothing to look up: nothing left the app");
}

#[test]
fn a_lost_reply_waits_past_the_deadline_then_unknown_oid_means_never_placed() {
    let (core, fake) = harness(|c| match c.action() {
        Some("order") => Some(Err(WireFail::AfterSend)),
        _ => None,
    });
    let r = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig3"));
    assert!(matches!(r, Err(E::Rejected { code: CODE_EXPIRED_UNPLACED, .. })), "{r:?}");
    assert_eq!(fake.actions("order").len(), 1, "never sent again");
    let log = fake.0.log.lock().unwrap();
    let exp = log.iter().find(|(p, _, _)| p == "/exchange").unwrap().1["expiresAfter"].as_u64().unwrap();
    let looked = log.iter().find(|(p, b, _)| p == "/info" && b["type"] == "orderStatus").unwrap();
    assert!(looked.2 > exp + EXP_GRACE_MS, "looked up only after the deadline");
    assert_eq!(looked.1["oid"], cloid_for("aesig3"), "by cloid");
}

#[test]
fn a_lost_reply_whose_order_filled_returns_the_fill() {
    let cl = cloid_for("aesig4");
    let cl2 = cl.clone();
    let (core, fake) = harness(move |c| match (c.action(), c.info()) {
        (Some("order"), _) => Some(Err(WireFail::AfterSend)),
        (_, Some("orderStatus")) => ok(json!({"status": "order", "order": {"order": {
            "coin": "BTC", "side": "B", "limitPx": "99750", "sz": "0.0", "oid": 78, "timestamp": T0,
            "isTrigger": false, "triggerPx": "0.0", "reduceOnly": false, "origSz": "0.002", "cloid": cl2
        }, "status": "filled", "statusTimestamp": T0}})),
        (_, Some("userFills")) => ok(json!([
            {"coin": "BTC", "px": "95000.0", "sz": "0.001", "side": "B", "time": T0, "oid": 78, "tid": 1, "fee": "0.04", "feeToken": "USDC"},
            {"coin": "BTC", "px": "95020.0", "sz": "0.001", "side": "B", "time": T0, "oid": 78, "tid": 2, "fee": "0.04", "feeToken": "USDC"}
        ])),
        _ => None,
    });
    let f = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig4")).unwrap();
    assert_eq!((f.order_id, f.executed_qty), (78, 0.002));
    assert!((f.avg_price - 95010.0).abs() < 1e-9);
    assert_eq!(fake.actions("order").len(), 1);
    let _ = cl;
}

#[test]
fn a_lookup_before_the_deadline_is_not_yet_expired() {
    let (core, _) = harness(|c| match c.action() {
        Some("order") => Some(Err(WireFail::AfterSend)),
        _ => None,
    });
    // Unknown to this session: plain "does not exist".
    assert!(matches!(block(core.order_by_client_id(&cred(), "BTCUSDT", "aeother")), Err(E::Rejected { code: -2013, .. })));
    let _ = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig5"));
    assert_eq!(block(core.order_by_client_id(&cred(), "BTCUSDT", "aesig5")).unwrap().status, "EXPIRED");
}

#[test]
fn an_entry_that_opens_cross_is_closed_and_entries_stop() {
    let (core, fake) = harness(|c| match (c.action(), c.info()) {
        (Some("order"), _) => statuses("order", json!({"filled": {"totalSz": "0.002", "avgPx": "95000.0", "oid": 80}})),
        (_, Some("clearinghouseState")) => ok(json!({"assetPositions": [{"type": "oneWay", "position": {
            "coin": "BTC", "szi": "0.002", "entryPx": "95000.0", "unrealizedPnl": "0.0", "leverage": {"type": "cross", "value": 5}
        }}], "marginSummary": {"accountValue": "1000.0"}, "withdrawable": "900.0"})),
        _ => None,
    });
    let r = block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig6"));
    assert!(matches!(r, Err(E::Rejected { code: CODE_ISOLATED_REFUSED, .. })), "{r:?}");
    let sent = fake.actions("order");
    assert_eq!(sent.len(), 2, "the entry and its close");
    assert_eq!(order_of(&sent[1])["r"], true);
    assert_eq!(order_of(&sent[1])["b"], false);
    assert!(core.isolated_refused());
    assert!(matches!(block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig7")), Err(E::Rejected { code: CODE_ISOLATED_REFUSED, .. })));
}

#[test]
fn leverage_is_set_isolated_and_read_back() {
    let (core, fake) = harness(|_| None);
    block(core.set_leverage(&cred(), "ETHUSDT", 5)).unwrap();
    let a = &fake.actions("updateLeverage")[0]["action"];
    assert_eq!(a, &json!({"type": "updateLeverage", "asset": 1, "isCross": false, "leverage": 5}));
    assert!(matches!(block(core.set_leverage(&cred(), "ETHUSDT", 26)), Err(E::Rejected { code: -4028, .. })), "above ETH's 25x");
    let (core, _) = harness(|c| (c.info() == Some("activeAssetData")).then(|| ok(json!({"leverage": {"type": "cross", "value": 5}}))).flatten());
    assert!(matches!(block(core.set_leverage(&cred(), "ETHUSDT", 5)), Err(E::Rejected { code: CODE_ISOLATED_REFUSED, .. })));
}

#[test]
fn a_rate_limit_holds_openings_but_not_protection() {
    let (core, fake) = harness(|c| match c.action() {
        Some("order") => Some(Ok(WireReply { status: 429, retry_after: None, body: String::new() })),
        _ => None,
    });
    assert_eq!(block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig8")), Err(E::RateLimited));
    assert_eq!(block(core.open_market(&cred(), "BTCUSDT", true, 0.002, "aesig9")), Err(E::RateLimited));
    assert_eq!(fake.actions("order").len(), 1, "the second opening is held here");
    // A close still goes out.
    let _ = block(core.reduce_market(&cred(), "BTCUSDT", true, 0.002));
    assert_eq!(fake.actions("order").len(), 2);
}

// ---- protection -------------------------------------------------------------

fn protected(trigger: &'static str) -> impl Fn(&Call) -> Option<Result<WireReply, WireFail>> + Send + Sync + 'static {
    move |c| match (c.action(), c.info()) {
        (Some("order"), _) => statuses("order", json!("waitingForTrigger")),
        (_, Some("orderStatus")) => ok(stop_row(c.body["oid"].as_str().unwrap(), trigger, "open")),
        _ => None,
    }
}

#[test]
fn a_stop_closes_the_whole_position_on_mark_and_reads_back() {
    let (core, fake) = harness(protected("94000"));
    let id = block(core.place_protective(&cred(), "BTCUSDT", true, Protective::Stop, 94_000.2)).unwrap();
    let sent = fake.actions("order");
    assert_eq!(sent[0]["action"]["grouping"], "positionTpsl");
    let o = order_of(&sent[0]);
    assert_eq!(o["b"], false, "a long's stop sells");
    assert_eq!(o["s"], "0", "the whole position");
    assert_eq!(o["r"], true);
    assert_eq!(o["p"], "84600", "10% through the trigger");
    assert_eq!(o["t"], json!({"trigger": {"isMarket": true, "triggerPx": "94000", "tpsl": "sl"}}));
    assert_eq!(o["c"], protective_cloid(id));
    assert!(sent[0].get("expiresAfter").is_none());
    assert_eq!(block(core.algo_read(&cred(), "BTCUSDT", id)).unwrap(), ("NEW".to_string(), Some(94_000.0)));
    let d = block(core.stop_detail(&cred(), "BTCUSDT", id)).unwrap().unwrap();
    assert!(d.closes_position && d.reduce_only && d.amount_base.is_none());
}

#[test]
fn a_stop_not_at_its_level_does_not_count() {
    let (core, _) = harness(protected("93000"));
    assert!(block(core.place_protective(&cred(), "BTCUSDT", true, Protective::Stop, 94_000.0)).is_err());
    let (core, _) = harness(|c| match (c.action(), c.info()) {
        (Some("order"), _) => statuses("order", json!({"error": "Invalid TP/SL price."})),
        _ => None,
    });
    assert!(matches!(block(core.place_protective(&cred(), "BTCUSDT", true, Protective::Stop, 96_000.0)), Err(E::Rejected { code: -2021, .. })));
}

#[test]
fn a_protected_position_never_reads_no_open_order() {
    let (core, _) = harness(|c| {
        (c.info() == Some("frontendOpenOrders")).then(|| {
            ok(json!([
                {"coin": "BTC", "isPositionTpsl": true, "isTrigger": true, "limitPx": "84600", "oid": 9001, "orderType": "Stop Market",
                 "origSz": "0.0", "reduceOnly": true, "side": "A", "sz": "0.0", "timestamp": T0, "triggerCondition": "Price below 94000", "triggerPx": "94000"},
                {"coin": "ETH", "isPositionTpsl": false, "isTrigger": false, "limitPx": "3000", "oid": 9002, "orderType": "Limit",
                 "origSz": "0.1", "reduceOnly": false, "side": "B", "sz": "0.1", "timestamp": T0, "triggerCondition": "N/A", "triggerPx": "0.0"}
            ]))
        })
        .flatten()
    });
    assert_eq!(block(core.open_order_count(&cred(), "BTCUSDT")).unwrap(), 1, "the trigger order counts");
    assert_eq!(block(core.open_order_count(&cred(), "ETHUSDT")).unwrap(), 1);
}

#[test]
fn a_stop_moves_in_place_and_keeps_its_id() {
    let level = Arc::new(Mutex::new("94000".to_string()));
    let l2 = level.clone();
    let (core, fake) = harness(move |c| match (c.action(), c.info()) {
        (Some("modify"), _) => {
            *l2.lock().unwrap() = c.body["action"]["order"]["t"]["trigger"]["triggerPx"].as_str().unwrap().to_string();
            ok(json!({"status": "ok", "response": {"type": "default"}}))
        }
        (_, Some("orderStatus")) => ok(stop_row(c.body["oid"].as_str().unwrap(), &l2.lock().unwrap(), "open")),
        _ => None,
    });
    let id = 17_966_871_660_000;
    assert_eq!(block(core.move_stop(&cred(), "BTCUSDT", id, 95_000.0)).unwrap(), id);
    let m = &fake.actions("modify")[0]["action"];
    assert_eq!(m["oid"], protective_cloid(id));
    assert_eq!(m["order"]["c"], protective_cloid(id));
    assert_eq!(m["order"]["s"], "0");
    assert_eq!(m["order"]["b"], false, "the stop of a long stays a sell");
    assert!(m.get("a").is_none(), "always_place is omitted when false");
    assert!(fake.actions("order").is_empty() && fake.actions("cancelByCloid").is_empty());
}

#[test]
fn a_refused_modify_places_a_new_stop_then_cancels_the_old() {
    let old = 17_966_870_000_000_i64;
    let (core, fake) = harness(move |c| match (c.action(), c.info()) {
        (Some("modify"), _) => statuses("order", json!({"error": "Cannot modify a positionTpsl order."})),
        (Some("order"), _) => statuses("order", json!("waitingForTrigger")),
        (Some("cancelByCloid"), _) => statuses("cancel", json!("success")),
        (_, Some("orderStatus")) => {
            let cl = c.body["oid"].as_str().unwrap();
            let lvl = if cl == protective_cloid(old) { "94000" } else { "95000" };
            ok(stop_row(cl, lvl, "open"))
        }
        _ => None,
    });
    let new = block(core.move_stop(&cred(), "BTCUSDT", old, 95_000.0)).unwrap();
    assert_ne!(new, old);
    let placed = fake.actions("order");
    let cancelled = fake.actions("cancelByCloid");
    assert_eq!(placed.len(), 1);
    assert_eq!(cancelled[0]["action"]["cancels"][0]["cloid"], protective_cloid(old));
    // Order of events: the new stop before the old one goes.
    let log = fake.0.log.lock().unwrap();
    let at = |k: &str| log.iter().position(|(p, b, _)| p == "/exchange" && b["action"]["type"] == k).unwrap();
    assert!(at("order") < at("cancelByCloid"));
}

#[test]
fn cancelling_a_stop_that_is_gone_is_done() {
    let (core, _) = harness(|c| match c.action() {
        Some("cancelByCloid") => statuses("cancel", json!({"error": http::GONE_MSG})),
        _ => None,
    });
    block(core.cancel_protective(&cred(), "BTCUSDT", 170)).unwrap();
    assert!(matches!(block(core.algo_status(&cred(), "BTCUSDT", 170)), Err(E::Rejected { code: -2013, .. })));
}

#[test]
fn fired_and_cancelled_stops_read_as_the_engine_expects() {
    for (st, want) in [("triggered", "FINISHED"), ("filled", "FINISHED"), ("canceled", "CANCELED"), ("reduceOnlyCanceled", "CANCELED"), ("siblingFilledCanceled", "CANCELED"), ("badTriggerPxRejected", "REJECTED")] {
        let (core, _) = harness(move |c| (c.info() == Some("orderStatus")).then(|| ok(stop_row(c.body["oid"].as_str().unwrap(), "94000", st))).flatten());
        assert_eq!(block(core.algo_read(&cred(), "BTCUSDT", 170)).unwrap(), (want.to_string(), None), "{st}");
    }
}

// ---- nonce, ids, account ---------------------------------------------------------

#[test]
fn nonces_rise_and_never_run_far_ahead_of_the_clock() {
    let (core, fake) = harness(|_| None);
    let mut last = 0;
    for _ in 0..3000 {
        let n = block(core.t.next_nonce());
        assert!(n > last);
        assert!(n <= fake.local_ms() + http::NONCE_AHEAD_MAX_MS);
        last = n;
    }
    assert!(fake.local_ms() > T0, "the burst waited instead of running ahead");
    // A fresh transport (an app restart, more than a second later) starts
    // above every nonce of the last run.
    let (core2, f2) = harness(|_| None);
    f2.0.now.store(last + http::NONCE_AHEAD_MAX_MS, Ordering::SeqCst);
    assert!(block(core2.t.next_nonce()) > last - http::NONCE_AHEAD_MAX_MS);
}

#[test]
fn cloids_are_stable_hex_and_tagged() {
    let a = cloid_for("ae5ded71932335436cba179bd2b5f8e87e");
    assert_eq!(cloid_for(&a), a);
    assert_eq!(cloid_for("0x00000000000000000000000000000001"), "0x00000000000000000000000000000001");
    assert_ne!(cloid_for("aea"), cloid_for("aeb"));
    assert_eq!(protective_cloid(17_966_871_660_000), format!("0xa7{:030x}", 17_966_871_660_000u64));
    assert_eq!(protective_cloid(1).len(), 34);
    assert!(close_cloid(5).starts_with("0xa8"));
    assert_eq!(parse_address(" 0x1719884EB866cb12b2287399b15f7db5e7d775ea "), Some(WALLET.into()));
    assert_eq!(parse_address("1719884eb866cb12b2287399b15f7db5e7d775ea"), None);
}

#[test]
fn the_account_reads_in_usdc_and_one_way() {
    let (core, _) = harness(|c| {
        (c.info() == Some("clearinghouseState")).then(|| {
            ok(json!({"assetPositions": [{"type": "oneWay", "position": {
                "coin": "kPEPE", "szi": "-1000", "entryPx": "0.012", "unrealizedPnl": "-0.5", "leverage": {"type": "isolated", "value": 3}
            }}], "marginSummary": {"accountValue": "100.5", "totalNtlPos": "12"}, "withdrawable": "80.0"}))
        })
        .flatten()
    });
    let acc = block(core.futures_account(&cred())).unwrap();
    assert_eq!((acc.total_wallet_balance, acc.available_balance, acc.total_unrealized_pnl), (101.0, 80.0, -0.5));
    assert_eq!(acc.positions[0].symbol, "1000PEPEUSDT");
    assert_eq!(acc.positions[0].position_amt, -1000.0);
    assert!(!block(core.hedge_mode(&cred())).unwrap());
    let d = block(core.position_detail(&cred(), "1000PEPEUSDT")).unwrap().unwrap();
    assert_eq!((d.base, d.contracts, d.entry), (-1000.0, 1000.0, 0.012));
}

#[test]
fn the_endpoint_is_the_testnet_host_alone() {
    let (core, _) = harness(|_| None);
    let e = core.endpoint();
    assert_eq!(e.hosts, ["api.hyperliquid-testnet.xyz"]);
    assert!(crate::exchange::venue::ccxt::testnet_endpoint_check("hyperliquid", &e).is_ok());
    let main = HlCore::new(Transport::new(harness(|_| None).1, http::MAINNET_BASE));
    assert!(crate::exchange::venue::ccxt::testnet_endpoint_check("hyperliquid", &main.endpoint()).is_err());
}
