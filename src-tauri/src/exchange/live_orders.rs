//! The live-order surface of `ExchangeManager`: thin wrappers that pair a pure
//! query builder with the signed transport and a pure parser. The bot engine
//! calls these and never touches reqwest, signing or wire formats directly.
//!
//! Everything here can move real money. Every ENGINE call site is reachable
//! only through `bot::engine::live::live_trading_allowed` (compile-time
//! `LIVE_TRADING_ENABLED`, false today) or through a position that path
//! opened, read via `OpenPosition::is_live()`.
//!
//! The engine is not the only caller. `exchange_close_position` and
//! `exchange_close_all` (`exchange/commands.rs`) are user-invoked Tauri
//! commands that reach `reduce_market` in EVERY build, master switch or not —
//! a manual flatten is the one thing this app will do on the real venue
//! today. Do not read the constant as "nothing here sends orders".
//!
//! One-way position mode is required; `hedge_mode` lets the engine refuse
//! before sending an order with the wrong position side.

use reqwest::Method;

use super::model::BinanceKeyCheckError as E;
use super::providers::binance_fills::{parse_user_trades, UserTrade};
use super::providers::binance_http::{now_ms as now, public_get, signed};
use super::providers::binance_parse::{
    parse_algo_id, parse_algo_status, parse_algo_trigger, parse_dual_side, parse_open_algo_orders, parse_open_count,
    parse_open_orders, parse_order_ack, parse_order_fill, parse_order_state, parse_recent_orders, OpenOrder, OrderFill,
    OrderState, RecentOrder,
};
use super::providers::binance_requests as q;
use super::providers::binance_rules::{self as rules_cache, close_parts, parse_all_rules, parse_symbol_rules, SymbolRules};
use super::providers::binance_sign::BinanceSigner;
use super::ExchangeManager;
use crate::vault::model::ExchangeCredential;


/// The books `bn_open_order_count` reads. The app's closePosition stop is an
/// algo order (`/fapi/v1/algoOrder`, CONDITIONAL) and lists only in the
/// second: without it a protected position reads "no open order".
const OPEN_COUNT_PATHS: [&str; 2] = [q::OPEN_ORDERS_PATH, q::OPEN_ALGO_ORDERS_PATH];

impl ExchangeManager {
    /// LOT_SIZE + tick for one symbol (public). Unknown symbol = error, never
    /// a guessed rule. Served from the one shared cache (`binance_rules`):
    /// futures send every symbol whatever `?symbol=` says, so one read
    /// serves every caller for 15 minutes.
    pub(crate) async fn bn_symbol_rules(&self, symbol: &str) -> Result<SymbolRules, E> {
        let base = crate::app::endpoints::binance_futures_base();
        let missing = || E::Rejected {
            code: 0,
            msg: format!("no trading rules for {symbol}"),
        };
        if let Some(hit) = rules_cache::cached(&base, symbol) {
            return hit.ok_or_else(missing);
        }
        let body = public_get(&self.client, &format!("/fapi/v1/exchangeInfo?symbol={symbol}")).await?;
        match parse_all_rules(&body) {
            Some(all) => {
                let hit = all.get(symbol).copied();
                rules_cache::store(&base, all);
                hit.ok_or_else(missing)
            }
            None => parse_symbol_rules(&body, symbol).ok_or_else(missing),
        }
    }

    /// Re-reads Binance's clock; the offset in ms, None when unreachable.
    pub async fn sync_clock(&self) -> Option<i64> {
        crate::exchange::providers::binance_http::sync_clock(&self.client).await;
        crate::exchange::providers::binance_http::clock_offset_ms()
    }

    /// Sets the symbol's initial leverage.
    pub(crate) async fn bn_set_leverage(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str, leverage: u8) -> Result<(), E> {
        // -1000 is Binance's "unknown error": transient by definition (the
        // futures testnet returns it on most leverage changes). One retry;
        // a second failure refuses the entry as before.
        match self.post_leverage(key, secret, symbol, leverage).await {
            Err(E::Rejected { code: -1000, .. }) => {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                self.post_leverage(key, secret, symbol, leverage).await
            }
            other => other,
        }
    }

    async fn post_leverage(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str, leverage: u8) -> Result<(), E> {
        signed(
            &self.client,
            Method::POST,
            q::LEVERAGE_PATH,
            &q::leverage_query(symbol, leverage, now()),
            key,
            secret,
        )
        .await
        .map(|_| ())
    }

