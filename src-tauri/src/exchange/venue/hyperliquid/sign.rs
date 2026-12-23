//! Hyperliquid L1 action signing, byte for byte as the official Python SDK
//! (`hyperliquid/utils/signing.py`, read 15 Dec 2026):
//!
//! 1. `action_hash` = keccak256(msgpack(action) ‖ nonce as 8 bytes big
//!    endian ‖ 0x00 (no vault) [‖ 0x00 ‖ expiresAfter as 8 bytes]);
//! 2. the phantom agent `{source: "a" mainnet / "b" testnet, connectionId:
//!    action_hash}` is signed as EIP-712 typed data, domain `Exchange`,
//!    version `1`, chainId 1337, verifyingContract the zero address;
//! 3. secp256k1 (k256 0.14, RFC 6979, low S) with v = 27 + recovery id.
//!
//! msgpack is written field by field in the order the SDK builds its dicts
//! (Python dicts keep insertion order, and the hash covers the bytes), with
//! the smallest integer and string forms, as `msgpack.packb` does. The test
//! vectors are the SDK's own (`tests/signing_test.py`).
//!
//! The private key is held only for the call: it is parsed from the vaulted
//! credential, used and dropped (k256 zeroizes it). Nothing here logs.

use k256::ecdsa::SigningKey;
use sha3::{Digest, Keccak256};

/// A msgpack value in the shape the SDK packs: maps keep their key order.
#[derive(Debug, Clone, PartialEq)]
pub enum Mp {
    Map(Vec<(&'static str, Mp)>),
    Arr(Vec<Mp>),
    Str(String),
    UInt(u64),
    Bool(bool),
}

impl Mp {
    pub fn s(v: impl Into<String>) -> Self {
        Mp::Str(v.into())
    }

    /// The same value as JSON, for the request body (key order kept as
    /// written; serde_json sorts keys, which the server does not mind:
    /// only the signed hash depends on the order).
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Mp::Map(kv) => serde_json::Value::Object(kv.iter().map(|(k, v)| ((*k).to_string(), v.to_json())).collect()),
            Mp::Arr(a) => serde_json::Value::Array(a.iter().map(Mp::to_json).collect()),
            Mp::Str(s) => serde_json::Value::String(s.clone()),
            Mp::UInt(n) => serde_json::Value::from(*n),
            Mp::Bool(b) => serde_json::Value::Bool(*b),
        }
    }
}

/// `msgpack.packb(value)` (pure).
pub fn pack(v: &Mp) -> Vec<u8> {
    let mut out = Vec::new();
    write(&mut out, v);
    out
}

fn write(out: &mut Vec<u8>, v: &Mp) {
    // Writing into a Vec cannot fail.
    match v {
        Mp::Map(kv) => {
            let _ = rmp::encode::write_map_len(out, kv.len() as u32);
            for (k, v) in kv {
                let _ = rmp::encode::write_str(out, k);
                write(out, v);
            }
        }
        Mp::Arr(a) => {
            let _ = rmp::encode::write_array_len(out, a.len() as u32);
            for x in a {
                write(out, x);
            }
        }
        Mp::Str(s) => {
            let _ = rmp::encode::write_str(out, s);
        }
        Mp::UInt(n) => {
            let _ = rmp::encode::write_uint(out, *n);
        }
        Mp::Bool(b) => {
            let _ = rmp::encode::write_bool(out, *b);
        }
    }
}

pub fn keccak(data: &[u8]) -> [u8; 32] {
    Keccak256::digest(data).into()
}

/// `action_hash(action, None, nonce, expires_after)`: no vault address
/// (the app trades the main account only).
pub fn action_hash(action: &Mp, nonce: u64, expires_after: Option<u64>) -> [u8; 32] {
    let mut data = pack(action);
    data.extend_from_slice(&nonce.to_be_bytes());
    data.push(0x00);
    if let Some(e) = expires_after {
        data.push(0x00);
        data.extend_from_slice(&e.to_be_bytes());
    }
    keccak(&data)
}

