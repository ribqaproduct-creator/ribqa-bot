//! The dry run against per-venue fakes of the order layer.
//!
//! Each fake answers at the `ExchangeManager` boundary the way the app's
//! ccxt layer would on that venue: contract size and lot in the venue's
//! own unit, whether the stop closes the position or is a reduce-only stop
//! re-synced to the size, Bybit's one stop slot, OKX's one full-close algo,
//! and the error a cancel of a gone order produces, classified through
//! ccxt's own exceptions table (`venue::ccxt::venue_error`; OKX: its native
//! client's `okx::http::code_error`; Hyperliquid: its native client's
//! `hyperliquid::http::err_of`, which reads texts, not codes). What is not in
//! the crate or confirmed by a live run is from each venue's API docs
//! (December 2026) and is named in `Profile::inferred`. ccxt's own request
//! and response mapping is NOT exercised here: only a testnet run does that,
//! which is what the runner is for.

use std::cell::RefCell;
use std::collections::HashMap;

use super::report::redact_text;
use super::*;
use crate::exchange::model::FuturesPosition;
use crate::exchange::venue::ccxt::contracts_for;

/// What the order layer hands the engine for venue `id`'s error `code`:
/// OKX through its native client, the others through ccxt's table.
fn venue_error(id: &str, code: &str, msg: &str) -> XErr {
    if id == "okx" {
        crate::exchange::venue::okx::http::code_error(code.parse().unwrap_or(0), msg)
    } else if id == "hyperliquid" {
        // Hyperliquid answers with text only: the profile's "code" is it.
        let _ = msg;
        crate::exchange::venue::hyperliquid::http::err_of(code)
    } else {
        crate::exchange::venue::ccxt::venue_error(id, code, msg)
    }
}

#[derive(Clone, Copy, Debug)]
struct Profile {
    id: &'static str,
    /// Base coin per contract.
    cs: f64,
    /// Order step and minimum, in contracts.
    lot: f64,
    min_contracts: f64,
    min_notional: f64,
    /// The stop closes whatever is open (caps `ClosesPosition`).
    closes: bool,
    /// Bybit: one stop slot per position; a new stop overwrites it.
    slot: bool,
    /// OKX: a second whole-position (closeFraction=1) algo is refused.
    one_full_close: bool,
    /// The venue drops the position's stops when the position closes.
    flat_clears: bool,
    /// The venue echoes our client id on stop orders.
    echo_cid: bool,
    isolated: bool,
    /// The venue's answer to a cancel of an order that is gone.
    gone_code: &'static str,
    /// Behaviour taken from docs, not observed on the venue.
    inferred: &'static str,
}

const PROFILES: [Profile; 8] = [
    Profile {
        id: "bybit",
        cs: 1.0,
        lot: 0.001,
        min_contracts: 0.001,
        min_notional: 5.0,
        closes: true,
        slot: true,
        one_full_close: false,
        flat_clears: true,
        echo_cid: true,
        isolated: true,
        gone_code: "110001",
        inferred: "slot overwrite (docs: trading-stop Full modifies the existing TP/SL); slot cleared when the position closes",
    },
    Profile {
        id: "okx",
        cs: 0.01,
        lot: 0.01,
        min_contracts: 0.01,
        min_notional: 0.0,
        closes: true,
        slot: false,
        one_full_close: true,
        flat_clears: false,
        echo_cid: true,
        isolated: true,
        // The native client reads OKX codes itself (`okx::http::code_error`):
        // 51603 "Order does not exist".
        gone_code: "51603",
        inferred: "one closeFraction=1 algo per position (docs quote); whether OKX cancels it at flat is unknown (fake keeps it)",
    },
    Profile {
        id: "bitget",
        cs: 1.0,
        lot: 0.0001,
        min_contracts: 0.0001,
        min_notional: 5.0,
        closes: true,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: true,
        isolated: true,
        gone_code: "43001",
        inferred: "pos_loss moved in place by modify-tpsl-order (docs: orderId + triggerPrice, size \"\"); pos_loss kept at flat (unknown)",
    },
    Profile {
        id: "gate",
        cs: 0.0001,
        lot: 1.0,
        min_contracts: 1.0,
        min_notional: 0.0,
        closes: false,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: false,
        isolated: true,
        gone_code: "ORDER_NOT_FOUND",
        inferred: "price orders echo no client id (crate comment); quanto_multiplier 0.0001 BTC (public contract read)",
    },
    Profile {
        id: "bingx",
        cs: 1.0,
        lot: 0.0001,
        min_contracts: 0.0001,
        min_notional: 2.0,
        closes: true,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: true,
        isolated: true,
        gone_code: "100404",
        inferred: "several closePosition stops allowed (docs silent); 100404 is unmapped in ccxt (ExchangeError)",
    },
    Profile {
        id: "woo",
        cs: 1.0,
        lot: 0.00001,
        min_contracts: 0.00001,
        min_notional: 0.0,
        closes: false,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: true,
        isolated: true,
        gone_code: "317152",
        inferred: "STOP algo with triggerPrice fires on the long's side below the price (docs do not say which side)",
    },
    Profile {
        id: "deribit",
        cs: 1.0,
        lot: 0.0001,
        min_contracts: 0.0001,
        min_notional: 0.0,
        closes: false,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: true,
        isolated: false,
        gone_code: "11044",
        inferred: "no isolated margin API (docs index); 11044 not_open_order maps to InvalidOrder in ccxt",
    },
    Profile {
        id: "hyperliquid",
        cs: 1.0,
        lot: 0.00001,
        min_contracts: 0.00001,
        min_notional: 10.0,
        closes: true,
        slot: false,
        one_full_close: false,
        flat_clears: false,
        echo_cid: true,
        isolated: true,
        // The cancel answer of the docs (ccxt: OrderNotFound).
        gone_code: crate::exchange::venue::hyperliquid::http::GONE_MSG,
        inferred: "positionTpsl stop of size 0 closes the whole position (ccxt source, not the docs); modify keeps the cloid; whether the stop is cancelled at flat is unknown (fake keeps it); $10 minimum from a docs error example",
    },
];