    /// Puts the symbol on ISOLATED margin. Already isolated (-4046) is fine.
    pub(crate) async fn bn_set_isolated(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str) -> Result<(), E> {
        match signed(
            &self.client,
            Method::POST,
            q::MARGIN_TYPE_PATH,
            &q::isolated_margin_query(symbol, now()),
            key,
            secret,
        )
        .await
        {
            Ok(_) | Err(E::Rejected { code: -4046, .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Open orders on `symbol` across BOTH books (regular + algo). A leftover
    /// closePosition stop on a flat symbol would act on the next position.
    pub(crate) async fn bn_open_order_count(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str) -> Result<usize, E> {
        let mut total = 0;
        for path in OPEN_COUNT_PATHS {
            let body = signed(
                &self.client,
                Method::GET,
                path,
                &q::symbol_query(symbol, now()),
                key,
                secret,
            )
            .await?;
            total += parse_open_count(&body).ok_or(E::Unknown)?;
        }
        Ok(total)
    }

    /// Every resting order on the account, both books (read-only): the
    /// regular `GET /fapi/v1/openOrders` and the conditional `GET
    /// /fapi/v1/openAlgoOrders`, each without a symbol (all symbols; weight
    /// 40 each, read only when the user opens the Exchange tab).
    pub(crate) async fn bn_open_orders(&self, key: &str, secret: BinanceSigner<'_>) -> Result<Vec<OpenOrder>, E> {
        let regular = signed(&self.client, Method::GET, q::OPEN_ORDERS_PATH, &q::timestamp_query(now()), key, secret).await?;
        let algo = signed(&self.client, Method::GET, q::OPEN_ALGO_ORDERS_PATH, &q::timestamp_query(now()), key, secret).await?;
        let mut out = parse_open_orders(&regular).ok_or(E::Unknown)?;
        out.extend(parse_open_algo_orders(&algo).ok_or(E::Unknown)?);
        Ok(out)
    }

    /// The order sent with `client_id`, or `Rejected{-2013}` if none exists.
    pub(crate) async fn bn_order_by_client_id(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        client_id: &str,
    ) -> Result<OrderState, E> {
        let body = signed(
            &self.client,
            Method::GET,
            q::ORDER_PATH,
            &q::order_by_client_id_query(symbol, client_id, now()),
            key,
            secret,
        )
        .await?;
        parse_order_state(&body).ok_or(E::Unknown)
    }

    /// The fill of a MARKET order answer. When the answer carries no price
    /// (the futures testnet omits avgPrice and cumQuote on a FILLED order),
    /// the order is read back by its id. Unknown only when that also shows
    /// no priced execution; callers then re-read the position.
    async fn fill_or_read_back(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str, body: &str) -> Result<OrderFill, E> {
        if let Some(fill) = parse_order_fill(body) {
            return Ok(fill);
        }
        let order_id = parse_order_ack(body).ok_or(E::Unknown)?;
        for attempt in 0..3u64 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(250 * attempt)).await;
            }
            let Ok(read) = signed(
                &self.client,
                Method::GET,
                q::ORDER_PATH,
                &q::order_by_id_query(symbol, order_id, now()),
                key,
                secret,
            )
            .await
            else {
                continue;
            };
            if let Some(fill) = parse_order_state(&read).and_then(|s| s.fill) {
                return Ok(fill);
            }
        }
        Err(E::Unknown)
    }

    /// The symbol's latest orders (read-only). Reconcile uses them to tell
    /// an entry of this app (client-id prefix) from the user's own trade.
    pub(crate) async fn bn_recent_orders(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str) -> Result<Vec<RecentOrder>, E> {
        let body = signed(
            &self.client,
            Method::GET,
            q::ALL_ORDERS_PATH,
            &q::recent_orders_query(symbol, q::RECENT_ORDERS_LIMIT, now()),
            key,
            secret,
        )
        .await?;
        parse_recent_orders(&body).ok_or(E::Unknown)
    }

    /// True when the account runs hedge (dual-side) mode.
    pub(crate) async fn bn_hedge_mode(&self, key: &str, secret: BinanceSigner<'_>) -> Result<bool, E> {
        let body = signed(
            &self.client,
            Method::GET,
            q::DUAL_SIDE_PATH,
            &q::timestamp_query(now()),
            key,
            secret,
        )
        .await?;
        parse_dual_side(&body).ok_or(E::NetworkUnavailable)
    }

    /// Opening MARKET order (BUY a long, SELL a short); the real fill back.
    /// `Unknown` = it may have executed: look it up by `client_id`.
    pub(crate) async fn bn_open_market(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        qty: f64,
        client_id: &str,
    ) -> Result<OrderFill, E> {
        let query = q::market_open_query(symbol, long, qty, client_id, now());
        let body = signed(
            &self.client,
            Method::POST,
            q::ORDER_PATH,
            &query,
            key,
            secret,
        )
        .await?;
        self.own_order(symbol, &body);
        self.fill_or_read_back(key, secret, symbol, &body).await
    }

    /// Records the order id in Binance's answer as this app's own (the
    /// foreign-trade check). An answer without an id records nothing; an
    /// entry is still recognised by its client id.
    fn own_order(&self, symbol: &str, body: &str) {
        if let Some(id) = parse_order_ack(body) {
            self.own.record_order(symbol, id, now());
        }
    }

    /// Reduce-only close of `qty`, in parts when it exceeds the symbol's
    /// MARKET_LOT_SIZE cap; one fill back with the volume-weighted price. A
    /// part that fails stops the loop: what closed so far is reported by the
    /// account on the next tick, and the caller retries the rest.
    pub(crate) async fn bn_reduce_market_all(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        qty: f64,
    ) -> Result<OrderFill, E> {
        let parts = match self.bn_symbol_rules(symbol).await {
            Ok(rules) => close_parts(qty, rules.market_max_qty, rules.lot),
            Err(_) => vec![qty],
        };
        let (mut filled, mut value, mut order_id) = (0.0, 0.0, 0);
        for part in parts {
            let fill = self.bn_reduce_market(key, secret, symbol, long, part).await?;
            filled += fill.executed_qty;
            value += fill.executed_qty * fill.avg_price;
            order_id = fill.order_id;
        }
        if filled <= 0.0 {
            return Err(E::Unknown);
        }
        Ok(OrderFill { order_id, avg_price: value / filled, executed_qty: filled })
    }

    /// Reduce-only MARKET close of `qty` on the closing side; the real fill.
    pub(crate) async fn bn_reduce_market(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        qty: f64,
    ) -> Result<OrderFill, E> {
        let query = q::reduce_market_query(symbol, long, qty, &q::close_client_id(), now());
        let body = signed(
            &self.client,
            Method::POST,
            q::ORDER_PATH,
            &query,
            key,
            secret,
        )
        .await?;
        self.own_order(symbol, &body);
        self.fill_or_read_back(key, secret, symbol, &body).await
    }

    /// Exchange-side stop / take-profit (closePosition algo order). Returns
    /// the algo id, which the position persists so it can be replaced,
    /// cancelled and queried later.
    pub(crate) async fn bn_place_protective(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        kind: q::Protective,
        trigger: f64,
    ) -> Result<i64, E> {
        self.bn_place_protective_read(key, secret, symbol, long, kind, trigger).await.map(|(id, _)| id)
    }

    /// `bn_place_protective` with the `triggerPrice` the exchange answered
    /// with (None when the answer has none): the stop price the UI shows.
    pub(crate) async fn bn_place_protective_read(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        kind: q::Protective,
        trigger: f64,
    ) -> Result<(i64, Option<f64>), E> {
        let query = q::protective_query(symbol, long, kind, trigger, now());
        let body = signed(
            &self.client,
            Method::POST,
            q::ALGO_ORDER_PATH,
            &query,
            key,
            secret,
        )
        .await?;
        let id = parse_algo_id(&body).ok_or(E::Unknown)?;
        self.own.record_algo(symbol, id, now());
        Ok((id, parse_algo_trigger(&body)))
    }

    /// Reduce-only quantity stop (the breakeven stop); its algo id.
    pub(crate) async fn bn_place_reduce_stop(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        long: bool,
        qty: f64,
        trigger: f64,
    ) -> Result<i64, E> {
        let body = signed(
            &self.client,
            Method::POST,
            q::ALGO_ORDER_PATH,
            &q::reduce_stop_query(symbol, long, qty, trigger, now()),
            key,
            secret,
        )
        .await?;
        let id = parse_algo_id(&body).ok_or(E::Unknown)?;
        self.own.record_algo(symbol, id, now());
        Ok(id)
    }

    pub(crate) async fn bn_cancel_algo(&self, key: &str, secret: BinanceSigner<'_>, algo_id: i64) -> Result<(), E> {
        let query = q::algo_id_query(algo_id, now());
        signed(
            &self.client,
            Method::DELETE,
            q::ALGO_ORDER_PATH,
            &query,
            key,
            secret,
        )
        .await
        .map(|_| ())
    }

    /// The algo order's `algoStatus` (NEW, TRIGGERED, FINISHED, CANCELED …).
    pub(crate) async fn bn_algo_status(&self, key: &str, secret: BinanceSigner<'_>, algo_id: i64) -> Result<String, E> {
        self.bn_algo_read(key, secret, algo_id).await.map(|(s, _)| s)
    }

    /// The algo order's `algoStatus` and the `triggerPrice` it holds.
    pub(crate) async fn bn_algo_read(&self, key: &str, secret: BinanceSigner<'_>, algo_id: i64) -> Result<(String, Option<f64>), E> {
        // A just-placed algo order can read as -2013 "does not exist" for a
        // moment (seen on the futures testnet): two short retries.
        let mut attempt = 0u64;
        loop {
            let body = signed(
                &self.client,
                Method::GET,
                q::ALGO_ORDER_PATH,
                &q::algo_id_query(algo_id, now()),
                key,
                secret,
            )
            .await;
            match body {
                Err(E::Rejected { code: -2013, .. }) if attempt < 2 => {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(300 * attempt)).await;
                }
                other => {
                    let body = other?;
                    let status = parse_algo_status(&body).ok_or(E::NetworkUnavailable)?;
                    return Ok((status, parse_algo_trigger(&body)));
                }
            }
        }
    }

