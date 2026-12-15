//! Update channel facts since 0.3.19: ONE build. The desktop app always has
//! the real-money order path (`LIVE_TRADING_ENABLED`, lib.rs refuses to
//! compile without it), the user picks Paper or Live per bot, and the one
//! identifier reads the one signed feed. So in-app Install can no longer put
//! a paper build over a LIVE install (the gap these tests pinned in 0.3.18),
//! and the live-exposure guard that stood in front of it is gone.

use serde_json::Value;

use crate::app::update::{install_refusal, updates_off, UPDATE_CONFIRMATION};
use crate::bot::model::{BotConfig, BotKind, TradeMode, LIVE_TRADING_ENABLED};
use crate::bot::strategy_live::{start_refusal_of, LiveState};
use crate::bot::{start_mode_refusal, BotManager};

#[test]
fn one_build_reads_one_feed_under_one_identity() {
    // The build the feed ships is the build every install runs.
    const { assert!(LIVE_TRADING_ENABLED) };
    let conf: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let id = conf["identifier"].as_str().unwrap();
    assert_eq!(id, "com.sentinelaleph.edge");
    assert!(!updates_off(id));
    let feeds = conf["plugins"]["updater"]["endpoints"].as_array().unwrap();
    assert_eq!(feeds.len(), 1, "one signed feed");
    assert!(feeds[0].as_str().unwrap().ends_with("/latest.json"));
    // The TESTNET identity stays separate and never installs the feed.
    let testnet: Value = serde_json::from_str(include_str!("../../tauri.testnet.conf.json")).unwrap();
    assert!(updates_off(testnet["identifier"].as_str().unwrap()));
}

#[test]
fn the_rename_to_ribqa_bot_keeps_what_an_installed_copy_depends_on() {
    // 0.3.24 shows "ribqa bot" everywhere a user looks. The updater, the
    // data folder, the keychain and the single-instance lock follow the
    // identifier, the updater also the key and the feed: none may change.
    let conf: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert_eq!(conf["productName"], "ribqa bot");
    assert_eq!(conf["app"]["windows"][0]["title"], "ribqa bot");
    assert_eq!(conf["identifier"], "com.sentinelaleph.edge");
    assert_eq!(conf["plugins"]["updater"]["endpoints"][0], "https://ribqa.com/downloads/aleph-edge/latest.json");
    let pubkey = conf["plugins"]["updater"]["pubkey"].as_str().unwrap();
    assert!(pubkey.starts_with("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE2Nzk5OEQ4QjhEQjY2M0MK"), "key id 167998D8B8DB663C");
    // The NSIS installer keys its folder, Programs entry and shortcuts on
    // the product and publisher names; the hooks move an "Aleph Edge"
    // install over in place (windows/installer-hooks.nsh, hooktest/).
    let nsis = &conf["bundle"]["windows"]["nsis"];
    assert_eq!(nsis["installMode"], "currentUser");
    assert_eq!(nsis["installerHooks"], "windows/installer-hooks.nsh");
    let hooks = include_str!("../../windows/installer-hooks.nsh");
    for needle in ["KEEP THESE HOOKS IN EVERY LATER RELEASE", "\"Aleph Edge\"", "\"Aleph Edge TESTNET\"", "\"ribqa bot TESTNET\"", r"Software\Sentinel Aleph", "NSIS_HOOK_PREINSTALL", "NSIS_HOOK_POSTINSTALL"] {
        assert!(hooks.contains(needle), "{needle}");
    }
    // The exe keeps its name (the Cargo package), so pinned shortcuts hold.
    assert!(include_str!("../../Cargo.toml").contains("name = \"aleph-edge\""));
    let testnet: Value = serde_json::from_str(include_str!("../../tauri.testnet.conf.json")).unwrap();
    assert_eq!(testnet["productName"], "ribqa bot TESTNET");
}

#[test]
fn install_needs_the_word_and_a_normal_identity_and_nothing_about_money() {
    assert_eq!(install_refusal("com.sentinelaleph.edge", UPDATE_CONFIRMATION), None);
    assert!(install_refusal("com.sentinelaleph.edge", "update").is_some_and(|e| e.starts_with("updateConfirmRequired|")));
    assert_eq!(install_refusal("com.sentinelaleph.edge.testnet", UPDATE_CONFIRMATION).as_deref(), Some("updateOffTestnet"));
}

