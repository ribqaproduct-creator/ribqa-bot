//! Bybit: which protective id last wrote each position stop slot, and at
//! what trigger (0.4.1 plan, section 4.2).
//!
//! A Bybit position has ONE stop slot (and one take-profit slot). A new stop
//! overwrites it, and a cancel of any id writes "0" into it
//! (`POST /v5/position/trading-stop`, "0 means cancel SL",
//! https://bybit-exchange.github.io/docs/v5/position/trading-stop). Until
//! 0.4.1 the owner of the slot lived in memory only: after an app restart a
//! cancel of an older id cleared the newest stop. The record now survives a
//! restart in the app database (meta `bybit_stop_slots`, beside the bot
//! state), and a cancel only clears the slot when the position's stop still
//! reads at the trigger this id set (`cancel_plan`). No key is stored: the
//! API key is a hash.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The protective id that last wrote a slot, and the trigger it wrote.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub id: i64,
    pub trigger: f64,
}

/// The record key of slot `take_profit` on `symbol` for one API key. The
/// key itself is never written: 16 hex characters of its SHA-256.
pub fn slot_key(api_key: &str, symbol: &str, take_profit: bool) -> String {
    format!("{}:{symbol}:{}", key_hash(api_key), take_profit as u8)
}

fn key_hash(api_key: &str) -> String {
    Sha256::digest(api_key.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// What a cancel of protective `id` may do to the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelPlan {
    /// Write "0" into the slot: it still holds what this id wrote.
    Clear,
    /// Send nothing. The slot holds a later stop (ours or the user's), holds
    /// nothing, or its owner is unknown; a stop left in place is protection,
    /// a stop deleted by mistake is not.
    Leave,
}

/// Pure: the cancel of `id`, given the record and the stop level the
/// position shows now (`live`, None when the slot is empty or flat).
pub fn cancel_plan(record: Option<Slot>, id: i64, live: Option<f64>, tick: f64) -> CancelPlan {
    match (record, live) {
        (_, None) => CancelPlan::Leave,
        (Some(r), Some(level)) if r.id == id && super::ccxt::stop_reads_at(Some(level), r.trigger, tick) => CancelPlan::Clear,
        _ => CancelPlan::Leave,
    }
}

/// Where the records are kept between runs: the app's database
/// (`meta` key `META_KEY`, beside the other bot state), set at startup.
pub trait Persist: Send + Sync {
    fn load(&self) -> Option<String>;
    fn save(&self, body: &str);
}

/// The slot records of this process, saved through `Persist` once `open`
/// gives one.
#[derive(Default)]
pub struct SlotStore {
    map: Mutex<HashMap<String, Slot>>,
    persist: Mutex<Option<Box<dyn Persist>>>,
}

impl SlotStore {
    /// Reads the records saved by an earlier run; from now on every change
    /// is saved there too.
    pub fn open(&self, persist: Box<dyn Persist>) {
        *self.map.lock().unwrap_or_else(|p| p.into_inner()) = parse(persist.load());
        *self.persist.lock().unwrap_or_else(|p| p.into_inner()) = Some(persist);
    }

    pub fn get(&self, key: &str) -> Option<Slot> {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).get(key).copied()
    }

    pub fn set(&self, key: &str, slot: Option<Slot>) {
        let snapshot = {
            let mut m = self.map.lock().unwrap_or_else(|p| p.into_inner());
            match slot {
                Some(s) => m.insert(key.to_string(), s),
                None => m.remove(key),
            };
            m.clone()
        };
        if let Some(p) = self.persist.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            // A failed save keeps memory right for this run; the next change
            // saves again. A cancel then finds no record and leaves the stop
            // in place (`cancel_plan`), never deletes it.
            if let Ok(body) = serde_json::to_string(&snapshot) {
                p.save(&body);
            }
        }
    }

    /// What an app restart does to this key's records: memory is dropped and
    /// what was saved is read again (the venue dry run's restart step).
    pub fn reload(&self, api_key: &str) {
        let prefix = format!("{}:", key_hash(api_key));
        let saved = self.persist.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|p| parse(p.load())).unwrap_or_default();
        let mut m = self.map.lock().unwrap_or_else(|p| p.into_inner());
        m.retain(|k, _| !k.starts_with(&prefix));
        m.extend(saved.into_iter().filter(|(k, _)| k.starts_with(&prefix)));
    }
}

/// The meta key the records are saved under.
pub const META_KEY: &str = "bybit_stop_slots";

