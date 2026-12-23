//! The TradingView bot's optional passphrase, as the bot keeps it.
//!
//! Since 0.3.20 it is an Argon2id hash (`TvSettings::passphrase_hash`):
//! `argon2id$v=19$m=<KiB>,t=<passes>,p=<lanes>$<salt>$<hash>`, salt and hash
//! in unpadded base64. The cost is stored with the hash, so a later release
//! can raise it without breaking saved bots.
//!
//! 0.3.19 kept hex SHA-256 of `salt:passphrase` (`passphrase_sha256` and
//! `passphrase_salt`). That format is no longer checked: a bot that still
//! holds only the old fields refuses every alert (`Verdict::ResetNeeded`)
//! until the passphrase is entered again in the form, which writes Argon2id.
//!
//! Every comparison is constant time. A stored hash that does not parse, or
//! whose cost is outside the accepted range, refuses every alert (fail
//! closed): the config file is not authenticated, and a tampered cost must
//! not become a large allocation on the alert path.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use base64::Engine;
use rand::rngs::OsRng;
use rand::Rng;
use subtle::ConstantTimeEq;

use super::super::model::TvSettings;

/// Argon2id cost written by this release: 19 MiB, 2 passes, 1 lane (the
/// OWASP minimum for Argon2id). Tens of milliseconds per alert in a release
/// build.
pub const COST: Cost = Cost { m: 19_456, t: 2, p: 1 };

/// Accepted range for a cost read back from disk.
const M_MIN: u32 = 8_192;
const M_MAX: u32 = 65_536;
const T_MAX: u32 = 4;
const P_MAX: u32 = 4;

const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;
const TAG: &str = "argon2id";
const VERSION_FIELD: &str = "v=19";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// Memory, KiB.
    pub m: u32,
    /// Passes.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

impl Cost {
    fn in_range(&self) -> bool {
        (M_MIN..=M_MAX).contains(&self.m) && (1..=T_MAX).contains(&self.t) && (1..=P_MAX).contains(&self.p)
    }
}

/// What an alert's passphrase does against the bot's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The bot has no passphrase: any alert passes this check.
    NoPassphrase,
    /// Matches the Argon2id hash.
    Match,
    /// Only a 0.3.19 SHA-256 hash is stored: refused until re-entered.
    ResetNeeded,
    /// Missing, wrong, or the stored hash is unreadable.
    Refused,
}

fn derive(passphrase: &str, salt: &[u8], cost: Cost) -> Result<[u8; HASH_LEN], String> {
    let params = Params::new(cost.m, cost.t, cost.p, Some(HASH_LEN)).map_err(|_| "tvPassphraseHashFailed".to_string())?;
    let mut out = [0u8; HASH_LEN];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|_| "tvPassphraseHashFailed".to_string())?;
    Ok(out)
}

fn encode(cost: Cost, salt: &[u8], hash: &[u8]) -> String {
    format!("{TAG}${VERSION_FIELD}$m={},t={},p={}${}${}", cost.m, cost.t, cost.p, B64.encode(salt), B64.encode(hash))
}

fn decode(stored: &str) -> Option<(Cost, Vec<u8>, Vec<u8>)> {
    let mut parts = stored.split('$');
    if parts.next()? != TAG || parts.next()? != VERSION_FIELD {
        return None;
    }
    let mut cost = Cost { m: 0, t: 0, p: 0 };
    for kv in parts.next()?.split(',') {
        let (k, v) = kv.split_once('=')?;
        let v: u32 = v.parse().ok()?;
        match k {
            "m" => cost.m = v,
            "t" => cost.t = v,
            "p" => cost.p = v,
            _ => return None,
        }
    }
    let salt = B64.decode(parts.next()?).ok()?;
    let hash = B64.decode(parts.next()?).ok()?;
    if parts.next().is_some() || !cost.in_range() || !(SALT_LEN..=64).contains(&salt.len()) || hash.len() != HASH_LEN {
        return None;
    }
    Some((cost, salt, hash))
}

/// A new salt straight from the OS random source.
fn fresh_salt() -> [u8; SALT_LEN] {
    OsRng.gen()
}

/// The stored form of `passphrase` (already trimmed by the caller), with a
/// fresh random salt.
pub fn hash(passphrase: &str) -> Result<String, String> {
    let salt = fresh_salt();
    let out = derive(passphrase, &salt, COST)?;
    Ok(encode(COST, &salt, &out))
}

