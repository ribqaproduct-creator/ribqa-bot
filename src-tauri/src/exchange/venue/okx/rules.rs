//! OKX instruments on the engine's trading rules (pure).
//!
//! OKX sizes SWAP orders in contracts: one contract is `ctVal * ctMult` of
//! the base coin (BTC-USDT-SWAP: 0.01 BTC). The engine thinks in base coin,
//! so every rule is converted here and every order amount converted back
//! (`contracts_text`). Demo and live instruments differ (7 Dec 2026: 396 of
//! 544 live USDT perpetuals are missing on demo, 29 have another ctVal), so
//! rules always come from the host the orders go to: the caller keeps one
//! cache per transport (host + demo flag), never shared.

use serde_json::Value;

use crate::exchange::model::BinanceKeyCheckError as E;
use crate::exchange::providers::binance_rules::{LotStep, SymbolRules};

/// One `public/instruments?instType=SWAP` row, the fields the order path uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Instrument {
    pub inst_id: String,
    pub ct_val: f64,
    pub ct_mult: f64,
    pub ct_type: String,
    pub settle_ccy: String,
    pub inst_category: String,
    pub lot_sz: f64,
    pub min_sz: f64,
    pub tick_sz: f64,
    pub max_mkt_sz: f64,
    /// The instrument's maximum leverage (`lever`).
    pub max_lever: f64,
    pub state: String,
    pub rule_type: String,
}