fn profile(id: &str) -> Profile {
    *PROFILES.iter().find(|p| p.id == id).expect("profile")
}

const PRICE: f64 = 100_000.0;
const TICK: f64 = 0.1;

#[derive(Clone, Debug)]
struct FStop {
    app_id: i64,
    venue_id: String,
    trigger: f64,
    /// Size in contracts; None on a whole-position stop.
    contracts: Option<f64>,
}

#[derive(Default)]
struct State {
    pos: f64,
    stops: Vec<FStop>,
    next_app: i64,
    next_venue: u64,
    entries_from_flat: u32,
    /// Bybit: the id this process last wrote the slot with (the venue
    /// layer's memory, `ccxt::CcxtVenues::bybit_slots`); lost on a restart.
    slot_mem: Option<i64>,
    ops: HashMap<&'static str, u32>,
    log: Vec<String>,
}

#[derive(Default, Clone, Copy)]
struct Faults {
    /// Stops of this cycle on are answered OK but never rest (0.3.25 class).
    drop_stops_from_cycle: Option<u32>,
    /// The position comes back in contracts as if they were coin (ccxt
    /// without the market's contractSize).
    position_cs_wrong: bool,
    /// The nth call of an operation is refused.
    fail: Option<(&'static str, u32)>,
    /// Every cancel is answered with the venue's "unknown order" code (the
    /// order went away under the cancel, as a fired or swept one does).
    gone_race: bool,
    /// Bybit before 0.4.1: a cancel of ANY id writes 0 into the slot.
    slot_cancel_clears: bool,
    /// The mirror before 0.4.1 on Bybit and OKX: place beside, then cancel
    /// (OKX refuses the second whole-position algo: cancel first, a gap).
    legacy_move: bool,
    /// The mirror before 0.4.1 on Bybit after a restart: a superseded id
    /// is cancelled like any other.
    cancel_superseded: bool,
    /// The venue refuses every in-place move.
    move_refused: bool,
    /// The client resolves to production.
    production: bool,
}

struct Fake {
    p: Profile,
    f: Faults,
    s: RefCell<State>,
}

impl Fake {
    fn new(id: &str, f: Faults) -> Self {
        Self { p: profile(id), f, s: RefCell::new(State { next_app: 17_000_000_000_000, next_venue: 900, ..State::default() }) }
    }

    fn op(&self, name: &'static str) -> Result<(), XErr> {
        let mut s = self.s.borrow_mut();
        let n = {
            let c = s.ops.entry(name).or_insert(0);
            *c += 1;
            *c
        };
        s.log.push(name.to_string());
        match self.f.fail {
            Some((op, nth)) if op == name && nth == n => Err(XErr::Rejected { code: 0, msg: format!("{}: injected refusal of {name} #{n}", self.p.id) }),
            _ => Ok(()),
        }
    }

