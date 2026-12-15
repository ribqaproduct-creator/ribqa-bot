//! A symbol's trading rules from the public exchangeInfo endpoint: LOT_SIZE
//! (quantity step + minimum) and PRICE_FILTER (tick size).
//!
//! Both matter for a real order. An OPEN or PARTIAL quantity is computed by
//! us, so it must sit on the step or Binance answers 400 — indistinguishable
//! from a bad key. The tick matters for trigger prices: Sentinel levels carry
//! more decimals than most ticks (a 2.5×ATR stop is not a round number), and
//! an over-precise `triggerPrice` is rejected (-1111), which on the stop
//! would flatten every entry the moment it opened.
//!
//! The minimum order is read from MIN_NOTIONAL (`notional` on USD-M futures,
//! `minNotional` on spot) and from spot's newer NOTIONAL filter
//! (`minNotional`). The smallest order Binance accepts at a price is not
//! MIN_NOTIONAL alone: the quantity must also sit on the lot step and reach
//! minQty (`min_order_usdt`). BTCUSDT on 7 Dec 2026: step 0.001 at 46,327.7
//! makes the smallest valid order 0.002 BTC = 92.66 USDT, not 50.
//!
//! ONE CACHE for every caller (`cached` / `store` / `invalidate`): USD-M
//! futures ignore `?symbol=` on exchangeInfo and send all ~520 symbols
//! (1.2 MB) every time, so a per-call read on the 4 s mirror tick moved tens
//! of GB a day. The whole answer is parsed once and kept 15 minutes; an
//! order refused for size or precision (-4164, -1013, -1111) drops it so the
//! next read is fresh.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LotStep {
    pub step: f64,
    pub min_qty: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymbolRules {
    pub lot: LotStep,
    pub tick: f64,
    /// MARKET_LOT_SIZE maxQty: the largest single MARKET order. None when the
    /// filter is absent. A close above it is sent in parts.
    pub market_max_qty: Option<f64>,
    /// MIN_NOTIONAL `notional` (futures) or `minNotional` (spot
    /// MIN_NOTIONAL / NOTIONAL), USDT; 0 when absent. An entry below it is
    /// refused up front instead of being rejected by Binance.
    pub min_notional: f64,
    /// `status == "TRADING"` (absent status reads as trading). A SETTLING,
    /// PENDING_TRADING or delisted symbol refuses new positions for good, so
    /// the entry is judged once instead of retried every tick.
    pub trading: bool,
}

#[derive(Deserialize)]
struct ExchangeInfo {
    symbols: Vec<SymbolInfo>,
}

#[derive(Deserialize)]
struct SymbolInfo {
    symbol: String,
    #[serde(default)]
    status: Option<String>,
    filters: Vec<SymbolFilter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolFilter {
    filter_type: String,
    step_size: Option<String>,
    min_qty: Option<String>,
    max_qty: Option<String>,
    tick_size: Option<String>,
    notional: Option<String>,
    /// Spot MIN_NOTIONAL and NOTIONAL carry the minimum here.
    min_notional: Option<String>,
}

fn num(v: &Option<String>) -> f64 {
    v.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.0)
}

/// Parses one symbol's rules. None for an unknown symbol, a missing filter or
/// a non-positive step/tick — never a guessed value: a guessed step becomes
/// a rejected order or a wrong position size.
pub fn parse_symbol_rules(body: &str, symbol: &str) -> Option<SymbolRules> {
    let info: ExchangeInfo = serde_json::from_str(body).ok()?;
    info.symbols.iter().find(|s| s.symbol == symbol).and_then(rules_of)
}

/// Every symbol's rules in one exchangeInfo answer (symbols whose filters
/// are unusable are left out, never guessed). None when the body is not
/// exchangeInfo at all.
pub fn parse_all_rules(body: &str) -> Option<HashMap<String, SymbolRules>> {
    let info: ExchangeInfo = serde_json::from_str(body).ok()?;
    Some(info.symbols.iter().filter_map(|s| Some((s.symbol.clone(), rules_of(s)?))).collect())
}

