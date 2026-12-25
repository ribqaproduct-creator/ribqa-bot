//! Sentinel membership: real ribqa.com auth + billing gate.
//!
//! No real order is placed unless `MembershipView.active` is true; paper bots
//! need no account (`bot::account_gate`). Any doubt — signed out, network
//! error, unfetched status — resolves to *not active* (fail-safe). The state mutex is never held across
//! an `.await`; tokens are cloned out, the request runs, then results are
//! stored. The only lock held across a request is `refresh_gate`, an async
//! mutex that makes token refresh single-flight.

mod client;
mod commands;
pub mod model;
mod session;

pub use commands::{
    membership_cancel_code, membership_login, membership_login_code, membership_logout, membership_refresh, membership_restore, membership_status,
};

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::Client;

use client::{ClientError, LoginStep, RefreshError};
use model::{
    health_from_billing, BillingStatus, LoginResponse, MembershipHealth, MembershipView, PersistedSession, Session,
};
use session::{clear_persisted_session, load_persisted_session, persist_session};

// The host comes from `app::endpoints` (rule 1 there); this module keeps no
// default or env lookup of its own.

/// An access token this close to its expiry is refreshed before use, so a
/// request never leaves with a token that dies in flight.
const REFRESH_AHEAD: Duration = Duration::from_secs(120);

struct MemState {
    base_url: String,
    session: Option<Session>,
    last_status: Option<BillingStatus>,
    /// When `last_status` was read from the server (UNIX ms).
    checked_at_ms: Option<i64>,
    /// A password step the server answered with a two-factor challenge.
    pending_challenge: Option<String>,
    /// The access token was refused and a new one could not be fetched: the
    /// last billing status stands, and `spawn` asks again.
    recheck: bool,
    /// See `MembershipView::session_ended`.
    session_ended: bool,
    /// See `MembershipView::resume_pending`.
    resume_pending: bool,
}

/// Stores a billing status read (or its absence) with the time it was read.
fn set_status(g: &mut MemState, status: Option<BillingStatus>) {
    g.checked_at_ms = status.as_ref().map(|_| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    });
    g.last_status = status;
    g.recheck = false;
}

/// How often `spawn` looks whether the membership still has to be read.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// The longest wait between two reads that failed.
const RETRY_MAX: Duration = Duration::from_secs(300);

/// The wait after `failures` failed reads in a row (pure): 5 s, doubling, at
/// most 5 minutes.
pub fn retry_wait(failures: u32) -> Duration {
    CHECK_EVERY.saturating_mul(1u32 << failures.saturating_sub(1).min(8)).min(RETRY_MAX)
}

/// Reads the billing status again, with back-off, while a session exists and
/// its status is unknown. Without this, one failed read at launch kept real
/// money blocked until the user pressed Refresh.
pub fn spawn(app: &tauri::AppHandle) {
    use tauri::Manager;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut failures = 0u32;
        let mut last = Instant::now();
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            let mgr = app.state::<MembershipManager>();
            if !mgr.status_wanted() {
                failures = 0;
                continue;
            }
            if failures > 0 && last.elapsed() < retry_wait(failures) {
                continue;
            }
            let _ = mgr.refresh_status().await;
            failures += 1;
            last = Instant::now();
        }
    });
}

/// Tauri-managed membership state.
pub struct MembershipManager {
    client: Client,
    state: Mutex<MemState>,
    /// Single-flight gate for `/auth/refresh`. The server ROTATES the refresh
    /// token on every use, so two refreshes racing with the same token (the UI
    /// poll and the signal stream's 401 handler, say) left the loser holding a
    /// token the server had already retired. Held across the request on
    /// purpose; it is an async mutex, unlike `state`.
    refresh_gate: tokio::sync::Mutex<()>,
}

/// `expires_in` (seconds) as a deadline on the monotonic clock.
fn expiry_from(expires_in: Option<u64>) -> Option<Instant> {
    expires_in.map(|secs| Instant::now() + Duration::from_secs(secs))
}

impl MembershipManager {
    pub fn new() -> Self {
        Self::with_base(crate::app::endpoints::api_base())
    }