/// The EIP-712 digest of the phantom agent for `connection_id`.
pub fn agent_digest(connection_id: &[u8; 32], mainnet: bool) -> [u8; 32] {
    let domain_type = keccak(b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)");
    let mut chain = [0u8; 32];
    chain[24..].copy_from_slice(&1337u64.to_be_bytes());
    let mut dom = Vec::with_capacity(32 * 5);
    dom.extend_from_slice(&domain_type);
    dom.extend_from_slice(&keccak(b"Exchange"));
    dom.extend_from_slice(&keccak(b"1"));
    dom.extend_from_slice(&chain);
    dom.extend_from_slice(&[0u8; 32]); // verifyingContract 0x000…0
    let domain_sep = keccak(&dom);

    let agent_type = keccak(b"Agent(string source,bytes32 connectionId)");
    let mut st = Vec::with_capacity(32 * 3);
    st.extend_from_slice(&agent_type);
    st.extend_from_slice(&keccak(if mainnet { b"a" } else { b"b" }));
    st.extend_from_slice(connection_id);
    let struct_hash = keccak(&st);

    let mut msg = Vec::with_capacity(2 + 64);
    msg.extend_from_slice(&[0x19, 0x01]);
    msg.extend_from_slice(&domain_sep);
    msg.extend_from_slice(&struct_hash);
    keccak(&msg)
}

/// A signature as the exchange endpoint takes it: `r` and `s` as `0x` hex
/// without leading zeros (the SDK's `to_hex(int)`), `v` 27 or 28.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sig {
    pub r: String,
    pub s: String,
    pub v: u8,
}

impl Sig {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({"r": self.r, "s": self.s, "v": self.v})
    }
}

/// Why a key cannot sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadKey;

/// The 32-byte private key in `hex` (`0x` optional, surrounding spaces
/// ignored). Not a valid secp256k1 scalar: `BadKey`.
pub fn signing_key(hex: &str) -> Result<SigningKey, BadKey> {
    let h = hex.trim();
    let h = h.strip_prefix("0x").or_else(|| h.strip_prefix("0X")).unwrap_or(h);
    if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(BadKey);
    }
    let mut bytes = zeroize::Zeroizing::new([0u8; 32]);
    for i in 0..32 {
        bytes[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).map_err(|_| BadKey)?;
    }
    SigningKey::from_slice(bytes.as_slice()).map_err(|_| BadKey)
}