fn rules_of(sym: &SymbolInfo) -> Option<SymbolRules> {
    let filter = |t: &str| sym.filters.iter().find(|f| f.filter_type == t);
    let lot = filter("LOT_SIZE")?;
    let price = filter("PRICE_FILTER")?;
    // Futures MIN_NOTIONAL: `notional`; spot MIN_NOTIONAL / NOTIONAL:
    // `minNotional`. The strictest one present applies.
    let min_notional = ["MIN_NOTIONAL", "NOTIONAL"]
        .iter()
        .filter_map(|t| filter(t))
        .map(|f| num(&f.notional).max(num(&f.min_notional)))
        .fold(0.0, f64::max);
    let rules = SymbolRules {
        lot: LotStep {
            step: num(&lot.step_size),
            min_qty: num(&lot.min_qty),
        },
        tick: num(&price.tick_size),
        market_max_qty: filter("MARKET_LOT_SIZE")
            .map(|f| num(&f.max_qty))
            .filter(|q| *q > 0.0),
        min_notional,
        trading: sym.status.as_deref().map_or(true, |s| s == "TRADING"),
    };
    (rules.lot.step > 0.0 && rules.tick > 0.0).then_some(rules)
}

/// Margin on MIN_NOTIONAL for an order this app sizes itself: the price it
/// sizes at (last 1m close, a ticker read) can sit a little off the price
/// Binance checks the order against.
pub const MIN_ORDER_DRIFT: f64 = 1.02;

/// The smallest order (USDT notional) on a symbol at `price` (pure): the
/// smallest quantity on the lot step that is at least `min_qty` and whose
/// notional reaches `min_notional`, rounded up to the cent. The only copy:
/// `bot::engine::tv_trade::symbol_min_usdt` delegates here. None without a
/// usable price or step.
pub fn min_order_usdt(min_qty: f64, step: f64, min_notional: f64, price: f64) -> Option<f64> {
    // The math lives in the strategy limits (pure, also mounted by the bot
    // farm) so paper and backtest apply the very same minimum.
    crate::bot::strategy::limits::min_order_usdt(min_qty, step, min_notional, price)
}

impl SymbolRules {
    /// The order-size part of the rules, as paper and backtest apply it.
    pub fn minimum(&self) -> crate::bot::strategy::limits::SymbolMinimum {
        crate::bot::strategy::limits::SymbolMinimum {
            min_qty: self.lot.min_qty,
            step: self.lot.step,
            min_notional: self.min_notional,
        }
    }

    /// The symbol's true minimum at `price`, with no margin (the figure
    /// Binance enforces). `fix-0326-mirror.md` lists this helper; it was
    /// added at the 0.3.24 merge.
    pub fn min_order_usdt(&self, price: f64) -> Option<f64> {
        min_order_usdt(self.lot.min_qty, self.lot.step, self.min_notional, price)
    }

    /// MIN_NOTIONAL with the drift margin: what an order this app sizes must
    /// reach at the price it was sized at.
    pub fn min_notional_with_margin(&self) -> f64 {
        self.min_notional * MIN_ORDER_DRIFT
    }

    /// The smallest order this app sends at `price`: on the step, at least
    /// minQty, and at least MIN_NOTIONAL plus the drift margin. An order of
    /// this notional at `price` floors to a quantity that clears
    /// `min_notional_with_margin` (the mirror's own check).
    pub fn live_min_order_usdt(&self, price: f64) -> Option<f64> {
        min_order_usdt(self.lot.min_qty, self.lot.step, self.min_notional_with_margin(), price)
    }
}

/// How long one exchangeInfo read serves every caller.
pub const RULES_TTL: Duration = Duration::from_secs(15 * 60);

struct CacheEntry {
    at: Instant,
    rules: Arc<HashMap<String, SymbolRules>>,
}

/// One entry per base URL (production and test network differ).
fn cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// A cached answer for `symbol` from `base`: Some(Some(rules)) when fresh,
/// Some(None) when the fresh answer has no such symbol (no re-read for it
/// within the TTL), None when there is no fresh answer.
pub fn cached(base: &str, symbol: &str) -> Option<Option<SymbolRules>> {
    cached_at(base, symbol, Instant::now())
}

