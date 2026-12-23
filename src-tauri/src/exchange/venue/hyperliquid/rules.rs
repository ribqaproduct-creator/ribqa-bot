//! Hyperliquid perpetual rules (pure): which coin a Binance-style symbol
//! is, the asset id, and how a price and a size are written.
//!
//! Docs, read 15 Dec 2026
//! (https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/tick-and-lot-size):
//! - sizes are rounded to the asset's `szDecimals` (from `meta`);
//! - prices have at most 5 significant figures and at most
//!   `6 - szDecimals` decimals (MAX_DECIMALS 6 for perps); an integer price
//!   is always allowed, whatever its significant figures.
//! - the asset id of a perp on the first perp dex is its index in
//!   `meta.universe`.
//!
//! The minimum order value is 10 USDC (the docs' own error example, "Order
//! must have minimum value of $10."; not stated as a rule, testnet run).

use serde_json::Value;

use crate::exchange::providers::binance_rules::{LotStep, SymbolRules};

/// Perps: MAX_DECIMALS.
pub const MAX_DECIMALS: i32 = 6;
/// The minimum order value, USDC (doc error example).
pub const MIN_ORDER_USDC: f64 = 10.0;

/// One perpetual from `metaAndAssetCtxs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub coin: String,
    /// Its index in the universe: the `a` / `asset` field of every action.
    pub index: u32,
    pub sz_decimals: i32,
    pub max_leverage: f64,
    pub delisted: bool,
    /// The mark price when the list was read (0 when absent).
    pub mark_px: f64,
}

pub fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `BTCUSDT` → `BTC`; Binance's `1000PEPEUSDT` → Hyperliquid's `kPEPE`
/// (the same 1000-coin unit). None for anything not a USDT pair.
pub fn coin_for(symbol: &str) -> Option<String> {
    let base = symbol.strip_suffix("USDT")?;
    if base.is_empty() {
        return None;
    }
    Some(match base.strip_prefix("1000") {
        Some(rest) if !rest.is_empty() => format!("k{rest}"),
        _ => base.to_string(),
    })
}

/// The app's symbol for a Hyperliquid coin (inverse of `coin_for`).
pub fn symbol_for(coin: &str) -> String {
    match coin.strip_prefix('k') {
        Some(rest) if rest.chars().next().is_some_and(|c| c.is_ascii_uppercase()) => format!("1000{rest}USDT"),
        _ => format!("{coin}USDT"),
    }
}

/// `metaAndAssetCtxs` → the perpetuals, by index (pure).
pub fn parse_assets(v: &Value) -> Vec<Asset> {
    let universe = v.get(0).and_then(|m| m.get("universe")).and_then(Value::as_array);
    let ctxs = v.get(1).and_then(Value::as_array);
    let Some(universe) = universe else { return Vec::new() };
    universe
        .iter()
        .enumerate()
        .filter_map(|(i, u)| {
            let coin = u.get("name")?.as_str()?.to_string();
            Some(Asset {
                coin,
                index: i as u32,
                sz_decimals: u.get("szDecimals").and_then(Value::as_i64).unwrap_or(0) as i32,
                max_leverage: u.get("maxLeverage").map(num).unwrap_or(0.0),
                delisted: u.get("isDelisted").and_then(Value::as_bool).unwrap_or(false),
                mark_px: ctxs.and_then(|c| c.get(i)).and_then(|c| c.get("markPx")).map(num).unwrap_or(0.0),
            })
        })
        .collect()
}

pub fn find<'a>(list: &'a [Asset], symbol: &str) -> Option<&'a Asset> {
    let coin = coin_for(symbol)?;
    list.iter().find(|a| a.coin == coin)
}

