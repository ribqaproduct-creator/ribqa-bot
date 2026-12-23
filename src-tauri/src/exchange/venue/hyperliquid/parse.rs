//! Hyperliquid `/info` answers on the engine's vocabulary (pure). Shapes
//! from the docs (info endpoint, perpetuals), read 15 Dec 2026; the
//! fixtures in `tests.rs` are cut from the docs' own examples.

use std::collections::HashMap;

use serde_json::Value;

use crate::exchange::model::{FuturesAccount, FuturesPosition};
use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_parse::{OrderFill, OrderState, RecentOrder};
use crate::exchange::providers::binance_requests::Side;

use super::rules::{num, symbol_for};

pub fn txt(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn uint(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// An order status (`orderStatus`, `historicalOrders`) as the engine names
/// order states. Every `…Canceled` is CANCELED, every `…Rejected` REJECTED.
pub fn order_status(s: &str) -> &'static str {
    match s {
        "open" => "NEW",
        "filled" => "FILLED",
        "triggered" => "TRIGGERED",
        "scheduledCancel" => "CANCELED",
        s if s.ends_with("Canceled") || s == "canceled" => "CANCELED",
        s if s.ends_with("Rejected") || s == "rejected" => "REJECTED",
        _ => "UNKNOWN",
    }
}

/// A protective order's status as `algo_status` answers: resting = NEW,
/// fired (`triggered`, or `filled`) = FINISHED.
pub fn stop_status(s: &str) -> &'static str {
    match order_status(s) {
        "TRIGGERED" | "FILLED" => "FINISHED",
        other => other,
    }
}

/// One order as `orderStatus` reports it (`{"status":"order","order":
/// {"order":{…},"status":…}}`); None for `{"status":"unknownOid"}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub oid: u64,
    pub coin: String,
    pub buy: bool,
    pub status: String,
    pub orig_sz: f64,
    /// Size still resting.
    pub sz: f64,
    pub trigger: Option<f64>,
    pub is_trigger: bool,
    pub position_tpsl: bool,
    pub reduce_only: bool,
    pub cloid: String,
    pub time: u64,
}

impl Order {
    pub fn from_row(o: &Value, status: &str, time: u64) -> Option<Self> {
        let trigger = num(o.get("triggerPx").unwrap_or(&Value::Null));
        Some(Order {
            oid: uint(o, "oid"),
            coin: o.get("coin")?.as_str()?.to_string(),
            buy: txt(o, "side") == "B",
            status: status.to_string(),
            orig_sz: num(o.get("origSz").unwrap_or(&Value::Null)),
            sz: num(o.get("sz").unwrap_or(&Value::Null)),
            trigger: (trigger > 0.0).then_some(trigger),
            is_trigger: o.get("isTrigger").and_then(Value::as_bool).unwrap_or(false),
            position_tpsl: o.get("isPositionTpsl").and_then(Value::as_bool).unwrap_or(false),
            reduce_only: o.get("reduceOnly").and_then(Value::as_bool).unwrap_or(false),
            cloid: txt(o, "cloid").to_ascii_lowercase(),
            time,
        })
    }

    /// What has executed: original size less what still rests.
    pub fn executed(&self) -> f64 {
        (self.orig_sz - self.sz).max(0.0)
    }
}

pub fn order_status_reply(v: &Value) -> Option<Order> {
    if v.get("status").and_then(Value::as_str) != Some("order") {
        return None;
    }
    let wrap = v.get("order")?;
    let status = wrap.get("status").and_then(Value::as_str).unwrap_or_default();
    Order::from_row(wrap.get("order")?, status, uint(wrap, "statusTimestamp"))
}

/// Fills of one order, summed: (quantity, quantity x price).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FillSum {
    pub qty: f64,
    pub value: f64,
}

impl FillSum {
    pub fn avg(&self) -> f64 {
        if self.qty > 0.0 {
            self.value / self.qty
        } else {
            0.0
        }
    }
}

/// `userFills` / `userFillsByTime` rows summed by oid.
pub fn fills_by_oid(rows: &Value) -> HashMap<u64, FillSum> {
    let mut m: HashMap<u64, FillSum> = HashMap::new();
    for f in rows.as_array().into_iter().flatten() {
        let (px, sz) = (num(f.get("px").unwrap_or(&Value::Null)), num(f.get("sz").unwrap_or(&Value::Null)));
        let e = m.entry(uint(f, "oid")).or_default();
        e.qty += sz;
        e.value += sz * px;
    }
    m
}

/// The engine's state of an order, with its fill (from the fills when the
/// order shows an executed size).
pub fn order_state(o: &Order, fills: Option<FillSum>) -> OrderState {
    let f = fills.unwrap_or_default();
    let qty = if f.qty > 0.0 { f.qty } else { o.executed() };
    let fill = (qty > 0.0 && f.avg() > 0.0).then(|| OrderFill { order_id: o.oid as i64, avg_price: f.avg(), executed_qty: qty });
    OrderState { status: order_status(&o.status).to_string(), fill }
}