    fn with_base(base: String) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            state: Mutex::new(MemState {
                base_url: base,
                session: None,
                last_status: None,
                checked_at_ms: None,
                pending_challenge: None,
                recheck: false,
                session_ended: false,
                resume_pending: false,
            }),
            refresh_gate: tokio::sync::Mutex::new(()),
        }
    }

    fn base(&self) -> String {
        self.state
            .lock()
            .expect("membership mutex")
            .base_url
            .clone()
    }

    /// The Sentinel API base URL. Used by other subsystems (e.g. the signal
    /// client) that authenticate against the same host.
    pub fn base_url(&self) -> String {
        self.base()
    }

    /// The current access token, if signed in. Never crosses IPC — only
    /// consumed Rust-side by subsystems that need to call Sentinel on the
    /// user's behalf (e.g. opening the signal stream).
    ///
    /// Prefer `fresh_access_token` where the caller can await: this one hands
    /// out the token as stored, even if it expired a minute ago.
    pub fn access_token(&self) -> Option<String> {
        self.state
            .lock()
            .expect("membership mutex")
            .session
            .as_ref()
            .map(|s| s.access_token.clone())
    }

    /// The access token, refreshed first when it is known to expire within
    /// `REFRESH_AHEAD`. A refresh that could not reach the server hands back
    /// the stored token (it may still be accepted); a refresh the server
    /// refused signs the user out and this is `None`.
    pub async fn fresh_access_token(&self) -> Option<String> {
        let (access, refresh, due) = {
            let g = self.state.lock().expect("membership mutex");
            let s = g.session.as_ref()?;
            let due = s
                .access_expires
                .is_some_and(|at| at <= Instant::now() + REFRESH_AHEAD);
            (s.access_token.clone(), s.refresh_token.clone(), due)
        };
        if !due {
            return Some(access);
        }
        match self.refresh_tokens(&refresh).await {
            Ok(fresh) => Some(fresh),
            Err(RefreshError::Rejected) => None,
            Err(RefreshError::Unavailable(_)) => self.access_token(),
        }
    }

    /// A Sentinel route refused `rejected_access` with 401. Refreshes once
    /// (single-flight) and reports whether a NEW access token is now in place,
    /// so the caller knows a retry can succeed. If another caller already
    /// replaced the token, no second refresh is spent.
    pub async fn refresh_after_unauthorized(&self, rejected_access: &str) -> bool {
        let refresh = {
            let g = self.state.lock().expect("membership mutex");
            match g.session.as_ref() {
                Some(s) if s.access_token != rejected_access => return true,
                Some(s) => s.refresh_token.clone(),
                None => return false,
            }
        };
        self.refresh_tokens(&refresh).await.is_ok()
    }

    /// The one place `/auth/refresh` is called for a live session.
    ///
    /// `seen_refresh` is the refresh token the caller read. If the session
    /// moved on while this call waited for the gate, the other refresh's
    /// result is used instead of spending a retired token. A rejected refresh
    /// signs the user out — a dead session must not keep a stale "active"
    /// billing status driving the trade gate.
    async fn refresh_tokens(&self, seen_refresh: &str) -> Result<String, RefreshError> {
        let _gate = self.refresh_gate.lock().await;
        let base = {
            let g = self.state.lock().expect("membership mutex");
            match g.session.as_ref() {
                None => return Err(RefreshError::Rejected),
                Some(s) if s.refresh_token != seen_refresh => {
                    return Ok(s.access_token.clone());
                }
                Some(_) => g.base_url.clone(),
            }
        };
        // The keychain entry is shared by every process of this app (and the
        // installed one beside a dev build). If another process rotated the
        // token, ours is retired: adopt the newer saved one and try it once
        // instead of signing the user out of every copy.
        let mut sent = seen_refresh.to_string();
        let mut adopted = false;
        loop {
            match client::refresh(&self.client, &base, &sent).await {
                Ok(tokens) => {
                    let persisted = {
                        let mut g = self.state.lock().expect("membership mutex");
                        match g.session.as_mut() {
                            // Signed out (or signed in afresh) while the request
                            // was in flight: do not resurrect or overwrite it.
                            Some(s) if s.refresh_token == seen_refresh => {
                                s.access_token = tokens.access_token.clone();
                                s.refresh_token = tokens.refresh_token.clone();
                                s.access_expires = expiry_from(tokens.expires_in);
                                Some(PersistedSession::from_session(
                                    tokens.refresh_token.clone(),
                                    &s.user,
                                ))
                            }
                            _ => None,
                        }
                    };
                    return match persisted {
                        Some(p) => {
                            // Keychain write happens OUTSIDE the state lock
                            // (blocking OS call).
                            persist_session(&p);
                            Ok(tokens.access_token)
                        }
                        None => Err(RefreshError::Rejected),
                    };
                }
                Err(RefreshError::Rejected) => {
                    let saved = load_persisted_session().map(|p| p.refresh_token);
                    if let Some(newer) = saved.filter(|t| *t != sent && !adopted) {
                        sent = newer;
                        adopted = true;
                        continue;
                    }
                    let ended = {
                        let mut g = self.state.lock().expect("membership mutex");
                        let same = g
                            .session
                            .as_ref()
                            .is_some_and(|s| s.refresh_token == seen_refresh);
                        if same {
                            g.session = None;
                            g.session_ended = true;
                            set_status(&mut g, None);
                        }
                        same
                    };
                    // Only the token we sent is known dead.
                    if ended && load_persisted_session().is_some_and(|p| p.refresh_token == sent) {
                        clear_persisted_session();
                    }
                    return Err(RefreshError::Rejected);
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Authenticate, then fetch billing status (best-effort). Persists the
    /// refresh token so the next app launch can restore this session without
    /// asking for a password again.
    pub async fn login(&self, email: &str, password: &str) -> Result<MembershipView, String> {
        let base = self.base();
        self.set_pending(None);
        match client::login(&self.client, &base, email, password).await? {
            LoginStep::Done(resp) => Ok(self.open_session(&base, *resp).await),
            LoginStep::Challenge(c) => {
                self.set_pending(Some(c));
                Ok(self.view())
            }
        }
    }

    /// The two-factor step of a sign-in `login` left pending. A wrong code or
    /// a failed request keeps the challenge, so the user can try again; a
    /// challenge the server no longer holds sends them back to the password.
    pub async fn login_code(&self, code: &str) -> Result<MembershipView, String> {
        let base = self.base();
        let pending = {
            let g = self.state.lock().expect("membership mutex");
            g.pending_challenge.clone()
        };
        let Some(challenge) = pending else {
            return Err(client::TWO_FACTOR_EXPIRED.to_string());
        };
        match client::login_code(&self.client, &base, &challenge, code.trim()).await {
            Ok(resp) => {
                self.set_pending(None);
                Ok(self.open_session(&base, resp).await)
            }
            Err(e) => {
                if e == client::TWO_FACTOR_EXPIRED {
                    self.set_pending(None);
                }
                Err(e)
            }
        }
    }

    fn set_pending(&self, challenge: Option<String>) {
        self.state.lock().expect("membership mutex").pending_challenge = challenge;
    }

    /// Leaves the two-factor step (Back, or the dialog closed).
    pub fn cancel_code(&self) -> MembershipView {
        self.set_pending(None);
        self.view()
    }

    /// Stores the session the server issued and reads billing (best-effort).
    async fn open_session(&self, base: &str, resp: LoginResponse) -> MembershipView {
        let token = resp.access_token.clone();
        let email = resp.user.email.clone();
        persist_session(&PersistedSession::from_session(
            resp.refresh_token.clone(),
            &resp.user,
        ));
        {
            let mut g = self.state.lock().expect("membership mutex");
            g.session = Some(Session {
                access_token: resp.access_token,
                refresh_token: resp.refresh_token,
                user: resp.user,
                access_expires: expiry_from(resp.expires_in),
            });
            g.session_ended = false;
            g.resume_pending = false;
            set_status(&mut g, None);
        }
        // A read that failed leaves the status unknown; `spawn` tries again.
        if let Ok(status) = client::billing_status(&self.client, base, &token).await {
            self.store_status(&email, status);
        }
        self.view()
    }

    /// Whether a session waits for its billing status. Admins skip the
    /// subscription gate, so theirs is not chased.
    pub fn status_wanted(&self) -> bool {
        let g = self.state.lock().expect("membership mutex");
        g.session.as_ref().is_some_and(|s| !s.user.is_admin()) && (g.last_status.is_none() || g.recheck)
    }

    /// Stores a status the server answered for `email`, unless that account
    /// signed out (or another one signed in) while the read was on its way.
    fn store_status(&self, email: &str, status: BillingStatus) {
        let mut g = self.state.lock().expect("membership mutex");
        if g.session.as_ref().is_some_and(|s| s.user.email == email) {
            set_status(&mut g, Some(status));
        }
    }

    fn has_session(&self) -> bool {
        self.state.lock().expect("membership mutex").session.is_some()
    }

    /// Signed out, with why: `ended` (the server refused the saved session)
    /// or `pending` (the server was not reached; the session is kept).
    fn not_restored(&self, ended: bool, pending: bool) -> MembershipView {
        let mut g = self.state.lock().expect("membership mutex");
        g.session_ended |= ended;
        g.resume_pending = pending;
        build_view(&g)
    }

    /// Silently restores a session on app launch from the persisted refresh
    /// token, if any. Any failure (no persisted session, expired/revoked
    /// token, network error) leaves the user signed out. With no saved
    /// session nothing is sent.
    ///
    /// Only a refusal from the server deletes the saved session; an offline
    /// launch keeps it (`resume_pending`), and the UI calls this again until
    /// the server answers.
    pub async fn restore(&self) -> MembershipView {
        // Everything below runs under the refresh gate. Launch can call this
        // twice at once (two mounts); outside the gate, the second call would
        // refresh with the token the first had just retired, get 401, and
        // delete the new session.
        let _gate = self.refresh_gate.lock().await;
        if self.has_session() {
            return self.view();
        }
        let Some(persisted) = load_persisted_session() else {
            return self.not_restored(false, false);
        };
        let base = self.base();
        let tokens = match client::refresh(&self.client, &base, &persisted.refresh_token).await {
            Ok(tokens) => tokens,
            Err(RefreshError::Rejected) => {
                // Only the token we sent is known dead; a newer one saved
                // meanwhile (another process) is left alone.
                if load_persisted_session().is_some_and(|p| p.refresh_token == persisted.refresh_token) {
                    clear_persisted_session();
                }
                return self.not_restored(true, false);
            }
            Err(RefreshError::Unavailable(_)) => return self.not_restored(false, true),
        };
        // The user signed in by hand meanwhile: that session stands.
        if self.has_session() {
            return self.view();
        }
        // The rotated refresh token is saved FIRST: the old one is already
        // retired server-side, so losing this one (a crash during `me`) would
        // sign the user out on the next launch.
        persist_session(&PersistedSession::from_session(
            tokens.refresh_token.clone(),
            &persisted.user(),
        ));
        // The keychain copy is a file any local process can edit; the role
        // (admin skips the subscription gate) is re-read from the server. If
        // the server cannot say, the session continues as an ordinary member.
        let user = match client::me(&self.client, &base, &tokens.access_token).await {
            Ok(user) => user,
            Err(_) => {
                let mut user = persisted.user();
                user.role = String::new();
                user
            }
        };
        if self.has_session() {
            return self.view();
        }
        persist_session(&PersistedSession::from_session(
            tokens.refresh_token.clone(),
            &user,
        ));
        let access = tokens.access_token.clone();
        let email = user.email.clone();
        {
            let mut g = self.state.lock().expect("membership mutex");
            g.session_ended = false;
            g.resume_pending = false;
            g.session = Some(Session {
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                user,
                access_expires: expiry_from(tokens.expires_in),
            });
        }
        // A read that failed leaves the status unknown; `spawn` tries again.
        if let Ok(status) = client::billing_status(&self.client, &base, &access).await {
            self.store_status(&email, status);
        }
        self.view()
    }

    pub fn logout(&self) {
        let mut g = self.state.lock().expect("membership mutex");
        g.session = None;
        g.pending_challenge = None;
        g.session_ended = false;
        g.resume_pending = false;
        set_status(&mut g, None);
        drop(g);
        clear_persisted_session();
    }

    /// Re-fetch billing status, refreshing the access token once on 401.
    ///
    /// The cached billing status goes only when the server refuses: a refused
    /// refresh token (the session ends with it), or a 401 for a token it has
    /// just issued. The gate then reads "unknown" (not active). An access
    /// token that merely ran out while the server is out of reach proves
    /// nothing: the last status stands and `spawn` asks again.
    pub async fn refresh_status(&self) -> Result<MembershipView, String> {
        let (base, access, refresh_tok, email) = {
            let g = self.state.lock().expect("membership mutex");
            match g.session.as_ref() {
                Some(s) => (
                    g.base_url.clone(),
                    s.access_token.clone(),
                    s.refresh_token.clone(),
                    s.user.email.clone(),
                ),
                // `g` is held here: `self.view()` would lock it twice.
                None => return Ok(build_view(&g)),
            }
        };
        match client::billing_status(&self.client, &base, &access).await {
            Ok(status) => {
                self.store_status(&email, status);
                Ok(self.view())
            }
            Err(ClientError::Unauthorized) => self.refresh_and_retry(&base, &refresh_tok, &email).await,
            Err(e) => Err(e.into_message()),
        }
    }

    async fn refresh_and_retry(
        &self,
        base: &str,
        refresh_tok: &str,
        email: &str,
    ) -> Result<MembershipView, String> {
        let new_access = match self.refresh_tokens(refresh_tok).await {
            Ok(access) => access,
            Err(e) => {
                // Refused: `refresh_tokens` already ended the session.
                if matches!(e, RefreshError::Unavailable(_)) {
                    self.state.lock().expect("membership mutex").recheck = true;
                }
                return Err(e.into_message());
            }
        };
        match client::billing_status(&self.client, base, &new_access).await {
            Ok(status) => {
                self.store_status(email, status);
                Ok(self.view())
            }
            Err(e) => {
                if matches!(e, ClientError::Unauthorized) {
                    set_status(&mut self.state.lock().expect("membership mutex"), None);
                }
                Err(e.into_message())
            }
        }
    }

    pub fn view(&self) -> MembershipView {
        build_view(&self.state.lock().expect("membership mutex"))
    }

    /// Health-strip projection of membership state.
    pub fn health_state(&self) -> MembershipHealth {
        self.view().state
    }
}

impl Default for MembershipManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;

fn build_view(g: &MemState) -> MembershipView {
    let Some(session) = g.session.as_ref() else {
        return MembershipView {
            two_factor_pending: g.pending_challenge.is_some(),
            session_ended: g.session_ended,
            resume_pending: g.resume_pending,
            ..MembershipView::anonymous()
        };
    };
    let email = Some(session.user.email.clone());
    let display_name = Some(session.user.display_name.clone()).filter(|s| !s.is_empty());

    // Admins have full access — the subscription gate never applies to them
    // (they have no billing record, so billing/status would otherwise leave
    // them stuck at "unknown"/"inactive").
    if session.user.is_admin() {
        let tier = if session.user.tier.is_empty() {
            "admin".to_string()
        } else {
            session.user.tier.clone()
        };
        return MembershipView {
            authenticated: true,
            active: true,
            state: MembershipHealth::Active,
            email,
            display_name,
            tier: Some(tier),
            current_period_end: None,
            cancel_at_period_end: false,
            admin: true,
            billing_status: g.last_status.as_ref().map(|b| b.status.clone()),
            checked_at_ms: g.checked_at_ms,
            two_factor_pending: false,
            session_ended: false,
            resume_pending: false,
        };
    }

    let (state, tier, period_end, cancel) = match g.last_status.as_ref() {
        Some(b) => (
            health_from_billing(b),
            Some(b.tier.clone()),
            b.current_period_end.clone().filter(|s| !s.is_empty()),
            b.cancel_at_period_end,
        ),
        None => (
            MembershipHealth::Unknown,
            Some(session.user.tier.clone()),
            None,
            false,
        ),
    };
    let active = matches!(state, MembershipHealth::Active | MembershipHealth::Expiring);
    MembershipView {
        authenticated: true,
        active,
        state,
        email,
        display_name,
        tier,
        current_period_end: period_end,
        cancel_at_period_end: cancel,
        admin: false,
        billing_status: g.last_status.as_ref().map(|b| b.status.clone()),
        checked_at_ms: g.checked_at_ms,
        two_factor_pending: false,
        session_ended: false,
        resume_pending: false,
    }
}