/// Whether `passphrase` matches a stored Argon2id hash (constant time).
pub fn verify(stored: &str, passphrase: &str) -> bool {
    let Some((cost, salt, want)) = decode(stored) else {
        return false;
    };
    match derive(passphrase, &salt, cost) {
        Ok(got) => bool::from(got.as_slice().ct_eq(want.as_slice())),
        Err(_) => false,
    }
}

/// Checks an alert's `passphrase` against the bot. The Argon2id hash wins
/// when both formats are present; the text is trimmed as the form trims it.
/// A bot with only the 0.3.19 fields refuses without comparing anything.
pub fn check(tv: &TvSettings, given: Option<&str>) -> Verdict {
    if let Some(stored) = tv.passphrase_hash.as_deref() {
        return match given {
            Some(g) if verify(stored, g.trim()) => Verdict::Match,
            _ => Verdict::Refused,
        };
    }
    if tv.passphrase_sha256.is_some() {
        return Verdict::ResetNeeded;
    }
    Verdict::NoPassphrase
}

/// A Live TradingView bot without a passphrase (audit M6): anyone holding
/// the webhook URL could move real money. Refused at the arm, at every Live
/// entry and for every alert; a bot saved Live before 0.3.26 comes back
/// disarmed and cannot be armed until a passphrase is set.
pub const LIVE_NEEDS_PASSPHRASE: &str = "tvLiveNeedsPassphrase";
/// Clearing the passphrase of a Live TradingView bot.
pub const CLEAR_REFUSED_LIVE: &str = "tvPassphraseClearLive";

/// The shortest passphrase that can be set (S2): the webhook URL can leak,
/// and a short one could then be guessed alert by alert.
pub const MIN_CHARS: usize = 12;
/// A new passphrase under `MIN_CHARS` (`tvPassphraseTooShort|12`).
pub const TOO_SHORT: &str = "tvPassphraseTooShort";
/// Arming a bot whose passphrase was saved before its length was checked.
pub const LIVE_RENEW: &str = "tvLivePassphraseRenew";

/// Why a TradingView bot may not be armed (pure): no passphrase, or one
/// whose length was never checked. Only the arm asks this: a Paper bot, and
/// the alert check, go on with the passphrase they have.
pub fn arm_passphrase_refusal(tv: Option<&TvSettings>) -> Option<&'static str> {
    live_passphrase_refusal(tv).or_else(|| (!tv.is_some_and(|t| t.passphrase_len_ok)).then_some(LIVE_RENEW))
}