    fn venue_id(&self) -> String {
        let mut s = self.s.borrow_mut();
        s.next_venue += 1;
        format!("{}-{}", self.p.id, s.next_venue)
    }

    /// The app's re-sync of reduce-only full-size stops after an order
    /// (`g_resync`): a replacement at the new size, cancelled at flat.
    fn after_order(&self) {
        let pos = self.s.borrow().pos;
        if pos == 0.0 && (self.p.flat_clears || !self.p.closes) {
            self.s.borrow_mut().stops.clear();
            return;
        }
        if !self.p.closes {
            let n = self.s.borrow().stops.len();
            for i in 0..n {
                let vid = self.venue_id();
                let mut s = self.s.borrow_mut();
                s.stops[i].contracts = Some(pos.abs() / self.p.cs);
                s.stops[i].venue_id = vid;
            }
        }
    }

    fn fill(&self, long: bool, qty: f64, reduce: bool) -> Result<OrderFill, XErr> {
        let contracts = contracts_for(qty, self.p.cs, self.p.lot);
        if contracts + 1e-12 < self.p.min_contracts {
            return Err(XErr::Rejected { code: 0, msg: format!("{}: below the minimum", self.p.id) });
        }
        let mut base = contracts * self.p.cs;
        {
            let mut s = self.s.borrow_mut();
            if reduce {
                base = base.min(s.pos.abs());
            }
            let was_flat = s.pos == 0.0;
            s.pos += if long { base } else { -base };
            s.pos = (s.pos * 1e9).round() / 1e9;
            if was_flat && !reduce {
                s.entries_from_flat += 1;
            }
        }
        self.after_order();
        let id = self.s.borrow().next_venue as i64;
        Ok(OrderFill { order_id: id, avg_price: PRICE, executed_qty: base })
    }

    fn gone(&self) -> XErr {
        venue_error(self.p.id, self.p.gone_code, "order not found")
    }

