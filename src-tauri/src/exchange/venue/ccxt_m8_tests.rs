//! Lost replies on the generic ccxt order path (plan 0.4.1, M8). A scripted
//! book stands in for the venue: it takes the request, changes its state,
//! then drops the reply, the way a timeout after the request left does.
//! Each test proves the app never sends a second entry or a second stop.

use std::future::Future;

use serde_json::{json, Value as Json};

use super::*;

const SYMBOL: &str = "BTC/USDT:USDT";

/// The venue as a list of orders and one position.
#[derive(Default)]
struct Book {
    orders: Vec<Json>,
    /// Signed position in contracts, and its entry price.
    position: f64,
    /// The venue echoes the client id (false: Gate-like).
    echo: bool,
    /// Requests that reach the venue but whose reply is dropped, by name
    /// ("create", "cancel"), next one each.
    lose: Vec<&'static str>,
    /// Requests that never reach the venue (connection refused), by name.
    refuse: Vec<&'static str>,
    /// The next N reads fail.
    failing_reads: u32,
    /// Every mutating request that reached the venue.
    sent: Vec<String>,
}

fn net(msg: &str) -> ExchangeError {
    ExchangeError::new("NetworkError", msg)
}

impl Book {
    fn new(echo: bool) -> Self {
        Book { echo, ..Default::default() }
    }

    fn take(list: &mut Vec<&'static str>, what: &str) -> bool {
        match list.iter().position(|w| *w == what) {
            Some(i) => {
                list.remove(i);
                true
            }
            None => false,
        }
    }

    fn read(&mut self) -> ccxt::Result<()> {
        if self.failing_reads > 0 {
            self.failing_reads -= 1;
            return Err(net("read failed"));
        }
        Ok(())
    }

    fn resting_stops(&self) -> Vec<&Json> {
        self.orders.iter().filter(|o| o["status"] == json!("open") && o.get("stopLossPrice").is_some_and(|p| !p.is_null())).collect()
    }

    fn sends(&self, what: &str) -> usize {
        self.sent.iter().filter(|s| *s == what).count()
    }
}

fn arr(list: Vec<Json>) -> Value {
    Value::from(Json::Array(list))
}

impl Unified for Book {
    async fn create_order(&mut self, symbol: &str, kind: &str, side: &str, amount: f64, params: Value) -> ccxt::Result<Value> {
        assert_eq!((symbol, kind), (SYMBOL, "market"));
        if Book::take(&mut self.refuse, "create") {
            return Err(net("connection refused"));
        }
        self.sent.push("create".into());
        let p = params.to_json();
        let id = format!("o{}", self.orders.len() + 1);
        let cid = if self.echo { p.get("clientOrderId").cloned().unwrap_or(Json::Null) } else { Json::Null };
        let row = if let Some(px) = p.get("stopLossPrice").filter(|v| !v.is_null()) {
            json!({"id": id, "clientOrderId": cid, "symbol": SYMBOL, "status": "open", "side": side, "amount": amount,
                   "stopLossPrice": px, "reduceOnly": true})
        } else {
            self.position += if side == "buy" { amount } else { -amount };
            json!({"id": id, "clientOrderId": cid, "symbol": SYMBOL, "status": "closed", "side": side, "amount": amount,
                   "filled": amount, "average": 100.0})
        };
        self.orders.push(row.clone());
        if Book::take(&mut self.lose, "create") {
            return Err(net("reply lost"));
        }
        Ok(Value::from(row))
    }

    async fn fetch_order(&mut self, id: &str, _symbol: &str) -> ccxt::Result<Value> {
        self.read()?;
        self.orders.iter().find(|o| o["id"] == json!(id)).map(|o| Value::from(o.clone())).ok_or(ExchangeError::new("OrderNotFound", id))
    }

    async fn fetch_order_by_client_id(&mut self, client_id: &str, _symbol: &str) -> ccxt::Result<Value> {
        self.read()?;
        self.orders
            .iter()
            .find(|o| o["clientOrderId"] == json!(client_id))
            .map(|o| Value::from(o.clone()))
            .ok_or(ExchangeError::new("OrderNotFound", client_id))
    }

    async fn fetch_open_orders(&mut self, _symbol: &str, params: Value) -> ccxt::Result<Value> {
        self.read()?;
        let trigger = params.to_json().get("trigger") == Some(&json!(true));
        let rows = self
            .orders
            .iter()
            .filter(|o| o["status"] == json!("open") && o.get("stopLossPrice").is_some() == trigger)
            .cloned()
            .collect();
        Ok(arr(rows))
    }