fn cached_at(base: &str, symbol: &str, now: Instant) -> Option<Option<SymbolRules>> {
    let map = cache().lock().ok()?;
    let e = map.get(base)?;
    (now.saturating_duration_since(e.at) < RULES_TTL).then(|| e.rules.get(symbol).copied())
}

/// Keeps one parsed exchangeInfo answer for `base`.
pub fn store(base: &str, rules: HashMap<String, SymbolRules>) {
    if let Ok(mut map) = cache().lock() {
        map.insert(base.to_string(), CacheEntry { at: Instant::now(), rules: Arc::new(rules) });
    }
}

/// Drops every cached answer: the next read goes to Binance.
pub fn invalidate() {
    if let Ok(mut map) = cache().lock() {
        map.clear();
    }
}

/// Binance codes that may mean the cached filters are out of date:
/// -4164 MIN_NOTIONAL, -1013 a filter failure, -1111 BAD_PRECISION.
pub fn is_rules_rejection(code: i64) -> bool {
    matches!(code, -4164 | -1013 | -1111)
}

/// Floors `qty` to the step. Flooring, never rounding up: rounding up would
/// order more than the capital the user allotted. 0.0 when the result sits
/// below the exchange minimum — "cannot trade", never "trade something tiny".
pub fn quantize_qty(qty: f64, lot: LotStep) -> f64 {
    if qty <= 0.0 || lot.step <= 0.0 {
        return 0.0;
    }
    // The epsilon guards the classic f64 trap: 2.3 / 0.1 evaluates to
    // 22.999999999999996, and a bare floor would knock an EXACT-step quantity
    // down a whole step. 1e-9 only rescues representation noise.
    let steps = (qty / lot.step + 1e-9).floor();
    let q = ((steps * lot.step) * 1e8).round() / 1e8;
    if q < lot.min_qty {
        return 0.0;
    }
    q
}

/// A reduce-only close of `qty` cut into MARKET orders no larger than
/// `market_max` (each on the step). One part when there is no cap.
pub fn close_parts(qty: f64, market_max: Option<f64>, lot: LotStep) -> Vec<f64> {
    let Some(max) = market_max.map(|m| quantize_qty(m, lot)).filter(|m| *m > 0.0) else {
        return vec![qty];
    };
    let mut parts = Vec::new();
    let mut left = qty;
    while left > max && parts.len() < 50 {
        parts.push(max);
        left = ((left - max) * 1e8).round() / 1e8;
    }
    if left > 0.0 {
        parts.push(left);
    }
    parts
}

/// Snaps a trigger price to the nearest tick. Nearest, not floor: a floor
/// would move a long's stop AWAY from entry but a short's TOWARD it — one
/// rule for both directions keeps the error symmetric and under half a tick.
pub fn quantize_price(price: f64, tick: f64) -> f64 {
    if price <= 0.0 || tick <= 0.0 {
        return 0.0;
    }
    (((price / tick).round() * tick) * 1e8).round() / 1e8
}