/// `historicalOrders` rows of `coin` → the engine's recent orders.
pub fn recent_orders(rows: &Value, coin: &str, fills: &HashMap<u64, FillSum>) -> Vec<RecentOrder> {
    let mut out: Vec<RecentOrder> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Order::from_row(r.get("order")?, r.get("status")?.as_str()?, uint(r, "statusTimestamp")))
        .filter(|o| o.coin == coin)
        .map(|o| {
            let f = fills.get(&o.oid).copied().unwrap_or_default();
            RecentOrder {
                order_id: o.oid as i64,
                client_order_id: o.cloid.clone(),
                buy: o.buy,
                status: order_status(&o.status).to_string(),
                avg_price: f.avg(),
                executed_qty: if f.qty > 0.0 { f.qty } else { o.executed() },
                reducing: o.reduce_only,
                update_time: o.time,
            }
        })
        .collect();
    out.sort_by_key(|o| o.update_time);
    out
}

/// `frontendOpenOrders` rows of `coin` (regular and trigger orders).
pub fn open_orders(rows: &Value, coin: &str) -> Vec<Order> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Order::from_row(r, "open", uint(r, "timestamp")))
        .filter(|o| o.coin == coin)
        .collect()
}

/// One open perpetual position (`clearinghouseState.assetPositions`).
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub coin: String,
    /// Signed size in coin (positive long).
    pub szi: f64,
    pub entry: f64,
    pub upnl: f64,
    /// `leverage.type`: "isolated" or "cross".
    pub margin: String,
}

pub fn positions(state: &Value) -> Vec<Position> {
    state
        .get("assetPositions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|ap| {
            let p = ap.get("position")?;
            let szi = num(p.get("szi")?);
            (szi != 0.0).then(|| Position {
                coin: txt(p, "coin"),
                szi,
                entry: num(p.get("entryPx").unwrap_or(&Value::Null)),
                upnl: num(p.get("unrealizedPnl").unwrap_or(&Value::Null)),
                margin: p.pointer("/leverage/type").and_then(Value::as_str).unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// `clearinghouseState` → the account the engine reads. Account value
/// includes the open profit; the wallet balance does not.
pub fn futures_account(state: &Value) -> FuturesAccount {
    let pos = positions(state);
    let upnl: f64 = pos.iter().map(|p| p.upnl).sum();
    let value = num(state.pointer("/marginSummary/accountValue").unwrap_or(&Value::Null));
    FuturesAccount {
        total_wallet_balance: value - upnl,
        available_balance: num(state.get("withdrawable").unwrap_or(&Value::Null)),
        total_unrealized_pnl: upnl,
        positions: pos
            .iter()
            .map(|p| FuturesPosition { symbol: symbol_for(&p.coin), position_amt: p.szi, entry_price: p.entry, unrealized_pnl: p.upnl })
            .collect(),
    }
}

/// `userFillsByTime` rows of `coin` → trades. The fee is in `feeToken`
/// (USDC), positive when charged, as the engine's commission.
pub fn user_trades(rows: &Value, coin: &str) -> Vec<UserTrade> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|f| txt(f, "coin") == coin)
        .map(|f| UserTrade {
            id: uint(f, "tid") as i64,
            order_id: uint(f, "oid") as i64,
            side: if txt(f, "side") == "B" { Side::Buy } else { Side::Sell },
            price: num(f.get("px").unwrap_or(&Value::Null)),
            qty: num(f.get("sz").unwrap_or(&Value::Null)),
            commission: num(f.get("fee").unwrap_or(&Value::Null)),
            commission_asset: txt(f, "feeToken"),
            time: uint(f, "time"),
        })
        .collect()
}

/// `userRole`: ("user" | "agent" | "vault" | "subAccount" | "missing", the
/// master account an agent trades for).
pub fn user_role(v: &Value) -> (String, Option<String>) {
    let role = txt(v, "role");
    let user = v.pointer("/data/user").and_then(Value::as_str).map(str::to_ascii_lowercase);
    (role, user)
}

/// `extraAgents`: the named API wallets of an account, (address, validUntil).
pub fn extra_agents(v: &Value) -> Vec<(String, u64)> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|a| (txt(a, "address").to_ascii_lowercase(), uint(a, "validUntil")))
        .collect()
}

/// `activeAssetData`: the leverage type on a coin ("isolated" / "cross"),
/// when the answer carries one.
pub fn leverage_type(v: &Value) -> Option<String> {
    v.pointer("/leverage/type").and_then(Value::as_str).map(str::to_string)
}