    /// Cancels every open order on the symbol in BOTH books (regular and
    /// algo) so no protective order outlives its position and fires on a
    /// later one. Both are attempted; the first error is returned.
    pub(crate) async fn bn_cancel_symbol_orders(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
    ) -> Result<(), E> {
        let regular = signed(
            &self.client,
            Method::DELETE,
            q::ALL_OPEN_ORDERS_PATH,
            &q::symbol_query(symbol, now()),
            key,
            secret,
        )
        .await;
        let algo = signed(
            &self.client,
            Method::DELETE,
            q::ALGO_OPEN_ORDERS_PATH,
            &q::symbol_query(symbol, now()),
            key,
            secret,
        )
        .await;
        regular.and(algo).map(|_| ())
    }

    /// The account's fills on `symbol` since `start_ms`, fetched in 7-day
    /// windows (Binance's limit), so a position held longer still settles on
    /// its real exit fills.
    pub(crate) async fn bn_user_trades(
        &self,
        key: &str,
        secret: BinanceSigner<'_>,
        symbol: &str,
        start_ms: u64,
        end: u64,
    ) -> Result<Vec<UserTrade>, E> {
        let mut trades = Vec::new();
        for (from, to) in trade_windows(start_ms, end) {
            let body = signed(
                &self.client,
                Method::GET,
                q::USER_TRADES_PATH,
                &q::user_trades_query(symbol, from, to, now()),
                key,
                secret,
            )
            .await?;
            trades.extend(parse_user_trades(&body).ok_or(E::Unknown)?);
        }
        Ok(trades)
    }