    fn flat_and_clean(&self) -> bool {
        let s = self.s.borrow();
        s.pos == 0.0 && s.stops.is_empty()
    }
}

impl DryRunVenue for Fake {
    fn venue(&self) -> &str {
        self.p.id
    }
    fn endpoint(&self) -> Result<ResolvedEndpoint, XErr> {
        let host = match (self.p.id, self.f.production) {
            (_, true) => format!("api.{}.com", self.p.id),
            ("bybit", _) => "api-testnet.bybit.com".into(),
            // The native client's host (`ExchangeManager::venue_endpoint`).
            ("okx", _) => "openapi.okx.com".into(),
            ("bitget", _) => "api.bitget.com".into(),
            ("gate", _) => "api-testnet.gateapi.io".into(),
            ("bingx", _) => "open-api-vst.bingx.com".into(),
            ("woo", _) => "api.staging.woox.io".into(),
            // The native client's host (`HlCore::endpoint`).
            ("hyperliquid", _) => "api.hyperliquid-testnet.xyz".into(),
            _ => "test.deribit.com".into(),
        };
        let test = !self.f.production;
        Ok(ResolvedEndpoint {
            hosts: vec![host],
            simulated_header: test && self.p.id == "okx",
            sandbox_option: test && self.p.id == "bitget",
            sandbox_flag: test,
        })
    }
    async fn futures_account(&self) -> Result<FuturesAccount, XErr> {
        self.op("futures_account")?;
        let pos = self.s.borrow().pos;
        let amt = if self.f.position_cs_wrong { pos / self.p.cs } else { pos };
        let positions = if pos == 0.0 {
            vec![]
        } else {
            vec![FuturesPosition { symbol: SYMBOL.into(), position_amt: amt, entry_price: PRICE, unrealized_pnl: 0.0 }]
        };
        Ok(FuturesAccount { total_wallet_balance: 10_000.0, available_balance: 10_000.0, total_unrealized_pnl: 0.0, positions })
    }
    async fn hedge_mode(&self, _: &str) -> Result<bool, XErr> {
        self.op("hedge_mode")?;
        Ok(false)
    }
    async fn set_isolated(&self, _: &str) -> Result<(), XErr> {
        self.op("set_isolated")?;
        if self.p.isolated {
            Ok(())
        } else {
            Err(XErr::Rejected { code: 0, msg: format!("{}: no per-position isolated margin", self.p.id) })
        }
    }
    async fn set_leverage(&self, _: &str, _: u8) -> Result<(), XErr> {
        self.op("set_leverage")
    }
    async fn symbol_rules(&self, _: &str) -> Result<SymbolRules, XErr> {
        self.op("symbol_rules")?;
        Ok(SymbolRules {
            lot: LotStep { step: self.p.lot * self.p.cs, min_qty: self.p.min_contracts * self.p.cs },
            tick: TICK,
            market_max_qty: None,
            min_notional: self.p.min_notional,
            trading: true,
        })
    }
    async fn last_price(&self, _: &str) -> Result<f64, XErr> {
        self.op("last_price")?;
        Ok(PRICE)
    }
    async fn open_order_count(&self, _: &str) -> Result<usize, XErr> {
        self.op("open_order_count")?;
        Ok(self.s.borrow().stops.len())
    }
    async fn open_market(&self, _: &str, long: bool, qty: f64, _: &str) -> Result<OrderFill, XErr> {
        self.op("open_market")?;
        self.fill(long, qty, false)
    }
    async fn reduce_market(&self, _: &str, long: bool, qty: f64) -> Result<OrderFill, XErr> {
        self.op("reduce_market")?;
        self.fill(!long, qty, true)
    }
    async fn reduce_market_all(&self, _: &str, long: bool, qty: f64) -> Result<OrderFill, XErr> {
        self.op("reduce_market_all")?;
        self.fill(!long, qty, true)
    }
    async fn place_stop_read(&self, _: &str, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        self.op("place_stop")?;
        let pos = self.s.borrow().pos;
        if pos == 0.0 || (pos > 0.0) != long {
            return Err(XErr::Rejected { code: 0, msg: "no open position on that side to protect".into() });
        }
        let id = {
            let mut s = self.s.borrow_mut();
            s.next_app += 10;
            s.next_app
        };
        let cycle = self.s.borrow().entries_from_flat;
        if self.f.drop_stops_from_cycle.is_some_and(|c| cycle >= c) {
            // Answered as placed; nothing rests.
            return Ok((id, None));
        }
        if self.p.one_full_close && !self.s.borrow().stops.is_empty() {
            return Err(XErr::Rejected { code: 0, msg: "okx: one TP/SL closing the whole position per position (docs)".into() });
        }
        let vid = if self.p.slot { "position slot".to_string() } else { self.venue_id() };
        let contracts = (!self.p.closes).then(|| pos.abs() / self.p.cs);
        let mut s = self.s.borrow_mut();
        if self.p.slot {
            s.stops.clear();
            s.slot_mem = Some(id);
        }
        s.stops.push(FStop { app_id: id, venue_id: vid, trigger, contracts });
        Ok((id, None))
    }
    async fn cancel_algo(&self, _: &str, id: i64) -> Result<(), XErr> {
        self.op("cancel_algo")?;
        if self.p.slot {
            if self.f.slot_cancel_clears {
                self.s.borrow_mut().stops.clear();
                return Ok(());
            }
            // ccxt::bybit_superseded: only what this process remembers.
            let mem = self.s.borrow().slot_mem;
            if mem.is_some_and(|m| m != id) {
                return Ok(());
            }
            let held = self.s.borrow().stops.first().map(|s| s.app_id);
            return match held {
                Some(_) => {
                    let mut s = self.s.borrow_mut();
                    s.stops.clear();
                    s.slot_mem = None;
                    Ok(())
                }
                // A cancel of an empty slot on a flat position.
                None => Err(venue_error("bybit", "10001", "can not set tp/sl/ts for zero position")),
            };
        }
        let found = self.s.borrow().stops.iter().position(|s| s.app_id == id);
        if let Some(i) = found {
            self.s.borrow_mut().stops.remove(i);
        }
        if self.f.gone_race {
            return Err(self.gone());
        }
        Ok(())
    }
    async fn algo_read(&self, _: &str, id: i64) -> Result<(String, Option<f64>), XErr> {
        self.op("algo_read")?;
        let s = self.s.borrow();
        let here = s.stops.iter().any(|x| x.app_id == id) || (!self.p.echo_cid && !s.stops.is_empty());
        Ok((if here { "NEW" } else { "CANCELED" }.into(), None))
    }
    async fn cancel_symbol_orders(&self, _: &str) -> Result<(), XErr> {
        self.op("cancel_symbol_orders")?;
        self.s.borrow_mut().stops.clear();
        Ok(())
    }
    async fn position_detail(&self, _: &str) -> Result<Option<PositionDetail>, XErr> {
        self.op("position_detail")?;
        let pos = self.s.borrow().pos;
        if pos == 0.0 {
            return Ok(None);
        }
        let contracts = pos.abs() / self.p.cs;
        let cs = if self.f.position_cs_wrong { 1.0 } else { self.p.cs };
        Ok(Some(PositionDetail { contracts, contract_size: cs, market_contract_size: self.p.cs, base: contracts * cs, entry: PRICE }))
    }
    async fn stop_detail(&self, _: &str, id: i64) -> Result<Option<StopDetail>, XErr> {
        self.op("stop_detail")?;
        let s = self.s.borrow();
        let hit = s.stops.iter().find(|x| x.app_id == id).or_else(|| if self.p.echo_cid { None } else { s.stops.first() });
        Ok(hit.map(|x| StopDetail {
            venue_order_id: x.venue_id.clone(),
            trigger: x.trigger,
            amount_base: x.contracts.map(|c| c * self.p.cs),
            closes_position: self.p.closes,
            reduce_only: true,
        }))
    }
    async fn move_stop(&self, _: &str, id: i64, trigger: f64) -> Result<i64, XErr> {
        self.op("move_stop")?;
        if self.f.move_refused {
            return Err(XErr::Rejected { code: 0, msg: format!("{}: move refused", self.p.id) });
        }
        if self.p.slot {
            // One trading-stop call: the slot takes the level under a new id.
            let pos = self.s.borrow().pos;
            if pos == 0.0 {
                return Err(venue_error("bybit", "10001", "can not set tp/sl/ts for zero position"));
            }
            let new = {
                let mut s = self.s.borrow_mut();
                s.next_app += 10;
                s.next_app
            };
            let mut s = self.s.borrow_mut();
            s.stops.clear();
            s.stops.push(FStop { app_id: new, venue_id: "position slot".into(), trigger, contracts: None });
            s.slot_mem = Some(new);
            return Ok(new);
        }
        if self.p.one_full_close || self.p.id == "bitget" || self.p.id == "hyperliquid" {
            // OKX amend-algos / Bitget modify-tpsl-order / Hyperliquid
            // modify on the same order: same id, new trigger.
            let mut s = self.s.borrow_mut();
            return match s.stops.iter_mut().find(|x| x.app_id == id) {
                Some(x) => {
                    x.trigger = trigger;
                    Ok(id)
                }
                None => Err(self.gone()),
            };
        }
        Err(XErr::Rejected { code: 0, msg: format!("{}: moves by place-then-cancel", self.p.id) })
    }
    fn forget_session(&self) {
        self.s.borrow_mut().slot_mem = None;
    }
    fn stop_move(&self) -> StopMove {
        if self.f.legacy_move {
            StopMove::PlaceThenCancel
        } else {
            venue_stop_move(self.p.id)
        }
    }
    fn one_stop_slot(&self) -> bool {
        self.p.slot && !self.f.cancel_superseded
    }
    async fn pause(&self, _: u64) {}
}

fn block<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

fn dry_run(id: &str, f: Faults) -> (DryRunReport, Fake) {
    let fake = Fake::new(id, f);
    let r = block(run(&fake, "test")).expect("runs");
    (r, fake)
}

const ORDER_VENUES: [&str; 7] = ["bybit", "okx", "bitget", "gate", "bingx", "woo", "hyperliquid"];

#[test]
fn every_profile_is_an_order_venue_and_states_what_is_inferred() {
    for p in PROFILES {
        let caps = crate::exchange::venue::caps::caps(p.id).expect("order venue");
        let closes = caps.stop == crate::exchange::venue::caps::StopKind::ClosesPosition;
        assert_eq!(p.closes, closes, "{}: fake stop kind follows caps", p.id);
        assert_eq!(p.isolated, caps.isolated != crate::exchange::venue::caps::Isolated::NotOffered, "{}", p.id);
        assert!(!p.inferred.is_empty());
    }
}

#[test]
fn the_happy_path_passes_all_nine_steps_on_every_venue_with_isolated_margin() {
    for id in ORDER_VENUES {
        let (r, fake) = dry_run(id, Faults::default());
        let failed = r.failed_step().map(|s| (s.n, s.checks.clone(), s.error.clone()));
        assert!(r.passed, "{id}: {failed:?}");
        assert_eq!(r.steps.len(), STEPS, "{id}");
        assert!(r.cleanup.is_none(), "{id}: nothing to clean up");
        assert!(fake.flat_and_clean(), "{id}: no position, no order left");
        assert!(r.qty > 0.0 && r.qty * PRICE <= MAX_LEG_USDT, "{id}: {}", r.qty);
        // Every step names what it sent and read.
        for s in &r.steps[1..] {
            assert!(!s.order_ids.is_empty(), "{id} step {}: order ids", s.n);
            assert!(s.finished_ms >= s.started_ms);
        }
        assert!(r.summary().contains("PASSED"), "{id}");
    }
}

#[test]
fn deribit_stops_at_step_one_because_it_has_no_isolated_margin() {
    let (r, fake) = dry_run("deribit", Faults::default());
    assert!(!r.passed);
    let s = r.failed_step().unwrap();
    assert_eq!((s.n, s.id.as_str()), (1, "account"));
    assert!(s.error.as_deref().unwrap_or("").contains("isolated"), "{:?}", s.error);
    assert!(r.cleanup.is_none(), "nothing was sent");
    assert!(!fake.s.borrow().log.iter().any(|o| o == "open_market"), "no order before the failure");
}

/// The 0.3.25 class: cycle 2 opens and its stop never rests. Step 9 fails
/// and the run closes what it opened.
#[test]
fn a_stop_missing_after_cycle_one_fails_step_eight() {
    for id in ORDER_VENUES {
        let (r, fake) = dry_run(id, Faults { drop_stops_from_cycle: Some(2), ..Faults::default() });
        let s = r.failed_step().expect("fails");
        assert_eq!(s.n, 9, "{id}: {:?}", s.checks);
        assert!(r.steps[..8].iter().all(|s| s.passed), "{id}: cycle 1 passed");
        let c = r.cleanup.as_ref().expect("cleanup ran");
        assert!(c.passed, "{id}: {:?}", c.checks);
        assert!(fake.flat_and_clean(), "{id}");
    }
}

#[test]
fn a_contract_size_mismatch_fails_step_two() {
    // Only venues that trade contracts other than one coin can get it wrong.
    for id in ["okx", "gate"] {
        let (r, fake) = dry_run(id, Faults { position_cs_wrong: true, ..Faults::default() });
        let s = r.failed_step().expect("fails");
        assert_eq!(s.n, 2, "{id}: {:?}", s.checks);
        assert!(s.checks.iter().any(|c| !c.passed && c.name.contains("position")), "{id}: {:?}", s.checks);
        assert!(r.cleanup.as_ref().is_some_and(|c| c.passed), "{id}");
        assert!(fake.flat_and_clean(), "{id}");
    }
}

/// Every cancel answered with the venue's own "unknown order" code: the
/// engine reads the stop back instead of trusting the answer, so the run
/// still passes. The codes the crate maps to OrderNotFound become -2013
/// (gone at once); the others take the read-back path.
#[test]
fn a_cancel_answered_with_the_venues_unknown_order_code_still_passes() {
    let mut kinds = Vec::new();
    for id in ORDER_VENUES {
        let (r, fake) = dry_run(id, Faults { gone_race: true, ..Faults::default() });
        assert!(r.passed, "{id}: {:?}", r.failed_step().map(|s| (s.n, &s.checks)));
        assert!(fake.flat_and_clean(), "{id}");
        let p = profile(id);
        kinds.push((id, venue_error(id, p.gone_code, "x")));
    }
    let gone_at_once: Vec<&str> = kinds.iter().filter(|(_, e)| matches!(e, XErr::Rejected { code: -2013, .. })).map(|k| k.0).collect();
    assert_eq!(gone_at_once, ["bybit", "okx", "bitget", "gate", "woo", "hyperliquid"], "{kinds:?}");
    // BingX 100404 and Deribit 11044 are not OrderNotFound in ccxt 4.5.85.
    assert!(matches!(venue_error("bingx", "100404", "x"), XErr::Rejected { code: 0, .. }));
    assert!(matches!(venue_error("deribit", "11044", "x"), XErr::Rejected { code: 0, .. }));
}

#[test]
fn a_mid_run_failure_closes_what_the_run_opened() {
    for id in ORDER_VENUES {
        // The add (second market order) is refused.
        let (r, fake) = dry_run(id, Faults { fail: Some(("open_market", 2)), ..Faults::default() });
        let s = r.failed_step().expect("fails");
        assert_eq!(s.n, 6, "{id}");
        assert!(s.error.as_deref().unwrap_or("").contains("injected"), "{id}: the venue's text is kept");
        let c = r.cleanup.as_ref().expect("cleanup");
        assert!(c.passed, "{id}: {:?}", c.checks);
        assert!(fake.flat_and_clean(), "{id}");
        let log = fake.s.borrow().log.clone();
        assert!(log.iter().any(|o| o == "reduce_market_all") && log.iter().any(|o| o == "cancel_symbol_orders"), "{id}: {log:?}");
    }
    // A failure before any order sends no cleanup orders.
    let (r, fake) = dry_run("okx", Faults { fail: Some(("set_leverage", 1)), ..Faults::default() });
    assert_eq!(r.failed_step().unwrap().n, 1);
    assert!(r.cleanup.is_none());
    assert!(!fake.s.borrow().log.iter().any(|o| o.starts_with("reduce") || o == "cancel_symbol_orders"));
}

/// Bybit before 0.4.1: the move placed beside and cancelled the old id,
/// and the cancel wrote 0 into the one stop slot and deleted the new stop.
/// The run catches it at step 4. The in-place move sends no cancel at all.
#[test]
fn the_old_bybit_slot_cancel_fails_the_stop_move() {
    let (r, _) = dry_run("bybit", Faults { slot_cancel_clears: true, legacy_move: true, ..Faults::default() });
    let s = r.failed_step().expect("fails");
    assert_eq!(s.n, 4, "{:?}", s.checks);
    assert!(s.checks.iter().any(|c| !c.passed && c.name == "no moment without a stop"), "{:?}", s.checks);
    let (r, fake) = dry_run("bybit", Faults { slot_cancel_clears: true, ..Faults::default() });
    assert!(r.steps[..7].iter().all(|s| s.passed), "{:?}", r.failed_step().map(|s| (s.n, &s.checks)));
    let log = fake.s.borrow().log.clone();
    let first_close = log.iter().position(|o| o == "reduce_market_all").unwrap();
    assert!(!log[..first_close].iter().any(|o| o == "cancel_algo"), "no cancel while the position is open: {log:?}");
}

/// Bybit after an app restart: the mirror's saved state still lists the
/// stop the first move replaced, and the venue layer no longer knows which
/// id wrote the slot. The mirror before 0.4.1 cancelled that id and the
/// cancel cleared the slot: step 5 catches it. Now the id is dropped and
/// the move is one trading-stop call.
#[test]
fn bybit_restart_then_move_leaves_exactly_one_stop() {
    let (r, fake) = dry_run("bybit", Faults::default());
    assert!(r.passed, "{:?}", r.failed_step().map(|s| (s.n, &s.checks)));
    let s5 = &r.steps[4];
    assert_eq!((s5.n, s5.id.as_str()), (5, "restartMove"));
    assert!(s5.checks.iter().any(|c| c.name == "restart" && c.detail.contains("replaced Some(")), "{:?}", s5.checks);
    assert!(s5.checks.iter().any(|c| c.name == "no moment without a stop" && c.passed));
    let log = fake.s.borrow().log.clone();
    assert_eq!(log.iter().filter(|o| *o == "place_stop").count(), 2, "the first stop of each cycle only: {log:?}");
    assert_eq!(log.iter().filter(|o| *o == "move_stop").count(), 2, "{log:?}");

    let (r, _) = dry_run("bybit", Faults { cancel_superseded: true, ..Faults::default() });
    let s = r.failed_step().expect("fails");
    assert_eq!(s.n, 5, "{:?}", s.checks);
    assert!(s.checks.iter().any(|c| !c.passed && (c.name == "no moment without a stop" || c.name.contains("first pass"))), "{:?}", s.checks);
    assert!(r.cleanup.as_ref().is_some_and(|c| c.passed));
}

/// OKX: one whole-position algo per position. The move is one amend-algos
/// call on that algo (same id): no read during either move finds the
/// position without a stop. The mirror before 0.4.1 placed beside, was
/// refused, cancelled first and left a gap: step 4 catches it.
#[test]
fn okx_moves_the_stop_with_no_moment_without_one() {
    let (r, fake) = dry_run("okx", Faults::default());
    assert!(r.passed, "{:?}", r.failed_step().map(|s| (s.n, &s.checks)));
    for n in [4, 5] {
        let s = &r.steps[n - 1];
        assert!(s.checks.iter().any(|c| c.name == "no moment without a stop" && c.passed), "step {n}: {:?}", s.checks);
        assert!(s.read_back.iter().any(|(k, v)| k == "stop move" && v == "InPlace"));
    }
    let log = fake.s.borrow().log.clone();
    assert_eq!(log.iter().filter(|o| *o == "move_stop").count(), 2, "{log:?}");

    let (r, _) = dry_run("okx", Faults { legacy_move: true, ..Faults::default() });
    let s = r.failed_step().expect("fails");
    assert_eq!(s.n, 4, "{:?}", s.checks);
    let gap = s.checks.iter().find(|c| c.name == "no moment without a stop").expect("checked");
    assert!(!gap.passed && gap.detail.contains("no stop after cancel"), "{gap:?}");
    assert!(r.cleanup.as_ref().is_some_and(|c| c.passed));

    // A refused amend leaves the old stop where it was: step 4 fails on
    // the level, never on a missing stop.
    let (r, fake) = dry_run("okx", Faults { move_refused: true, ..Faults::default() });
    let s = r.failed_step().expect("fails");
    assert_eq!(s.n, 4, "{:?}", s.checks);
    assert!(s.checks.iter().any(|c| c.name == "no moment without a stop" && c.passed), "{:?}", s.checks);
    assert!(s.checks.iter().any(|c| c.name == "stop trigger" && !c.passed), "{:?}", s.checks);
    assert!(fake.flat_and_clean());
}

#[test]
fn a_client_on_production_is_refused_before_anything_is_sent() {
    for id in ORDER_VENUES {
        let fake = Fake::new(id, Faults { production: true, ..Faults::default() });
        let e = block(run(&fake, "test")).unwrap_err();
        assert!(e.starts_with("dryRunNotTestnet|"), "{id}: {e}");
        assert!(fake.s.borrow().log.is_empty(), "{id}: nothing sent");
    }
}

#[test]
fn the_saved_report_never_holds_key_material() {
    let key = "AKEY1234567890";
    let secret = "SECRET0987654321";
    let fake = Fake::new("okx", Faults { fail: Some(("open_market", 2)), ..Faults::default() });
    let mut r = block(run(&fake, "test")).unwrap();
    // A venue error that echoes the key (Deribit's auth echoes client_id).
    r.steps[4].error = Some(format!("rejected 0: bad request client_id={key}&sig={secret}"));
    r.steps[4].read("echo", key.to_string());
    r.redact(&[key, secret, "pass"]);
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains(key) && !json.contains(secret), "{json}");
    assert!(!r.summary().contains(key));
    assert!(json.contains("[redacted]"));
    assert_eq!(redact_text("x abcd y", &["", "abcd"]), "x [redacted] y");
    assert_eq!(redact_text("ab", &["ab"]), "ab", "too short to be a key: left alone");
}