/// Real filters read from Binance's public exchangeInfo on 7 Dec 2026
/// (USD-M BTCUSDT / ETHUSDT, spot DOGEUSDT), cut to the filters parsed here.
#[cfg(test)]
pub(crate) mod fixtures {
    /// Last prices the same day.
    pub const BTC_PRICE: f64 = 46_327.7;
    pub const ETH_PRICE: f64 = 1_436.46;
    pub const FUT_7DEC: &str = r#"{"symbols":[{"symbol":"BTCUSDT","status":"TRADING","filters":[{"filterType":"PRICE_FILTER","maxPrice":"4529764","tickSize":"0.10","minPrice":"556.80"},{"maxQty":"1000","stepSize":"0.001","minQty":"0.001","filterType":"LOT_SIZE"},{"minQty":"0.001","filterType":"MARKET_LOT_SIZE","stepSize":"0.001","maxQty":"120"},{"filterType":"MIN_NOTIONAL","notional":"50"}]},{"symbol":"ETHUSDT","status":"TRADING","filters":[{"filterType":"PRICE_FILTER","minPrice":"39.86","maxPrice":"306177","tickSize":"0.01"},{"filterType":"LOT_SIZE","minQty":"0.001","maxQty":"10000","stepSize":"0.001"},{"minQty":"0.001","stepSize":"0.001","maxQty":"2000","filterType":"MARKET_LOT_SIZE"},{"filterType":"MIN_NOTIONAL","notional":"20"}]}]}"#;
    pub const SPOT_DOGE_7DEC: &str = r#"{"symbols":[{"symbol":"DOGEUSDT","status":"TRADING","filters":[{"filterType":"PRICE_FILTER","minPrice":"0.00001000","maxPrice":"1000.00000000","tickSize":"0.00001000"},{"filterType":"LOT_SIZE","minQty":"1.00000000","maxQty":"9000000.00000000","stepSize":"1.00000000"},{"filterType":"MARKET_LOT_SIZE","minQty":"0.00000000","maxQty":"19301042.35833333","stepSize":"0.00000000"},{"filterType":"NOTIONAL","minNotional":"1.00000000","applyMinToMarket":true,"maxNotional":"9000000.00000000","applyMaxToMarket":false,"avgPriceMins":5}]}]}"#;
    /// BTCUSDT on the demo host (`https://demo-fapi.binance.com/fapi/v1/exchangeInfo`,
    /// public), fetched 8 Dec 2026 with the price beside it. The demo symbol has a
    /// finer lot step than production (0.0001) and two filter types the parser
    /// does not use (MAX_NUM_ORDERS, PERCENT_PRICE, POSITION_RISK_CONTROL).
    pub const DEMO_BTC_PRICE: f64 = 47_613.9;
    pub const DEMO_FUT_8DEC: &str = r#"{"symbols":[{"symbol":"BTCUSDT","status":"TRADING","filters":[{"tickSize":"0.10","minPrice":"261.10","maxPrice":"809484","filterType":"PRICE_FILTER"},{"minQty":"0.0001","filterType":"LOT_SIZE","maxQty":"1000","stepSize":"0.0001"},{"minQty":"0.0001","stepSize":"0.0001","filterType":"MARKET_LOT_SIZE","maxQty":"120"},{"limit":10000,"filterType":"MAX_NUM_ORDERS"},{"filterType":"MIN_NOTIONAL","notional":"50"},{"multiplierUp":"1.0500","multiplierDecimal":"4","multiplierDown":"0.9500","filterType":"PERCENT_PRICE"},{"positionControlSide":"NONE","filterType":"POSITION_RISK_CONTROL"}]}]}"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    // 0.3.24: the TESTNET build defaults to demo-fapi. Its BTCUSDT filters
    // (real answer, 8 Dec 2026) parse into the rules the app sizes with.
    #[test]
    fn the_demo_host_btc_filters_are_read() {
        use fixtures::*;
        let all = parse_all_rules(DEMO_FUT_8DEC).unwrap();
        let btc = all["BTCUSDT"];
        assert_eq!((btc.lot.step, btc.lot.min_qty, btc.tick, btc.min_notional), (0.0001, 0.0001, 0.1, 50.0));
        assert_eq!(btc.market_max_qty, Some(120.0));
        assert!(btc.trading);
        // 50 / 47,613.9 = 0.00105 BTC, up to the 0.0001 step: 0.0011 = 52.38.
        assert_eq!(btc.min_order_usdt(DEMO_BTC_PRICE), Some(52.38));
        assert_eq!(btc.live_min_order_usdt(DEMO_BTC_PRICE), Some(52.38));
        assert_eq!(parse_symbol_rules(DEMO_FUT_8DEC, "BTCUSDT"), Some(btc));
    }

