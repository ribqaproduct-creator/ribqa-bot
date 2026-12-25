//! Tray icon (menu bar on macOS) and the way out of the app.
//!
//! - The window's X hides the window; the bots keep running. The first time,
//!   the UI says so once (`CLOSE_EVENT`, then `app_hide_to_tray`).
//! - The tray menu has Open and Quit. A left click on the icon opens the
//!   window (Windows, macOS; Linux has no tray click events).
//! - Quit (tray menu, macOS Cmd+Q, any exit the user asks for) with bots
//!   running first shows the UI's warning listing what stops
//!   (`QUIT_EVENT`, then `app_quit`). With none running, it quits at once.
//! - Both questions need the UI. It answers each one with `app_prompt_shown`;
//!   when it does not (a blank page, a hung webview) the X hides the window
//!   anyway after `UI_WAIT`, and a second Quit after that goes through.
//! - Every quit still waits (at most 10 s) for a real entry between its
//!   market order and its booking (`exit_hold`, audit H2).
//!
//! `on_close` and `on_quit` hold the decisions; they are pure and tested.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use super::exit_hold;
use crate::bot::strategy::{driver, StrategyManager};
use crate::bot::strategy_live::StrategyLiveManager;
use crate::bot::BotManager;
use crate::store::StoreManager;

/// The UI shows the one-time "keeps running in the tray" notice.
pub const CLOSE_EVENT: &str = "app://close-to-tray";
/// The UI shows the quit warning; payload `QuitSummary`.
pub const QUIT_EVENT: &str = "app://quit-requested";

const TRAY_ID: &str = "main";
const OPEN_ID: &str = "tray-open";
pub const QUIT_ID: &str = "app-quit";
const NOTICE_KEY: &str = "tray_notice_seen";

/// The tray icon (the Lens mark, `icons/tray/`). The single place to change
/// when the logo changes: the window and bundle icons come from
/// `tauri.conf.json` (`bundle.icon`). `include_image!` decodes the PNG at
/// compile time into the binary, so nothing has to be bundled as a resource.
///
/// - macOS: the black-and-alpha template at 2x; the menu bar recolours it
///   for light and dark (`TRAY_ICON_IS_TEMPLATE`).
/// - Windows and Linux: the navy Lens on a small light tile (8 Dec 2026).
///   Tauri 2.12 exposes no taskbar theme (the window theme is the app's,
///   which can differ), and the white-ring mark all but vanished in the
///   Windows 11 light overflow flyout. The tile reads on light and dark.
fn tray_icon() -> Image<'static> {
    #[cfg(target_os = "macos")]
    {
        tauri::include_image!("icons/tray/trayTemplate@2x.png")
    }
    #[cfg(not(target_os = "macos"))]
    {
        tauri::include_image!("icons/tray/tray-tile-32.png")
    }
}

/// The tray tooltip: the build's product name ("ribqa bot", or
/// "ribqa bot TESTNET" from tauri.testnet.conf.json), never a fixed string.
pub fn tray_tooltip(product_name: Option<&str>) -> String {
    match product_name.map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => "ribqa bot".to_string(),
    }
}

/// `icon_as_template` is macOS-only in Tauri; elsewhere it is ignored.
const TRAY_ICON_IS_TEMPLATE: bool = cfg!(target_os = "macos");

/// Managed once the tray icon exists: only then does the X hide the window
/// (without a tray there would be no way back to it).
pub struct TrayReady;

/// Set once the user confirmed the quit (or nothing was running): the exit
/// that follows passes without a second warning.
static CONFIRMED: AtomicBool = AtomicBool::new(false);

/// How long the UI has to show a question before it counts as not answering.
const UI_WAIT: Duration = Duration::from_secs(3);

/// The quit warning the UI was asked for and has not shown yet: since when.
static QUIT_UNSHOWN: Mutex<Option<Instant>> = Mutex::new(None);
/// The press of the X whose tray notice the UI has not shown yet (0: none).
static CLOSE_UNSHOWN: AtomicU64 = AtomicU64::new(0);
static CLOSE_PRESSES: AtomicU64 = AtomicU64::new(0);