    async fn fetch_closed_orders(&mut self, _symbol: &str) -> ccxt::Result<Value> {
        self.read()?;
        Ok(arr(self.orders.iter().filter(|o| o["status"] == json!("closed")).cloned().collect()))
    }

    async fn fetch_positions(&mut self, _symbol: &str) -> ccxt::Result<Value> {
        self.read()?;
        if self.position == 0.0 {
            return Ok(arr(Vec::new()));
        }
        let side = if self.position > 0.0 { "long" } else { "short" };
        Ok(arr(vec![json!({"symbol": SYMBOL, "contracts": self.position.abs(), "contractSize": 1.0, "side": side, "entryPrice": 100.0})]))
    }

    async fn cancel_order(&mut self, id: &str, _symbol: &str, _params: Value) -> ccxt::Result<Value> {
        if Book::take(&mut self.refuse, "cancel") {
            return Err(net("connection refused"));
        }
        self.sent.push("cancel".into());
        let Some(o) = self.orders.iter_mut().find(|o| o["id"] == json!(id) && o["status"] == json!("open")) else {
            return Err(ExchangeError::new("OrderNotFound", id));
        };
        o["status"] = json!("canceled");
        let row = o.clone();
        if Book::take(&mut self.lose, "cancel") {
            return Err(net("reply lost"));
        }
        Ok(Value::from(row))
    }
}

fn market() -> MarketInfo {
    MarketInfo {
        unified: SYMBOL.into(),
        venue_id: "BTCUSDT".into(),
        contract_size: 1.0,
        lot_contracts: 0.001,
        rules: SymbolRules {
            lot: LotStep { step: 0.001, min_qty: 0.001 },
            tick: 0.1,
            market_max_qty: None,
            min_notional: 0.0,
            trading: true,
        },
    }
}

fn venue(id: &str) -> &'static VenueCaps {
    caps::caps(id).expect("caps")
}

fn block<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

/// A long of one contract at 100, as a filled entry leaves it.
fn long_book(echo: bool) -> Book {
    let mut b = Book::new(echo);
    b.position = 1.0;
    b
}

const HELD: Held = Held { amt: 1.0, entry: 100.0 };

// ---- the error mapping -------------------------------------------------------

#[test]
fn a_failed_request_that_changes_something_is_outcome_unknown_never_not_sent() {
    for kind in ["NetworkError", "RequestTimeout", "ExchangeNotAvailable", "OnMaintenance", "BadResponse", "NullResponse", "CancelPending"] {
        assert_eq!(map_sent_err(ExchangeError::new(kind, "x")), E::Unknown, "{kind}");
    }
    // The venue's own refusals stay what they are.
    assert_eq!(map_sent_err(ExchangeError::new("RateLimitExceeded", "x")), E::RateLimited);
    assert_eq!(map_sent_err(ExchangeError::new("DDoSProtection", "x")), E::RateLimited);
    assert!(matches!(map_sent_err(ExchangeError::new("AuthenticationError", "x")), E::InvalidCredentials { .. }));
    assert!(matches!(map_sent_err(ExchangeError::new("InsufficientFunds", "x")), E::Rejected { .. }));
    assert!(matches!(map_sent_err(ExchangeError::new("OrderNotFound", "x")), E::Rejected { code: -2013, .. }));
    // A read that fails changed nothing: still "not reachable".
    assert_eq!(map_err(ExchangeError::new("NetworkError", "x")), E::NetworkUnavailable);
}

// ---- entry ---------------------------------------------------------------------

#[test]
fn a_lost_entry_reply_is_unknown_and_the_order_is_found_by_its_client_id() {
    let caps = venue("bitget");
    let m = market();
    let mut b = Book::new(true);
    b.lose.push("create");
    let sent = block(g_market(caps, &mut b, &m, true, 1.0, false, Some("ae-entry-1")));
    assert_eq!(sent, Err(E::Unknown), "never NetworkUnavailable: the engine would treat it as not sent");
    // What the engine does next (`resolve_unknown_entry`): look it up, never re-send.
    let found = block(g_order_by_client_id(caps, &mut b, &m, true, "ae-entry-1")).unwrap();
    assert_eq!(found.fill.map(|f| f.executed_qty), Some(1.0));
    assert_eq!(b.sends("create"), 1);
    assert_eq!(b.position, 1.0, "one position, not two");
}