    pub(crate) async fn bn_maint_rate(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str, notional: f64) -> Result<f64, E> {
        use super::providers::binance_brackets as br;
        let body = signed(&self.client, Method::GET, br::BRACKET_PATH, &br::bracket_query(symbol, now()), key, secret).await?;
        br::parse_maint_rate(&body, symbol, notional).ok_or(E::Unknown)
    }

    /// Funding `symbol` received or paid in [start, end], USDT.
    pub(crate) async fn bn_funding(&self, key: &str, secret: BinanceSigner<'_>, symbol: &str, start_ms: u64, end: u64) -> Result<f64, E> {
        use super::providers::binance_income as inc;
        let query = inc::funding_query(symbol, start_ms, end, now());
        let body = signed(&self.client, Method::GET, inc::INCOME_PATH, &query, key, secret).await?;
        inc::parse_funding_usdt(&body).ok_or(E::Unknown)
    }
}

/// [start, end] cut into consecutive windows no longer than userTrades allows.
fn trade_windows(start: u64, end: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut from = start;
    while from < end {
        let to = (from + q::USER_TRADES_MAX_SPAN_MS - 1).min(end);
        out.push((from, to));
        from = to + 1;
    }
    if out.is_empty() {
        out.push((start, end.max(start)));
    }
    out
}

