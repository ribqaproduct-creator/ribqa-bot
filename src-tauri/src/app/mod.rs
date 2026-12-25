//! App-level surface: the composition helpers that aren't a domain subsystem.
//! `commands` (health snapshot + version IPC), `cockpit` (the top-bar
//! connectivity checks), and `health` (the aggregated health model) live here
//! so the crate root stays at its two entry files (lib.rs, main.rs).

pub mod about;
pub mod backup;
pub mod before_you_trade;
pub mod cockpit;
pub mod data_health;
pub mod deal_life;
pub mod commands;
pub mod endpoints;
pub mod exit_hold;
pub mod foreign_fill;
pub mod health;
pub mod instance;
pub mod keychain;
pub mod market_trend;
pub mod preflight;
pub mod presets_live;
pub mod report;
pub mod settings_transfer;
pub mod terms;
pub mod tray;
pub mod update;
pub mod window;

#[cfg(test)]
mod update_channel_tests;
