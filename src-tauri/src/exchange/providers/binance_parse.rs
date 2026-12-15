//! Pure parsers for live-order responses: order fills, algo order ids and
//! statuses, position mode. Binance sends amounts as strings and ids as
//! numbers; everything is parsed defensively and a malformed body is None,
//! never a zero that would read as a real fill.

use serde::Deserialize;

/// A MARKET order's real execution (`newOrderRespType=RESULT`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderFill {
    pub order_id: i64,
    pub avg_price: f64,
    pub executed_qty: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOrder {
    order_id: i64,
    #[serde(default)]
    avg_price: Option<String>,
    #[serde(default)]
    cum_quote: Option<String>,
    executed_qty: String,
}

/// Average fill price: `avgPrice`, else `cumQuote / executedQty`, else 0.
/// The futures testnet answers a filled MARKET order without either field
/// (status FILLED, executedQty, cumQty), so absence is not malformed.
fn average_price(avg: Option<&str>, cum_quote: Option<&str>, qty: f64) -> Option<f64> {
    let avg: f64 = match avg {
        Some(a) => a.parse().ok()?,
        None => 0.0,
    };
    if avg > 0.0 {
        return Some(avg);
    }
    let quote: f64 = match cum_quote {
        Some(c) => c.parse().ok()?,
        None => 0.0,
    };
    Some(if quote > 0.0 && qty > 0.0 { quote / qty } else { 0.0 })
}

/// None when the body is malformed OR reports no priced execution: a 200
/// with no fill is not success, and recording it would create a position
/// the exchange does not hold. A fill without a price is read back by
/// order id (`parse_order_ack` + `GET /fapi/v1/order`).
pub fn parse_order_fill(body: &str) -> Option<OrderFill> {
    let raw: RawOrder = serde_json::from_str(body).ok()?;
    let executed_qty: f64 = raw.executed_qty.parse().ok()?;
    let fill = OrderFill {
        order_id: raw.order_id,
        avg_price: average_price(raw.avg_price.as_deref(), raw.cum_quote.as_deref(), executed_qty)?,
        executed_qty,
    };
    (fill.avg_price > 0.0 && fill.executed_qty > 0.0).then_some(fill)
}

/// The order id of an accepted order whose answer carried no usable fill,
/// so the caller can read the real execution back by id.
pub fn parse_order_ack(body: &str) -> Option<i64> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("orderId")?.as_i64()
}

/// A queried order's state (`GET /fapi/v1/order`).
#[derive(Debug, Clone, PartialEq)]
pub struct OrderState {
    pub status: String,
    /// Some when anything executed (avg price and quantity both positive).
    pub fill: Option<OrderFill>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOrderState {
    order_id: i64,
    status: String,
    #[serde(default)]
    avg_price: Option<String>,
    #[serde(default)]
    cum_quote: Option<String>,
    executed_qty: String,
}

pub fn parse_order_state(body: &str) -> Option<OrderState> {
    let raw: RawOrderState = serde_json::from_str(body).ok()?;
    let qty: f64 = raw.executed_qty.parse().ok()?;
    let avg = average_price(raw.avg_price.as_deref(), raw.cum_quote.as_deref(), qty)?;
    Some(OrderState {
        status: raw.status,
        fill: (avg > 0.0 && qty > 0.0).then_some(OrderFill {
            order_id: raw.order_id,
            avg_price: avg,
            executed_qty: qty,
        }),
    })
}

/// One order from `GET /fapi/v1/allOrders`, as reconcile needs it to tell
/// this app's entries from the user's own trades.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentOrder {
    pub order_id: i64,
    pub client_order_id: String,
    /// side == "BUY".
    pub buy: bool,
    pub status: String,
    pub avg_price: f64,
    pub executed_qty: f64,
    /// reduceOnly or closePosition: it can only shrink a position.
    pub reducing: bool,
    /// updateTime (ms), 0 when absent.
    pub update_time: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRecentOrder {
    order_id: i64,
    #[serde(default)]
    client_order_id: String,
    side: String,
    status: String,
    #[serde(default)]
    avg_price: Option<String>,
    #[serde(default)]
    cum_quote: Option<String>,
    executed_qty: String,
    #[serde(default)]
    reduce_only: bool,
    #[serde(default)]
    close_position: bool,
    #[serde(default)]
    update_time: u64,
}

/// None when the body is not an order array or any row is malformed: a
/// partly read history must not attribute (or fail to attribute) a position.
pub fn parse_recent_orders(body: &str) -> Option<Vec<RecentOrder>> {
    let raw: Vec<RawRecentOrder> = serde_json::from_str(body).ok()?;
    raw.into_iter()
        .map(|r| {
            let executed_qty: f64 = r.executed_qty.parse().ok()?;
            Some(RecentOrder {
                order_id: r.order_id,
                client_order_id: r.client_order_id,
                buy: r.side == "BUY",
                status: r.status,
                avg_price: average_price(r.avg_price.as_deref(), r.cum_quote.as_deref(), executed_qty)?,
                executed_qty,
                reducing: r.reduce_only || r.close_position,
                update_time: r.update_time,
            })
        })
        .collect()
}

/// Number of entries in an open-orders array (regular or algo book).
pub fn parse_open_count(body: &str) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.as_array()
        .or_else(|| v.get("orders").and_then(|o| o.as_array()))
        .map(Vec::len)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAlgo {
    algo_id: i64,
    #[serde(default)]
    algo_status: Option<String>,
}

/// The id of a just-placed algo (conditional) order.
pub fn parse_algo_id(body: &str) -> Option<i64> {
    serde_json::from_str::<RawAlgo>(body)
        .ok()
        .map(|a| a.algo_id)
}

/// The `algoStatus` of a queried algo order.
pub fn parse_algo_status(body: &str) -> Option<String> {
    serde_json::from_str::<RawAlgo>(body).ok()?.algo_status
}

/// A number Binance sends as a string ("42724.40") or a bare number. Zero,
/// empty and malformed read as None: "0" is how Binance says "not set".
fn num(v: Option<&serde_json::Value>) -> Option<f64> {
    let v = v?;
    let n = match v {
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok()?,
        serde_json::Value::Number(n) => n.as_f64()?,
        _ => return None,
    };
    (n.is_finite() && n != 0.0).then_some(n)
}

/// The `triggerPrice` of an algo order answer (`POST` or `GET
/// /fapi/v1/algoOrder`): the price the exchange holds, which is what the UI
/// shows. None when the answer carries none (an `ACK` without it).
pub fn parse_algo_trigger(body: &str) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    num(v.get("triggerPrice"))
}

