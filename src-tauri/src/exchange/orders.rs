//! The engine's order surface, one method per question, routed by the
//! credential's exchange: Binance to its own layer (`live_orders.rs`), OKX
//! to its own signed client (`venue/okx`, v0.4.0), Hyperliquid to its own
//! (`venue/hyperliquid`, v0.4.1, test network only for now), every other
//! order venue (`venue/caps.rs`) to ccxt (`venue/ccxt.rs`). Callers hand over the
//! vaulted credential, never a bare key/secret pair, so a key can only ever
//! reach the exchange it belongs to.

use super::model::{BinanceKeyCheckError as E, FuturesAccount};
use super::providers::binance_fills::UserTrade;
use super::providers::binance_parse::{OpenOrder, OrderFill, OrderState, RecentOrder};
use super::providers::binance_requests::Protective;
use super::providers::binance_rules::SymbolRules;
use super::venue::ccxt::{is_ccxt_venue, sandbox_from_env, venue_client_id_on, PositionDetail, ResolvedEndpoint, StopDetail, CCXT_VENUES};
use super::venue::keycheck::KeyPerms;
use super::ExchangeManager;
use crate::vault::model::ExchangeCredential;

/// Exchanges with an order path in this process. Hyperliquid and WOO X
/// (`caps::TESTNET_ONLY`) only against their test networks.
pub fn has_order_path(exchange_id: &str) -> bool {
    has_order_path_in(exchange_id, sandbox_from_env())
}

/// `has_order_path` with the sandbox switch passed in (pure, tested).
pub fn has_order_path_in(exchange_id: &str, sandbox: bool) -> bool {
    if super::venue::caps::testnet_only(exchange_id) {
        return sandbox;
    }
    exchange_id == "binance" || exchange_id == "okx" || is_ccxt_venue(exchange_id)
}

/// Every venue with an order module: Binance, OKX and Hyperliquid
/// (native), then ccxt's. Hyperliquid's path exists only on the test
/// network (`has_order_path`).
pub fn order_venues() -> impl Iterator<Item = &'static str> {
    ["binance", "okx", "hyperliquid"].into_iter().chain(CCXT_VENUES)
}

/// The venues the in-app dry run (`bot::venue_dryrun`) serves: every order
/// venue but Binance, which passed with its own harness.
pub fn dry_run_venues() -> impl Iterator<Item = &'static str> {
    order_venues().filter(|v| *v != "binance")
}

pub fn is_dry_run_venue(venue: &str) -> bool {
    dry_run_venues().any(|v| v == venue)
}

/// Venues whose order path ran end to end on the exchange's own test network
/// (`testnet_tests.rs`: entry, stop, move, add, reduce, close, clean symbol).
/// Real money can be switched ON only here. Binance has passed; the 7 ccxt
/// venues have not run yet. Adding a venue is a release decision taken after its dry
/// run passes, never a setting. Closing a position is never gated by this list.
/// 0.4.1 targets (owner, 15 and 16 Dec 2026): Bybit, OKX, Bitget, Gate, BingX,
/// Hyperliquid; each joins only after the owner's two testnet runs and a small
/// live test. WOO X is out of the 0.4.1 target (`caps::NOT_IN_RELEASE`).
pub const DRY_RUN_PASSED: [&str; 1] = ["binance"];

/// The refusal for switching real money on where no dry run passed
/// (`errors.liveVenueNotDryRun`, `strategy.errors.liveVenueNotDryRun`).
pub const VENUE_NOT_DRY_RUN: &str = "liveVenueNotDryRun";

/// Whether real money may be switched on for `venue` in this process: it has
/// an order path and passed its dry run, or the app runs against the venues'
/// test networks (`ALEPH_EDGE_VENUE_SANDBOX=1`) to make that dry run.
pub fn live_venue_allowed(venue: &str) -> bool {
    live_venue_allowed_in(venue, sandbox_from_env())
}