/// Whether the UI left the last quit warning unshown for too long (pure).
pub fn ui_silent(unshown_for: Option<Duration>) -> bool {
    unshown_for.is_some_and(|d| d >= UI_WAIT)
}

#[derive(Debug, PartialEq, Eq)]
pub enum CloseStep {
    /// First X: the UI explains the tray, then hides the window.
    Notice,
    /// The window hides; nothing stops.
    Hide,
}

/// What the window's X does (pure).
pub fn on_close(notice_seen: bool) -> CloseStep {
    if notice_seen {
        CloseStep::Hide
    } else {
        CloseStep::Notice
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum QuitStep {
    /// Bots are running and the user has not confirmed: show the warning.
    Ask,
    /// Confirmed, but a real entry is between its order and its booking.
    Wait,
    Exit,
}

/// What a quit does (pure). `hold`: `exit_hold::hold_close()`.
pub fn on_quit(confirmed: bool, bots_running: bool, hold: bool) -> QuitStep {
    if bots_running && !confirmed {
        QuitStep::Ask
    } else if hold {
        QuitStep::Wait
    } else {
        QuitStep::Exit
    }
}

/// One running bot, for the quit warning.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunningBot {
    /// "futures", "spot", "pump", "tradingview", "pine", "dca", "grid".
    pub kind: String,
    /// The user's name for a DCA / Grid bot.
    pub name: Option<String>,
    pub live: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuitSummary {
    pub bots: Vec<RunningBot>,
}

fn running_bots(app: &AppHandle) -> Vec<RunningBot> {
    let mut out: Vec<RunningBot> = app
        .state::<BotManager>()
        .running_bots()
        .into_iter()
        .map(|(k, live)| RunningBot { kind: k.as_str().to_string(), name: None, live })
        .collect();
    let live = app.state::<StrategyLiveManager>();
    out.extend(
        app.state::<StrategyManager>()
            .bots()
            .into_iter()
            .filter(|b| driver::is_running(b.state))
            .map(|b| RunningBot {
                kind: b.cfg.params.kind().as_str().to_string(),
                live: live.get(&b.id).is_some_and(|s| s.enabled),
                name: Some(b.cfg.name),
            }),
    );
    out
}

/// How many bots run now, for the unlock screen. Counts only: a locked
/// screen shows no bot names.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunningCounts {
    pub paper: usize,
    pub live: usize,
}

fn count_by_mode(bots: &[RunningBot]) -> RunningCounts {
    let live = bots.iter().filter(|b| b.live).count();
    RunningCounts { paper: bots.len() - live, live }
}

#[tauri::command]
pub fn app_running_counts(app: AppHandle) -> RunningCounts {
    count_by_mode(&running_bots(&app))
}

/// Tells WebView2 whether it can be seen. A hidden window alone does not: the
/// page went on drawing and running its timers in the tray. The bots, alerts
/// and Telegram run in Rust and are not touched, and events still reach a
/// hidden page. macOS does this itself for a window that is ordered out.
#[cfg(windows)]
fn set_webview_visible(w: &tauri::WebviewWindow, visible: bool) {
    let page: &tauri::Webview = w.as_ref();
    let _ = if visible { page.show() } else { page.hide() };
}

#[cfg(not(windows))]
fn set_webview_visible(_w: &tauri::WebviewWindow, _visible: bool) {}

/// The one way to bring the window back: showing the window without its
/// webview would leave it blank.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        set_webview_visible(&w, true);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
        set_webview_visible(&w, false);
    }
}

fn notice_seen(app: &AppHandle) -> bool {
    let Ok(dir) = app.path().app_data_dir() else { return true };
    matches!(app.state::<StoreManager>().get_meta(&dir, NOTICE_KEY), Ok(Some(_)))
}