/// `x` written the SDK's way (`float_to_wire`): at most 8 decimals,
/// trailing zeros and a trailing point dropped, never `-0`.
pub fn wire(x: f64) -> String {
    let s = format!("{x:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

impl Asset {
    pub fn lot(&self) -> f64 {
        10f64.powi(-self.sz_decimals)
    }

    /// The finest price step at `px`: one unit of the 5th significant
    /// figure, at least 10^-(6 - szDecimals), never coarser than 1 (an
    /// integer is always allowed).
    pub fn tick_at(&self, px: f64) -> f64 {
        let max_dec = 10f64.powi(-(MAX_DECIMALS - self.sz_decimals).max(0));
        if px <= 0.0 {
            return max_dec;
        }
        let sig = 10f64.powi(px.log10().floor() as i32 - 4);
        sig.max(max_dec).min(1.0)
    }

    /// A price the exchange accepts, nearest to `px` (5 significant
    /// figures, at most 6 - szDecimals decimals, as the SDK rounds).
    pub fn price(&self, px: f64) -> f64 {
        if px <= 0.0 {
            return 0.0;
        }
        let t = self.tick_at(px);
        let q = (px / t).round() * t;
        // Re-round to the decimals the step has, so the float is exact text.
        let dec = (-t.log10()).round().max(0.0) as i32;
        let f = 10f64.powi(dec);
        (q * f).round() / f
    }

    pub fn price_text(&self, px: f64) -> String {
        wire(self.price(px))
    }

    /// `qty` floored to the lot (never rounded up: a close never asks for
    /// more than is held). None below one lot.
    pub fn size_text(&self, qty: f64) -> Option<String> {
        let lot = self.lot();
        let n = (qty / lot + 1e-9).floor();
        (n >= 1.0).then(|| wire(n * lot))
    }

    /// The rules the engine sizes with. `tick` is the price step at the
    /// mark price when the list was read.
    pub fn rules(&self) -> SymbolRules {
        let lot = self.lot();
        SymbolRules {
            lot: LotStep { step: lot, min_qty: lot },
            tick: self.tick_at(self.mark_px),
            market_max_qty: None,
            min_notional: MIN_ORDER_USDC,
            trading: !self.delisted,
        }
    }
}

#[cfg(test)]
pub mod fixtures {
    /// `metaAndAssetCtxs` cut to three perps, in the docs' shape (15 Dec
    /// 2026: BTC szDecimals 5, ETH 4, kPEPE 0), prices set for the tests.
    pub const META: &str = r#"[
      {"universe": [
        {"name": "BTC", "szDecimals": 5, "maxLeverage": 40},
        {"name": "ETH", "szDecimals": 4, "maxLeverage": 25},
        {"name": "kPEPE", "szDecimals": 0, "maxLeverage": 10},
        {"name": "LOOM", "szDecimals": 1, "maxLeverage": 3, "isDelisted": true, "marginMode": "strictIsolated", "onlyIsolated": true}
      ], "collateralToken": 0},
      [
        {"markPx": "95123.0", "midPx": "95122.5", "oraclePx": "95100.0"},
        {"markPx": "3456.7", "midPx": "3456.65", "oraclePx": "3455.0"},
        {"markPx": "0.012345", "midPx": "0.012344", "oraclePx": "0.01234"},
        {"markPx": "0.05", "midPx": "0.05", "oraclePx": "0.05"}
      ]
    ]"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Vec<Asset> {
        parse_assets(&serde_json::from_str(fixtures::META).unwrap())
    }

    #[test]
    fn symbols_map_to_coins_and_back() {
        assert_eq!(coin_for("BTCUSDT").as_deref(), Some("BTC"));
        assert_eq!(coin_for("1000PEPEUSDT").as_deref(), Some("kPEPE"));
        assert_eq!(coin_for("BTCUSDC"), None);
        assert_eq!(coin_for("USDT"), None);
        assert_eq!(symbol_for("BTC"), "BTCUSDT");
        assert_eq!(symbol_for("kPEPE"), "1000PEPEUSDT");
        let a = assets();
        assert_eq!(find(&a, "ETHUSDT").map(|x| x.index), Some(1));
        assert_eq!(find(&a, "1000PEPEUSDT").map(|x| x.index), Some(2));
        assert!(find(&a, "DOGEUSDT").is_none());
        assert!(a[3].delisted && !a[3].rules().trading);
    }

    #[test]
    fn prices_follow_five_significant_figures_and_the_decimal_cap() {
        let a = assets();
        let (btc, eth, pepe) = (&a[0], &a[1], &a[2]);
        // Docs: 1234.5 valid, 1234.56 not; integers always allowed.
        assert_eq!(eth.price_text(1234.56), "1234.6");
        assert_eq!(eth.price_text(1234.5), "1234.5");
        assert_eq!(btc.price_text(95_123.4), "95123", "an integer above 5 figures");
        assert_eq!(btc.price_text(123_456.7), "123457", "integers are always allowed");
        // Docs: 0.001234 valid, 0.0012345 not (6 decimals for szDecimals 0).
        assert_eq!(pepe.price_text(0.001234), "0.001234");
        assert_eq!(pepe.price_text(0.00123456), "0.001235");
        // szDecimals 1: at most 5 decimals (docs: 0.01234 valid, 0.012345 not).
        let one = Asset { sz_decimals: 1, ..pepe.clone() };
        assert_eq!(one.price_text(0.01234), "0.01234");
        assert_eq!(one.price_text(0.0123456), "0.01235");
        assert_eq!(btc.tick_at(95_000.0), 1.0);
        assert_eq!(eth.tick_at(3_456.7), 0.1);
        assert_eq!(btc.rules().tick, 1.0);
        assert_eq!(wire(100.0), "100");
        assert_eq!(wire(0.0147), "0.0147");
        assert_eq!(wire(-0.0), "0");
    }

    #[test]
    fn sizes_floor_to_the_lot() {
        let a = assets();
        assert_eq!(a[0].size_text(0.0012345).as_deref(), Some("0.00123"));
        assert_eq!(a[0].size_text(0.000009), None, "below one lot");
        assert_eq!(a[2].size_text(1234.9).as_deref(), Some("1234"));
        assert_eq!(a[1].size_text(0.3).as_deref(), Some("0.3"), "float noise does not lose a lot");
        let r = a[0].rules();
        assert_eq!((r.lot.step, r.lot.min_qty, r.min_notional), (0.00001, 0.00001, 10.0));
    }
}