    #[test]
    fn the_smallest_accepted_order_counts_the_step_not_min_notional_alone() {
        use fixtures::*;
        let all = parse_all_rules(FUT_7DEC).unwrap();
        assert_eq!(all.len(), 2);
        let btc = all["BTCUSDT"];
        let eth = all["ETHUSDT"];
        assert_eq!((btc.lot.step, btc.lot.min_qty, btc.min_notional), (0.001, 0.001, 50.0));
        assert_eq!(eth.min_notional, 20.0);
        // Audit 7 Dec: 0.002 BTC = 92.66 (one step, 46.33, is under 50).
        let plain = |r: SymbolRules, px| min_order_usdt(r.lot.min_qty, r.lot.step, r.min_notional, px);
        assert_eq!(plain(btc, BTC_PRICE), Some(92.66));
        assert_eq!(plain(eth, ETH_PRICE), Some(20.12));
        // With the drift margin: BTC still two steps; ETH 20.40 needs 0.015.
        assert_eq!(btc.live_min_order_usdt(BTC_PRICE), Some(92.66));
        assert_eq!(eth.live_min_order_usdt(ETH_PRICE), Some(21.55));
        // An order of that notional floors to a quantity that clears the
        // mirror's own check (MIN_NOTIONAL with the margin).
        for (r, px) in [(btc, BTC_PRICE), (eth, ETH_PRICE)] {
            let n = r.live_min_order_usdt(px).unwrap();
            let q = quantize_qty(n / px, r.lot);
            assert!(q * px >= r.min_notional_with_margin(), "{q} at {px}");
        }
        assert_eq!(min_order_usdt(0.001, 0.001, 50.0, 0.0), None);
    }

