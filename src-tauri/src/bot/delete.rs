//! Delete for the bots of the book: the retired signal bots (Futures,
//! Spot, Pump), the TradingView bot and the Pine bot (8 Dec 2026, owner's
//! TESTNET report: stopped bots with nothing open could not be removed).
//!
//! A delete drops the bot's saved config (`bot_config.<kind>`) and its saved
//! pilot count (`pilot_left.<kind>`), so the row leaves All bots and a bot
//! made later starts a fresh pilot. Closed trades stay: they live in the
//! `trades` table under the bot kind, which History & stats and the CSV
//! export read with or without a config. Skip notes stay in the feed.
//!
//! Refused while the bot can still touch money. Everything the app knows
//! about the exchange for this bot is read from its own state, the same
//! state reconcile keeps: the book's open positions (reconcile adopts this
//! app's own untracked entries into it), real-money rows the restore could
//! not read, real entries in flight (`inflight-entries.json`), and closed
//! positions' protective orders the close could not cancel (reconcile
//! retries them). No exchange request is made here.
//!
//! A retired signal bot has no code reason to stay: `retired.rs` refuses
//! starting, saving a config and arming it, and a delete does none of these.

use super::model::BotKind;

/// What the app knows about one bot when a delete is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteCheck {
    pub configured: bool,
    pub running: bool,
    /// Book positions of this bot, paper and real.
    pub open_positions: usize,
    /// Real-money position rows of this bot the restore could not read.
    pub unreadable_rows: usize,
    /// Real entries of this bot between their market order and the book.
    pub entries_in_flight: usize,
    /// Protective orders of this bot's closed positions still resting on the exchange.
    pub exchange_orders: usize,
}

/// Why `kind` may not be deleted now, or None. Codes are `errors.*` keys.
pub fn delete_refusal(c: &DeleteCheck) -> Option<&'static str> {
    if !c.configured {
        return Some("botNotConfigured");
    }
    if c.running {
        return Some("deleteRunning");
    }
    if c.open_positions > 0 || c.unreadable_rows > 0 {
        return Some("deleteOpenPositions");
    }
    if c.entries_in_flight > 0 {
        return Some("deleteEntryInFlight");
    }
    if c.exchange_orders > 0 {
        return Some("deleteExchangeOrders");
    }
    None
}

/// Real-money rows the restore could not read, labelled "<kind> <signal id>".
pub fn unreadable_for(labels: &[String], kind: BotKind) -> usize {
    let prefix = format!("{} ", kind.as_str());
    labels.iter().filter(|l| l.starts_with(&prefix)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle() -> DeleteCheck {
        DeleteCheck { configured: true, ..Default::default() }
    }

    #[test]
    fn a_stopped_bot_with_nothing_open_is_deleted() {
        assert_eq!(delete_refusal(&idle()), None);
    }

    #[test]
    fn a_running_bot_is_refused() {
        assert_eq!(delete_refusal(&DeleteCheck { running: true, ..idle() }), Some("deleteRunning"));
    }

    #[test]
    fn an_open_position_or_an_unreadable_real_row_is_refused() {
        assert_eq!(delete_refusal(&DeleteCheck { open_positions: 1, ..idle() }), Some("deleteOpenPositions"));
        assert_eq!(delete_refusal(&DeleteCheck { unreadable_rows: 1, ..idle() }), Some("deleteOpenPositions"));
    }

    #[test]
    fn an_exchange_order_or_an_entry_in_flight_is_refused() {
        assert_eq!(delete_refusal(&DeleteCheck { exchange_orders: 2, ..idle() }), Some("deleteExchangeOrders"));
        assert_eq!(delete_refusal(&DeleteCheck { entries_in_flight: 1, ..idle() }), Some("deleteEntryInFlight"));
    }

    #[test]
    fn running_is_named_first_then_positions() {
        let all = DeleteCheck { configured: true, running: true, open_positions: 1, unreadable_rows: 1, entries_in_flight: 1, exchange_orders: 1 };
        assert_eq!(delete_refusal(&all), Some("deleteRunning"));
        assert_eq!(delete_refusal(&DeleteCheck { running: false, ..all }), Some("deleteOpenPositions"));
    }

    #[test]
    fn a_bot_never_made_is_not_deleted() {
        assert_eq!(delete_refusal(&DeleteCheck::default()), Some("botNotConfigured"));
    }

    #[test]
    fn retired_signal_bots_follow_the_same_rules_and_never_need_a_start() {
        // retired.rs refuses start, config and arm; a delete needs none.
        for kind in [BotKind::Futures, BotKind::Spot, BotKind::Pump] {
            assert!(kind.is_retired_signal_bot());
            assert_eq!(super::super::retired::config_refusal(kind), Some("signalsRetired"));
            assert_eq!(delete_refusal(&idle()), None, "{kind:?}");
            assert_eq!(delete_refusal(&DeleteCheck { open_positions: 1, ..idle() }), Some("deleteOpenPositions"), "{kind:?}");
        }
    }

    #[test]
    fn unreadable_rows_are_counted_per_bot() {
        let labels = vec!["pine sig-1".to_string(), "tradingview sig-2".into(), "pine sig-3".into(), "pump x".into()];
        assert_eq!(unreadable_for(&labels, BotKind::Pine), 2);
        assert_eq!(unreadable_for(&labels, BotKind::Tradingview), 1);
        assert_eq!(unreadable_for(&labels, BotKind::Futures), 0);
        assert_eq!(unreadable_for(&labels, BotKind::Pump), 1);
    }
}
