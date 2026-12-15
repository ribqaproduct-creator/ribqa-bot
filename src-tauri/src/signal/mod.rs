//! Sentinel signal types. The desktop app no longer connects to Sentinel's
//! signal stream (the signals were retired on 3 Nov 2026 and the Signals menu
//! removed in v0.4). What stays:
//! - `model`: the `Signal` shape the entry pipeline runs on. TradingView and
//!   Pine alerts and manual trades are turned into one; retired signal-bot
//!   rows and their open positions still carry Sentinel's fields.
//! - `time`: the RFC 3339 parser those rows use.
//!
//! Both files are shared with the headless bot farm (`crates/aleph-bot-farm`,
//! `#[path]`), which also holds the pending backfill, buffer and
//! resolved-signal snapshot that moved out of here.

// The veto event, `market_key` and the Open/Resolved answers are read only
// by the farm since v0.4.
#[allow(dead_code)]
pub mod model;
pub mod time;