#[test]
fn an_entry_that_never_reached_the_venue_is_unknown_too_and_the_lookup_finds_nothing() {
    let caps = venue("bingx");
    let m = market();
    let mut b = Book::new(true);
    b.refuse.push("create");
    assert_eq!(block(g_market(caps, &mut b, &m, true, 1.0, false, Some("ae-entry-2"))), Err(E::Unknown));
    // The lookup says "not found"; the engine then reads the position
    // (flat here) before it calls the entry failed.
    assert!(matches!(block(g_order_by_client_id(caps, &mut b, &m, true, "ae-entry-2")), Err(E::Rejected { code: -2013, .. })));
    assert_eq!((b.sends("create"), b.position), (0, 0.0));
}

// ---- stop placement -----------------------------------------------------------

#[test]
fn a_lost_stop_reply_is_settled_by_the_read_back() {
    let caps = venue("bitget");
    let m = market();
    let mut b = long_book(true);
    b.lose.push("create");
    let mut pending = Vec::new();
    let id = protective_id(1_000, Protective::Stop);
    assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, id, &mut pending)), Ok(id));
    assert_eq!((b.sends("create"), b.resting_stops().len()), (1, 1));
    assert!(pending.is_empty());
}

#[test]
fn a_retry_after_a_lost_stop_reply_adopts_the_stop_and_sends_nothing() {
    for (venue_id, echo) in [("bitget", true), ("gate", false)] {
        let caps = venue(venue_id);
        let m = market();
        let mut b = long_book(echo);
        // Sent, the reply lost, and the read-back fails too.
        b.lose.push("create");
        b.failing_reads = 1;
        let mut pending = Vec::new();
        let first = protective_id(1_000, Protective::Stop);
        assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, first, &mut pending)), Err(E::Unknown), "{venue_id}");
        assert_eq!(pending.len(), 1);
        // While the venue cannot be read, a retry sends nothing.
        b.failing_reads = 1;
        let second = protective_id(2_000, Protective::Stop);
        assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, second, &mut pending)), Err(E::Unknown));
        assert_eq!(b.sends("create"), 1, "{venue_id}: nothing sent while unresolved");
        // Readable again: the stop that landed is adopted under its own id.
        let third = protective_id(3_000, Protective::Stop);
        assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, third, &mut pending)), Ok(first), "{venue_id}");
        assert_eq!((b.sends("create"), b.resting_stops().len()), (1, 1), "{venue_id}: one stop, never two");
        assert!(pending.is_empty());
    }
}

#[test]
fn a_lost_stop_that_never_landed_is_dropped_and_placed_once() {
    let caps = venue("bitget");
    let m = market();
    let mut b = long_book(true);
    b.refuse.push("create");
    b.failing_reads = 1;
    let mut pending = Vec::new();
    let first = protective_id(1_000, Protective::Stop);
    assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, first, &mut pending)), Err(E::Unknown));
    let second = protective_id(2_000, Protective::Stop);
    assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, second, &mut pending)), Ok(second));
    assert_eq!((b.sends("create"), b.resting_stops().len()), (1, 1));
}

// ---- stop move --------------------------------------------------------------------

#[test]
fn a_lost_stop_move_never_leaves_a_second_new_stop() {
    let caps = venue("bitget");
    let m = market();
    let mut b = long_book(true);
    let mut pending = Vec::new();
    let old = protective_id(1_000, Protective::Stop);
    block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, old, &mut pending)).unwrap();
    // The new stop is sent, its reply lost, and its read-back fails: the
    // old stop is kept (never cancelled on an unknown outcome).
    b.lose.push("create");
    let moved_id = protective_id(2_000, Protective::Stop);
    let res = block(g_move_failing_read_back(caps, &mut b, &m, old, 97.0, moved_id, &mut pending));
    assert_eq!(res, Err(E::Unknown));
    assert_eq!(b.resting_stops().len(), 2, "old stop kept, the new one landed unseen");
    assert_eq!(pending.len(), 1);
    // The next pass moves again: the landed stop is adopted, the old one
    // cancelled, and no third stop is sent.
    let retry_id = protective_id(3_000, Protective::Stop);
    assert_eq!(block(g_move(caps, &mut b, &m, old, 97.0, retry_id, &mut pending)), Ok(moved_id));
    assert_eq!(b.sends("create"), 2, "the first stop and the lost one: never a third");
    let left = b.resting_stops();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["stopLossPrice"], json!(97.0));
    assert!(pending.is_empty());
}

