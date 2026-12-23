//! Gap check on the generic ccxt venues (plan 0.4.1, 4.3): a position the
//! app protected never reads as "no open order". Each fake answers the way
//! ccxt 4.5.85 routes the listing on that venue, so a stop that only shows
//! in the venue's trigger list is missed if the app stops asking for it.

use std::future::Future;

use serde_json::{json, Value as Json};

use super::*;

const SYMBOL: &str = "BTC/USDT:USDT";

/// Where the venue keeps the app's position stop, and what its listings
/// answer to the params ccxt passes on.
struct Lists {
    venue: &'static str,
    /// The app's stop, as ccxt parses it.
    stop: Json,
    /// The trigger listing is refused (an older API, a parameter the venue
    /// does not take).
    refuse_trigger: bool,
}

impl Lists {
    fn new(venue: &'static str) -> Self {
        let stop = match venue {
            // Bitget pos_loss, BingX STOP_MARKET closePosition: ccxt fills stopLossPrice.
            "bitget" | "bingx" => json!({"id": "s1", "symbol": SYMBOL, "status": "open", "side": "sell", "stopLossPrice": 95.0}),
            // Gate price order, WOO X STOP algo, Deribit stop_market: a trigger price.
            _ => json!({"id": "s1", "symbol": SYMBOL, "status": "open", "side": "sell", "triggerPrice": 95.0, "reduceOnly": true}),
        };
        Lists { venue, stop, refuse_trigger: false }
    }

    /// Which listing holds the stop, given the params of the call.
    fn lists_stop(&self, p: &Json) -> bool {
        let trigger = p.get("trigger") == Some(&json!(true));
        match self.venue {
            // GET /openApi/swap/v2/trade/openOrders: one list, stops as NEW.
            "bingx" => true,
            // orders-plan-pending: pos_loss only under planType profit_loss.
            "bitget" => trigger && p.get("planType") == Some(&json!("profit_loss")),
            // /futures/usdt/price_orders, /v3/trade/algoOrders.
            "gate" | "woo" => trigger,
            // The default type `all` is not documented to hold untriggered
            // stops: the fake assumes the worst.
            "deribit" => p.get("type") == Some(&json!("trigger_all")),
            v => panic!("not a generic venue: {v}"),
        }
    }

    fn is_trigger_call(p: &Json) -> bool {
        p.get("trigger").is_some() || p.get("type").is_some() || p.get("planType").is_some()
    }
}

impl Unified for Lists {
    async fn create_order(&mut self, _: &str, _: &str, _: &str, _: f64, _: Value) -> ccxt::Result<Value> {
        unreachable!("the count only reads")
    }
    async fn fetch_order(&mut self, id: &str, _: &str) -> ccxt::Result<Value> {
        Err(ExchangeError::new("OrderNotFound", id))
    }
    async fn fetch_order_by_client_id(&mut self, id: &str, _: &str) -> ccxt::Result<Value> {
        Err(ExchangeError::new("OrderNotFound", id))
    }
    async fn fetch_open_orders(&mut self, symbol: &str, params: Value) -> ccxt::Result<Value> {
        assert_eq!(symbol, SYMBOL);
        let p = params.to_json();
        if self.refuse_trigger && Lists::is_trigger_call(&p) {
            return Err(ExchangeError::new("BadRequest", "unknown parameter"));
        }
        let rows = if self.lists_stop(&p) { vec![self.stop.clone()] } else { Vec::new() };
        Ok(Value::from(Json::Array(rows)))
    }
    async fn fetch_closed_orders(&mut self, _: &str) -> ccxt::Result<Value> {
        Ok(Value::from(json!([])))
    }
    async fn fetch_positions(&mut self, _: &str) -> ccxt::Result<Value> {
        Ok(Value::from(json!([{"symbol": SYMBOL, "contracts": 1.0, "contractSize": 1.0, "side": "long", "entryPrice": 100.0}])))
    }
    async fn cancel_order(&mut self, id: &str, _: &str, _: Value) -> ccxt::Result<Value> {
        Err(ExchangeError::new("OrderNotFound", id))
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

fn block<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

fn count(l: &mut Lists) -> Result<usize, E> {
    let c = caps::caps(l.venue).expect("caps");
    block(g_open_order_count(c, l, &market()))
}

#[test]
fn a_protected_bitget_position_never_reads_as_no_open_order() {
    assert_eq!(count(&mut Lists::new("bitget")), Ok(1), "pos_loss lists under planType profit_loss");
}

#[test]
fn a_protected_gate_position_never_reads_as_no_open_order() {
    assert_eq!(count(&mut Lists::new("gate")), Ok(1), "the price-triggered order counts");
}

#[test]
fn a_protected_bingx_position_never_reads_as_no_open_order() {
    // Listed by both calls (same endpoint): counted once.
    assert_eq!(count(&mut Lists::new("bingx")), Ok(1));
    // A refused trigger call loses nothing: the stop is a regular order.
    let mut l = Lists::new("bingx");
    l.refuse_trigger = true;
    assert_eq!(count(&mut l), Ok(1));
}

#[test]
fn a_protected_woo_position_never_reads_as_no_open_order() {
    assert_eq!(count(&mut Lists::new("woo")), Ok(1), "the STOP algo counts");
}

#[test]
fn a_protected_deribit_position_never_reads_as_no_open_order() {
    assert_eq!(count(&mut Lists::new("deribit")), Ok(1), "type=trigger_all lists the untriggered stop");
}

#[test]
fn a_refused_trigger_listing_is_an_error_never_zero_orders() {
    // Before 0.4.1 a refused trigger listing was skipped, and a venue whose
    // stop shows only there read "no open order" while protected.
    for venue in ["bitget", "gate", "woo", "deribit"] {
        let mut l = Lists::new(venue);
        l.refuse_trigger = true;
        assert!(count(&mut l).is_err(), "{venue}");
    }
}