/// `live_venue_allowed` with the sandbox switch passed in (pure, tested).
pub fn live_venue_allowed_in(venue: &str, sandbox: bool) -> bool {
    has_order_path_in(venue, sandbox) && (DRY_RUN_PASSED.contains(&venue) || sandbox)
}

/// `Err("liveVenueNotDryRun|<venue>")` where real money may not be switched
/// on (`sandbox` = `ALEPH_EDGE_VENUE_SANDBOX=1`, passed in by the caller).
pub fn live_venue_check_in(venue: &str, sandbox: bool) -> Result<(), String> {
    if live_venue_allowed_in(venue, sandbox) {
        Ok(())
    } else {
        Err(format!("{VENUE_NOT_DRY_RUN}|{venue}"))
    }
}

/// The venues real money can be switched on for now, for the UI.
pub fn live_venues() -> Vec<String> {
    let sandbox = sandbox_from_env();
    order_venues()
        .filter(|v| live_venue_allowed_in(v, sandbox))
        .map(str::to_string)
        .collect()
}

/// How a breakeven move reaches the exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakevenMove {
    /// Binance: a reduce-only QUANTITY stop placed beside the original
    /// closePosition stop, then the original cancelled (never a window
    /// without a stop).
    StopBeside,
    /// Every ccxt venue (`move_stop`): Bybit / OKX change the stop in place,
    /// nothing cancelled (Bybit has one stop slot per position, so the
    /// Binance plan's cancel would delete the moved stop). The others place
    /// the new stop, read it back, then cancel the old one, all inside
    /// `move_stop`, which returns the id the stop now carries.
    MoveInPlace,
}

/// The breakeven move for `exchange_id` in this process, or None when the
/// breakeven exists only in the app. Behind the same gate as real money:
/// ccxt venues move on the exchange only where real money may be switched
/// on (`live_venue_allowed`: the dry-run list, or the sandbox).
pub fn breakeven_move(exchange_id: &str) -> Option<BreakevenMove> {
    breakeven_move_in(exchange_id, sandbox_from_env())
}

/// `breakeven_move` with the sandbox switch passed in (pure, tested).
pub fn breakeven_move_in(exchange_id: &str, sandbox: bool) -> Option<BreakevenMove> {
    match exchange_id {
        "binance" => Some(BreakevenMove::StopBeside),
        v if (v == "okx" || v == "hyperliquid" || is_ccxt_venue(v)) && live_venue_allowed_in(v, sandbox) => Some(BreakevenMove::MoveInPlace),
        _ => None,
    }
}

/// The client id an order sent with `client_id` carries ON the venue: ccxt
/// venues rewrite it to their own form (`caps::ClientIdForm`: 32 letters
/// and digits, Gate `t-`, an integer on HTX / WOO X /
/// Bitfinex), Binance keeps it. Whatever later recognises our own orders in the venue's
/// history (reconcile) must compare against THIS, not the id we passed in.
pub fn venue_order_client_id(exchange_id: &str, client_id: &str) -> String {
    if exchange_id == "okx" {
        super::venue::caps::client_id_for(super::venue::caps::ClientIdForm::Alnum32, client_id)
    } else if exchange_id == "hyperliquid" {
        super::venue::caps::client_id_for(super::venue::caps::ClientIdForm::Hex128, client_id)
    } else if is_ccxt_venue(exchange_id) {
        venue_client_id_on(exchange_id, client_id)
    } else {
        client_id.to_string()
    }
}

fn unsupported() -> E {
    E::Rejected { code: 0, msg: "no order path for this exchange".into() }
}

macro_rules! route {
    ($cred:expr, binance => $bn:expr, okx => $ok:expr, hl => $hl:expr, ccxt => $cx:expr) => {
        if $cred.exchange_id == "binance" {
            $bn
        } else if $cred.exchange_id == "okx" {
            $ok
        } else if $cred.exchange_id == "hyperliquid" {
            if has_order_path(&$cred.exchange_id) {
                $hl
            } else {
                Err(unsupported())
            }
        } else if is_ccxt_venue(&$cred.exchange_id) {
            $cx
        } else {
            Err(unsupported())
        }
    };
}

