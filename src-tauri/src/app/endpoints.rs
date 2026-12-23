//! Where this desk talks to, and who it is. Every host and identity the app
//! uses is read here, so pointing a build at another deployment means setting
//! a variable, not editing source.
//!
//! Three rules:
//!
//! 1. **One host, one place.** The relay is DERIVED from the API base rather
//!    than configured twice. Two knobs for one deployment is how a desk ends up
//!    authenticating against one host and streaming from another.
//! 2. **The desk id is per-device and generated, never a constant.** A literal
//!    `desk-1` in the source would give every user on earth the same desk
//!    identity, which for a pairing system is not a cosmetic problem.
//! 3. **The frontend carries no host at all.** It asks for this struct. A UI
//!    that hardcodes an endpoint will always drift from the backend that owns
//!    the real one.
//!
//! This is also where any OTHER environment knob is read (see
//! `vault_idle_minutes`), for the same reason: one file that answers "what can
//! be configured, and to what", rather than a `std::env::var` in whichever
//! module happened to need it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The deployment this build talks to when nothing overrides it.
///
/// Overridable with `ALEPH_EDGE_API_BASE`; the relay follows it unless
/// `ALEPH_EDGE_RELAY_URL` is set explicitly.
pub const DEFAULT_API_BASE: &str = "https://ribqa.com";

/// Binance USD-M futures REST base for signed account/order calls.
///
/// Overridable with `ALEPH_EDGE_BINANCE_FUTURES_BASE` so a build can be pointed
/// at the Futures TESTNET (`https://demo-fapi.binance.com`, or the older
/// `https://testnet.binancefuture.com`) for a dry run
/// before real money. This knob only moves WHERE orders go; it cannot enable
/// live trading — that stays the compile-time `LIVE_TRADING_ENABLED` switch.
pub const DEFAULT_BINANCE_FUTURES_BASE: &str = "https://fapi.binance.com";

/// Minutes of vault inactivity after which the decrypted exchange keys are
/// dropped from memory (`vault::idle`).
///
/// Overridable with `ALEPH_EDGE_VAULT_IDLE_MINUTES`; the user's choice in
/// Settings (from 5 minutes to never) wins over both. Twelve hours: a locked
/// vault takes the whole window and holds back a Live bot's orders, and at
/// thirty minutes that read as "the app closed" (owner testnet, 22 Dec 2026).
pub const DEFAULT_VAULT_IDLE_MINUTES: u64 = 720;

/// One minute. Not zero: a zero budget would expire the session between the
/// unlock and the first credential read, which does not harden anything — it
/// makes the desk unusable, and an unusable safety feature is one the user
/// turns off.
pub const VAULT_IDLE_MINUTES_MIN: u64 = 1;

/// 24 hours. A ceiling exists so a typo ("3000") cannot quietly mean "never
/// lock" — the value that looks like a hardened configuration would be the
/// weakest one in the file.
pub const VAULT_IDLE_MINUTES_MAX: u64 = 1_440;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Endpoints {
    pub api_base: String,
    pub relay_url: String,
    /// Stable identity for THIS installation. Generated once, then persisted.
    pub desk_id: String,
    /// Where live futures orders go. Shown so a testnet build can never be
    /// mistaken for a production one (and vice versa).
    pub binance_futures_base: String,
    /// `binance_futures_base` is Binance production (not the testnet).
    #[serde(default)]
    pub binance_is_production: bool,
}

pub fn api_base() -> String {
    secure_or_default(
        base_or_default(std::env::var("ALEPH_EDGE_API_BASE").ok(), DEFAULT_API_BASE),
        DEFAULT_API_BASE,
    )
}

/// The API base carries the account password (sign-in), every access and
/// refresh token, and the stream ticket, so an override like
/// `http://staging.example.com` must not be taken as-is: it would send all of
/// that in clear text. Only an encrypted scheme (`https`/`wss`) is accepted, plus
/// plain `http`/`ws` to this machine itself for local development; anything
/// else falls back to the default, which is the safe end.
fn secure_or_default(base: String, default: &str) -> String {
    if is_encrypted_or_loopback(&base) {
        base
    } else {
        default.to_string()
    }
}