/// The Ethereum address of `key`, lower-case `0x` + 40 hex.
pub fn address_of(key: &SigningKey) -> String {
    let point = key.verifying_key().to_sec1_point(false);
    let hash = keccak(&point.as_bytes()[1..]);
    format!("0x{}", hex(&hash[12..]))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `to_hex(int)`: `0x` and the value without leading zeros.
fn int_hex(bytes: &[u8]) -> String {
    let h = hex(bytes);
    let t = h.trim_start_matches('0');
    format!("0x{}", if t.is_empty() { "0" } else { t })
}

/// Signs the 32-byte EIP-712 digest.
pub fn sign_digest(key: &SigningKey, digest: &[u8; 32]) -> Sig {
    let (sig, recid) = key.sign_prehash_recoverable(digest);
    let (r, s) = sig.split_bytes();
    Sig { r: int_hex(&r), s: int_hex(&s), v: 27 + u8::from(recid) }
}

/// `sign_l1_action(wallet, action, None, nonce, expires_after, is_mainnet)`.
pub fn sign_l1_action(key: &SigningKey, action: &Mp, nonce: u64, expires_after: Option<u64>, mainnet: bool) -> Sig {
    let h = action_hash(action, nonce, expires_after);
    sign_digest(key, &agent_digest(&h, mainnet))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The SDK's test wallet (`tests/signing_test.py`).
    const SDK_KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn key() -> SigningKey {
        signing_key(SDK_KEY).unwrap()
    }

    /// `order_request_to_order_wire` + `order_wires_to_order_action` with
    /// grouping "na", as the SDK tests build them.
    fn order_action(asset: u64, buy: bool, px: &str, sz: &str, reduce: bool, t: Mp, cloid: Option<&str>) -> Mp {
        let mut o = vec![("a", Mp::UInt(asset)), ("b", Mp::Bool(buy)), ("p", Mp::s(px)), ("s", Mp::s(sz)), ("r", Mp::Bool(reduce)), ("t", t)];
        if let Some(c) = cloid {
            o.push(("c", Mp::s(c)));
        }
        Mp::Map(vec![("type", Mp::s("order")), ("orders", Mp::Arr(vec![Mp::Map(o)])), ("grouping", Mp::s("na"))])
    }

    fn limit(tif: &str) -> Mp {
        Mp::Map(vec![("limit", Mp::Map(vec![("tif", Mp::s(tif))]))])
    }

    fn dummy() -> Mp {
        // {"type": "dummy", "num": float_to_int_for_hashing(1000)}
        Mp::Map(vec![("type", Mp::s("dummy")), ("num", Mp::UInt(100_000_000_000))])
    }

    fn check(sig: Sig, r: &str, s: &str, v: u8) {
        assert_eq!(sig, Sig { r: r.into(), s: s.into(), v });
    }

    #[test]
    fn the_phantom_agent_matches_production() {
        // test_phantom_agent_creation_matches_production: ETH buy 0.0147 @
        // 1670.1 IOC, asset 4, nonce 1677777606040.
        let a = order_action(4, true, "1670.1", "0.0147", false, limit("Ioc"), None);
        let h = action_hash(&a, 1_677_777_606_040, None);
        assert_eq!(format!("0x{}", hex(&h)), "0x0fcbeda5ae3c4950a548021552a4fea2226858c4453571bf3f24ba017eac2908");
    }

    #[test]
    fn l1_action_signing_matches_the_sdk_on_both_networks() {
        // test_l1_action_signing_matches
        check(
            sign_l1_action(&key(), &dummy(), 0, None, true),
            "0x53749d5b30552aeb2fca34b530185976545bb22d0b3ce6f62e31be961a59298",
            "0x755c40ba9bf05223521753995abb2f73ab3229be8ec921f350cb447e384d8ed8",
            27,
        );
        check(
            sign_l1_action(&key(), &dummy(), 0, None, false),
            "0x542af61ef1f429707e3c76c5293c80d01f74ef853e34b76efffcb57e574f9510",
            "0x17b8b32f086e8cdede991f1e2c529f5dd5297cbe8128500e00cbaf766204a613",
            28,
        );
    }

    #[test]
    fn an_order_signs_as_the_sdk_does() {
        // test_l1_action_signing_order_matches: ETH buy 100 @ 100 GTC, asset 1.
        let a = order_action(1, true, "100", "100", false, limit("Gtc"), None);
        check(
            sign_l1_action(&key(), &a, 0, None, true),
            "0xd65369825a9df5d80099e513cce430311d7d26ddf477f5b3a33d2806b100d78e",
            "0x2b54116ff64054968aa237c20ca9ff68000f977c93289157748a3162b6ea940e",
            28,
        );
        check(
            sign_l1_action(&key(), &a, 0, None, false),
            "0x82b2ba28e76b3d761093aaded1b1cdad4960b3af30212b343fb2e6cdfa4e3d54",
            "0x6b53878fc99d26047f4d7e8c90eb98955a109f44209163f52d8dc4278cbbd9f5",
            27,
        );
    }

    #[test]
    fn an_order_with_a_cloid_signs_as_the_sdk_does() {
        // test_l1_action_signing_order_with_cloid_matches
        let a = order_action(1, true, "100", "100", false, limit("Gtc"), Some("0x00000000000000000000000000000001"));
        check(
            sign_l1_action(&key(), &a, 0, None, true),
            "0x41ae18e8239a56cacbc5dad94d45d0b747e5da11ad564077fcac71277a946e3",
            "0x3c61f667e747404fe7eea8f90ab0e76cc12ce60270438b2058324681a00116da",
            27,
        );
        check(
            sign_l1_action(&key(), &a, 0, None, false),
            "0xeba0664bed2676fc4e5a743bf89e5c7501aa6d870bdb9446e122c9466c5cd16d",
            "0x7f3e74825c9114bc59086f1eebea2928c190fdfbfde144827cb02b85bbe90988",
            28,
        );
    }

    #[test]
    fn a_trigger_stop_signs_as_the_sdk_does() {
        // test_l1_action_signing_tpsl_order_matches: trigger 103, market, sl.
        let t = Mp::Map(vec![(
            "trigger",
            Mp::Map(vec![("isMarket", Mp::Bool(true)), ("triggerPx", Mp::s("103")), ("tpsl", Mp::s("sl"))]),
        )]);
        let a = order_action(1, true, "100", "100", false, t, None);
        check(
            sign_l1_action(&key(), &a, 0, None, true),
            "0x98343f2b5ae8e26bb2587daad3863bc70d8792b09af1841b6fdd530a2065a3f9",
            "0x6b5bb6bb0633b710aa22b721dd9dee6d083646a5f8e581a20b545be6c1feb405",
            27,
        );
        check(
            sign_l1_action(&key(), &a, 0, None, false),
            "0x971c554d917c44e0e1b6cc45d8f9404f32172a9d3b3566262347d0302896a2e4",
            "0x206257b104788f80450f8e786c329daa589aa0b32ba96948201ae556d5637eac",
            28,
        );
    }

    #[test]
    fn create_sub_account_signs_as_the_sdk_does() {
        // test_create_sub_account_action: a 7-byte string field.
        let a = Mp::Map(vec![("type", Mp::s("createSubAccount")), ("name", Mp::s("example"))]);
        check(
            sign_l1_action(&key(), &a, 0, None, true),
            "0x51096fe3239421d16b671e192f574ae24ae14329099b6db28e479b86cdd6caa7",
            "0xb71f7d293af92d3772572afb8b102d167a7cef7473388286bc01f52a5c5b423",
            27,
        );
        check(
            sign_l1_action(&key(), &a, 0, None, false),
            "0xa699e3ed5c2b89628c746d3298b5dc1cca604694c2c855da8bb8250ec8014a5b",
            "0x53f1b8153a301c72ecc655b1c315d64e1dcea3ee58921fd7507e35818fcc1584",
            28,
        );
    }

    #[test]
    fn expires_after_is_part_of_the_hash() {
        // The SDK appends 0x00 + expires_after (8 bytes BE) after the vault
        // byte; no published vector, so the bytes are checked directly.
        let a = dummy();
        let mut want = pack(&a);
        want.extend_from_slice(&7u64.to_be_bytes());
        want.push(0);
        want.push(0);
        want.extend_from_slice(&1_800_000_000_000u64.to_be_bytes());
        assert_eq!(action_hash(&a, 7, Some(1_800_000_000_000)), keccak(&want));
        assert_ne!(action_hash(&a, 7, Some(1)), action_hash(&a, 7, None));
    }

    #[test]
    fn msgpack_uses_the_smallest_forms() {
        assert_eq!(pack(&Mp::UInt(5)), [0x05]);
        assert_eq!(pack(&Mp::UInt(200)), [0xcc, 200]);
        assert_eq!(pack(&Mp::UInt(100_000_000_000))[0], 0xcf);
        assert_eq!(pack(&Mp::s("a")), [0xa1, b'a']);
        assert_eq!(pack(&Mp::s("x".repeat(40)))[..2], [0xd9, 40], "str8 like msgpack-python");
        assert_eq!(pack(&Mp::Bool(true)), [0xc3]);
        assert_eq!(pack(&Mp::Map(vec![("a", Mp::UInt(1))])), [0x81, 0xa1, b'a', 0x01]);
    }

    #[test]
    fn addresses_come_from_the_key() {
        // Private key 1: the well-known address 0x7e5f…5bdf.
        let one = signing_key(&format!("{:064x}", 1)).unwrap();
        assert_eq!(address_of(&one), "0x7e5f4552091a69125d5dfcb7b8c2659029395bdf");
        assert_eq!(address_of(&key()), "0x14791697260e4c9a71f18484c9f997b308e59325", "the SDK test wallet");
        assert!(signing_key("0x1234").is_err());
        assert!(signing_key(&"z".repeat(64)).is_err());
        assert!(signing_key(&format!("{:064x}", 0)).is_err(), "zero is not a key");
        assert!(signing_key(&format!("  0x{:064x}  ", 2)).is_ok());
    }

    /// RUSTSEC-2026-0387 (crypto-bigint 0.5.x): the app's own signing is on
    /// k256 0.14 / crypto-bigint 0.7.x, and k256 0.13 is reached only
    /// through ccxt-base (whose Hyperliquid code is not compiled in). Same
    /// check by hand: `cargo tree -i k256@0.13.4 -e normal`.
    #[test]
    fn only_ccxt_reaches_k256_0_13() {
        let lock = include_str!("../../../../Cargo.lock");
        let blocks: Vec<&str> = lock.split("[[package]]").collect();
        let name_of = |b: &str| b.lines().find_map(|l| l.strip_prefix("name = \"")).map(|n| n.trim_end_matches('"').to_string());
        let deps_on = |b: &str, dep: &str| b.contains(&format!("\"{dep}\""));
        let app = blocks.iter().find(|b| name_of(b).as_deref() == Some("aleph-edge")).expect("the app's own entry");
        assert!(deps_on(app, "k256 0.14.0"), "the app signs with k256 0.14");
        assert!(!deps_on(app, "k256 0.13.4") && !deps_on(app, "k256"), "the app does not name k256 0.13");
        let users_013: Vec<String> = blocks.iter().filter(|b| deps_on(b, "k256 0.13.4")).filter_map(|b| name_of(b)).collect();
        assert_eq!(users_013, ["ccxt-base"], "k256 0.13 only through ccxt-base");
        let users_055: Vec<String> = blocks.iter().filter(|b| deps_on(b, "crypto-bigint 0.5.5")).filter_map(|b| name_of(b)).collect();
        assert_eq!(users_055, ["elliptic-curve"], "crypto-bigint 0.5.5 only under elliptic-curve 0.13 (k256 0.13)");
    }
}
