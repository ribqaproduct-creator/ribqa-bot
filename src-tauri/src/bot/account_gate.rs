//! Real money needs a signed-in, active ribqa.com account; paper needs none
//! (owner, 22 Dec 2026). The one rule every place asks: switching a bot to
//! Live or arming it, starting a Live bot, opening a new Live cycle or
//! entry. Closing, stopping and protecting a real position never ask it.
//!
//! The bar walk's copy for the DCA / Grid bots is `Gates::for_mode`
//! (strategy/walk.rs), which the headless bot farm compiles too.

use tauri::{AppHandle, Manager};

use crate::membership::MembershipManager;

/// The refusal's code (`strategy.errors.*`, `bots.skipReasons.*`).
pub const REFUSAL: &str = "membershipInactive";

/// Why a bot may not start or open now, or None (pure). `live`: Some(false)
/// = a Paper bot, Some(true) = Live, None = its mode could not be read,
/// which counts as Live.
pub fn refusal(live: Option<bool>, account_active: bool) -> Option<&'static str> {
    (live != Some(false) && !account_active).then_some(REFUSAL)
}

/// Whether the signed-in account may trade real money now. Signed out, an
/// inactive membership and an unread one are all false.
pub fn account_active(app: &AppHandle) -> bool {
    app.state::<MembershipManager>().view().active
}

/// Why real money may not be switched on, armed or opened now, or None.
pub fn live_refusal(app: &AppHandle) -> Option<&'static str> {
    refusal(Some(true), account_active(app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn only_a_known_paper_bot_passes_without_an_account() {
        assert_eq!(refusal(Some(false), false), None);
        assert_eq!(refusal(Some(true), false), Some(REFUSAL));
        assert_eq!(refusal(None, false), Some(REFUSAL), "an unread mode counts as Live");
        for live in [Some(false), Some(true), None] {
            assert_eq!(refusal(live, true), None);
        }
    }

    fn src(file: &str) -> String {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file)).unwrap().replace("\r\n", "\n")
    }

    /// The body of a top-level or impl function, cut at its closing brace.
    fn body(src: &str, signature: &str) -> String {
        let at = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
        let indent = at - src[..at].rfind('\n').map_or(0, |n| n + 1);
        let pad = src[..at].rsplit('\n').next().unwrap_or("").chars().take(indent).take_while(|c| *c == ' ').count();
        let end = format!("\n{}}}\n", " ".repeat(pad));
        let rest = &src[at..];
        rest[..rest.find(&end).expect("end of the function")].to_string()
    }

    /// The commands need a running app, so their order is pinned from the
    /// source: each way to real money asks the account before anything that
    /// arms, stores or sends.
    #[test]
    fn every_way_to_real_money_asks_the_account_first() {
        let live = src("bot/strategy_live.rs");
        let checks = body(&live, "async fn go_live_checks(");
        let ask = checks.find("account_gate::live_refusal(app)").expect("go_live_checks asks");
        assert!(ask < checks.find("enable_refusal(").unwrap());
        for f in ["pub async fn strategy_create_live(", "pub async fn strategy_set_live("] {
            let b = body(&live, f);
            assert!(b.find("go_live_checks(").unwrap() < b.find("fresh_live_state(").unwrap(), "{f}");
            assert!(b.find("go_live_checks(").unwrap() < b.find("lmgr.arm(").unwrap(), "{f}");
        }
        let arm = body(&live, "pub async fn strategy_arm_live(");
        assert!(arm.find("account_gate::live_refusal(&app)").expect("strategy_arm_live asks") < arm.find("lmgr.arm(").unwrap());
        // No other function arms a DCA / Grid bot.
        let code = &live[..live.find("#[cfg(test)]").unwrap()];
        assert_eq!(code.matches("lmgr.arm(").count(), 3);

        let cmds = src("bot/commands.rs");
        let set = body(&cmds, "pub fn bot_set_live(");
        assert!(set.find("account_gate::live_refusal(&app)").expect("bot_set_live asks") < set.find("cfg.live = true").unwrap());
        assert_eq!(cmds[..cmds.rfind("#[cfg(test)]").unwrap()].matches("cfg.live = true").count(), 1);

        let desk = src("bot/mod.rs");
        let start = body(&desk, "pub fn start(&self");
        assert!(start.find("account_gate::refusal(").expect("start asks") < start.find(".insert(kind)").unwrap());

        let strategy = src("bot/strategy/commands.rs");
        let start = body(&strategy, "pub async fn strategy_start(");
        assert!(start.find("account_gate::refusal(").expect("strategy_start asks") < start.find("driver::arm(").unwrap());

        // The one door of a real entry (TradingView, Pine, New trade).
        let engine = src("bot/engine/live.rs");
        let open = body(&engine, "pub async fn open_live_with(");
        assert!(open.find("account_gate::live_refusal(app)").expect("open_live_with asks") < open.find("open_market(").unwrap());
        // Without the dot: live_tests.rs lists every file that names a sender call.
        assert_eq!(engine[..engine.find("#[cfg(test)]").unwrap()].matches("open_market(").count(), 1);
    }

    /// Stopping, closing and protecting must work signed out, as before.
    #[test]
    fn nothing_that_ends_or_protects_exposure_asks_the_account() {
        let asks = |s: &str| s.contains("account_gate") || s.contains("MembershipManager");
        for (file, fns) in [
            (
                "bot/strategy_live.rs",
                &[
                    "pub async fn sync_all(",
                    "async fn sync_bot(",
                    "async fn keep_stop<",
                    "async fn close_unprotected(",
                    "pub async fn stop_all_live(",
                    "pub async fn close_held_in_book(",
                ][..],
            ),
            ("bot/strategy/commands.rs", &["pub async fn strategy_stop(", "pub async fn strategy_apply_stop(", "pub async fn strategy_close("][..]),
            ("bot/commands.rs", &["pub async fn bot_close_live_and_paper(", "pub async fn live_stop_all("][..]),
            ("bot/mod.rs", &["pub fn stop(&self"][..]),
        ] {
            let s = src(file);
            for f in fns {
                assert!(!asks(&body(&s, f)), "{file}: {f} must not ask the account");
            }
        }
        // Switching real money OFF returns before the account is asked.
        let live = src("bot/strategy_live.rs");
        let set = body(&live, "pub async fn strategy_set_live(");
        assert!(set.find("if !enabled {").unwrap() < set.find("go_live_checks(").unwrap() && !asks(&set));
        let cmds = src("bot/commands.rs");
        let set = body(&cmds, "pub fn bot_set_live(");
        assert!(set.find("if !enabled {").unwrap() < set.find("account_gate").unwrap());
        // Whole files that only manage, protect, reconcile or close.
        for file in ["bot/engine/live_close.rs", "bot/engine/live_manage.rs", "bot/engine/protect_check.rs", "bot/engine/reconcile.rs", "bot/engine/inflight.rs", "bot/engine/book.rs", "exchange/live_orders.rs"] {
            assert!(!asks(&src(file)), "{file}");
        }
    }
}
