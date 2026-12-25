//! ribqa bot (formerly Aleph Edge): Rust core, the composition root.
//!
//! Subsystems: the local key **vault**, the Sentinel **membership** gate, the
//! **signal** client (SSE), the **exchange** adapters, the **risk** manager,
//! Sentinel **market** data (FR/LD/BTC macro), the SQLite **store**, the
//! **bot** orchestrator, the phone **link**, optional **telegram**
//! notifications and the TradingView alert link (**tvlink**). One build: the
//! real-money order path is always compiled in and each bot is Paper or Live
//! (see `bot::model::TradeMode`). Each subsystem owns its own types, logic, and
//! commands; this file only registers managed state and the command surface,
//! then runs the app.

// One build for every user since 0.3.19: a desktop build without the order
// path would keep a Live bot's real positions out of its book (the paper /
// LIVE update swap this replaced). The headless bot farm has no such feature.
#[cfg(not(feature = "live"))]
compile_error!("the desktop app is one build: the `live` feature (default) must stay on");

mod app;
mod assistant;
mod bot;
mod exchange;
mod link;
mod market;
mod pine;
mod membership;
mod risk;
mod riskview;
mod signal;
mod store;
mod telegram;
mod tvlink;
mod vault;

use app::cockpit::{cockpit_exchange, cockpit_server};
use app::commands::{app_version, get_endpoints, get_health_snapshot};
use app::update::{app_check_update, app_install_update};
use bot::strategy::commands::{
    strategy_archive, strategy_close, strategy_close_all, strategy_create, strategy_cycles, strategy_tails,
    strategy_default, strategy_detail, strategy_equity, strategy_export_csv, strategy_fills,
    strategy_list, strategy_notes, strategy_orders, strategy_pnl, strategy_presets, strategy_preview,
    strategy_risk_get, strategy_risk_set, strategy_start, strategy_stats, strategy_stop,
    strategy_update, strategy_apply_stop, strategy_validate, strategy_budget_floor,
};
use bot::strategy::backtest_commands::{
    backtest_budget_floor, backtest_delete, backtest_delete_all, backtest_get, backtest_list, backtest_multi_start, backtest_run,
    crash_replay, grid_suggest,
};
use bot::strategy::StrategyManager;
use bot::{
    bot_close_live_and_paper, bot_close_position, bot_configure, bot_default_config, bot_end_pilot, bot_live_terms, bot_set_live,
    bot_start, live_stop_all,
    bot_status, bot_stop, bot_delete, BotManager,
};
use exchange::{
    exchange_account, exchange_close_all, exchange_close_position, exchange_list, exchange_status,
    exchange_symbols, ExchangeManager,
};
use market::MarketManager;
use membership::{
    membership_cancel_code, membership_login, membership_login_code, membership_logout, membership_refresh, membership_restore, membership_status,
    MembershipManager,
};
use risk::{
    risk_daily_stop, risk_get, risk_set_balance, risk_set_close_on_stop, risk_set_daily_loss, risk_set_level,
    risk_set_view_thresholds, RiskManager,
};
use riskview::{riskview_get, riskview_replay, riskview_whatif, RiskViewManager};
use store::{skips_export_csv, trades_export_csv, trades_list, trades_stats, trades_stats_by_bot, StoreManager};
use tauri::Manager;
use vault::{
    spawn_idle_watchdog, vault_add_credential, vault_create, vault_ed25519_discard, vault_ed25519_generate,
    vault_ed25519_pending, vault_list_credentials, vault_lock, vault_recheck_credential,
    vault_remove_credential, vault_set_idle_minutes, vault_change_password, vault_rename_credential, vault_replace_credential, vault_reset, vault_reveal_credential, vault_status, vault_touch, vault_unlock, VaultManager,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // Keychain entries are per build (release, TESTNET, e2e): set before any
    // command can read the vault salt or the saved session.
    app::keychain::init(&context.config().identifier);
    // A TESTNET build signs every Binance request against the testnet, whatever
    // the environment says (`endpoints::futures_base_for`).
    app::endpoints::init_identity(&context.config().identifier);
    tauri::Builder::default()
        // FIRST plugin: a second launch hands over to this window and exits
        // before any other plugin or the setup below runs. Keyed on the app
        // identifier, so TESTNET and release still run side by side.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            app::tray::show_main(app);
        }))
        .plugin(tauri_plugin_opener::init())
        // The window's X hides the window to the tray; the bots keep running
        // (`app::tray`). Quitting goes through the tray menu or Cmd+Q.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && window.app_handle().try_state::<app::tray::TrayReady>().is_some() {
                    api.prevent_close();
                    app::tray::close_requested(window.app_handle());
                }
            }
        })
        // Tray menu and, on macOS, the app menu's Quit (Cmd+Q).
        .on_menu_event(app::tray::menu_handler)
        .setup(|app| {
            let data_dir = app.path().app_data_dir().ok();
            // Second guard, before anything reads or writes edge.db: an
            // exclusive lock on the data dir, held for the life of the process.
            if let Some(dir) = data_dir.as_deref() {
                match app::instance::acquire(dir, app::instance::HANDOFF_WAIT) {
                    Ok(lock) => {
                        app.manage(lock);
                    }
                    Err(e) if e == "alreadyRunning" => {
                        // Before any restore: this process never touched the
                        // database. The other window stays the desk.
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.hide();
                        }
                        eprintln!("ribqa bot is already running on {}", dir.display());
                        std::process::exit(0);
                    }
                    // The dir cannot hold a lock file: the single-instance
                    // plugin above still guards; carry on without the second
                    // guard rather than refuse to open.
                    Err(e) => eprintln!("instance lock unavailable: {e}"),
                }
            }
            app::window::fit_to_screen(app);
            // Tray icon (menu bar on macOS); without one the X would leave no
            // way back to the window, so a failure is logged and the X then
            // quits like before (`tray::close_requested` is not reached).
            if let Err(e) = app::tray::install(app.handle()) {
                eprintln!("tray icon unavailable: {e}");
            } else {
                app.manage(app::tray::TrayReady);
            }
            // Bybit: which stop id wrote each position's stop slot, kept
            // across restarts beside the bot state (0.4.1 plan 4.2).
            if let Some(dir) = data_dir.clone() {
                app.state::<ExchangeManager>()
                    .open_stop_records(Box::new(exchange::venue::bybit_slots::AppMeta::new(app.handle().clone(), dir)));
            }
            app.manage(RiskManager::load(data_dir));
            // Reload open paper positions persisted by the previous run.
            app.state::<BotManager>().restore(app.handle().clone());
            // DCA / Grid bots: paper bots resume as they were; a bot on real
            // money comes back Stopped (its open cycle stays managed).
            bot::strategy::engine::restore(app.handle());
            // Real-money state of DCA / Grid bots (bot/strategy_live.rs).
            bot::strategy_live::restore(app.handle());
            // Live builds: watch the Binance account for fills this app did
            // not make (a leaked key). Paper builds: nothing.
            app::foreign_fill::spawn(app.handle());
            // BTC regime from launch, not only once a bot runs.
            bot::engine::spawn_regime_poller(app.handle().clone());
            // Paper trades booked before the catch-up: recalculated on
            // Sentinel's graded close, once, beside the original rows.
            let recalc_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                bot::engine::catch_up_io::recalc_old_trades(&recalc_app).await;
            });
            // Auto-lock the vault once it has been idle for its configured
            // budget. Started here, unconditionally and for the life of the
            // process, so an unattended desk never holds decrypted exchange
            // keys past that budget.
            vault::restore_idle_minutes(app.handle());
            spawn_idle_watchdog(app.handle().clone());
            // The membership's billing status, asked for again until it is known.
            membership::spawn(app.handle());
            // Optional Telegram notifications: idle until the user sets a
            // token and links a chat (Settings, Notifications).
            telegram::spawn(app.handle());
            // TradingView alerts through Sentinel's relay: idle until the
            // user turns them on (Settings, TradingView) and while signed out.
            tvlink::spawn(app.handle());
            // Real entries a quit or crash left between their order and their
            // booking: resolved as soon as the key is unlocked (H2).
            bot::engine::inflight::spawn(app.handle());
            // Portfolio risk view: recomputed every few minutes so a
            // threshold crossing alerts with no page open.
            riskview::spawn(app.handle());
            // Signature-verified auto-update (desktop only).
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .manage(VaultManager::new())
        .manage(MembershipManager::new())
        .manage(ExchangeManager::new())
        .manage(MarketManager::new())
        .manage(StoreManager::new())
        .manage(BotManager::new())
        .manage(StrategyManager::new())
        .manage(bot::strategy_live::StrategyLiveManager::new())
        .manage(link::commands::PairingState::new())
        .manage(link::commands::LinkRuntime::new())
        .manage(telegram::TelegramManager::new())
        .manage(tvlink::TvManager::new())
        .manage(bot::pinebot::PineManager::new())
        .manage(app::foreign_fill::ForeignFillManager::new())
        .manage(RiskViewManager::new())
        .manage(assistant::AssistantManager::new())
        .invoke_handler(tauri::generate_handler![
            link::commands::link_begin_pairing,
            link::commands::link_pairing_status,
            link::commands::link_cancel_pairing,
            link::health::link_relay_health,
            link::commands::link_state,
            telegram::commands::telegram_status,
            telegram::commands::telegram_set_token,
            telegram::commands::telegram_remove,
            telegram::commands::telegram_start_over,
            telegram::commands::telegram_link_code,
            telegram::commands::telegram_set_prefs,
            telegram::commands::telegram_test,
            telegram::commands::telegram_set_mode,
            telegram::commands::telegram_official_link,
            telegram::commands::telegram_official_open,
            telegram::commands::telegram_official_unlink,
            tvlink::commands::tv_status,
            tvlink::commands::tv_create_url,
            tvlink::commands::tv_revoke,
            tvlink::commands::tv_set_prefs,
            tvlink::commands::tv_send_test,
            tvlink::commands::tv_results,
            tvlink::commands::tv_set_notice,
            tvlink::commands::tv_symbol_minimum,
            bot::pinebot::commands::pine_compile,
            bot::pinebot::commands::pine_default_config,
            bot::pinebot::commands::pine_get_config,
            bot::pinebot::commands::pine_save_config,
            bot::pinebot::commands::pine_start,
            bot::pinebot::commands::pine_stop,
            bot::pinebot::commands::pine_status,
            bot::pinebot::commands::pine_results,
            get_health_snapshot,
            get_endpoints,
            app_version,
            app::tray::app_quit,
            app::tray::app_prompt_shown,
            app::tray::app_hide_to_tray,
            app::tray::app_tray_labels,
            app::tray::app_running_counts,
            app::about::app_info,
            app::about::open_help_link,
            app::terms::terms_status,
            app::terms::terms_accept,
            app::about::open_data_dir,
            app::backup::backup_list,
            app::backup::backup_now,
            app::backup::backup_open_dir,
            app::settings_transfer::settings_export_file,
            app::settings_transfer::settings_export_open_dir,
            app::settings_transfer::settings_import,
            app_check_update,
            app_install_update,
            vault_status,
            vault_create,
            vault_unlock,
            vault_lock,
            vault_touch,
            vault_add_credential,
            vault_list_credentials,
            vault_remove_credential,
            vault_replace_credential,
            vault_rename_credential,
            vault_change_password,
            vault_set_idle_minutes,
            vault_reset,
            vault_recheck_credential,
            vault_reveal_credential,
            vault::activity::vault_activity,
            vault_ed25519_generate,
            vault_ed25519_pending,
            vault_ed25519_discard,
            membership_login,
            membership_login_code,
            membership_cancel_code,
            membership_logout,
            membership_status,
            membership_refresh,
            membership_restore,
            exchange_status,
            exchange_list,
            exchange_symbols,
            exchange_account,
            exchange_close_position,
            exchange_close_all,
            cockpit_exchange,
            cockpit_server,
            risk_get,
            risk_daily_stop,
            risk_set_level,
            risk_set_balance,
            risk_set_close_on_stop,
            risk_set_daily_loss,
            risk_set_view_thresholds,
            riskview_get,
            riskview_replay,
            riskview_whatif,
            trades_list,
            trades_stats,
            trades_stats_by_bot,
            trades_export_csv,
            skips_export_csv,
            bot_configure,
            bot_set_live,
            bot_live_terms,
            live_stop_all,
            bot_end_pilot,
            bot_default_config,
            bot_start,
            bot_stop,
            bot_delete,
            bot_status,
            bot_close_position,
            bot_close_live_and_paper,
            strategy_list,
            strategy_detail,
            strategy_default,
            strategy_preview,
            strategy_validate,
            strategy_budget_floor,
            strategy_create,
            strategy_update,
            strategy_apply_stop,
            strategy_start,
            strategy_stop,
            strategy_close,
            strategy_close_all,
            bot::strategy_live::strategy_live_status,
            bot::exchange_orders::exchange_open_orders,
            bot::venue_dryrun::commands::venue_dryrun_status,
            bot::venue_dryrun::commands::venue_dryrun_run,
            bot::venue_dryrun::commands::venue_dryrun_summary,
            bot::strategy_live::strategy_set_live,
            bot::strategy_live::strategy_create_live,
            bot::strategy_live::strategy_arm_live,
            bot::strategy_live::strategy_live_terms,
            bot::strategy_live::strategy_end_pilot,
            bot::strategy_live::strategy_live_report,
            app::preflight::live_preflight,
            app::foreign_fill::foreign_fill_status,
            app::foreign_fill::foreign_fill_ack,
            app::foreign_fill::foreign_fill_set_enabled,
            app::market_trend::market_trend,
            app::presets_live::presets_live,
            app::deal_life::deal_life,
            app::report::send_report,
            app::before_you_trade::before_you_trade,
            app::before_you_trade::byt_open_link,
            assistant::commands::assistant_status,
            assistant::commands::assistant_set_key,
            assistant::commands::assistant_remove_key,
            assistant::commands::assistant_models,
            assistant::commands::assistant_set_model,
            assistant::commands::assistant_save_prompt,
            assistant::commands::assistant_reset_prompt,
            assistant::commands::assistant_restore_prompt,
            assistant::commands::assistant_clear_conversation,
            assistant::commands::assistant_open_keys_page,
            assistant::commands::assistant_send,
            strategy_archive,
            strategy_cycles,
            strategy_tails,
            strategy_orders,
            strategy_fills,
            strategy_equity,
            strategy_stats,
            strategy_pnl,
            strategy_export_csv,
            strategy_risk_get,
            strategy_risk_set,
            strategy_notes,
            strategy_presets,
            backtest_run,
            backtest_budget_floor,
            backtest_multi_start,
            crash_replay,
            backtest_list,
            backtest_get,
            backtest_delete,
            backtest_delete_all,
            grid_suggest,
        ])
        .build(context)
        .expect("error while building ribqa bot")
        .run(|app, event| match &event {
            // A quit the user asked for (the last window gone, the OS) goes
            // through the quit warning and the entry wait (`app::tray`);
            // `app.exit(0)` from there comes back with a code and passes.
            tauri::RunEvent::ExitRequested { code: None, api, .. } => {
                api.prevent_exit();
                app::tray::request_quit(app);
            }
            // macOS: a click on the Dock icon brings the hidden window back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => app::tray::show_main(app),
            _ => {}
        });
}