fn txt(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub fn num(v: &Value, k: &str) -> f64 {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

impl Instrument {
    pub fn parse(v: &Value) -> Option<Self> {
        let inst_id = txt(v, "instId");
        if inst_id.is_empty() {
            return None;
        }
        Some(Self {
            inst_id,
            ct_val: num(v, "ctVal"),
            ct_mult: num(v, "ctMult"),
            ct_type: txt(v, "ctType"),
            settle_ccy: txt(v, "settleCcy"),
            inst_category: txt(v, "instCategory"),
            lot_sz: num(v, "lotSz"),
            min_sz: num(v, "minSz"),
            tick_sz: num(v, "tickSz"),
            max_mkt_sz: num(v, "maxMktSz"),
            max_lever: num(v, "lever"),
            state: txt(v, "state"),
            rule_type: txt(v, "ruleType"),
        })
    }

    /// Base coin per contract (`ctVal * ctMult`; ctMult 0 or absent reads 1).
    pub fn face(&self) -> f64 {
        let mult = if self.ct_mult > 0.0 { self.ct_mult } else { 1.0 };
        clean(self.ct_val * mult)
    }

    /// Whether new positions may be opened here: a live, normal, linear
    /// USDT-settled crypto perpetual (instCategory 1). Stock (3) and
    /// commodity (4) perpetuals are refused: Sentinel's symbols are crypto.
    pub fn tradable(&self) -> bool {
        self.state == "live"
            && (self.rule_type.is_empty() || self.rule_type == "normal")
            && self.ct_type == "linear"
            && self.settle_ccy == "USDT"
            && (self.inst_category.is_empty() || self.inst_category == "1")
            && self.inst_id.ends_with("-USDT-SWAP")
            && self.face() > 0.0
            && self.lot_sz > 0.0
    }

    /// The engine's rules in base coin.
    pub fn rules(&self) -> SymbolRules {
        let face = self.face();
        SymbolRules {
            lot: LotStep { step: clean(self.lot_sz * face), min_qty: clean(self.min_sz.max(self.lot_sz) * face) },
            tick: self.tick_sz,
            market_max_qty: (self.max_mkt_sz > 0.0).then(|| clean(self.max_mkt_sz * face)),
            min_notional: 0.0,
            trading: self.tradable(),
        }
    }

    /// `qty` base coin as the order's `sz` text: whole lots, floored (never
    /// more than asked), printed at the lot's decimals. None below one lot
    /// or below minSz (never sent as 0, never rounded up).
    pub fn contracts_text(&self, qty: f64) -> Option<String> {
        let c = contracts_for(qty, self.face(), self.lot_sz);
        if !(c > 0.0) || c + 1e-12 < self.min_sz {
            return None;
        }
        Some(trim(format!("{c:.*}", decimals(self.lot_sz))))
    }

    /// Contracts (as OKX reports them) -> base coin.
    pub fn base_qty(&self, contracts: f64) -> f64 {
        clean(contracts * self.face())
    }

    /// A trigger price printed at the tick (nearest tick).
    pub fn price_text(&self, price: f64) -> String {
        price_text(price, self.tick_sz)
    }
}

/// Removes float noise from a product of two decimals (0.1 * 0.01).
fn clean(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let digits = (12 - x.abs().log10().floor() as i32).clamp(0, 18) as usize;
    format!("{x:.digits$}").parse().unwrap_or(x)
}

/// Decimal places of a step like 0.01 (2) or 1 (0) or 1e-10 (10).
pub fn decimals(step: f64) -> usize {
    let s = format!("{step:.12}");
    s.trim_end_matches('0').split_once('.').map_or(0, |(_, frac)| frac.len())
}

fn trim(s: String) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// `qty` base coin in contracts: a whole number of `lot` steps. Within 1e-6
/// of a whole step rounds to it (0.3 / 0.1 lands at 2.9999999999999996);
/// anything else floors.
pub fn contracts_for(qty: f64, face: f64, lot: f64) -> f64 {
    let face = if face > 0.0 { face } else { 1.0 };
    let raw = qty / face;
    if !(lot > 0.0) || !raw.is_finite() {
        return raw;
    }
    let steps = raw / lot;
    let whole = if (steps - steps.round()).abs() < 1e-6 { steps.round() } else { steps.floor() };
    let amount = whole.max(0.0) * lot;
    format!("{amount:.*}", decimals(lot)).parse().unwrap_or(amount)
}

/// `price` at the nearest `tick`, printed at the tick's decimals.
pub fn price_text(price: f64, tick: f64) -> String {
    if !(tick > 0.0) {
        return trim(format!("{price}"));
    }
    let n = (price / tick).round();
    trim(format!("{:.*}", decimals(tick), n * tick))
}

/// `BTCUSDT` -> `BTC-USDT-SWAP`. None for anything that is not a USDT pair.
pub fn inst_id_for(symbol: &str) -> Option<String> {
    let base = symbol.strip_suffix("USDT")?;
    (!base.is_empty() && base.chars().all(|c| c.is_ascii_alphanumeric())).then(|| format!("{base}-USDT-SWAP"))
}

/// `BTC-USDT-SWAP` -> `BTCUSDT`.
pub fn symbol_for(inst_id: &str) -> Option<String> {
    let base = inst_id.strip_suffix("-USDT-SWAP")?;
    (!base.is_empty()).then(|| format!("{base}USDT"))
}

/// The instrument list in an answer's data.
pub fn parse_instruments(data: &[Value]) -> Vec<Instrument> {
    data.iter().filter_map(Instrument::parse).collect()
}

/// The one instrument for `symbol` in a list, or the refusal the engine reads
/// as "not trading" (`setup_failure_skip`: 51001).
pub fn find<'a>(list: &'a [Instrument], symbol: &str) -> Result<&'a Instrument, E> {
    let id = inst_id_for(symbol).ok_or(E::Rejected { code: 51001, msg: format!("{symbol} is not a USDT pair") })?;
    list.iter().find(|i| i.inst_id == id).ok_or(E::Rejected { code: 51001, msg: format!("{id} is not listed on this OKX host") })
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    pub const LIVE: &str = include_str!("fixtures/instruments_live_20261207.json");
    pub const DEMO: &str = include_str!("fixtures/instruments_demo_20261207.json");

    pub fn list(raw: &str) -> Vec<Instrument> {
        let v: Value = serde_json::from_str(raw).unwrap();
        parse_instruments(v["data"].as_array().unwrap())
    }

    pub fn live(symbol: &str) -> Instrument {
        find(&list(LIVE), symbol).unwrap().clone()
    }

    pub fn demo(symbol: &str) -> Instrument {
        find(&list(DEMO), symbol).unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{demo, list, live, DEMO, LIVE};
    use super::*;
    use crate::bot::engine::live::{entry_qty, SKIP_QTY_BELOW_MIN};

    /// Last prices of 7 Dec 2026 23:46 UTC (public tickers, same capture).
    const BTC_LAST: f64 = 47_588.0;
    const BNB_LAST: f64 = 451.4;

    // T1: the Binance F4 failure (the pilot floored below the minimum) cannot
    // happen on OKX BTC: 50 USDT is 0.10 contracts, which is sent.
    #[test]
    fn t1_btc_a_50_usdt_pilot_is_ten_hundredths_of_a_contract() {
        let btc = live("BTCUSDT");
        assert_eq!((btc.ct_val, btc.lot_sz, btc.min_sz, btc.tick_sz), (0.01, 0.01, 0.01, 0.1));
        let rules = btc.rules();
        assert_eq!(rules.lot.step, 0.0001);
        assert_eq!(rules.lot.min_qty, 0.0001);
        assert!(rules.trading);
        // The symbol's minimum is 0.0001 BTC = 4.76 USDT at 47,588.
        assert_eq!(rules.min_order_usdt(BTC_LAST), Some(4.76));
        let qty = entry_qty(1_000.0, 3, BTC_LAST, &rules).expect("the pilot entry is sent");
        assert_eq!(qty, 0.001);
        assert_eq!(btc.contracts_text(qty).as_deref(), Some("0.1"));
        assert!((qty * BTC_LAST - 47.588).abs() < 1e-9);
    }

    // T2: a coarse lot floors, and an amount under one lot is refused before
    // anything is sent.
    #[test]
    fn t2_bnb_coarse_lot_floors_and_a_tiny_size_is_refused() {
        let bnb = live("BNBUSDT");
        let rules = bnb.rules();
        assert_eq!((rules.lot.step, rules.lot.min_qty), (0.01, 0.01));
        let qty = entry_qty(50.0, 0, BNB_LAST, &rules).unwrap();
        assert_eq!(qty, 0.11);
        assert_eq!(bnb.contracts_text(qty).as_deref(), Some("11"));
        assert_eq!(entry_qty(4.0, 0, BNB_LAST, &rules), Err(SKIP_QTY_BELOW_MIN));
        assert_eq!(bnb.contracts_text(0.0088), None, "never sent as 0 or rounded up");
    }

    // T3: float edges.
    #[test]
    fn t3_contract_conversion_has_no_drift() {
        assert_eq!(contracts_for(0.3, 0.1, 1.0), 3.0);
        let pepe = live("PEPEUSDT");
        assert_eq!(pepe.face(), 10_000_000.0);
        let doge = live("DOGEUSDT");
        assert_eq!(doge.face(), 1_000.0);
        for (inst, contracts) in [(&pepe, 12.3), (&pepe, 0.1), (&doge, 7.01), (&doge, 0.01)] {
            let base = inst.base_qty(contracts);
            let back: f64 = inst.contracts_text(base).unwrap().parse().unwrap();
            assert_eq!(back, contracts, "{} {contracts}", inst.inst_id);
        }
        assert_eq!(doge.contracts_text(7_010.0).as_deref(), Some("7.01"), "lot decimals, trailing zeros trimmed");
        assert_eq!(pepe.contracts_text(123_000_000.0).as_deref(), Some("12.3"));
    }

    // T4: demo and live rows never mix; the filter refuses what is not a
    // crypto USDT perpetual.
    #[test]
    fn t4_demo_and_live_size_apart_and_the_filter_holds() {
        let (a_live, a_demo) = (live("AUSDT"), demo("AUSDT"));
        assert_eq!((a_live.ct_val, a_demo.ct_val), (10.0, 100.0));
        assert_eq!(a_demo.rules().lot.step / a_live.rules().lot.step, 10.0);
        // Same base quantity, ten times fewer contracts on demo.
        assert_eq!(a_live.contracts_text(1_000.0).as_deref(), Some("100"));
        assert_eq!(a_demo.contracts_text(1_000.0).as_deref(), Some("10"));
        assert_ne!(list(LIVE), list(DEMO));
        let aapl = live("AAPLUSDT");
        assert_eq!(aapl.inst_category, "3");
        assert!(!aapl.rules().trading, "stock perpetuals are refused");
        let inverse = list(LIVE).into_iter().find(|i| i.inst_id == "BTC-USD-SWAP").unwrap();
        assert!(!inverse.tradable(), "USD-margined inverse is refused");
        let mut suspended = live("ETHUSDT");
        suspended.state = "suspend".into();
        assert!(!suspended.tradable());
        let mut usdc = live("ETHUSDT");
        usdc.settle_ccy = "USDC".into();
        assert!(!usdc.tradable());
        for s in ["BTCUSDT", "ETHUSDT", "SOLUSDT", "DOGEUSDT", "PEPEUSDT", "BNBUSDT", "AUSDT"] {
            assert!(live(s).tradable(), "{s}");
        }
        assert!(matches!(find(&list(LIVE), "XYZUSDT"), Err(E::Rejected { code: 51001, .. })));
        assert!(matches!(find(&list(LIVE), "BTCUSDC"), Err(E::Rejected { code: 51001, .. })));
    }

    // T19: triggers are printed at the host's tick.
    #[test]
    fn t19_triggers_print_at_the_hosts_tick() {
        assert_eq!(live("BTCUSDT").price_text(47_123.456), "47123.5");
        assert_eq!(demo("BTCUSDT").price_text(47_123.456), "47123.46");
        assert_eq!(live("PEPEUSDT").price_text(0.00000361064), "0.0000036106");
        assert_eq!(live("BTCUSDT").price_text(47_000.0), "47000");
    }

    #[test]
    fn symbols_map_both_ways() {
        assert_eq!(inst_id_for("BTCUSDT").as_deref(), Some("BTC-USDT-SWAP"));
        assert_eq!(inst_id_for("USDT"), None);
        assert_eq!(inst_id_for("BTC-USDT"), None);
        assert_eq!(symbol_for("PEPE-USDT-SWAP").as_deref(), Some("PEPEUSDT"));
        assert_eq!(symbol_for("BTC-USD-SWAP"), None);
    }
}
