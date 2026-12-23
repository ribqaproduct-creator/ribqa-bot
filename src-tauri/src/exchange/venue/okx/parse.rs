//! OKX answers on the engine's types (pure). Field names and states from
//! docs-v5 (read 8 Dec 2026).

use serde_json::Value;

use crate::exchange::model::{FuturesAccount, FuturesPosition};
use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_parse::{OrderFill, OrderState, RecentOrder};
use crate::exchange::providers::binance_requests::Side;
use crate::exchange::venue::keycheck::KeyPerms;

use super::rules::{num, symbol_for, Instrument};

fn txt(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn int(v: &Value, k: &str) -> i64 {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        _ => 0,
    }
}

/// OKX ids are decimal strings well inside i64; a non-numeric one (never
/// seen) hashes to a stable positive number.
pub fn id_num(id: &str) -> i64 {
    if let Ok(n) = id.parse::<i64>() {
        return n;
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    (h >> 1) as i64
}

/// `GET /api/v5/account/config`, the fields the preflight reads.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountConfig {
    /// 1 Spot, 2 Futures, 3 Multi-currency margin, 4 Portfolio margin.
    pub acct_lv: i64,
    /// `net_mode` or `long_short_mode`.
    pub pos_mode: String,
    pub kyc_lv: i64,
    /// `read_only,withdraw,trade`.
    pub perm: String,
    /// The key's IP allow-list, comma separated; "" = none.
    pub ip: String,
}

impl AccountConfig {
    pub fn parse(data: &[Value]) -> Option<Self> {
        let d = data.first()?;
        Some(Self {
            acct_lv: int(d, "acctLv"),
            pos_mode: txt(d, "posMode"),
            kyc_lv: int(d, "kycLv"),
            perm: txt(d, "perm"),
            ip: txt(d, "ip"),
        })
    }

    fn has_perm(&self, p: &str) -> bool {
        self.perm.split(',').any(|x| x.trim() == p)
    }

    /// What the key may do. OKX's `trade` also moves funds between the
    /// user's own accounts (F38); there is no separate transfer flag to
    /// read, so `transfer` stays false and docs/okx.md says why.
    pub fn perms(&self) -> KeyPerms {
        KeyPerms { trade: self.has_perm("trade"), withdraw: self.has_perm("withdraw"), transfer: false }
    }

    pub fn ip_restricted(&self) -> bool {
        !self.ip.trim().is_empty()
    }

    /// Why this account may not take live orders, or None (pure). Demo
    /// accounts report no KYC level of their own, so the KYC rule is read
    /// on live keys only.
    pub fn refusal(&self, demo: bool) -> Option<&'static str> {
        if self.acct_lv != 2 {
            return Some(PRE_ACCOUNT_MODE);
        }
        if self.pos_mode != "net_mode" {
            return Some(PRE_POSITION_MODE);
        }
        if !demo && self.kyc_lv < 2 {
            return Some(PRE_KYC);
        }
        if self.has_perm("withdraw") {
            return Some(PRE_WITHDRAW);
        }
        if !self.has_perm("trade") {
            return Some(PRE_NO_TRADE);
        }
        None
    }
}

/// Preflight refusals (UI keys under `errors.`).
pub const PRE_ACCOUNT_MODE: &str = "okxNeedsFuturesMode";
pub const PRE_POSITION_MODE: &str = "okxNeedsNetMode";
pub const PRE_KYC: &str = "okxNeedsKyc2";
pub const PRE_WITHDRAW: &str = "okxKeyCanWithdraw";
pub const PRE_NO_TRADE: &str = "okxKeyCannotTrade";

/// One open position row.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub inst_id: String,
    /// Signed contracts (net mode: positive long, negative short).
    pub pos: f64,
    pub avg_px: f64,
    pub upl: f64,
    pub mgn_mode: String,
    pub pos_side: String,
}