/// `g_move` with every read after the send failing: the position and the
/// old stop read, the new stop's read-back does not.
async fn g_move_failing_read_back(
    caps: &VenueCaps,
    b: &mut Book,
    m: &MarketInfo,
    old: i64,
    trigger: f64,
    new_id: i64,
    pending: &mut Vec<Unconfirmed>,
) -> Result<i64, E> {
    struct Fail<'a> {
        b: &'a mut Book,
    }
    impl Unified for Fail<'_> {
        async fn create_order(&mut self, symbol: &str, kind: &str, side: &str, amount: f64, params: Value) -> ccxt::Result<Value> {
            // From the send on, every read fails.
            self.b.failing_reads = 100;
            self.b.create_order(symbol, kind, side, amount, params).await
        }
        async fn fetch_order(&mut self, id: &str, symbol: &str) -> ccxt::Result<Value> {
            self.b.fetch_order(id, symbol).await
        }
        async fn fetch_order_by_client_id(&mut self, client_id: &str, symbol: &str) -> ccxt::Result<Value> {
            self.b.fetch_order_by_client_id(client_id, symbol).await
        }
        async fn fetch_open_orders(&mut self, symbol: &str, params: Value) -> ccxt::Result<Value> {
            self.b.fetch_open_orders(symbol, params).await
        }
        async fn fetch_closed_orders(&mut self, symbol: &str) -> ccxt::Result<Value> {
            self.b.fetch_closed_orders(symbol).await
        }
        async fn fetch_positions(&mut self, symbol: &str) -> ccxt::Result<Value> {
            self.b.fetch_positions(symbol).await
        }
        async fn cancel_order(&mut self, id: &str, symbol: &str, params: Value) -> ccxt::Result<Value> {
            self.b.cancel_order(id, symbol, params).await
        }
    }
    let mut f = Fail { b };
    let r = g_move(caps, &mut f, m, old, trigger, new_id, pending).await;
    f.b.failing_reads = 0;
    r
}

// ---- cancel -------------------------------------------------------------------------

fn one_stop(echo: bool) -> (Book, Resting) {
    let caps = venue("bitget");
    let m = market();
    let mut b = long_book(echo);
    let mut pending = Vec::new();
    let id = protective_id(1_000, Protective::Stop);
    block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, id, &mut pending)).unwrap();
    let list = block(g_resting(caps, &mut b, &m, Some(HELD), Some(id))).unwrap();
    let ours = generic::find_ours(&list, Protective::Stop).cloned().unwrap();
    (b, ours)
}

#[test]
fn a_lost_cancel_reply_is_settled_by_the_venues_list() {
    let caps = venue("bitget");
    let m = market();
    // Cancelled, the reply lost: gone from the list, so done. Sent once.
    let (mut b, ours) = one_stop(true);
    b.lose.push("cancel");
    assert_eq!(block(g_cancel(caps, &mut b, &m, &ours)), Ok(()));
    assert_eq!((b.sends("cancel"), b.resting_stops().len()), (1, 0));
    // Cancelled, the reply lost, the list unreadable: unknown, not "not sent".
    let (mut b, ours) = one_stop(true);
    b.lose.push("cancel");
    b.failing_reads = 1;
    assert_eq!(block(g_cancel(caps, &mut b, &m, &ours)), Err(E::Unknown));
    // Never reached the venue: still listed, so unknown; the stop protects.
    let (mut b, ours) = one_stop(true);
    b.refuse.push("cancel");
    assert_eq!(block(g_cancel(caps, &mut b, &m, &ours)), Err(E::Unknown));
    assert_eq!(b.resting_stops().len(), 1);
}

#[test]
fn a_sweep_after_a_lost_stop_forgets_it_and_the_retry_places_one_stop() {
    // The engine's retry (`place_stop`): Unknown, then the symbol's orders
    // are swept, then the stop is placed again. One stop at the end.
    let caps = venue("bitget");
    let m = market();
    let mut b = long_book(true);
    b.lose.push("create");
    b.failing_reads = 1;
    let mut pending = Vec::new();
    let first = protective_id(1_000, Protective::Stop);
    assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, first, &mut pending)), Err(E::Unknown));
    assert_eq!(block(g_cancel_symbol_orders(caps, &mut b, &m)), Ok(()));
    pending.clear(); // what `cancel_symbol_orders` does on success
    let second = protective_id(2_000, Protective::Stop);
    assert_eq!(block(g_protect(caps, &mut b, &m, HELD, Protective::Stop, 95.0, second, &mut pending)), Ok(second));
    assert_eq!(b.resting_stops().len(), 1);
}