// ---- Calls only the DCA / Grid mirror (`bot::strategy_live`) makes.

/// What a reduce-only close in parts did: the parts that filled as one fill
/// (volume-weighted), and the error that stopped the rest. Both can be set.
#[derive(Debug, Clone, PartialEq)]
pub struct ReduceOutcome {
    pub fill: Option<OrderFill>,
    pub err: Option<E>,
}

/// Sends `parts` one after the other and stops at the first error, keeping
/// what filled before it.
async fn send_parts<Fut: std::future::Future<Output = Result<OrderFill, E>>>(parts: Vec<f64>, mut send: impl FnMut(f64) -> Fut) -> ReduceOutcome {
    let (mut qty, mut value, mut order_id) = (0.0, 0.0, 0);
    let mut err = None;
    for part in parts {
        match send(part).await {
            Ok(f) => {
                qty += f.executed_qty;
                value += f.executed_qty * f.avg_price;
                order_id = f.order_id;
            }
            Err(e) => {
                err = Some(e);
                break;
            }
        }
    }
    let fill = (qty > 0.0).then(|| OrderFill { order_id, avg_price: value / qty, executed_qty: qty });
    if fill.is_none() && err.is_none() {
        err = Some(E::Unknown);
    }
    ReduceOutcome { fill, err }
}

/// The closePosition stop with this app's own id. Binance: `clientAlgoId`
/// is "a unique id among open orders" (POST /fapi/v1/algoOrder, read 22 Dec
/// 2026), so the same id sent twice cannot leave two stops.
fn own_stop_query(symbol: &str, long: bool, trigger: f64, client_id: &str, ts: u64) -> String {
    format!("{}&clientAlgoId={client_id}", q::protective_query(symbol, long, q::Protective::Stop, trigger, ts))
}

/// `GET /fapi/v1/algoOrder` takes `algoId` or `clientAlgoId`.
fn algo_client_id_query(client_id: &str, ts: u64) -> String {
    format!("clientAlgoId={client_id}&timestamp={ts}")
}

impl ExchangeManager {
    /// Places the whole-position stop under `client_id` (Binance), so a lost
    /// answer can be looked up. Other venues place it as `place_stop_read`.
    pub async fn place_stop_own(&self, cred: &ExchangeCredential, symbol: &str, long: bool, trigger: f64, client_id: &str) -> Result<(i64, Option<f64>), E> {
        if cred.exchange_id != "binance" {
            return self.place_stop_read(cred, symbol, long, trigger).await;
        }
        let query = own_stop_query(symbol, long, trigger, client_id, now());
        let body = signed(&self.client, Method::POST, q::ALGO_ORDER_PATH, &query, &cred.api_key, cred.binance_signer()).await?;
        let id = parse_algo_id(&body).ok_or(E::Unknown)?;
        self.own.record_algo(symbol, id, now());
        Ok((id, parse_algo_trigger(&body)))
    }