pub fn positions(data: &[Value]) -> Vec<Position> {
    data.iter()
        .map(|d| Position {
            inst_id: txt(d, "instId"),
            pos: num(d, "pos"),
            avg_px: num(d, "avgPx"),
            upl: num(d, "upl"),
            mgn_mode: txt(d, "mgnMode"),
            pos_side: txt(d, "posSide"),
        })
        .filter(|p| p.pos != 0.0)
        .collect()
}

/// Balance + positions -> the engine's account (base coin, signed). Rows
/// of instruments not in `insts` (not USDT linear SWAP) are left out; a
/// zero position row (left by an isolated manual transfer) never counts.
pub fn futures_account(balance: &[Value], pos: &[Position], insts: &[Instrument]) -> FuturesAccount {
    let usdt = balance
        .first()
        .and_then(|b| b.get("details"))
        .and_then(Value::as_array)
        .and_then(|d| d.iter().find(|x| txt(x, "ccy") == "USDT").cloned());
    let (wallet, avail, upl_ccy) = match &usdt {
        Some(u) => {
            let avail = if u.get("availBal").is_some_and(|v| v.as_str() != Some("")) { num(u, "availBal") } else { num(u, "availEq") };
            (num(u, "cashBal"), avail, num(u, "upl"))
        }
        None => (0.0, 0.0, 0.0),
    };
    let mut positions = Vec::new();
    let mut upl = 0.0;
    for p in pos {
        let (Some(symbol), Some(inst)) = (symbol_for(&p.inst_id), insts.iter().find(|i| i.inst_id == p.inst_id)) else {
            continue;
        };
        upl += p.upl;
        positions.push(FuturesPosition { symbol, position_amt: inst.base_qty(p.pos), entry_price: p.avg_px, unrealized_pnl: p.upl });
    }
    FuturesAccount {
        total_wallet_balance: wallet,
        available_balance: avail,
        total_unrealized_pnl: if usdt.is_some() { upl_ccy } else { upl },
        positions,
    }
}

/// OKX order state -> the engine's (Binance) words.
pub fn order_status(state: &str) -> &'static str {
    match state {
        "live" => "NEW",
        "partially_filled" => "PARTIALLY_FILLED",
        "filled" => "FILLED",
        "canceled" | "mmp_canceled" => "CANCELED",
        _ => "UNKNOWN",
    }
}

/// `GET /api/v5/trade/order` row -> state with the real fill in base coin.
pub fn order_state(d: &Value, inst: &Instrument) -> OrderState {
    let filled = inst.base_qty(num(d, "accFillSz"));
    let avg = num(d, "avgPx");
    let fill = (filled > 0.0 && avg > 0.0).then(|| OrderFill { order_id: id_num(&txt(d, "ordId")), avg_price: avg, executed_qty: filled });
    OrderState { status: order_status(&txt(d, "state")).to_string(), fill }
}

/// `orders-history` / `orders-pending` rows -> the engine's recent orders.
pub fn recent_orders(data: &[Value], inst: &Instrument) -> Vec<RecentOrder> {
    data.iter()
        .map(|d| RecentOrder {
            order_id: id_num(&txt(d, "ordId")),
            client_order_id: txt(d, "clOrdId"),
            buy: txt(d, "side") == "buy",
            status: order_status(&txt(d, "state")).to_string(),
            avg_price: num(d, "avgPx"),
            executed_qty: inst.base_qty(num(d, "accFillSz")),
            reducing: txt(d, "reduceOnly") == "true",
            update_time: int(d, "uTime").max(0) as u64,
        })
        .collect()
}

/// `fills-history` rows -> trades in base coin; OKX's fee is negative when
/// charged, the engine's commission positive when it is a cost (T22).
pub fn user_trades(data: &[Value], inst: &Instrument) -> Vec<UserTrade> {
    data.iter()
        .filter(|d| txt(d, "instId") == inst.inst_id)
        .map(|d| UserTrade {
            id: id_num(&txt(d, "tradeId")),
            order_id: id_num(&txt(d, "ordId")),
            side: if txt(d, "side") == "buy" { Side::Buy } else { Side::Sell },
            price: num(d, "fillPx"),
            qty: inst.base_qty(num(d, "fillSz")),
            commission: -num(d, "fee"),
            commission_asset: txt(d, "feeCcy"),
            time: { let t = int(d, "fillTime"); if t > 0 { t as u64 } else { int(d, "ts").max(0) as u64 } },
        })
        .collect()
}