#[test]
fn a_restarted_live_signal_bot_is_still_a_live_bot_and_waits_for_its_typed_live() {
    // What restore_configs leaves for a Live bot: the stored mode, the arm
    // cleared. Never a silent Paper bot, never real orders without LIVE.
    let bots = BotManager::new();
    let mut cfg = BotConfig::new_default(BotKind::Futures, "binance");
    cfg.mode = TradeMode::Live;
    cfg.live = false;
    bots.configure(cfg.clone());
    assert_eq!(bots.config_for(BotKind::Futures).unwrap().mode, TradeMode::Live);
    assert_eq!(start_mode_refusal(&cfg), Some("liveArmRequired"));
    // Disarmed and flat: not money in play (the vault may lock), but still Live.
    assert!(!bots.has_live_exposure());
    // The stored mode round-trips through the saved config.
    let back: BotConfig = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(back.mode, TradeMode::Live);
}

#[test]
fn a_restarted_live_dca_bot_starts_again_only_after_its_typed_live() {
    let st = LiveState { enabled: true, ..LiveState::default() };
    assert_eq!(start_refusal_of(&st, false, true, true), Some("liveArmRequired"));
    assert_eq!(start_refusal_of(&st, true, true, true), None);
}

#[test]
fn release_proc_macros_stay_loadable_on_macos() {
    // A stripped proc-macro dylib built for macOS 13.0 does not load on
    // macOS 27 (Cargo.toml, [profile.release.build-override]).
    let cargo = include_str!("../../Cargo.toml").replace("\r\n", "\n");
    let at = cargo.find("\n[profile.release.build-override]\n").expect("build-override profile");
    let section = cargo[at + 1..].split("\n[").next().unwrap();
    assert!(section.lines().any(|l| l.trim() == "strip = false"), "{section}");
}

#[test]
fn the_macos_build_keeps_the_identity_and_reads_its_own_feed() {
    // tauri.macos.conf.json is merged over tauri.conf.json on macOS builds
    // only (JSON merge patch: objects merge, arrays are replaced), then a
    // `--config` file such as the TESTNET one on top of both.
    let base: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let mac: Value = serde_json::from_str(include_str!("../../tauri.macos.conf.json")).unwrap();
    // Nothing that names the app, its data folder or its keychain entries.
    for key in ["identifier", "productName", "version", "app"] {
        assert!(mac.get(key).is_none(), "{key} stays the base config's");
    }
    let bundle = &mac["bundle"];
    // The updater archive is made, notarized and signed by hand after the
    // build (scripts/build-macos.sh); the updater key never sits on the Mac.
    assert_eq!(bundle["createUpdaterArtifacts"], false);
    let macos = &bundle["macOS"];
    assert_eq!(macos["minimumSystemVersion"], "13.0");
    assert_eq!(macos["hardenedRuntime"], true);
    // The signing identity comes from APPLE_SIGNING_IDENTITY at build time.
    assert!(macos.get("signingIdentity").is_none(), "no certificate name in the repo");
    assert!(!include_str!("../../tauri.macos.conf.json").contains("Developer ID"));
    assert_eq!(macos["infoPlist"], "macos/Info.plist");
    let plist = include_str!("../../macos/Info.plist");
    for key in ["<key>LSAppNapIsDisabled</key>", "<key>NSAppSleepDisabled</key>"] {
        let at = plist.find(key).unwrap_or_else(|| panic!("{key}"));
        assert!(plist[at + key.len()..].trim_start().starts_with("<true/>"), "{key} is true");
    }
    // Its own feed, so a Windows-only release never fails a Mac's update
    // check (the plugin validates every platform entry of a feed it reads).
    let feeds = mac["plugins"]["updater"]["endpoints"].as_array().unwrap();
    assert_eq!(feeds.len(), 1);
    assert_eq!(feeds[0], "https://ribqa.com/downloads/aleph-edge/latest-macos.json");
    assert_ne!(feeds[0], base["plugins"]["updater"]["endpoints"][0]);
    assert!(mac["plugins"]["updater"].get("pubkey").is_none(), "the same updater key signs every platform");
    // TESTNET needs no macOS file of its own: its only bundle setting is its
    // own icon list (v0.4 Lens icons). The merge patch merges objects, so it
    // inherits everything above, and it never reads a feed (updates_off).
    let testnet: Value = serde_json::from_str(include_str!("../../tauri.testnet.conf.json")).unwrap();
    let keys: Vec<&String> = testnet["bundle"].as_object().map(|b| b.keys().collect()).unwrap_or_default();
    assert_eq!(keys, ["icon"], "TESTNET overrides only the bundle icon");
    assert!(mac["bundle"].get("icon").is_none(), "the macOS file keeps the base icons, so TESTNET's list wins");
    assert!(testnet.get("plugins").is_none());
}