/// Why a TradingView bot may not trade real money for want of a passphrase
/// (pure): only an Argon2id hash counts (a 0.3.19 hash refuses every alert
/// anyway).
pub fn live_passphrase_refusal(tv: Option<&TvSettings>) -> Option<&'static str> {
    tv.and_then(|t| t.passphrase_hash.as_deref()).filter(|h| !h.is_empty()).is_none().then_some(LIVE_NEEDS_PASSPHRASE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random test passphrase, made at run time (no literal secrets).
    fn random_text() -> String {
        let b: [u8; 12] = OsRng.gen();
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// A 0.3.19 bot's settings as 0.3.19 wrote them (random hex in both fields).
    fn legacy_tv() -> TvSettings {
        TvSettings {
            passphrase_sha256: Some(format!("{:064x}", rand::random::<u128>())),
            passphrase_salt: Some(format!("{:032x}", rand::random::<u128>())),
            ..TvSettings::default()
        }
    }

    #[test]
    fn every_salt_is_fresh() {
        let (a, b) = (fresh_salt(), fresh_salt());
        assert_eq!(a.len(), SALT_LEN);
        assert_ne!(a, b);
    }

    #[test]
    fn a_new_hash_verifies_only_its_own_passphrase() {
        let pass = random_text();
        let stored = hash(&pass).unwrap();
        assert!(stored.starts_with("argon2id$v=19$m=19456,t=2,p=1$"), "{stored}");
        assert!(!stored.contains(&pass));
        assert!(verify(&stored, &pass));
        assert!(!verify(&stored, &format!("{pass}x")));
        assert!(!verify(&stored, ""));
        // A fresh salt per hash.
        assert_ne!(stored, hash(&pass).unwrap());
    }

    #[test]
    fn an_unreadable_or_out_of_range_hash_refuses_everything() {
        let pass = random_text();
        let stored = hash(&pass).unwrap();
        let swap = |from: &str, to: &str| stored.replacen(from, to, 1);
        for bad in [
            String::new(),
            swap("argon2id", "argon2i"),
            swap("v=19", "v=16"),
            swap("m=19456", "m=4000000"), // a tampered cost is never allocated
            swap("m=19456", "m=1024"),
            swap("t=2", "t=99"),
            swap("p=1", "p=0"),
            format!("{stored}$extra"),
            stored[..stored.len() - 4].to_string(),
        ] {
            assert!(!verify(&bad, &pass), "{bad}");
            let tv = TvSettings { passphrase_hash: Some(bad.clone()), ..TvSettings::default() };
            assert_eq!(check(&tv, Some(&pass)), Verdict::Refused, "{bad}");
        }
    }

    #[test]
    fn the_alert_check_covers_none_new_and_legacy() {
        let pass = random_text();
        assert_eq!(check(&TvSettings::default(), None), Verdict::NoPassphrase);
        assert_eq!(check(&TvSettings::default(), Some(&pass)), Verdict::NoPassphrase);
        let tv = TvSettings { passphrase_hash: Some(hash(&pass).unwrap()), ..TvSettings::default() };
        assert_eq!(check(&tv, Some(&pass)), Verdict::Match);
        assert_eq!(check(&tv, Some(&format!("  {pass} "))), Verdict::Match, "trimmed as the form trims");
        assert_eq!(check(&tv, Some(&random_text())), Verdict::Refused);
        assert_eq!(check(&tv, None), Verdict::Refused, "a set passphrase must be sent");
        let old = legacy_tv();
        assert_eq!(check(&old, Some(&pass)), Verdict::ResetNeeded);
        assert_eq!(check(&old, None), Verdict::ResetNeeded);
    }

    // A bot saved by 0.3.19 (salted SHA-256) refuses every alert until the
    // passphrase is entered again; the old fields are read, never compared.
    #[test]
    fn a_0319_passphrase_refuses_until_it_is_entered_again() {
        let pass = random_text();
        let json = serde_json::to_string(&legacy_tv()).unwrap();
        assert!(json.contains("\"passphraseSha256\"") && !json.contains("passphraseHash"), "{json}");
        let tv: TvSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(check(&tv, Some(&pass)), Verdict::ResetNeeded);
        // Re-entered: the Argon2id hash wins over the leftover fields.
        let renewed = TvSettings { passphrase_hash: Some(hash(&pass).unwrap()), ..tv };
        assert_eq!(check(&renewed, Some(&pass)), Verdict::Match);
        assert_eq!(check(&renewed, Some(&random_text())), Verdict::Refused);
    }

    #[test]
    fn a_live_bot_needs_an_argon2id_passphrase() {
        assert_eq!(live_passphrase_refusal(None), Some(LIVE_NEEDS_PASSPHRASE));
        assert_eq!(live_passphrase_refusal(Some(&TvSettings::default())), Some(LIVE_NEEDS_PASSPHRASE));
        assert_eq!(live_passphrase_refusal(Some(&legacy_tv())), Some(LIVE_NEEDS_PASSPHRASE), "a 0.3.19 hash refuses every alert");
        let tv = TvSettings { passphrase_hash: Some(hash(&random_text()).unwrap()), ..TvSettings::default() };
        assert_eq!(live_passphrase_refusal(Some(&tv)), None);
    }

    // S2: a hash says nothing about the length, so a passphrase from before
    // the rule is asked for again at the arm only.
    #[test]
    fn a_passphrase_of_unknown_length_checks_alerts_but_cannot_be_armed() {
        let pass = random_text();
        let old = TvSettings { passphrase_hash: Some(hash(&pass).unwrap()), ..TvSettings::default() };
        let old: TvSettings = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(check(&old, Some(&pass)), Verdict::Match, "its alerts still run");
        assert_eq!(live_passphrase_refusal(Some(&old)), None);
        assert_eq!(arm_passphrase_refusal(Some(&old)), Some(LIVE_RENEW));
        assert_eq!(arm_passphrase_refusal(Some(&TvSettings::default())), Some(LIVE_NEEDS_PASSPHRASE));
        let new = TvSettings { passphrase_len_ok: true, ..old };
        assert_eq!(arm_passphrase_refusal(Some(&new)), None);
    }

    #[test]
    fn the_cost_is_inside_the_accepted_range() {
        assert!(COST.in_range());
    }
}
