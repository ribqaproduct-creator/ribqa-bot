//! Helpers of the user-driven entries (user_trade.rs, user_entry.rs): the
//! paper-only refusal, the refusal code a skip becomes, and reward:risk.
//! Desktop only: the bot farm never compiles this file.

/// Refusal: the bot trades real money. Manual entries are paper only.
pub const PAPER_ONLY: &str = "manualTakePaperOnly";

/// A refusal as the command returns it: `key` or `key|detail`.
pub fn skip_code(skip: &super::precheck::Skip) -> String {
    match &skip.detail {
        Some(d) => format!("{}|{d}", skip.key),
        None => skip.key.to_string(),
    }
}

/// Reward:risk of `entry` against `target` and `stop` (0 when the risk is 0).
pub fn reward_risk(entry: f64, target: f64, stop: f64) -> f64 {
    let risk = (entry - stop).abs();
    if risk > 0.0 && risk.is_finite() {
        (target - entry).abs() / risk
    } else {
        0.0
    }
}