    #[test]
    fn spot_notional_filter_is_read() {
        let doge = parse_symbol_rules(fixtures::SPOT_DOGE_7DEC, "DOGEUSDT").unwrap();
        assert_eq!(doge.min_notional, 1.0, "spot NOTIONAL.minNotional");
        // MIN_NOTIONAL on spot also carries `minNotional`.
        let old = fixtures::SPOT_DOGE_7DEC.replace(r#""filterType":"NOTIONAL""#, r#""filterType":"MIN_NOTIONAL""#);
        assert_eq!(parse_symbol_rules(&old, "DOGEUSDT").unwrap().min_notional, 1.0);
    }

    #[test]
    fn one_cache_serves_every_symbol_until_it_expires_or_is_dropped() {
        let base = "https://cache-test.invalid";
        let all = parse_all_rules(fixtures::FUT_7DEC).unwrap();
        store(base, all);
        assert_eq!(cached(base, "BTCUSDT").flatten().map(|r| r.min_notional), Some(50.0));
        assert_eq!(cached(base, "ETHUSDT").flatten().map(|r| r.min_notional), Some(20.0));
        assert_eq!(cached(base, "NOPEUSDT"), Some(None), "a fresh answer without the symbol is not re-read");
        assert_eq!(cached("https://other.invalid", "BTCUSDT"), None, "per base URL");
        let later = Instant::now() + RULES_TTL + Duration::from_secs(1);
        assert_eq!(cached_at(base, "BTCUSDT", later), None, "expired after 15 minutes");
        assert!(is_rules_rejection(-4164) && is_rules_rejection(-1013) && is_rules_rejection(-1111));
        assert!(!is_rules_rejection(-2019));
        invalidate();
        assert_eq!(cached(base, "BTCUSDT"), None, "a size or precision refusal drops it");
    }

    const INFO: &str = r#"{"symbols":[{"symbol":"SOLUSDT","filters":[
        {"filterType":"PRICE_FILTER","minPrice":"0.4200","maxPrice":"6857","tickSize":"0.0100"},
        {"filterType":"LOT_SIZE","stepSize":"1","minQty":"1","maxQty":"1000000"},
        {"filterType":"MARKET_LOT_SIZE","stepSize":"1","minQty":"1","maxQty":"4000"}]}]}"#;

    #[test]
    fn parses_step_min_and_tick() {
        let r = parse_symbol_rules(INFO, "SOLUSDT").unwrap();
        assert_eq!(
            r.lot,
            LotStep {
                step: 1.0,
                min_qty: 1.0
            }
        );
        assert_eq!(r.tick, 0.01);
        assert!(
            parse_symbol_rules(INFO, "ETHUSDT").is_none(),
            "unknown symbol is not guessed"
        );
    }

    #[test]
    fn floors_to_step_never_rounds_up() {
        let lot = LotStep {
            step: 0.1,
            min_qty: 0.1,
        };
        assert_eq!(quantize_qty(2.39, lot), 2.3);
        assert_eq!(quantize_qty(2.30001, lot), 2.3);
        // 2.3/0.1 is 22.999999999999996 in f64; without the guard an EXACT
        // step quantity would floor down a whole step to 2.2.
        assert_eq!(quantize_qty(2.3, lot), 2.3);
    }

    #[test]
    fn below_minimum_is_zero_not_tiny() {
        let lot = LotStep {
            step: 0.001,
            min_qty: 0.01,
        };
        assert_eq!(quantize_qty(0.009, lot), 0.0);
        assert_eq!(quantize_qty(0.0, lot), 0.0);
        assert_eq!(quantize_qty(-1.0, lot), 0.0);
        let whole = LotStep {
            step: 1.0,
            min_qty: 1.0,
        };
        assert_eq!(quantize_qty(17.9, whole), 17.0);
        assert_eq!(quantize_qty(0.9, whole), 0.0);
    }

    #[test]
    fn prices_snap_to_nearest_tick() {
        assert_eq!(quantize_price(142.34567, 0.01), 142.35);
        assert_eq!(quantize_price(142.3412, 0.01), 142.34);
        assert_eq!(quantize_price(0.248713, 0.00001), 0.24871);
        assert_eq!(quantize_price(64_123.47, 0.1), 64_123.5);
        assert_eq!(quantize_price(-1.0, 0.01), 0.0);
    }

    #[test]
    fn reads_the_market_order_cap_and_min_notional() {
        let r = parse_symbol_rules(INFO, "SOLUSDT").unwrap();
        assert_eq!(r.market_max_qty, Some(4000.0));
        assert_eq!(r.min_notional, 0.0, "absent filter");
        let with_min = INFO.replace(
            r#"{"filterType":"MARKET_LOT_SIZE""#,
            r#"{"filterType":"MIN_NOTIONAL","notional":"5"},{"filterType":"MARKET_LOT_SIZE""#,
        );
        assert_eq!(parse_symbol_rules(&with_min, "SOLUSDT").unwrap().min_notional, 5.0);
    }

    // Live, public, unsigned: the exact request `ExchangeManager::symbol_rules`
    // sends, parsed against Binance's real payload. Run by hand:
    // `cargo test --lib real_exchange_info -- --ignored`.
    #[test]
    #[ignore]
    fn real_exchange_info_parses_for_btcusdt() {
        let body = tauri::async_runtime::block_on(async {
            reqwest::get("https://fapi.binance.com/fapi/v1/exchangeInfo?symbol=BTCUSDT")
                .await
                .expect("reachable")
                .text()
                .await
                .expect("body")
        });
        let r = parse_symbol_rules(&body, "BTCUSDT").expect("BTCUSDT rules");
        assert!(r.lot.step > 0.0 && r.lot.min_qty > 0.0 && r.tick > 0.0, "{r:?}");
        assert!(r.min_notional > 0.0, "futures MIN_NOTIONAL.notional read: {r:?}");
        assert!(r.market_max_qty.is_some(), "MARKET_LOT_SIZE read: {r:?}");
    }

    #[test]
    fn a_symbol_not_trading_is_flagged() {
        assert!(parse_symbol_rules(INFO, "SOLUSDT").unwrap().trading, "no status: trading");
        let with = |status: &str| {
            INFO.replace(r#""symbol":"SOLUSDT","#, &format!(r#""symbol":"SOLUSDT","status":"{status}","#))
        };
        assert!(parse_symbol_rules(&with("TRADING"), "SOLUSDT").unwrap().trading);
        for status in ["SETTLING", "PENDING_TRADING", "CLOSE", "DELIVERING"] {
            let r = parse_symbol_rules(&with(status), "SOLUSDT").expect("rules still parse");
            assert!(!r.trading, "{status}");
        }
    }

    #[test]
    fn close_parts_respect_the_cap_and_add_up() {
        let lot = LotStep { step: 1.0, min_qty: 1.0 };
        assert_eq!(close_parts(9500.0, Some(4000.0), lot), vec![4000.0, 4000.0, 1500.0]);
        assert_eq!(close_parts(300.0, Some(4000.0), lot), vec![300.0]);
        assert_eq!(close_parts(300.0, None, lot), vec![300.0]);
    }
}