/// Funding bills (subType 173 expense, 174 income) of `inst_id` summed, USDT
/// (positive = received). The amount is the bill's `pnl`, falling back to
/// `balChg` when a row carries none (T23).
#[cfg_attr(not(test), allow(dead_code))] // see OkxCore::funding_usdt
pub fn funding_sum(bills: &[Value], inst_id: &str) -> f64 {
    bills
        .iter()
        .filter(|b| txt(b, "instId") == inst_id && matches!(txt(b, "subType").as_str(), "173" | "174"))
        .map(|b| if b.get("pnl").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) { num(b, "pnl") } else { num(b, "balChg") })
        .sum()
}

/// One algo order as `order-algo` / `orders-algo-pending` show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Algo {
    pub algo_id: String,
    pub algo_cl_ord_id: String,
    pub inst_id: String,
    pub ord_type: String,
    pub state: String,
    pub sl_trigger: Option<f64>,
    pub tp_trigger: Option<f64>,
    /// `sl` / `tp` once fired; "" before.
    pub actual_side: String,
    pub close_fraction: String,
    pub fail_code: String,
}

fn level(d: &Value, k: &str) -> Option<f64> {
    let x = num(d, k);
    (x > 0.0).then_some(x)
}

pub fn algos(data: &[Value]) -> Vec<Algo> {
    data.iter()
        .map(|d| Algo {
            algo_id: txt(d, "algoId"),
            algo_cl_ord_id: txt(d, "algoClOrdId"),
            inst_id: txt(d, "instId"),
            ord_type: txt(d, "ordType"),
            state: txt(d, "state"),
            sl_trigger: level(d, "slTriggerPx"),
            tp_trigger: level(d, "tpTriggerPx"),
            actual_side: txt(d, "actualSide"),
            close_fraction: txt(d, "closeFraction"),
            fail_code: txt(d, "failCode"),
        })
        .collect()
}

/// The engine's word for one leg of an algo (pure). `tp_leg` = the
/// take-profit id of a pair. FAILED (order_failed / partially_failed) means
/// the order fired and did NOT close the position: no protection (T18).
pub fn leg_status(a: &Algo, tp_leg: bool) -> &'static str {
    match a.state.as_str() {
        "live" | "pause" | "partially_effective" => {
            let present = if tp_leg { a.tp_trigger.is_some() } else { a.sl_trigger.is_some() };
            if present {
                "NEW"
            } else {
                "CANCELED"
            }
        }
        "effective" => {
            let fired_tp = a.actual_side == "tp";
            match (tp_leg, fired_tp) {
                (false, false) => "FINISHED",
                (true, true) => "FINISHED",
                // The other leg of a fired pair: gone with it.
                _ => "EXPIRED",
            }
        }
        "canceled" => "CANCELED",
        "order_failed" | "partially_failed" => "FAILED",
        _ => "UNKNOWN",
    }
}

#[cfg(test)]
mod tests {
    use super::super::rules::fixtures::live;
    use super::*;
    use serde_json::json;

    fn cfg(lv: i64, mode: &str, kyc: i64, perm: &str, ip: &str) -> AccountConfig {
        AccountConfig { acct_lv: lv, pos_mode: mode.into(), kyc_lv: kyc, perm: perm.into(), ip: ip.into() }
    }