impl ExchangeManager {
    /// Trading rules for `symbol` on `exchange_id`. Binance reads them
    /// publicly; ccxt venues need the credential only to pick the client.
    pub async fn symbol_rules(&self, cred: &ExchangeCredential, symbol: &str) -> Result<SymbolRules, E> {
        route!(cred, binance => self.bn_symbol_rules(symbol).await, okx => self.okx.core_for(cred).symbol_rules(symbol).await, hl => self.hl.core().symbol_rules(symbol).await, ccxt => self.venues.symbol_rules(cred, symbol).await)
    }

    pub async fn futures_account(&self, cred: &ExchangeCredential) -> Result<FuturesAccount, E> {
        route!(cred,
            binance => self.bn_futures_account(&cred.api_key, cred.binance_signer()).await,
            okx => self.okx.core_for(cred).futures_account(cred).await, hl => self.hl.core().futures_account(cred).await,
            ccxt => self.venues.futures_account(cred).await)
    }

    /// Hedge (two-sided) position mode. Binance sets it per account; Bybit
    /// per symbol, so the symbol about to be traded or closed is the one
    /// asked about.
    pub async fn hedge_mode(&self, cred: &ExchangeCredential, symbol: &str) -> Result<bool, E> {
        route!(cred,
            binance => self.bn_hedge_mode(&cred.api_key, cred.binance_signer()).await,
            okx => self.okx.core_for(cred).hedge_mode(cred).await, hl => self.hl.core().hedge_mode(cred).await,
            ccxt => self.venues.hedge_mode(cred, symbol).await)
    }

    pub async fn set_leverage(&self, cred: &ExchangeCredential, symbol: &str, leverage: u8) -> Result<(), E> {
        route!(cred,
            binance => self.bn_set_leverage(&cred.api_key, cred.binance_signer(), symbol, leverage).await,
            okx => self.okx.core_for(cred).set_leverage(cred, symbol, leverage).await, hl => self.hl.core().set_leverage(cred, symbol, leverage).await,
            ccxt => self.venues.set_leverage(cred, symbol, leverage).await)
    }

    pub async fn set_isolated(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        route!(cred,
            binance => self.bn_set_isolated(&cred.api_key, cred.binance_signer(), symbol).await,
            okx => self.okx.core_for(cred).set_isolated(cred, symbol).await, hl => self.hl.core().set_isolated(cred, symbol).await,
            ccxt => self.venues.set_isolated(cred, symbol).await)
    }

    pub async fn open_order_count(&self, cred: &ExchangeCredential, symbol: &str) -> Result<usize, E> {
        route!(cred,
            binance => self.bn_open_order_count(&cred.api_key, cred.binance_signer(), symbol).await,
            okx => self.okx.core_for(cred).open_order_count(cred, symbol).await, hl => self.hl.core().open_order_count(cred, symbol).await,
            ccxt => self.venues.open_order_count(cred, symbol).await)
    }

    pub async fn order_by_client_id(&self, cred: &ExchangeCredential, symbol: &str, client_id: &str) -> Result<OrderState, E> {
        route!(cred,
            binance => self.bn_order_by_client_id(&cred.api_key, cred.binance_signer(), symbol, client_id).await,
            okx => self.okx.core_for(cred).order_by_client_id(cred, symbol, client_id).await, hl => self.hl.core().order_by_client_id(cred, symbol, client_id).await,
            ccxt => self.venues.order_by_client_id(cred, symbol, client_id).await)
    }

    pub async fn recent_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Vec<RecentOrder>, E> {
        route!(cred,
            binance => self.bn_recent_orders(&cred.api_key, cred.binance_signer(), symbol).await,
            okx => self.okx.core_for(cred).recent_orders(cred, symbol).await, hl => self.hl.core().recent_orders(cred, symbol).await,
            ccxt => self.venues.recent_orders(cred, symbol).await)
    }