/// One resting order on the exchange, from either book: the regular book
/// (`GET /fapi/v1/openOrders`) or the conditional / algo book (`GET
/// /fapi/v1/openAlgoOrders`). Read-only: shown on the Exchange tab.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOrder {
    /// `orderId` (regular) or `algoId` (algo).
    pub id: i64,
    /// From the algo (conditional) book.
    pub algo: bool,
    pub symbol: String,
    /// BUY or SELL.
    pub side: String,
    /// STOP_MARKET, TAKE_PROFIT_MARKET, LIMIT ...
    pub order_type: String,
    /// The trigger (`triggerPrice` on an algo order, `stopPrice` on a
    /// regular one); None when the order has none.
    pub trigger: Option<f64>,
    /// Limit price; None for a market order.
    pub price: Option<f64>,
    /// Quantity; None for a closePosition order (it closes whatever is held).
    pub qty: Option<f64>,
    pub close_position: bool,
    pub reduce_only: bool,
    pub client_id: Option<String>,
}

fn open_orders_rows(body: &str) -> Option<Vec<serde_json::Value>> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.as_array()
        .or_else(|| v.get("orders").and_then(|o| o.as_array()))
        .cloned()
}

fn text(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(str::to_string).filter(|s| !s.is_empty())
}

fn flag(v: &serde_json::Value, k: &str) -> bool {
    match v.get(k) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        _ => false,
    }
}

/// `GET /fapi/v1/openOrders`. None when the body is not an order array or a
/// row has no id, symbol or side: a half-read list is not shown as complete.
pub fn parse_open_orders(body: &str) -> Option<Vec<OpenOrder>> {
    open_orders_rows(body)?
        .iter()
        .map(|r| {
            let close_position = flag(r, "closePosition");
            Some(OpenOrder {
                id: r.get("orderId")?.as_i64()?,
                algo: false,
                symbol: text(r, "symbol")?,
                side: text(r, "side")?,
                order_type: text(r, "type").or_else(|| text(r, "origType")).unwrap_or_default(),
                trigger: num(r.get("stopPrice")),
                price: num(r.get("price")),
                qty: if close_position { None } else { num(r.get("origQty")) },
                close_position,
                reduce_only: flag(r, "reduceOnly"),
                client_id: text(r, "clientOrderId"),
            })
        })
        .collect()
}

/// `GET /fapi/v1/openAlgoOrders`. The documented field is `triggerPrice`
/// (as on `GET /fapi/v1/algoOrder`); `slTriggerPrice` / `tpTriggerPrice`
/// are read too, as one sample in Binance's docs shows them instead.
pub fn parse_open_algo_orders(body: &str) -> Option<Vec<OpenOrder>> {
    open_orders_rows(body)?
        .iter()
        .map(|r| {
            let close_position = flag(r, "closePosition");
            Some(OpenOrder {
                id: r.get("algoId")?.as_i64()?,
                algo: true,
                symbol: text(r, "symbol")?,
                side: text(r, "side")?,
                order_type: text(r, "orderType").or_else(|| text(r, "type")).unwrap_or_default(),
                trigger: num(r.get("triggerPrice"))
                    .or_else(|| num(r.get("slTriggerPrice")))
                    .or_else(|| num(r.get("tpTriggerPrice"))),
                price: num(r.get("price")),
                qty: if close_position { None } else { num(r.get("quantity")) },
                close_position,
                reduce_only: flag(r, "reduceOnly"),
                client_id: text(r, "clientAlgoId"),
            })
        })
        .collect()
}