/// The app database's meta row (`StoreManager`, edge.db), where the bot
/// state is kept too: backed up and restored with it.
pub struct AppMeta {
    app: tauri::AppHandle,
    dir: std::path::PathBuf,
}

impl AppMeta {
    pub fn new(app: tauri::AppHandle, dir: std::path::PathBuf) -> Self {
        Self { app, dir }
    }
}

impl Persist for AppMeta {
    fn load(&self) -> Option<String> {
        use tauri::Manager;
        self.app.state::<crate::store::StoreManager>().get_meta(&self.dir, META_KEY).ok().flatten()
    }

    fn save(&self, body: &str) {
        use tauri::Manager;
        let _ = self.app.state::<crate::store::StoreManager>().set_meta(&self.dir, META_KEY, body);
    }
}

fn parse(body: Option<String>) -> HashMap<String, Slot> {
    body.and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_never_stored_and_each_slot_has_its_own_record() {
        let k = slot_key("my-api-key", "BTCUSDT", false);
        assert!(!k.contains("my-api-key"));
        assert_eq!(k.len(), 16 + ":BTCUSDT:0".len());
        assert_ne!(k, slot_key("my-api-key", "BTCUSDT", true));
        assert_ne!(k, slot_key("other", "BTCUSDT", false));
    }

    #[test]
    fn a_cancel_clears_the_slot_only_while_it_holds_this_ids_stop() {
        let mine = Slot { id: 10, trigger: 95_000.0 };
        assert_eq!(cancel_plan(Some(mine), 10, Some(95_000.0), 0.1), CancelPlan::Clear);
        assert_eq!(cancel_plan(Some(mine), 10, Some(95_000.04), 0.1), CancelPlan::Clear, "inside half a tick");
        // The slot moved on (a newer stop of ours, or the user's own).
        assert_eq!(cancel_plan(Some(mine), 10, Some(96_000.0), 0.1), CancelPlan::Leave);
        assert_eq!(cancel_plan(Some(Slot { id: 20, trigger: 95_000.0 }), 10, Some(95_000.0), 0.1), CancelPlan::Leave, "superseded");
        assert_eq!(cancel_plan(Some(mine), 10, None, 0.1), CancelPlan::Leave, "nothing rests");
        // Owner unknown: never delete a stop we cannot tell is ours.
        assert_eq!(cancel_plan(None, 10, Some(95_000.0), 0.1), CancelPlan::Leave);
    }

    /// The database's meta row, shared by "processes" in the test.
    #[derive(Clone, Default)]
    struct Row(std::sync::Arc<Mutex<Option<String>>>);

    impl Persist for Row {
        fn load(&self) -> Option<String> {
            self.0.lock().unwrap().clone()
        }
        fn save(&self, body: &str) {
            *self.0.lock().unwrap() = Some(body.to_string());
        }
    }

    #[test]
    fn records_survive_a_restart() {
        let row = Row::default();
        let a = SlotStore::default();
        a.open(Box::new(row.clone()));
        let k = slot_key("key", "BTCUSDT", false);
        a.set(&k, Some(Slot { id: 7, trigger: 1.5 }));
        // A new process reads it back.
        let b = SlotStore::default();
        b.open(Box::new(row.clone()));
        assert_eq!(b.get(&k), Some(Slot { id: 7, trigger: 1.5 }));
        // The dry run's restart: memory dropped, the saved row read again.
        b.set(&k, Some(Slot { id: 8, trigger: 2.5 }));
        a.reload("key");
        assert_eq!(a.get(&k), Some(Slot { id: 8, trigger: 2.5 }));
        a.set(&k, None);
        let c = SlotStore::default();
        c.open(Box::new(row.clone()));
        assert_eq!(c.get(&k), None);
        a.set(&k, Some(Slot { id: 9, trigger: 3.5 }));
        assert!(!row.load().unwrap().contains("\"key"), "the API key is not stored");
        // A row that no longer parses reads as no record (a cancel then
        // leaves the stop alone).
        row.save("not json");
        let d = SlotStore::default();
        d.open(Box::new(row));
        assert_eq!(d.get(&k), None);
    }

    #[test]
    fn without_a_store_records_live_in_memory_only() {
        let s = SlotStore::default();
        let k = slot_key("key", "ETHUSDT", true);
        s.set(&k, Some(Slot { id: 1, trigger: 3.0 }));
        assert_eq!(s.get(&k), Some(Slot { id: 1, trigger: 3.0 }));
        s.reload("key");
        assert_eq!(s.get(&k), None, "a restart without a file forgets");
    }
}