fn is_encrypted_or_loopback(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("wss://") {
        return true;
    }
    let Some(rest) = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("ws://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // Userinfo would let `http://localhost@evil.example` pass a prefix check.
    if authority.contains('@') {
        return false;
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    host == "localhost" || host == "127.0.0.1" || host == "::1" || host.ends_with(".localhost")
}

pub fn binance_futures_base() -> String {
    futures_base_for(testnet_identity(), std::env::var("ALEPH_EDGE_BINANCE_FUTURES_BASE").ok())
}

/// Set once at start from the identifier compiled into this binary
/// (`init_identity`). Unset (tests, a binary that never calls it) reads as
/// the normal build.
static TESTNET_IDENTITY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// A TESTNET build: the same rule as `update::updates_off`, so the build that
/// never installs the feed is also the build that never reaches production.
pub fn is_testnet_identity(identifier: &str) -> bool {
    identifier.ends_with(".testnet")
}

/// Called by `run()` before any command can sign a request. The first call
/// wins; a later call cannot turn a TESTNET build back into a normal one.
pub fn init_identity(identifier: &str) {
    let _ = TESTNET_IDENTITY.set(is_testnet_identity(identifier));
}

pub(crate) fn testnet_identity() -> bool {
    TESTNET_IDENTITY.get().copied().unwrap_or(false)
}

/// This binary is the TESTNET build (`com.sentinelaleph.edge.testnet`). It
/// never reaches a production order endpoint: Binance resolves to its demo
/// host and every ccxt venue to its test network (`venue::ccxt::
/// sandbox_from_env`), whatever the environment says.
pub fn is_testnet_build() -> bool {
    testnet_identity()
}

/// The futures base for a build (pure). A TESTNET build always gets the
/// testnet: the environment variable is ignored there, so nothing can point
/// it at production. The normal build reads the variable exactly as before.
///
/// Since 0.3.24 the TESTNET build defaults to Binance's demo host
/// (`demo-fapi.binance.com`, the only one Binance's docs list in Dec 2026).
/// The variable may still pick the older testnet host, so a setup that was
/// made against it keeps working; any other value gives the demo host.
fn futures_base_for(testnet_build: bool, raw: Option<String>) -> String {
    if testnet_build {
        return match testnet_host(&base_or_default(raw, BINANCE_FUTURES_TESTNET_BASE)) {
            Some(host) => host.to_string(),
            None => BINANCE_FUTURES_TESTNET_BASE.to_string(),
        };
    }
    futures_base_or_default(raw)
}

/// Binance's USDⓈ-M test network: the demo host, the default of a TESTNET
/// build since 0.3.24 (REST; the stream host would be
/// `wss://demo-fstream.binance.com`, but the app opens no Binance stream).
pub const BINANCE_FUTURES_TESTNET_BASE: &str = "https://demo-fapi.binance.com";

/// The older USDⓈ-M testnet host. No longer in Binance's docs; still
/// accepted so an existing testnet setup keeps working.
pub const BINANCE_FUTURES_TESTNET_LEGACY_BASE: &str = "https://testnet.binancefuture.com";

/// The two test-network bases, exactly (https, no path). None for anything
/// else, production included.
fn testnet_host(base: &str) -> Option<&'static str> {
    [BINANCE_FUTURES_TESTNET_BASE, BINANCE_FUTURES_TESTNET_LEGACY_BASE]
        .into_iter()
        .find(|t| base.eq_ignore_ascii_case(t))
}

/// Signed requests carry the API key and a valid signature: an override to
/// any other host (or to plain http) would hand both to it, and a signed
/// order can be replayed against Binance within its recvWindow. So the base
/// is production or one of the two test-network hosts, and anything else
/// falls back to production.
fn futures_base_or_default(raw: Option<String>) -> String {
    let base = base_or_default(raw, DEFAULT_BINANCE_FUTURES_BASE);
    match testnet_host(&base) {
        Some(host) => host.to_string(),
        None => DEFAULT_BINANCE_FUTURES_BASE.to_string(),
    }
}

/// False when `ALEPH_EDGE_BINANCE_FUTURES_BASE` points somewhere else (the
/// testnet). The UI reads this flag rather than comparing hosts itself.
pub fn binance_is_production() -> bool {
    binance_futures_base() == DEFAULT_BINANCE_FUTURES_BASE
}

/// OKX's REST host for the global site (docs-v5 Overview, 8 Dec 2026). Live
/// and demo trading share it; demo adds `x-simulated-trading: 1`.
pub const OKX_REST_BASE: &str = "https://openapi.okx.com";
/// The older global host, still served. The only other host a signed OKX
/// request may go to.
pub const OKX_REST_FALLBACK: &str = "https://www.okx.com";

/// The EEA site's host (my.okx.com accounts). Used by the TESTNET build alone,
/// where every OKX request is demo trading (owner decision, 22 Dec 2026).
pub const OKX_REST_EEA: &str = "https://eea.okx.com";

/// The host an OKX key of `region` is used on: the global base, or the EEA
/// host for an EEA key in the TESTNET build. A released build never reaches
/// the EEA host.
pub fn okx_rest_base_for(region: Option<&str>) -> String {
    okx_base_for(region, testnet_identity(), okx_rest_base())
}

fn okx_base_for(region: Option<&str>, testnet_build: bool, global: String) -> String {
    if testnet_build && region == Some("eea") {
        OKX_REST_EEA.to_string()
    } else {
        global
    }
}

/// The global OKX host: `ALEPH_EDGE_OKX_BASE` may pick the
/// fallback, anything else (the EEA, US/AU and TR hosts, plain http, any
/// other name) gives the default. A signed request carries the key and a
/// replayable signature, so it never leaves the two global hosts.
pub fn okx_rest_base() -> String {
    okx_base_or_default(std::env::var("ALEPH_EDGE_OKX_BASE").ok())
}

fn okx_base_or_default(raw: Option<String>) -> String {
    let base = base_or_default(raw, OKX_REST_BASE);
    if base.eq_ignore_ascii_case(OKX_REST_FALLBACK) {
        OKX_REST_FALLBACK.to_string()
    } else {
        OKX_REST_BASE.to_string()
    }
}

/// OKX demo trading: a TESTNET build always, or the venue sandbox switch
/// (`ALEPH_EDGE_VENUE_SANDBOX=1`) of the dry run. Rules, orders and caches
/// then all come from demo.
pub fn okx_demo() -> bool {
    testnet_identity() || crate::exchange::venue::ccxt::sandbox_from_env()
}

/// Hyperliquid's host for this process (SDK constants, 15 Dec 2026): the
/// testnet `api.hyperliquid-testnet.xyz` on a TESTNET build or with the
/// venue sandbox switch, mainnet otherwise. No variable can name another
/// host. Orders exist only on the testnet until the dry runs pass
/// (`exchange::orders::has_order_path_in`).
pub fn hyperliquid_base() -> String {
    hyperliquid_base_for(okx_demo())
}

fn hyperliquid_base_for(testnet: bool) -> String {
    if testnet {
        crate::exchange::venue::hyperliquid::http::TESTNET_BASE.to_string()
    } else {
        crate::exchange::venue::hyperliquid::http::MAINNET_BASE.to_string()
    }
}

#[cfg(test)]
#[test]
fn hyperliquid_takes_its_testnet_host_in_a_sandbox() {
    assert_eq!(hyperliquid_base_for(true), "https://api.hyperliquid-testnet.xyz");
    assert_eq!(hyperliquid_base_for(false), "https://api.hyperliquid.xyz");
}

/// Minutes of vault idleness before auto-lock, from the environment.
pub fn vault_idle_minutes() -> u64 {
    idle_minutes_or_default(std::env::var("ALEPH_EDGE_VAULT_IDLE_MINUTES").ok())
}

/// Same shape as `base_or_default`: one pure function per knob so the rule is
/// tested rather than re-implemented at the call site.
///
/// Anything unparseable falls back to the default rather than failing the
/// launch. A desk that refuses to start because of a stray character in an
/// optional variable is worse than a desk on the documented default, and
/// there is no value here an attacker gains by supplying garbage: the fallback
/// is the safe end.
fn idle_minutes_or_default(raw: Option<String>) -> u64 {
    raw.and_then(|s| s.trim().parse::<u64>().ok())
        .map(|m| m.clamp(VAULT_IDLE_MINUTES_MIN, VAULT_IDLE_MINUTES_MAX))
        .unwrap_or(DEFAULT_VAULT_IDLE_MINUTES)
}

/// One normalisation for every base override: trimmed, no trailing slash,
/// empty means unset. Pure so the rule is tested, not re-implemented.
fn base_or_default(raw: Option<String>, default: &str) -> String {
    raw.map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Turns the API base into a websocket origin: `https` → `wss`, `http` → `ws`.
///
/// Derived rather than configured, so a deployment cannot end up half-moved.
/// An explicit `ALEPH_EDGE_RELAY_URL` still wins, because a relay does not have
/// to live on the API host.
pub fn relay_url() -> String {
    if let Some(explicit) = std::env::var("ALEPH_EDGE_RELAY_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        // The relay handshake carries the access token too.
        .filter(|s| is_encrypted_or_loopback(s))
    {
        return explicit;
    }
    ws_origin(&api_base())
}

/// The derivation itself, pure so it can be tested without touching the
/// environment — and so there is exactly ONE implementation of it. A test that
/// re-implements the rule it is checking passes while the shipped rule is
/// broken.
fn ws_origin(base: &str) -> String {
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        // Already a websocket scheme, or something we do not recognise: hand it
        // back untouched rather than guessing. A silently rewritten endpoint is
        // harder to debug than one that plainly does not connect.
        base.to_string()
    }
}

/// Reads the persisted desk id, generating one on first run.
///
/// Not random-per-launch: the phone pairs with an identity and has to find the
/// same desk tomorrow.
pub fn desk_id(app_data_dir: &Path) -> String {
    let path = desk_id_path(app_data_dir);
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let fresh = generate_desk_id();
    // A write failure is not fatal — the desk still works this session, it just
    // gets a new identity next launch and the phone must pair again. Better
    // than refusing to start.
    //
    // Owner-only and atomic for the same reason as the vault: this is the
    // identity the phone pairs against, so a world-readable copy hands a local
    // attacker the name to impersonate on the relay, and a half-written file
    // silently re-identifies the desk and unpairs the phone.
    let _ = crate::vault::secure_file::write_private_atomic(&path, fresh.as_bytes());
    fresh
}

fn desk_id_path(dir: &Path) -> PathBuf {
    dir.join("desk-id")
}

fn generate_desk_id() -> String {
    format!("desk-{}", uuid::Uuid::new_v4().simple())
}

pub fn endpoints(app_data_dir: &Path) -> Endpoints {
    Endpoints {
        api_base: api_base(),
        relay_url: relay_url(),
        desk_id: desk_id(app_data_dir),
        binance_futures_base: binance_futures_base(),
        binance_is_production: binance_is_production(),
    }
}

#[cfg(test)]
mod tests {

    fn overrides() -> Vec<Option<String>> {
        [
            None,
            Some("https://fapi.binance.com"),
            Some("https://testnet.binancefuture.com/"),
            Some("http://testnet.binancefuture.com"),
            Some("https://demo-fapi.binance.com"),
            Some("http://demo-fapi.binance.com"),
            Some("https://demo-fapi.binance.com.evil.example"),
            Some("https://evil.example"),
            Some(""),
        ]
            .into_iter()
            .map(|o| o.map(str::to_string))
            .collect()
    }

    #[test]
    fn a_testnet_build_resolves_every_futures_base_to_the_testnet() {
        for raw in overrides() {
            let base = futures_base_for(true, raw.clone());
            assert!(testnet_host(&base).is_some(), "{raw:?} -> {base}");
            assert_ne!(base, DEFAULT_BINANCE_FUTURES_BASE, "{raw:?}: never production");
            // Only the exact older host keeps it; everything else is the demo host.
            let legacy = raw.as_deref().is_some_and(|r| r.trim().trim_end_matches('/').eq_ignore_ascii_case(BINANCE_FUTURES_TESTNET_LEGACY_BASE));
            let want = if legacy { BINANCE_FUTURES_TESTNET_LEGACY_BASE } else { BINANCE_FUTURES_TESTNET_BASE };
            assert_eq!(base, want, "{raw:?}");
        }
    }

    // Dec 2026: Binance's docs list only demo-fapi for USDⓈ-M test trading.
    #[test]
    fn a_testnet_build_defaults_to_the_demo_host_and_keeps_the_old_one() {
        assert_eq!(BINANCE_FUTURES_TESTNET_BASE, "https://demo-fapi.binance.com");
        assert_eq!(futures_base_for(true, None), "https://demo-fapi.binance.com");
        assert_eq!(futures_base_for(true, Some("".into())), "https://demo-fapi.binance.com");
        assert_eq!(futures_base_for(true, Some("https://fapi.binance.com".into())), "https://demo-fapi.binance.com", "production is never taken");
        assert_eq!(futures_base_for(true, Some("https://testnet.binancefuture.com".into())), "https://testnet.binancefuture.com", "an existing setup keeps its host");
        assert_eq!(futures_base_for(true, Some(" HTTPS://TESTNET.BINANCEFUTURE.COM/ ".into())), BINANCE_FUTURES_TESTNET_LEGACY_BASE);
        assert_eq!(futures_base_for(true, Some("http://testnet.binancefuture.com".into())), BINANCE_FUTURES_TESTNET_BASE, "plain http is not the old host");
        assert_eq!(testnet_host("https://fapi.binance.com"), None);
        assert_eq!(testnet_host("https://demo-fapi.binance.com/fapi"), None, "a path is not the host");
    }

    #[test]
    fn the_normal_build_reads_the_variable_as_before() {
        for raw in overrides() {
            assert_eq!(futures_base_for(false, raw.clone()), futures_base_or_default(raw.clone()), "{raw:?}");
        }
        assert_eq!(futures_base_for(false, None), DEFAULT_BINANCE_FUTURES_BASE);
        assert_eq!(futures_base_for(false, Some("https://testnet.binancefuture.com".into())), BINANCE_FUTURES_TESTNET_LEGACY_BASE);
        assert_eq!(futures_base_for(false, Some("https://demo-fapi.binance.com".into())), BINANCE_FUTURES_TESTNET_BASE);
        // Nothing in the test binary calls init_identity: it is the normal build.
        assert!(!testnet_identity());
    }

    #[test]
    fn the_identity_comes_from_the_two_bundle_configs() {
        let read = |f: &str| -> String {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f);
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            v["identifier"].as_str().unwrap().to_string()
        };
        let testnet = read("tauri.testnet.conf.json");
        assert_eq!(testnet, "com.sentinelaleph.edge.testnet");
        assert!(is_testnet_identity(&testnet));
        assert!(crate::app::update::updates_off(&testnet), "same rule as the feed switch");
        let normal = read("tauri.conf.json");
        assert_eq!(normal, "com.sentinelaleph.edge");
        assert!(!is_testnet_identity(&normal));
        assert!(!crate::app::update::updates_off(&normal));
        let lib = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
        assert!(lib.contains("app::endpoints::init_identity(&context.config().identifier);"), "run() sets the identity");
    }

    /// Every signed Binance request takes its host from `binance_futures_base`
    /// (directly, through `binance_auth::futures_base`, or a base passed in by
    /// a caller that read it), and the one production SPOT call runs only when
    /// `binance_is_production()`. A new file that sends a Binance API key
    /// fails here until its hosts are checked. The app opens no Binance
    /// WebSocket or user-data stream (no listen key).
    #[test]
    fn signed_binance_requests_take_their_host_from_the_futures_base() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut signing = Vec::new();
        let mut all = String::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                    // Outside tests: tests assert the header is absent on public calls.
                    let code = src.split("#[cfg(test)]").next().unwrap_or_default();
                    if code.contains(concat!("\"X-MBX", "-APIKEY\"")) {
                        let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                        signing.push((rel, src.clone()));
                    }
                    if !p.ends_with("endpoints.rs") {
                        all.push_str(&src);
                    }
                }
            }
        }
        signing.sort();
        let names: Vec<&str> = signing.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["exchange/providers/binance_auth.rs", "exchange/providers/binance_http.rs"], "files that send a Binance API key");
        for (name, src) in &signing {
            let code = src.split("#[cfg(test)]").next().unwrap();
            for host in ["fapi.binance.com", "dapi.binance.com", "fstream.binance.com", "stream.binance.com", "binancefuture.com", "wss://"] {
                assert!(!code.contains(host), "{name} names {host}");
            }
        }
        for stream in [concat!("listen", "Key"), concat!("userData", "Stream"), concat!("fstream", ".binance")] {
            assert!(!all.contains(stream), "a Binance stream ({stream}) needs a testnet host here");
        }
        let http = &signing.iter().find(|(n, _)| n.ends_with("binance_http.rs")).unwrap().1;
        assert!(http.contains("futures_base()"), "binance_http signs against the futures base");
        let auth = &signing.iter().find(|(n, _)| n.ends_with("binance_auth.rs")).unwrap().1;
        assert!(auth.contains("crate::app::endpoints::binance_futures_base()"));
        let guard = auth.find("if !crate::app::endpoints::binance_is_production()").expect("spot call guarded");
        let spot = auth.find("{SPOT_BASE}/sapi/v1/account/apiRestrictions").expect("spot call");
        assert!(guard < spot, "the production spot check runs only after the testnet branch returned");
    }

    // T8: signed OKX requests stay on the two global hosts.
    #[test]
    fn t8_the_okx_base_is_one_of_the_two_global_hosts() {
        assert_eq!(okx_base_or_default(None), "https://openapi.okx.com");
        assert_eq!(okx_base_or_default(Some("https://www.okx.com/".into())), "https://www.okx.com");
        assert_eq!(okx_base_or_default(Some(" HTTPS://WWW.OKX.COM ".into())), "https://www.okx.com");
        for other in [
            "https://eea.okx.com",
            "https://my.okx.com",
            "https://us.okx.com",
            "https://app.okx.com",
            "https://tr.okx.com",
            "http://www.okx.com",
            "http://openapi.okx.com",
            "https://www.okx.com.evil.example",
            "https://okx.com.evil.example",
            "https://www.0kx.com",
            "https://www.okx.com/api",
            "http://127.0.0.1:9000",
        ] {
            assert_eq!(okx_base_or_default(Some(other.into())), OKX_REST_BASE, "{other}");
        }
        // The EEA host: an EEA key in the TESTNET build, and nothing else.
        let global = || OKX_REST_BASE.to_string();
        assert_eq!(okx_base_for(Some("eea"), true, global()), "https://eea.okx.com");
        assert_eq!(okx_base_for(Some("eea"), false, global()), OKX_REST_BASE, "a released build stays global");
        for region in [Some("global"), Some("global_tr"), Some("us_au"), Some("tr"), Some("EEA"), None] {
            assert_eq!(okx_base_for(region, true, global()), OKX_REST_BASE, "{region:?}");
        }
        // Nothing in the test binary sets the identity; the sandbox switch is
        // off unless a dry run sets it.
        assert_eq!(okx_demo(), crate::exchange::venue::ccxt::sandbox_from_env());
    }

    /// Every OKX key leaves the app from the OKX transport alone, against the
    /// base it was built with (`okx_rest_base`), never a host named in code.
    #[test]
    fn signed_okx_requests_take_their_host_from_the_okx_base() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut signing = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                    let code = src.split("#[cfg(test)]").next().unwrap_or_default().to_string();
                    // Test-only modules (`tests.rs`, `*_tests.rs`) only read the header back.
                    let test_only = p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("tests.rs"));
                    if !test_only && code.contains(concat!("\"OK-ACCESS", "-KEY\"")) {
                        let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                        signing.push((rel, code));
                    }
                }
            }
        }
        let names: Vec<&str> = signing.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["exchange/venue/okx/http.rs"], "files that send an OKX API key");
        let code = &signing[0].1;
        for host in ["okx.com", "http://", "https://", "wss://"] {
            assert!(!code.contains(host), "the OKX transport names {host}");
        }
        let venue = std::fs::read_to_string(root.join("exchange/venue/okx/mod.rs")).unwrap();
        let venue = venue.split("#[cfg(test)]").next().unwrap();
        assert!(venue.contains("crate::app::endpoints::okx_rest_base_for("), "the transport is built on the allowed base");
        assert!(venue.contains("crate::app::endpoints::okx_demo()"));
    }

    #[test]
    fn the_futures_base_is_production_or_the_testnet_only() {
        assert_eq!(futures_base_or_default(None), DEFAULT_BINANCE_FUTURES_BASE);
        assert_eq!(
            futures_base_or_default(Some("https://testnet.binancefuture.com/".into())),
            BINANCE_FUTURES_TESTNET_LEGACY_BASE
        );
        assert_eq!(futures_base_or_default(Some("https://demo-fapi.binance.com/".into())), BINANCE_FUTURES_TESTNET_BASE);
        assert_eq!(futures_base_or_default(Some("https://DEMO-FAPI.binance.com".into())), BINANCE_FUTURES_TESTNET_BASE);
        // Production hosts are unchanged.
        assert_eq!(futures_base_or_default(Some("https://fapi.binance.com".into())), "https://fapi.binance.com");
        assert_eq!(DEFAULT_BINANCE_FUTURES_BASE, "https://fapi.binance.com");
        for other in [
            "http://testnet.binancefuture.com",
            "http://demo-fapi.binance.com",
            "https://demo-fapi.binance.com.evil.example",
            "https://demo-fstream.binance.com",
            "wss://demo-fstream.binance.com",
            "https://evil.example",
            "http://127.0.0.1:9000",
            "https://fapi.binance.com.evil.example",
        ] {
            assert_eq!(futures_base_or_default(Some(other.into())), DEFAULT_BINANCE_FUTURES_BASE, "{other}");
        }
    }

    use super::*;

    #[test]
    fn relay_is_derived_from_the_api_base() {
        // One deployment, one knob. Configuring both invites a desk that
        // authenticates against one host and streams from another.
        assert_eq!(ws_origin("https://example.test"), "wss://example.test");
        assert_eq!(ws_origin("http://localhost:8080"), "ws://localhost:8080");
    }

    #[test]
    fn a_plain_http_api_base_is_refused_unless_it_is_this_machine() {
        // The password and every token travel to this host.
        let d = DEFAULT_API_BASE;
        assert_eq!(secure_or_default("http://staging.example.com".into(), d), d);
        assert_eq!(secure_or_default("ftp://x".into(), d), d);
        assert_eq!(secure_or_default("http://localhost@evil.example".into(), d), d);
        assert_eq!(secure_or_default("http://127.0.0.1.evil.example".into(), d), d);
        for ok in [
            "https://staging.example.com",
            "http://localhost:8080",
            "http://127.0.0.1:8080",
            "http://[::1]:8080",
            "HTTPS://ribqa.com",
        ] {
            assert_eq!(secure_or_default(ok.into(), d), ok);
        }
        assert!(is_encrypted_or_loopback("wss://ribqa.com"));
        assert!(!is_encrypted_or_loopback("ws://relay.example.com"));
    }

    #[test]
    fn an_unrecognised_scheme_is_handed_back_untouched() {
        // A silently rewritten endpoint is harder to debug than one that
        // plainly refuses to connect.
        assert_eq!(ws_origin("wss://already.ws"), "wss://already.ws");
    }

    #[test]
    fn base_overrides_are_normalised_and_default_to_production() {
        let d = DEFAULT_BINANCE_FUTURES_BASE;
        assert_eq!(base_or_default(None, d), "https://fapi.binance.com");
        assert_eq!(base_or_default(Some("  ".into()), d), d);
        assert_eq!(
            base_or_default(Some(" https://testnet.binancefuture.com/ ".into()), d),
            "https://testnet.binancefuture.com"
        );
    }

    #[test]
    fn the_idle_budget_defaults_to_twelve_hours_and_is_clamped() {
        // The default is the documented one, garbage falls back to it, and both
        // ends are clamped: a 0 would lock the vault before the first
        // credential read, and an unbounded value would let a typo mean
        // "never lock" while looking like configuration.
        assert_eq!(idle_minutes_or_default(None), 720);
        assert_eq!(idle_minutes_or_default(Some("  ".into())), 720);
        assert_eq!(idle_minutes_or_default(Some("soon".into())), 720);
        assert_eq!(idle_minutes_or_default(Some(" 5 ".into())), 5);
        assert_eq!(
            idle_minutes_or_default(Some("0".into())),
            VAULT_IDLE_MINUTES_MIN
        );
        assert_eq!(
            idle_minutes_or_default(Some("99999".into())),
            VAULT_IDLE_MINUTES_MAX
        );
    }

    #[test]
    fn desk_ids_are_unique_per_installation() {
        // A constant here would hand every user on earth the same desk
        // identity. For a pairing system that is not cosmetic.
        assert_ne!(generate_desk_id(), generate_desk_id());
        assert!(generate_desk_id().starts_with("desk-"));
    }

    #[test]
    fn a_generated_desk_id_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("aleph-desk-{}", uuid::Uuid::new_v4()));
        let first = desk_id(&dir);
        let second = desk_id(&dir);
        assert_eq!(first, second, "the phone must find the same desk tomorrow");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