    // T10.
    #[test]
    fn t10_preflight_refuses_every_account_the_live_path_cannot_serve() {
        let good = cfg(2, "net_mode", 2, "read_only,trade", "");
        assert_eq!(good.refusal(false), None);
        for lv in [1, 3, 4] {
            assert_eq!(cfg(lv, "net_mode", 2, "read_only,trade", "").refusal(false), Some(PRE_ACCOUNT_MODE), "acctLv {lv}");
        }
        assert_eq!(cfg(2, "long_short_mode", 2, "read_only,trade", "").refusal(false), Some(PRE_POSITION_MODE));
        assert_eq!(cfg(2, "net_mode", 1, "read_only,trade", "").refusal(false), Some(PRE_KYC));
        assert_eq!(cfg(2, "net_mode", 0, "read_only,trade", "").refusal(true), None, "demo reports no KYC of its own");
        assert_eq!(cfg(2, "net_mode", 2, "read_only,withdraw,trade", "").refusal(false), Some(PRE_WITHDRAW));
        assert_eq!(cfg(2, "net_mode", 2, "read_only", "").refusal(false), Some(PRE_NO_TRADE));
        assert!(!good.ip_restricted(), "no IP: the 14-day expiry warning applies");
        assert!(cfg(2, "net_mode", 2, "trade", "1.2.3.4,5.6.7.8").ip_restricted());
        assert_eq!(good.perms(), KeyPerms { trade: true, withdraw: false, transfer: false });
        let parsed = AccountConfig::parse(&[json!({"acctLv":"2","posMode":"net_mode","kycLv":"2","perm":"read_only,trade","ip":""})]).unwrap();
        assert_eq!(parsed, good);
    }

    // T22.
    #[test]
    fn t22_fees_become_costs_and_rebates_stay_income() {
        let btc = live("BTCUSDT");
        let rows = [
            json!({"instId":"BTC-USDT-SWAP","tradeId":"11","ordId":"21","side":"buy","fillPx":"47588","fillSz":"0.1","fee":"-0.0238","feeCcy":"USDT","fillTime":"1796687166000"}),
            json!({"instId":"BTC-USDT-SWAP","tradeId":"12","ordId":"22","side":"sell","fillPx":"47600","fillSz":"0.1","fee":"0.0048","feeCcy":"USDT","fillTime":"1796687167000"}),
            json!({"instId":"ETH-USDT-SWAP","tradeId":"13","ordId":"23","side":"sell","fillPx":"1450","fillSz":"1","fee":"-0.01","feeCcy":"USDT","fillTime":"1"}),
        ];
        let t = user_trades(&rows, &btc);
        assert_eq!(t.len(), 2, "other instruments are left out");
        assert!((t[0].commission - 0.0238).abs() < 1e-12);
        assert!((t[1].commission + 0.0048).abs() < 1e-12, "a rebate is income");
        assert_eq!(t[0].qty, 0.001, "contracts to BTC");
        assert_eq!((t[0].side, t[0].order_id, t[0].time), (Side::Buy, 21, 1_796_687_166_000));
    }

    // T23: funding bills summed per position; with the fills' fees the net
    // equals what OKX books as the position's realised P&L.
    #[test]
    fn t23_funding_bills_are_summed_and_reconcile_with_realised_pnl() {
        let bills = [
            json!({"instId":"BTC-USDT-SWAP","type":"8","subType":"173","pnl":"-0.0123","balChg":"-0.0123"}),
            json!({"instId":"BTC-USDT-SWAP","type":"8","subType":"174","pnl":"0.0031","balChg":"0.0031"}),
            json!({"instId":"BTC-USDT-SWAP","type":"8","subType":"173","pnl":"","balChg":"-0.0010"}),
            json!({"instId":"ETH-USDT-SWAP","type":"8","subType":"173","pnl":"-5","balChg":"-5"}),
            json!({"instId":"BTC-USDT-SWAP","type":"2","subType":"5","pnl":"1.2","balChg":"1.2"}),
        ];
        let funding = funding_sum(&bills, "BTC-USDT-SWAP");
        assert!((funding - (-0.0102)).abs() < 1e-12);
        // Fixture position: long 0.1 contract (0.001 BTC) 47,588 -> 47,600 =
        // 0.012 USDT gross, fees 0.0238 on each fill. OKX books realizedPnl
        // = pnl + fee + fundingFee.
        let gross = (47_600.0 - 47_588.0) * 0.001;
        let fees = 0.0238 * 2.0;
        let realized_pnl_okx = -0.0458; // positions-history.realizedPnl of the fixture
        let ours = gross - fees + funding;
        assert!((ours - realized_pnl_okx).abs() < 0.01, "{ours}");
    }