    /// The stop sent under `client_id` (Binance only): its algo id, status
    /// and trigger, or `Rejected{-2013}` when Binance has none. An order just
    /// placed can read as missing for a moment: two short retries.
    pub async fn stop_by_client_id(&self, cred: &ExchangeCredential, symbol: &str, client_id: &str) -> Result<(i64, String, Option<f64>), E> {
        if cred.exchange_id != "binance" {
            return Err(E::Unknown);
        }
        let mut attempt = 0u64;
        loop {
            let query = algo_client_id_query(client_id, now());
            match signed(&self.client, Method::GET, q::ALGO_ORDER_PATH, &query, &cred.api_key, cred.binance_signer()).await {
                Err(E::Rejected { code: -2013, .. }) if attempt < 2 => {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(300 * attempt)).await;
                }
                other => {
                    let body = other?;
                    let id = parse_algo_id(&body).ok_or(E::Unknown)?;
                    let status = parse_algo_status(&body).ok_or(E::Unknown)?;
                    self.own.record_algo(symbol, id, now());
                    return Ok((id, status, parse_algo_trigger(&body)));
                }
            }
        }
    }

    /// `reduce_market_all` that also reports what filled before an error.
    /// Binance splits at the symbol's MARKET_LOT_SIZE here; the other venues
    /// answer for the whole close.
    pub async fn reduce_market_parts(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> ReduceOutcome {
        if cred.exchange_id != "binance" {
            return match self.reduce_market_all(cred, symbol, long, qty).await {
                Ok(f) => ReduceOutcome { fill: Some(f), err: None },
                Err(e) => ReduceOutcome { fill: None, err: Some(e) },
            };
        }
        let parts = match self.bn_symbol_rules(symbol).await {
            Ok(rules) => close_parts(qty, rules.market_max_qty, rules.lot),
            Err(_) => vec![qty],
        };
        send_parts(parts, |part| self.bn_reduce_market(&cred.api_key, cred.binance_signer(), symbol, long, part)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cover_the_span_without_gaps_or_overlap() {
        let day = 24 * 3_600_000;
        let w = trade_windows(0, 16 * day);
        assert_eq!(w.len(), 3);
        assert_eq!(w[0], (0, 7 * day - 1));
        assert_eq!(w[1].0, 7 * day);
        assert_eq!(w.last().unwrap().1, 16 * day);
        assert!(w.iter().all(|(a, b)| b - a < q::USER_TRADES_MAX_SPAN_MS));
        assert_eq!(trade_windows(5, 5), vec![(5, 5)]);
    }

    #[test]
    fn a_protected_binance_position_never_reads_as_no_open_order() {
        assert!(OPEN_COUNT_PATHS.contains(&q::OPEN_ALGO_ORDERS_PATH), "the algo book holds the stop");
        // The regular book is empty; the app's closePosition stop rests in the algo book.
        let regular = "[]";
        let algo = r#"[{"algoId":9001,"clientAlgoId":"as17597000001230","algoType":"CONDITIONAL","orderType":"STOP_MARKET","symbol":"BTCUSDT","side":"SELL","quantity":"0","triggerPrice":"42724.4","closePosition":true,"workingType":"CONTRACT_PRICE","algoStatus":"NEW"}]"#;
        let total: usize = [regular, algo].iter().map(|b| parse_open_count(b).unwrap()).sum();
        assert_eq!(total, 1);
    }
}

#[cfg(test)]
mod mirror_tests {
    use super::*;

    #[test]
    fn the_own_stop_carries_its_id_and_is_looked_up_by_it() {
        use crate::exchange::providers::binance_http::{classify_request, RequestClass};
        let cid = "asabcdefgh-3-1792000000000";
        let place = own_stop_query("BTCUSDT", true, 40_000.0, cid, 1);
        assert_eq!(
            place,
            "algoType=CONDITIONAL&symbol=BTCUSDT&side=SELL&type=STOP_MARKET&triggerPrice=40000&closePosition=true&workingType=CONTRACT_PRICE&timestamp=1&clientAlgoId=asabcdefgh-3-1792000000000"
        );
        let read = algo_client_id_query(cid, 1);
        assert_eq!(read, "clientAlgoId=asabcdefgh-3-1792000000000&timestamp=1");
        // Both still go out while a 429 holds other requests.
        for (m, query) in [(Method::POST, &place), (Method::GET, &read)] {
            assert_eq!(classify_request(&m, q::ALGO_ORDER_PATH, query), RequestClass::Protective);
        }
    }

    #[test]
    fn a_close_that_fails_midway_still_reports_what_filled() {
        let run = |answers: Vec<Result<OrderFill, E>>| {
            let mut it = answers.into_iter();
            tauri::async_runtime::block_on(send_parts(vec![1.0, 1.0, 1.0], |_| std::future::ready(it.next().expect("no part after an error"))))
        };
        let fill = |id, px| Ok(OrderFill { order_id: id, avg_price: px, executed_qty: 1.0 });
        let out = run(vec![fill(1, 100.0), fill(2, 102.0), Err(E::Unknown)]);
        assert_eq!(out.fill, Some(OrderFill { order_id: 2, avg_price: 101.0, executed_qty: 2.0 }));
        assert_eq!(out.err, Some(E::Unknown));
        let out = run(vec![Err(E::RateLimited)]);
        assert_eq!(out, ReduceOutcome { fill: None, err: Some(E::RateLimited) });
        let out = run(vec![fill(1, 100.0), fill(2, 100.0), fill(3, 103.0)]);
        assert_eq!((out.fill.map(|f| f.executed_qty), out.err), (Some(3.0), None));
    }
}
