//! Signals were retired on 3 Nov 2026 (0.3.24). The pure rules for the
//! signal bots (Futures, Spot, Pump) that remain on a desk: nothing makes
//! one trade again, everything that ends its exposure keeps working. The
//! commands and `BotManager` call these; the tests below pin them.

use super::model::{BotKind, SIGNALS_RETIRED};

/// Why `kind` may not start (bot_start and the restore of a bot that was
/// running before the update), or None.
pub fn start_refusal(kind: BotKind) -> Option<&'static str> {
    kind.is_retired_signal_bot().then_some(SIGNALS_RETIRED)
}

/// Why a config for `kind` may not be saved (created, edited or imported),
/// or None. A saved one keeps its settings as they are.
pub fn config_refusal(kind: BotKind) -> Option<&'static str> {
    kind.is_retired_signal_bot().then_some(SIGNALS_RETIRED)
}

/// Why real money may not be switched for `kind`, or None. Switching it on
/// would only serve new entries; switching it off always works (it stops
/// and disarms the bot, which then manages its real positions until they
/// close).
pub fn arm_refusal(kind: BotKind, enabled: bool) -> Option<&'static str> {
    (enabled && kind.is_retired_signal_bot()).then_some(SIGNALS_RETIRED)
}

/// The saved running list split into the retired signal bots (dropped, with
/// one note) and the bots that are started again.
pub fn split_running(kinds: Vec<BotKind>) -> (Vec<BotKind>, Vec<BotKind>) {
    kinds.into_iter().partition(|k| k.is_retired_signal_bot())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::commands::own_live_rows;
    use crate::bot::engine::reconcile::{untracked_action, OwnEntry, UntrackedAction};
    use crate::bot::engine::test_fixtures::{position, signal};
    use crate::bot::engine::user_trade::{mode_refusal, TradeRequest};
    use crate::bot::model::{BotConfig, TradeMode};
    use crate::bot::restore::restored_config;
    use crate::bot::start_mode_refusal;
    use crate::signal::model::Direction;

    const RETIRED: [BotKind; 3] = [BotKind::Futures, BotKind::Spot, BotKind::Pump];

    #[test]
    fn no_signal_bot_is_started_configured_or_armed_and_the_others_are_untouched() {
        for kind in RETIRED {
            assert_eq!(start_refusal(kind), Some("signalsRetired"), "{kind:?}");
            assert_eq!(config_refusal(kind), Some("signalsRetired"), "{kind:?}");
            assert_eq!(arm_refusal(kind, true), Some("signalsRetired"), "{kind:?}");
            assert_eq!(arm_refusal(kind, false), None, "switching off always works: {kind:?}");
        }
        for kind in [BotKind::Tradingview, BotKind::Pine] {
            assert_eq!(start_refusal(kind), None);
            assert_eq!(config_refusal(kind), None);
            assert_eq!(arm_refusal(kind, true), None);
        }
    }

    #[test]
    fn the_restore_drops_retired_bots_from_the_running_list_and_keeps_the_rest_in_order() {
        let saved = vec![BotKind::Futures, BotKind::Tradingview, BotKind::Spot, BotKind::Pine, BotKind::Pump];
        let (retired, rest) = split_running(saved);
        assert_eq!(retired, vec![BotKind::Futures, BotKind::Spot, BotKind::Pump]);
        assert_eq!(rest, vec![BotKind::Tradingview, BotKind::Pine]);
        assert_eq!(split_running(vec![]), (vec![], vec![]));
    }

    fn live_futures() -> BotConfig {
        let mut cfg = BotConfig::new_default(BotKind::Futures, "binance");
        cfg.mode = TradeMode::Live;
        cfg.live = true;
        cfg
    }

    #[test]
    fn a_live_futures_signal_bot_restored_from_0_3_23_comes_back_unarmed_and_cannot_arm() {
        // 0.3.23 saved it armed; the restore clears the arm and keeps Live.
        let (cfg, was_live) = restored_config(live_futures());
        assert!(was_live);
        assert_eq!(cfg.mode, TradeMode::Live);
        assert!(!cfg.live, "never armed after a restart");
        assert_eq!(start_mode_refusal(&cfg), Some("liveArmRequired"));
        assert_eq!(start_refusal(cfg.kind), Some("signalsRetired"));
        assert_eq!(arm_refusal(cfg.kind, true), Some("signalsRetired"));
    }

    fn trade(mode: TradeMode) -> TradeRequest {
        TradeRequest {
            kind: BotKind::Futures,
            symbol: "BTCUSDT".into(),
            direction: Direction::Long,
            notional_usdt: None,
            take_profit: 110.0,
            stop_loss: 95.0,
            mode,
            confirmation: Some("LIVE".into()),
            confirmed_margin_usdt: None,
        }
    }

    #[test]
    fn new_trade_on_that_bot_refuses_live_and_paper() {
        let (cfg, _) = restored_config(live_futures());
        // Live needs the arm, which a retired bot never gets back.
        assert_eq!(mode_refusal(&cfg, &trade(TradeMode::Live)), Err("liveArmRequired".to_string()));
        // Paper and real money never share a bot's book.
        assert_eq!(mode_refusal(&cfg, &trade(TradeMode::Paper)), Err("manualTakePaperOnly".to_string()));
    }

    #[test]
    fn close_positions_and_switch_selects_only_that_bots_own_real_rows() {
        let row = |kind: BotKind, live: bool, id: &str| {
            let mut p = position(&signal("long", 100.0, 106.0, 90.0), None);
            p.bot_kind = kind;
            p.live = live;
            p.signal_id = id.into();
            p
        };
        let book = vec![
            row(BotKind::Futures, true, "f-live"),
            row(BotKind::Futures, false, "f-paper"),
            row(BotKind::Tradingview, true, "tv-live"),
            row(BotKind::Spot, false, "s-paper"),
            row(BotKind::Futures, true, "f-live-2"),
        ];
        assert_eq!(own_live_rows(BotKind::Futures, &book), vec!["f-live".to_string(), "f-live-2".to_string()]);
        assert!(own_live_rows(BotKind::Spot, &book).is_empty());
    }

    #[test]
    fn an_untracked_own_entry_is_flattened_never_adopted_when_no_futures_bot_can_hold_it() {
        // A retired Futures bot never runs, so no live-allowed bot can hold
        // the entry (bot_can_hold = false).
        let own = OwnEntry { client_id: "ae-x".into(), order_id: 1, avg_price: 100.0, qty: 1.0, filled_at: 0 };
        let sig = signal("long", 100.0, 106.0, 95.0);
        for price in [Some(101.0), None] {
            assert_eq!(untracked_action(1.0, Some(&own), Some(&sig), false, price, 3), UntrackedAction::Flatten);
        }
        // Without its signal (the stream is not connected any more) it is
        // flattened too; a position that is not provably ours is only reported.
        assert_eq!(untracked_action(1.0, Some(&own), None, false, Some(101.0), 3), UntrackedAction::Flatten);
        assert_eq!(untracked_action(1.0, None, Some(&sig), false, Some(101.0), 3), UntrackedAction::Report);
    }
}