    // T18.
    #[test]
    fn t18_failed_algos_read_failed_and_pairs_split_by_the_fired_leg() {
        let a = |state: &str, side: &str, sl: bool, tp: bool| Algo {
            algo_id: "1".into(),
            algo_cl_ord_id: "ap10".into(),
            inst_id: "BTC-USDT-SWAP".into(),
            ord_type: "oco".into(),
            state: state.into(),
            sl_trigger: sl.then_some(47_000.0),
            tp_trigger: tp.then_some(48_000.0),
            actual_side: side.into(),
            close_fraction: "1".into(),
            fail_code: String::new(),
        };
        assert_eq!(leg_status(&a("order_failed", "sl", true, true), false), "FAILED");
        assert_eq!(leg_status(&a("partially_failed", "sl", true, true), false), "FAILED");
        assert_eq!(leg_status(&a("live", "", true, true), false), "NEW");
        assert_eq!(leg_status(&a("live", "", true, true), true), "NEW");
        assert_eq!(leg_status(&a("live", "", true, false), true), "CANCELED", "TP leg deleted");
        assert_eq!(leg_status(&a("partially_effective", "", true, true), false), "NEW");
        assert_eq!(leg_status(&a("effective", "sl", true, true), false), "FINISHED");
        assert_eq!(leg_status(&a("effective", "sl", true, true), true), "EXPIRED");
        assert_eq!(leg_status(&a("effective", "tp", true, true), true), "FINISHED");
        assert_eq!(leg_status(&a("effective", "tp", true, true), false), "EXPIRED");
        assert_eq!(leg_status(&a("canceled", "", true, true), false), "CANCELED");
    }

    #[test]
    fn positions_read_in_base_coin_with_their_sign() {
        let insts = [live("BTCUSDT"), live("ETHUSDT")];
        let pos = positions(&[
            json!({"instId":"BTC-USDT-SWAP","pos":"-0.3","avgPx":"47588","upl":"-1.5","mgnMode":"isolated","posSide":"net"}),
            json!({"instId":"ETH-USDT-SWAP","pos":"0","avgPx":"","upl":"0","mgnMode":"isolated","posSide":"net"}),
            json!({"instId":"AAPL-USDT-SWAP","pos":"1","avgPx":"348","upl":"0","mgnMode":"isolated","posSide":"net"}),
        ]);
        assert_eq!(pos.len(), 2, "the zero row never counts");
        let bal = [json!({"totalEq":"1000","details":[{"ccy":"USDT","cashBal":"1000","availBal":"900","upl":"-1.5"}]})];
        let acc = futures_account(&bal, &pos, &insts);
        assert_eq!(acc.positions.len(), 1, "only instruments of the order path");
        assert_eq!(acc.positions[0].symbol, "BTCUSDT");
        assert!((acc.positions[0].position_amt + 0.003).abs() < 1e-12);
        assert_eq!((acc.total_wallet_balance, acc.available_balance), (1000.0, 900.0));
    }

    #[test]
    fn order_rows_read_in_base_coin() {
        let btc = live("BTCUSDT");
        let st = order_state(&json!({"ordId":"77","state":"filled","accFillSz":"0.1","avgPx":"47590.1"}), &btc);
        assert_eq!(st.status, "FILLED");
        assert_eq!(st.fill, Some(OrderFill { order_id: 77, avg_price: 47_590.1, executed_qty: 0.001 }));
        let none = order_state(&json!({"ordId":"78","state":"canceled","accFillSz":"0","avgPx":""}), &btc);
        assert_eq!((none.status.as_str(), none.fill), ("CANCELED", None));
    }
}