/// Whether an algo order FIRED. Binance's documented statuses are NEW,
/// TRIGGERING, TRIGGERED, FINISHED, CANCELED, EXPIRED, REJECTED; the first
/// three after NEW mean the trigger price was hit and the close order was
/// (being) sent.
pub fn algo_fired(status: &str) -> bool {
    matches!(status, "TRIGGERING" | "TRIGGERED" | "FINISHED")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDualSide {
    dual_side_position: bool,
}

/// `GET /fapi/v1/positionSide/dual`: true = hedge mode.
pub fn parse_dual_side(body: &str) -> Option<bool> {
    serde_json::from_str::<RawDualSide>(body)
        .ok()
        .map(|d| d.dual_side_position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_fill_needs_a_real_execution() {
        let ok = r#"{"orderId":22542179,"avgPrice":"150.2000","executedQty":"10","status":"FILLED","cumQuote":"1502"}"#;
        assert_eq!(
            parse_order_fill(ok),
            Some(OrderFill {
                order_id: 22542179,
                avg_price: 150.2,
                executed_qty: 10.0
            })
        );
        let unfilled = r#"{"orderId":1,"avgPrice":"0.00000","executedQty":"0","status":"NEW"}"#;
        assert_eq!(parse_order_fill(unfilled), None);
        assert_eq!(parse_order_fill("{}"), None);
    }

    #[test]
    fn order_fill_without_avg_price_uses_cum_quote_or_needs_a_read_back() {
        // Futures testnet answer to a filled MARKET order (RESULT): no avgPrice, no cumQuote.
        let testnet = r#"{"orderId":12345,"symbol":"BTCUSDT","status":"FILLED","clientOrderId":"astest-1","price":"0.00","origQty":"0.0015","executedQty":"0.0015","cumQty":"0.0015","timeInForce":"GTC","type":"MARKET","reduceOnly":false,"side":"BUY","updateTime":1759600000000}"#;
        assert_eq!(parse_order_fill(testnet), None);
        assert_eq!(parse_order_ack(testnet), Some(12345));
        let quoted = r#"{"orderId":5,"status":"FILLED","executedQty":"0.0015","cumQuote":"129.0456"}"#;
        let fill = parse_order_fill(quoted).unwrap();
        assert!((fill.avg_price - 86030.4).abs() < 1e-6, "{fill:?}");
        assert_eq!(parse_order_ack("{}"), None);
        // GET /fapi/v1/order on the testnet carries avgPrice.
        let state = r#"{"orderId":12345,"status":"FILLED","avgPrice":"86030.400000","executedQty":"0.0015","cumQuote":"129.045600"}"#;
        assert_eq!(parse_order_state(state).unwrap().fill.unwrap().avg_price, 86030.4);
        let bare = r#"{"orderId":1,"status":"NEW","executedQty":"0"}"#;
        assert_eq!(parse_order_state(bare).unwrap().fill, None);
    }

    #[test]
    fn algo_id_status_and_fired() {
        let placed =
            r#"{"algoId":2146760,"clientAlgoId":"x","algoType":"CONDITIONAL","algoStatus":"NEW"}"#;
        assert_eq!(parse_algo_id(placed), Some(2146760));
        assert_eq!(parse_algo_status(placed).as_deref(), Some("NEW"));
        for s in ["TRIGGERING", "TRIGGERED", "FINISHED"] {
            assert!(algo_fired(s), "{s}");
        }
        for s in ["NEW", "CANCELED", "EXPIRED", "REJECTED"] {
            assert!(!algo_fired(s), "{s}");
        }
    }

    #[test]
    fn order_state_reports_partial_and_empty_fills() {
        let filled = r#"{"orderId":7,"status":"FILLED","avgPrice":"2.5","executedQty":"4"}"#;
        assert_eq!(parse_order_state(filled).unwrap().fill.unwrap().executed_qty, 4.0);
        let new = r#"{"orderId":7,"status":"NEW","avgPrice":"0","executedQty":"0"}"#;
        let s = parse_order_state(new).unwrap();
        assert_eq!((s.status.as_str(), s.fill), ("NEW", None));
        assert_eq!(parse_order_state("{}"), None);
    }

    #[test]
    fn recent_orders_parse_side_fill_and_reducing_flags() {
        let body = r#"[
            {"orderId":1,"clientOrderId":"aeabc","side":"SELL","status":"FILLED","avgPrice":"150.2","executedQty":"10","reduceOnly":false,"closePosition":false,"updateTime":1758100000000,"type":"MARKET"},
            {"orderId":2,"clientOrderId":"web_x","side":"BUY","status":"NEW","avgPrice":"0","executedQty":"0","reduceOnly":false,"closePosition":true,"updateTime":5}
        ]"#;
        let orders = parse_recent_orders(body).unwrap();
        assert_eq!(orders.len(), 2);
        assert_eq!(
            orders[0],
            RecentOrder {
                order_id: 1,
                client_order_id: "aeabc".into(),
                buy: false,
                status: "FILLED".into(),
                avg_price: 150.2,
                executed_qty: 10.0,
                reducing: false,
                update_time: 1_758_100_000_000,
            }
        );
        assert!(orders[1].buy && orders[1].reducing, "closePosition reduces");
        assert_eq!(parse_recent_orders("[]"), Some(vec![]));
        assert_eq!(parse_recent_orders("{}"), None);
        let bad = r#"[{"orderId":1,"side":"BUY","status":"FILLED","avgPrice":"x","executedQty":"1"}]"#;
        assert_eq!(parse_recent_orders(bad), None, "a malformed row fails the whole read");
    }

    #[test]
    fn open_counts_accept_both_shapes() {
        assert_eq!(parse_open_count("[]"), Some(0));
        assert_eq!(parse_open_count(r#"[{"orderId":1},{"orderId":2}]"#), Some(2));
        assert_eq!(parse_open_count(r#"{"orders":[{"algoId":1}]}"#), Some(1));
        assert_eq!(parse_open_count("x"), None);
    }

    #[test]
    fn dual_side_mode() {
        assert_eq!(parse_dual_side(r#"{"dualSidePosition":true}"#), Some(true));
        assert_eq!(
            parse_dual_side(r#"{"dualSidePosition":false}"#),
            Some(false)
        );
        assert_eq!(parse_dual_side("[]"), None);
    }

    #[test]
    fn an_algo_answer_carries_the_trigger_the_exchange_holds() {
        let placed = r#"{"algoId":2146760,"algoType":"CONDITIONAL","orderType":"STOP_MARKET","symbol":"BTCUSDT","side":"SELL","algoStatus":"NEW","triggerPrice":"42754.30","price":"0.00","closePosition":true}"#;
        assert_eq!(parse_algo_id(placed), Some(2146760));
        assert_eq!(parse_algo_trigger(placed), Some(42754.3));
        assert_eq!(parse_algo_trigger(r#"{"algoId":1}"#), None);
        assert_eq!(parse_algo_trigger(r#"{"algoId":1,"triggerPrice":"0"}"#), None);
        assert_eq!(parse_algo_trigger("nope"), None);
    }

    #[test]
    fn open_orders_from_both_books() {
        let regular = r#"[{"orderId":11,"symbol":"ETHUSDT","side":"BUY","type":"LIMIT","price":"2000.5","origQty":"0.02","stopPrice":"0","closePosition":false,"reduceOnly":false,"clientOrderId":"web_x"}]"#;
        let r = parse_open_orders(regular).unwrap();
        assert_eq!(r[0].id, 11);
        assert!(!r[0].algo);
        assert_eq!((r[0].price, r[0].qty, r[0].trigger), (Some(2000.5), Some(0.02), None));
        let algo = r#"[{"algoId":9001,"clientAlgoId":"abc","algoType":"CONDITIONAL","orderType":"STOP_MARKET","symbol":"BTCUSDT","side":"SELL","quantity":"0","triggerPrice":"42724.4","price":"0","closePosition":true,"reduceOnly":false,"algoStatus":"NEW"}]"#;
        let a = parse_open_algo_orders(algo).unwrap();
        assert_eq!(a[0].id, 9001);
        assert!(a[0].algo && a[0].close_position);
        assert_eq!((a[0].trigger, a[0].qty, a[0].price), (Some(42724.4), None, None));
        assert_eq!(a[0].order_type, "STOP_MARKET");
        let sl_only = r#"[{"algoId":5,"symbol":"BTCUSDT","side":"SELL","orderType":"STOP_MARKET","slTriggerPrice":"100.5","quantity":"0.01"}]"#;
        assert_eq!(parse_open_algo_orders(sl_only).unwrap()[0].trigger, Some(100.5));
        assert_eq!(parse_open_algo_orders("[]"), Some(vec![]));
        assert_eq!(parse_open_algo_orders(r#"[{"symbol":"BTCUSDT"}]"#), None);
        assert_eq!(parse_open_orders(r#"{"code":-1}"#), None);
    }
}