    pub async fn open_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, E> {
        route!(cred,
            binance => self.bn_open_market(&cred.api_key, cred.binance_signer(), symbol, long, qty, client_id).await,
            okx => self.okx.core_for(cred).open_market(cred, symbol, long, qty, client_id).await, hl => self.hl.core().open_market(cred, symbol, long, qty, client_id).await,
            ccxt => self.venues.open_market(cred, symbol, long, qty, client_id).await)
    }

    pub async fn reduce_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        route!(cred,
            binance => self.bn_reduce_market(&cred.api_key, cred.binance_signer(), symbol, long, qty).await,
            okx => self.okx.core_for(cred).reduce_market(cred, symbol, long, qty).await, hl => self.hl.core().reduce_market(cred, symbol, long, qty).await,
            ccxt => self.venues.reduce_market(cred, symbol, long, qty).await)
    }

    pub async fn reduce_market_all(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        route!(cred,
            binance => self.bn_reduce_market_all(&cred.api_key, cred.binance_signer(), symbol, long, qty).await,
            okx => self.okx.core_for(cred).reduce_market_all(cred, symbol, long, qty).await, hl => self.hl.core().reduce_market_all(cred, symbol, long, qty).await,
            ccxt => self.venues.reduce_market_all(cred, symbol, long, qty).await)
    }

    pub async fn place_protective(&self, cred: &ExchangeCredential, symbol: &str, long: bool, kind: Protective, trigger: f64) -> Result<i64, E> {
        route!(cred,
            binance => self.bn_place_protective(&cred.api_key, cred.binance_signer(), symbol, long, kind, trigger).await,
            okx => self.okx.core_for(cred).place_protective(cred, symbol, long, kind, trigger).await, hl => self.hl.core().place_protective(cred, symbol, long, kind, trigger).await,
            ccxt => self.venues.place_protective(cred, symbol, long, kind, trigger).await)
    }

    /// The Binance breakeven stop (`BreakevenMove::StopBeside`). The ccxt
    /// venues' stops are position-level: they move in place (`move_stop`).
    pub async fn place_reduce_stop(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64, trigger: f64) -> Result<i64, E> {
        route!(cred,
            binance => self.bn_place_reduce_stop(&cred.api_key, cred.binance_signer(), symbol, long, qty, trigger).await,
            okx => Err(E::Rejected { code: 0, msg: "quantity stops are Binance only; OKX moves its stop".into() }),
            hl => Err(E::Rejected { code: 0, msg: "quantity stops are Binance only; Hyperliquid moves its stop".into() }),
            ccxt => Err(E::Rejected { code: 0, msg: "quantity stops are Binance only; this venue moves its stop".into() }))
    }

    /// Moves the whole-position stop `algo_id` to `trigger` in place
    /// (`BreakevenMove::MoveInPlace`), read back; the id the stop now
    /// carries. Binance moves by placing beside and cancelling instead.
    pub async fn move_stop(&self, cred: &ExchangeCredential, symbol: &str, algo_id: i64, trigger: f64) -> Result<i64, E> {
        route!(cred,
            binance => Err(E::Rejected { code: 0, msg: "Binance moves a stop by place-then-cancel".into() }),
            okx => self.okx.core_for(cred).move_stop(cred, symbol, algo_id, trigger).await, hl => self.hl.core().move_stop(cred, symbol, algo_id, trigger).await,
            ccxt => self.venues.move_stop(cred, symbol, algo_id, trigger).await)
    }

    /// Cancels a protective order. ccxt venues need the symbol; Binance
    /// cancels by algo id alone.
    pub async fn cancel_algo(&self, cred: &ExchangeCredential, symbol: &str, algo_id: i64) -> Result<(), E> {
        route!(cred,
            binance => self.bn_cancel_algo(&cred.api_key, cred.binance_signer(), algo_id).await,
            okx => self.okx.core_for(cred).cancel_protective(cred, symbol, algo_id).await, hl => self.hl.core().cancel_protective(cred, symbol, algo_id).await,
            ccxt => self.venues.cancel_protective(cred, symbol, algo_id).await)
    }

    /// `place_protective` for a stop, with the trigger the exchange answered
    /// with (Binance's `triggerPrice`; None on the ccxt venues).
    pub async fn place_stop_read(&self, cred: &ExchangeCredential, symbol: &str, long: bool, trigger: f64) -> Result<(i64, Option<f64>), E> {
        route!(cred,
            binance => self.bn_place_protective_read(&cred.api_key, cred.binance_signer(), symbol, long, Protective::Stop, trigger).await,
            // Read back live at the level before it returns; the level shown
            // comes from the next `algo_read`, as on the ccxt venues.
            okx => self.okx.core_for(cred).place_protective(cred, symbol, long, Protective::Stop, trigger).await.map(|id| (id, None)), hl => self.hl.core().place_protective(cred, symbol, long, Protective::Stop, trigger).await.map(|id| (id, None)),
            ccxt => self.venues.place_protective(cred, symbol, long, Protective::Stop, trigger).await.map(|id| (id, None)))
    }

    /// `algo_status` with the trigger the exchange holds (Binance, Bybit's
    /// position slot, OKX's algo; None on the other ccxt venues).
    pub async fn algo_read(&self, cred: &ExchangeCredential, symbol: &str, algo_id: i64) -> Result<(String, Option<f64>), E> {
        route!(cred,
            binance => self.bn_algo_read(&cred.api_key, cred.binance_signer(), algo_id).await,
            okx => self.okx.core_for(cred).algo_read(cred, symbol, algo_id).await, hl => self.hl.core().algo_read(cred, symbol, algo_id).await,
            ccxt => self.venues.algo_read(cred, symbol, algo_id).await)
    }

    /// Drops what this process remembers about `cred`'s stops (Bybit: which
    /// id wrote the slot), as an app restart does. Venue dry run only.
    pub fn venue_forget_session(&self, cred: &ExchangeCredential) {
        if is_ccxt_venue(&cred.exchange_id) {
            self.venues.forget_stop_slots(cred);
        }
    }

    /// Every resting order on the account, regular and conditional
    /// (read-only). Binance only; the ccxt venues answer unsupported.
    pub async fn open_orders(&self, cred: &ExchangeCredential) -> Result<Vec<OpenOrder>, E> {
        route!(cred,
            binance => self.bn_open_orders(&cred.api_key, cred.binance_signer()).await,
            okx => Err(unsupported()),
            hl => Err(unsupported()),
            ccxt => Err(unsupported()))
    }

    pub async fn algo_status(&self, cred: &ExchangeCredential, symbol: &str, algo_id: i64) -> Result<String, E> {
        route!(cred,
            binance => self.bn_algo_status(&cred.api_key, cred.binance_signer(), algo_id).await,
            okx => self.okx.core_for(cred).algo_status(cred, symbol, algo_id).await, hl => self.hl.core().algo_status(cred, symbol, algo_id).await,
            ccxt => self.venues.algo_status(cred, symbol, algo_id).await)
    }

    pub async fn cancel_symbol_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        route!(cred,
            binance => self.bn_cancel_symbol_orders(&cred.api_key, cred.binance_signer(), symbol).await,
            okx => self.okx.core_for(cred).cancel_symbol_orders(cred, symbol).await, hl => self.hl.core().cancel_symbol_orders(cred, symbol).await,
            ccxt => self.venues.cancel_symbol_orders(cred, symbol).await)
    }

    /// The read-only OKX key check (`venue::okx::OkxCore::key_check`).
    pub async fn okx_key_check(&self, cred: &ExchangeCredential) -> Result<super::venue::okx::KeyFacts, E> {
        if cred.exchange_id != "okx" {
            return Err(unsupported());
        }
        self.okx.core_for(cred).key_check(cred).await
    }

    /// The read-only Hyperliquid key check (`venue::hyperliquid::HlCore::key_check`).
    pub async fn hl_key_check(&self, cred: &ExchangeCredential) -> Result<super::venue::hyperliquid::KeyFacts, E> {
        if cred.exchange_id != "hyperliquid" || !has_order_path(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.hl.core().key_check(cred).await
    }

    /// OKX stop and take-profit as one algo (`VenueCaps::joint_tpsl`): the
    /// (stop id, take-profit id) pair. No other venue places them together.
    pub async fn place_protection_pair(&self, cred: &ExchangeCredential, symbol: &str, long: bool, stop: f64, take_profit: f64) -> Result<(i64, i64), E> {
        if cred.exchange_id != "okx" {
            return Err(unsupported());
        }
        self.okx.core_for(cred).place_protection_pair(cred, symbol, long, stop, take_profit).await
    }

    /// Why real money may not be switched on for this OKX key now (region,
    /// isolated go/no-go), or None. None for every other exchange.
    pub fn okx_live_refusal(&self, cred: &ExchangeCredential) -> Option<String> {
        if cred.exchange_id == "hyperliquid" {
            return self.hl.core().isolated_refused().then(|| super::venue::hyperliquid::ISOLATED_REFUSED_CODE.to_string());
        }
        (cred.exchange_id == "okx").then(|| super::venue::okx::live_refusal(cred, self.okx.isolated_refused(cred))).flatten()
    }

    /// Read-only account check before real money on a ccxt venue: the i18n
    /// key of what the user must change on the venue's site (Bybit: margin
    /// mode Isolated), or None. Never switches a setting. Err: the account
    /// could not be read; the caller refuses then too (`account_check_code`).
    pub async fn venue_account_refusal(&self, cred: &ExchangeCredential) -> Result<Option<&'static str>, E> {
        if !is_ccxt_venue(&cred.exchange_id) {
            return Ok(None);
        }
        self.venues.account_refusal(cred).await
    }

    /// `venue_account_refusal` as a go-live refusal code: the setting to
    /// change, or `liveVenueAccountUnread` when the account did not answer.
    pub async fn account_check_code(&self, cred: &ExchangeCredential) -> Option<String> {
        match self.venue_account_refusal(cred).await {
            Ok(None) => None,
            Ok(Some(key)) => Some(key.to_string()),
            Err(_) => Some("liveVenueAccountUnread".to_string()),
        }
    }

    /// Where the Bybit stop-slot records are kept between runs (startup).
    pub fn open_stop_records(&self, persist: Box<dyn super::venue::bybit_slots::Persist>) {
        self.venues.open_stop_records(persist);
    }

    /// What a ccxt venue's key may do (trade, withdraw, transfer).
    pub async fn venue_key_permissions(&self, cred: &ExchangeCredential) -> Result<KeyPerms, E> {
        if !is_ccxt_venue(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.venues.key_permissions(cred).await
    }

    /// Read-backs of the venue dry run (`bot::venue_dryrun`): OKX through
    /// its native client, the others through ccxt. Read-only: nothing here
    /// sends an order.
    pub fn venue_endpoint(&self, cred: &ExchangeCredential) -> Result<ResolvedEndpoint, E> {
        // OKX orders go to the native client (`route!`), so the dry run
        // checks the host that client sends to, not ccxt's.
        if cred.exchange_id == "okx" {
            return Ok(self.okx.core_for(cred).endpoint());
        }
        if cred.exchange_id == "hyperliquid" {
            return Ok(self.hl.core().endpoint());
        }
        if !is_ccxt_venue(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.venues.endpoint(cred)
    }

    pub async fn venue_last_price(&self, cred: &ExchangeCredential, symbol: &str) -> Result<f64, E> {
        if cred.exchange_id == "okx" {
            return self.okx.core_for(cred).last_price(symbol).await;
        }
        if cred.exchange_id == "hyperliquid" && has_order_path(&cred.exchange_id) {
            return self.hl.core().last_price(symbol).await;
        }
        if !is_ccxt_venue(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.venues.last_price(cred, symbol).await
    }

    pub async fn venue_position_detail(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Option<PositionDetail>, E> {
        if cred.exchange_id == "okx" {
            return self.okx.core_for(cred).position_detail(cred, symbol).await;
        }
        if cred.exchange_id == "hyperliquid" && has_order_path(&cred.exchange_id) {
            return self.hl.core().position_detail(cred, symbol).await;
        }
        if !is_ccxt_venue(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.venues.position_detail(cred, symbol).await
    }

    pub async fn venue_stop_detail(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<Option<StopDetail>, E> {
        if cred.exchange_id == "okx" {
            return self.okx.core_for(cred).stop_detail(cred, symbol, id).await;
        }
        if cred.exchange_id == "hyperliquid" && has_order_path(&cred.exchange_id) {
            return self.hl.core().stop_detail(cred, symbol, id).await;
        }
        if !is_ccxt_venue(&cred.exchange_id) {
            return Err(unsupported());
        }
        self.venues.stop_detail(cred, symbol, id).await
    }

    pub async fn user_trades(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64) -> Result<Vec<UserTrade>, E> {
        route!(cred,
            binance => self.bn_user_trades(&cred.api_key, cred.binance_signer(), symbol, start_ms, crate::exchange::providers::binance_http::now_ms()).await,
            okx => self.okx.core_for(cred).user_trades(cred, symbol, start_ms).await, hl => self.hl.core().user_trades(cred, symbol, start_ms).await,
            ccxt => self.venues.user_trades(cred, symbol, start_ms).await)
    }

    /// The account's trades of `symbol` in [start, end] (Binance only).
    pub async fn user_trades_between(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64, end_ms: u64) -> Result<Vec<UserTrade>, E> {
        if cred.exchange_id != "binance" {
            return Err(unsupported());
        }
        self.bn_user_trades(&cred.api_key, cred.binance_signer(), symbol, start_ms, end_ms).await
    }

    /// The maintenance margin rate Binance uses for a position of `notional`
    /// USDT; None on a venue whose rate the app does not read.
    pub async fn maint_rate(&self, cred: &ExchangeCredential, symbol: &str, notional: f64) -> Result<Option<f64>, E> {
        if cred.exchange_id != "binance" {
            return Ok(None);
        }
        self.bn_maint_rate(&cred.api_key, cred.binance_signer(), symbol, notional).await.map(Some)
    }

    /// Funding `symbol` received (+) or paid (-) in [start, end], USDT
    /// (Binance only).
    pub async fn funding_between(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64, end_ms: u64) -> Result<f64, E> {
        if cred.exchange_id != "binance" {
            return Err(unsupported());
        }
        self.bn_funding(&cred.api_key, cred.binance_signer(), symbol, start_ms, end_ms).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::providers::binance_requests::entry_client_id;

    #[test]
    fn real_money_switches_on_only_where_a_dry_run_passed() {
        assert!(live_venue_allowed_in("binance", false));
        for venue in order_venues().filter(|v| *v != "binance") {
            assert!(has_order_path_in(venue, true), "{venue} keeps its order path: closing stays possible");
            assert!(!live_venue_allowed_in(venue, false), "{venue}: no dry run passed");
            assert_eq!(live_venue_check_in(venue, false), Err(format!("liveVenueNotDryRun|{venue}")));
        }
        assert_eq!(live_venue_check_in("binance", false), Ok(()));
    }

    #[test]
    fn the_sandbox_dry_run_may_switch_any_order_venue_on() {
        for venue in order_venues() {
            assert!(live_venue_allowed_in(venue, true), "{venue}");
        }
        // No order path at all stays refused, sandbox or not (MEXC and the
        // spot-only regional exchanges are price data only).
        for venue in ["mexc", "coindcx", "bitso", "bitmart", "kucoinfutures", "htx", "phemex", "coinex", "krakenfutures", "bitfinex", ""] {
            assert!(!live_venue_allowed_in(venue, true), "{venue}");
            assert!(!live_venue_allowed_in(venue, false), "{venue}");
        }
    }

    #[test]
    fn every_order_venue_is_listed_once_and_okx_is_native() {
        let all: Vec<&str> = order_venues().collect();
        let mut uniq = all.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), all.len(), "{all:?}");
        assert!(!is_ccxt_venue("okx"), "OKX orders go to the native client only");
        assert!(is_dry_run_venue("okx") && is_dry_run_venue("bybit"));
        assert!(!is_dry_run_venue("binance") && is_dry_run_venue("hyperliquid"));
        // Hyperliquid's order path is the test network's alone (0.4.1).
        assert!(has_order_path_in("hyperliquid", true) && !has_order_path_in("hyperliquid", false));
        assert!(!live_venue_allowed_in("hyperliquid", false));
        assert!(!is_ccxt_venue("hyperliquid"));
        // WOO X is out of the 0.4.1 live target: test network only.
        assert!(has_order_path_in("woo", true) && !has_order_path_in("woo", false));
        assert!(!live_venue_allowed_in("woo", false));
        let mut caps: Vec<&str> = super::super::venue::caps::VENUES.iter().map(|v| v.id).collect();
        caps.sort_unstable();
        assert_eq!(uniq, caps, "the router serves exactly the caps rows");
    }

    #[test]
    fn the_dry_run_list_is_binance_alone_today() {
        // Lifting the gate for a venue is a release decision after its dry
        // run: this test fails on purpose when the list changes.
        assert_eq!(DRY_RUN_PASSED, ["binance"]);
    }

    #[test]
    fn breakeven_moves_follow_the_real_money_gate() {
        for sandbox in [false, true] {
            assert_eq!(breakeven_move_in("binance", sandbox), Some(BreakevenMove::StopBeside));
            for venue in ["mexc", "coindcx", ""] {
                assert_eq!(breakeven_move_in(venue, sandbox), None, "{venue}");
            }
        }
        for venue in order_venues().filter(|v| *v != "binance") {
            // No dry run passed: the breakeven stays in the app.
            assert_eq!(breakeven_move_in(venue, false), None, "{venue}");
            // The sandbox dry run moves the stop on the test network.
            assert_eq!(breakeven_move_in(venue, true), Some(BreakevenMove::MoveInPlace), "{venue}");
        }
    }

    #[test]
    fn venue_client_ids_are_what_the_venue_stores() {
        let entry = entry_client_id("5ded7193-2335-436c-ba17-9bd2b5f8e87e");
        assert_eq!(entry.len(), 34);
        assert_eq!(venue_order_client_id("binance", &entry), entry, "Binance keeps the full id");
        for venue in ["bybit", "okx", "bitget", "bingx", "deribit"] {
            let stored = venue_order_client_id(venue, &entry);
            assert_eq!(stored, "ae5ded71932335436cba179bd2b5f8e8", "{venue}: cut to 32");
        }
        assert_eq!(venue_order_client_id("gate", &entry), "t-ae5ded71932335436cba179bd2b5");
        // Hyperliquid stores a cloid (0x + 32 hex).
        let hl = venue_order_client_id("hyperliquid", &entry);
        assert!(hl.len() == 34 && hl.starts_with("0x"), "{hl}");
        for venue in order_venues() {
            // ccxt maps the id again on a lookup: the mapping must be stable.
            let stored = venue_order_client_id(venue, &entry);
            assert_eq!(venue_order_client_id(venue, &stored), stored, "{venue}");
        }
    }
}
