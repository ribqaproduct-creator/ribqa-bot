//! The exchange's resting orders, read-only, for Positions → Exchange: both
//! books (regular and conditional / algo), each order named by the bot whose
//! stored stop or take-profit id it carries. An order no bot of this app
//! holds the id of is shown as such: placed elsewhere (the exchange's app,
//! another device on the same account), or an id this app lost track of.
//!
//! Reads go through `ExchangeManager::open_orders` only; nothing is sent.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::strategy::StrategyManager;
use super::strategy_live::StrategyLiveManager;
use super::BotManager;
use crate::exchange::providers::binance_parse::OpenOrder;
use crate::exchange::ExchangeManager;
use crate::vault::VaultManager;

/// What the order is to the bot that holds its id.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OrderRole {
    Stop,
    TakeProfit,
    /// A replaced stop whose cancel has not confirmed yet; retried every pass.
    OldStop,
}

/// The bot an order belongs to.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OrderOwner {
    pub bot_id: String,
    pub bot_name: String,
    /// A signal bot (Futures / Spot ...): `bot_id` is its kind.
    pub signal: bool,
    pub role: OrderRole,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpenOrderView {
    #[serde(flatten)]
    pub order: OpenOrder,
    /// None: no bot of this app holds this order's id.
    pub owner: Option<OrderOwner>,
}

/// One algo id a bot of this app holds.
#[derive(Clone, Debug)]
pub struct HeldId {
    pub algo_id: i64,
    pub owner: OrderOwner,
}

/// Pure: names each order by the bot holding its id. Only algo orders carry
/// ids the app stores (stops and take-profits are all algo orders); a
/// regular-book order is never matched by id.
pub fn attribute(orders: Vec<OpenOrder>, held: &[HeldId]) -> Vec<OpenOrderView> {
    let mut out: Vec<OpenOrderView> = orders
        .into_iter()
        .map(|o| {
            let owner = if o.algo { held.iter().find(|h| h.algo_id == o.id).map(|h| h.owner.clone()) } else { None };
            OpenOrderView { order: o, owner }
        })
        .collect();
    out.sort_by(|a, b| a.order.symbol.cmp(&b.order.symbol).then(b.order.algo.cmp(&a.order.algo)).then(a.order.id.cmp(&b.order.id)));
    out
}

/// Every algo id the app's bots hold: DCA / Grid mirror stops (current and
/// replaced) and signal-bot positions' stops and take-profits.
fn held_ids(app: &AppHandle) -> Vec<HeldId> {
    let smgr = app.state::<StrategyManager>();
    let name_of = |id: &str| smgr.bot(id).map(|b| b.cfg.name.clone()).unwrap_or_else(|| id.to_string());
    let mut held = Vec::new();
    for (id, st) in app.state::<StrategyLiveManager>().snapshot() {
        let owner = |role| OrderOwner { bot_id: id.clone(), bot_name: name_of(&id), signal: false, role };
        if let Some(a) = st.stop_algo_id {
            held.push(HeldId { algo_id: a, owner: owner(OrderRole::Stop) });
        }
        for a in &st.stale_stops {
            held.push(HeldId { algo_id: *a, owner: owner(OrderRole::OldStop) });
        }
    }
    for p in app.state::<BotManager>().positions_snapshot() {
        let owner = |role| OrderOwner { bot_id: p.bot_kind.as_str().to_string(), bot_name: p.bot_kind.as_str().to_string(), signal: true, role };
        if let Some(a) = p.stop_algo_id {
            held.push(HeldId { algo_id: a, owner: owner(OrderRole::Stop) });
        }
        if let Some(a) = p.tp_algo_id {
            held.push(HeldId { algo_id: a, owner: owner(OrderRole::TakeProfit) });
        }
    }
    held
}

/// The account's resting orders on `exchange_id`, both books, read with the
/// vaulted key. Binance only; another venue answers `exchangeBinanceOnly`.
#[tauri::command]
pub async fn exchange_open_orders(
    app: AppHandle,
    vault: State<'_, VaultManager>,
    exchange: State<'_, ExchangeManager>,
    exchange_id: String,
) -> Result<Vec<OpenOrderView>, String> {
    if exchange_id != "binance" {
        return Err("exchangeBinanceOnly".into());
    }
    // Polled by Positions: a quiet read, so auto-lock still counts.
    let cred = vault.credential_quiet(&exchange_id).ok_or_else(|| "noVaultedKey".to_string())?;
    let orders = exchange.open_orders(&cred).await.map_err(|e| match e {
        crate::exchange::model::BinanceKeyCheckError::NetworkUnavailable => "binanceUnreachable".to_string(),
        crate::exchange::model::BinanceKeyCheckError::RateLimited => "binanceRateLimited".to_string(),
        crate::exchange::model::BinanceKeyCheckError::Rejected { code, msg } => format!("binanceRefused|{code}: {msg}"),
        e @ crate::exchange::model::BinanceKeyCheckError::InvalidCredentials { .. } => e.key_rejected(&cred.label),
        crate::exchange::model::BinanceKeyCheckError::Unknown => "binanceUnconfirmed".to_string(),
    })?;
    Ok(attribute(orders, &held_ids(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(id: i64, algo: bool, symbol: &str) -> OpenOrder {
        OpenOrder {
            id,
            algo,
            symbol: symbol.into(),
            side: "SELL".into(),
            order_type: if algo { "STOP_MARKET" } else { "LIMIT" }.into(),
            trigger: algo.then_some(42724.4),
            price: (!algo).then_some(1.0),
            qty: None,
            close_position: algo,
            reduce_only: false,
            client_id: None,
        }
    }

    fn held(id: i64, bot: &str, role: OrderRole) -> HeldId {
        HeldId { algo_id: id, owner: OrderOwner { bot_id: bot.into(), bot_name: format!("{bot} name"), signal: false, role } }
    }

    #[test]
    fn each_order_is_named_by_the_bot_holding_its_id() {
        let ids = [held(9001, "b1", OrderRole::Stop), held(9000, "b1", OrderRole::OldStop), held(9001, "x", OrderRole::TakeProfit)];
        let v = attribute(vec![order(9002, true, "BTCUSDT"), order(9001, true, "BTCUSDT"), order(9000, true, "BTCUSDT"), order(9001, false, "ADAUSDT")], &ids);
        let got: Vec<(i64, bool, Option<OrderRole>)> = v.iter().map(|o| (o.order.id, o.order.algo, o.owner.as_ref().map(|w| w.role))).collect();
        assert_eq!(
            got,
            vec![
                // A regular order with a colliding number is not matched.
                (9001, false, None),
                (9000, true, Some(OrderRole::OldStop)),
                (9001, true, Some(OrderRole::Stop)),
                // Placed elsewhere (another device, the exchange's app).
                (9002, true, None),
            ]
        );
        assert_eq!(v[2].owner.as_ref().unwrap().bot_name, "b1 name");
    }

    #[test]
    fn the_view_is_flat_camel_case() {
        let v = attribute(vec![order(1, true, "BTCUSDT")], &[held(1, "b", OrderRole::Stop)]);
        let j = serde_json::to_value(&v[0]).unwrap();
        assert_eq!(j["id"], 1);
        assert_eq!(j["orderType"], "STOP_MARKET");
        assert_eq!(j["closePosition"], true);
        assert_eq!(j["owner"]["role"], "stop");
        assert_eq!(j["owner"]["botId"], "b");
    }
}