/// The window's X (CloseRequested): the window never closes, it hides.
pub fn close_requested(app: &AppHandle) {
    match on_close(notice_seen(app)) {
        CloseStep::Hide => hide_main(app),
        CloseStep::Notice => {
            let press = CLOSE_PRESSES.fetch_add(1, Ordering::SeqCst) + 1;
            CLOSE_UNSHOWN.store(press, Ordering::SeqCst);
            // No UI to answer (the event cannot be sent): hide anyway.
            if app.emit(CLOSE_EVENT, ()).is_err() {
                hide_main(app);
                return;
            }
            // Sent, but nobody may be listening: the X must still work.
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(UI_WAIT).await;
                if CLOSE_UNSHOWN.compare_exchange(press, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    hide_main(&handle);
                }
            });
        }
    }
}

/// A quit from the tray, the app menu (Cmd+Q) or an exit request.
pub fn request_quit(app: &AppHandle) {
    let bots = running_bots(app);
    // No window left to show the warning in (no tray, the X closed it):
    // nobody can answer, so the quit goes on. The same when the UI never
    // showed the warning the last quit asked for.
    let unshown_for = QUIT_UNSHOWN.lock().expect("quit mutex").map(|at| at.elapsed());
    let confirmed = CONFIRMED.load(Ordering::SeqCst) || app.get_webview_window("main").is_none() || ui_silent(unshown_for);
    match on_quit(confirmed, !bots.is_empty(), exit_hold::hold_close()) {
        QuitStep::Ask => {
            // Before the event: the answer may come at once. A repeated press
            // does not start the wait again.
            QUIT_UNSHOWN.lock().expect("quit mutex").get_or_insert_with(Instant::now);
            show_main(app);
            let _ = app.emit(QUIT_EVENT, QuitSummary { bots });
        }
        QuitStep::Wait => {
            CONFIRMED.store(true, Ordering::SeqCst);
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                exit_hold::wait().await;
                handle.exit(0);
            });
        }
        QuitStep::Exit => {
            CONFIRMED.store(true, Ordering::SeqCst);
            app.exit(0);
        }
    }
}

/// Tray menu items, kept so the UI can put them in the user's language.
pub struct TrayMenu {
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    match event.id.as_ref() {
        OPEN_ID => show_main(app),
        QUIT_ID => request_quit(app),
        _ => {}
    }
}

/// Builds the tray icon and, on macOS, an app menu whose Quit (Cmd+Q) goes
/// through `request_quit`: the stock Quit item terminates the app directly,
/// with no exit request to hold.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, OPEN_ID, "Open ribqa bot", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT_ID, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tray_icon())
        .icon_as_template(TRAY_ICON_IS_TEMPLATE)
        .tooltip(tray_tooltip(app.config().product_name.as_deref()))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    app.manage(TrayMenu { open, quit });
    #[cfg(target_os = "macos")]
    install_app_menu(app)?;
    Ok(())
}

/// Registered once on the builder: the tray menu and the macOS app menu.
pub fn menu_handler(app: &AppHandle, event: MenuEvent) {
    on_menu(app, event);
}

#[cfg(target_os = "macos")]
fn install_app_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::MenuItemKind;
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(app_menu)) = menu.items()?.into_iter().next() {
        // The last item of the default app menu is the stock Quit.
        if let Some(stock_quit) = app_menu.items()?.pop() {
            app_menu.remove(&stock_quit)?;
        }
        let quit = MenuItem::with_id(app, QUIT_ID, "Quit ribqa bot", true, Some("CmdOrCtrl+Q"))?;
        app_menu.append(&quit)?;
    }
    app.set_menu(menu)?;
    Ok(())
}

/// The UI put a question on the screen: "quit" or "close".
#[tauri::command]
pub fn app_prompt_shown(prompt: String) {
    match prompt.as_str() {
        "quit" => *QUIT_UNSHOWN.lock().expect("quit mutex") = None,
        "close" => CLOSE_UNSHOWN.store(0, Ordering::SeqCst),
        _ => {}
    }
}

/// The user confirmed the quit warning (or chose Quit in the tray notice).
#[tauri::command]
pub fn app_quit(app: AppHandle) {
    CONFIRMED.store(true, Ordering::SeqCst);
    request_quit(&app);
}

