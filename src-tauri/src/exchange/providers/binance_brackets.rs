//! Maintenance margin of one symbol (`GET /fapi/v1/leverageBracket`, signed,
//! weight 1; docs read 25 Dec 2026). The docs allow a list or one object, so
//! both are read.

use serde::Deserialize;

pub const BRACKET_PATH: &str = "/fapi/v1/leverageBracket";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bracket {
    notional_floor: f64,
    maint_margin_ratio: f64,
}

#[derive(Deserialize)]
struct SymbolBrackets {
    symbol: String,
    brackets: Vec<Bracket>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Body {
    Many(Vec<SymbolBrackets>),
    One(SymbolBrackets),
}

pub fn bracket_query(symbol: &str, ts: u64) -> String {
    format!("symbol={symbol}&timestamp={ts}")
}

/// The maintenance margin rate (0.02 = 2%) of a position of `notional` USDT.
/// None when the body does not say.
pub fn parse_maint_rate(body: &str, symbol: &str, notional: f64) -> Option<f64> {
    let all = match serde_json::from_str(body).ok()? {
        Body::Many(v) => v,
        Body::One(s) => vec![s],
    };
    all.into_iter()
        .find(|s| s.symbol == symbol)?
        .brackets
        .into_iter()
        .filter(|b| b.notional_floor <= notional)
        .max_by(|a, b| a.notional_floor.total_cmp(&b.notional_floor))
        .map(|b| b.maint_margin_ratio)
        .filter(|r| (0.0..1.0).contains(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bracket_of_the_position_gives_the_rate() {
        let one = r#"{"symbol":"XUSDT","notionalCoef":1.5,"brackets":[
            {"bracket":2,"initialLeverage":10,"notionalCap":50000,"notionalFloor":5000,"maintMarginRatio":0.05,"cum":125},
            {"bracket":1,"initialLeverage":20,"notionalCap":5000,"notionalFloor":0,"maintMarginRatio":0.025,"cum":0}]}"#;
        for body in [one.to_string(), format!("[{one}]")] {
            assert_eq!(parse_maint_rate(&body, "XUSDT", 100.0), Some(0.025));
            assert_eq!(parse_maint_rate(&body, "XUSDT", 9_000.0), Some(0.05));
            assert_eq!(parse_maint_rate(&body, "YUSDT", 100.0), None);
        }
        assert_eq!(parse_maint_rate(r#"{"code":-1121,"msg":"Invalid symbol."}"#, "XUSDT", 1.0), None);
    }
}