#[test]
fn reports_round_trip_through_their_files() {
    let (r, _) = dry_run("gate", Faults::default());
    let dir = std::env::temp_dir().join(format!("ribqa-dryrun-test-{}", std::process::id()));
    report::save(&dir, &r).unwrap();
    assert_eq!(report::load_latest(&dir, "gate"), Some(r.clone()));
    assert_eq!(report::load_latest(&dir, "okx"), None);
    let (_, _, text) = report::file_names("gate", r.started_ms);
    assert!(std::fs::read_to_string(dir.join(text)).unwrap().contains("10 of 10 steps passed"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_leg_is_just_above_the_venue_minimum() {
    let rules = |step: f64, min_qty: f64, min_notional: f64| SymbolRules {
        lot: LotStep { step, min_qty },
        tick: TICK,
        market_max_qty: None,
        min_notional,
        trading: true,
    };
    // Bybit-like: 0.001 BTC minimum at 100k (100 USDT): one step above.
    assert_eq!(leg_qty(&rules(0.001, 0.001, 5.0), PRICE), Some(0.002));
    // Gate-like: one contract of 0.0001 BTC.
    assert_eq!(leg_qty(&rules(0.0001, 0.0001, 0.0), PRICE), Some(0.0002));
    // A minimum above the cap is refused.
    assert_eq!(leg_qty(&rules(0.01, 0.01, 5.0), PRICE), None);
    assert_eq!(leg_qty(&rules(0.001, 0.001, 5.0), 0.0), None);
    assert!(same_size(0.3, 0.1 + 0.2, 0.001));
    let stop = |closes, amount| StopDetail { venue_order_id: "x".into(), trigger: 1.0, amount_base: amount, closes_position: closes, reduce_only: true };
    assert!(covers(&stop(true, None), 5.0, 0.001));
    assert!(covers(&stop(false, Some(0.004)), 0.004, 0.001));
    assert!(!covers(&stop(false, Some(0.002)), 0.004, 0.001), "a stop for the first leg only");
    assert_eq!(report::iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(report::iso(1_765_369_845_000), "2025-12-10T12:30:45Z");
}