/// The tray notice was read: hide now, and straight away from now on.
#[tauri::command]
pub fn app_hide_to_tray(app: AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = app.state::<StoreManager>().set_meta(&dir, NOTICE_KEY, "1");
    }
    hide_main(&app);
}

/// The tray menu in the UI's language.
#[tauri::command]
pub fn app_tray_labels(app: AppHandle, open: String, quit: String) {
    if let Some(m) = app.try_state::<TrayMenu>() {
        let _ = m.open.set_text(open);
        let _ = m.quit.set_text(quit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_names_the_build() {
        assert_eq!(tray_tooltip(Some("ribqa bot TESTNET")), "ribqa bot TESTNET");
        assert_eq!(tray_tooltip(Some("ribqa bot")), "ribqa bot");
        assert_eq!(tray_tooltip(None), "ribqa bot");
        assert_eq!(tray_tooltip(Some("  ")), "ribqa bot");
    }

    #[test]
    fn running_bots_are_counted_by_mode() {
        let bot = |live| RunningBot { kind: "dca".into(), name: None, live };
        assert_eq!(count_by_mode(&[]), RunningCounts { paper: 0, live: 0 });
        assert_eq!(count_by_mode(&[bot(false), bot(true), bot(false)]), RunningCounts { paper: 2, live: 1 });
    }

    #[test]
    fn the_x_explains_the_tray_once_then_only_hides() {
        assert_eq!(on_close(false), CloseStep::Notice);
        assert_eq!(on_close(true), CloseStep::Hide);
    }

    #[test]
    fn a_quit_with_bots_running_asks_first() {
        assert_eq!(on_quit(false, true, false), QuitStep::Ask);
        assert_eq!(on_quit(false, true, true), QuitStep::Ask, "the warning comes before the entry wait");
    }

    #[test]
    fn a_second_quit_goes_through_when_the_ui_never_showed_the_warning() {
        assert!(!ui_silent(None), "nothing asked, or the UI showed it");
        assert!(!ui_silent(Some(Duration::from_secs(1))), "still time to answer");
        assert!(ui_silent(Some(UI_WAIT)));
        // It then counts as confirmed: the entry wait still holds.
        assert_eq!(on_quit(ui_silent(Some(UI_WAIT)), true, true), QuitStep::Wait);
        assert_eq!(on_quit(ui_silent(Some(UI_WAIT)), true, false), QuitStep::Exit);
    }

    #[test]
    fn a_shown_warning_takes_the_quit_back_to_asking() {
        *QUIT_UNSHOWN.lock().unwrap() = Some(Instant::now());
        app_prompt_shown("close".into());
        assert!(QUIT_UNSHOWN.lock().unwrap().is_some(), "the other question");
        app_prompt_shown("quit".into());
        assert!(QUIT_UNSHOWN.lock().unwrap().is_none());
        CLOSE_UNSHOWN.store(4, Ordering::SeqCst);
        app_prompt_shown("close".into());
        assert_eq!(CLOSE_UNSHOWN.load(Ordering::SeqCst), 0);
    }

    // A window shown without its webview is blank on Windows.
    #[test]
    fn the_window_is_shown_and_hidden_only_here() {
        let lib = include_str!("../lib.rs");
        assert_eq!(lib.matches(".show()").count(), 0);
        assert_eq!(lib.matches("app::tray::show_main(").count(), 2, "second launch, macOS Dock");
    }

    #[test]
    fn a_quit_with_nothing_running_exits_at_once() {
        assert_eq!(on_quit(false, false, false), QuitStep::Exit);
    }

    #[test]
    fn a_confirmed_quit_waits_for_an_entry_in_flight_then_exits() {
        assert_eq!(on_quit(true, true, true), QuitStep::Wait);
        assert_eq!(on_quit(true, true, false), QuitStep::Exit);
        assert_eq!(on_quit(false, false, true), QuitStep::Wait, "nothing running, an entry still booking");
    }
}
