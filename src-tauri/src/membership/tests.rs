//! Membership session tests against a local scripted HTTP server. Nothing here
//! reaches ribqa.com, and the keychain is the per-thread test double in
//! `session::store` — never the user's real entry.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use super::model::{health_from_billing, AuthUser, BillingStatus, MembershipHealth, PersistedSession, Session};
use super::session::{load_persisted_session, persist_session};
use super::MembershipManager;

/// (method, path, bearer, body) -> (status, json body)
type Handler = dyn Fn(&str, &str, &str, &str) -> (u16, String) + Send + Sync;

/// Serves `handler` on 127.0.0.1; returns the base URL. One request per
/// connection, `Connection: close`, so the client never reuses a socket.
fn serve(handler: Arc<Handler>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let handler = handler.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or_default().to_string();
                let path = parts.next().unwrap_or_default().to_string();
                let (mut len, mut bearer) = (0usize, String::new());
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h == "\r\n" || h.is_empty() {
                        break;
                    }
                    let lower = h.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    if lower.starts_with("authorization:") {
                        bearer = h["authorization:".len()..]
                            .trim()
                            .trim_start_matches("Bearer ")
                            .to_string();
                    }
                }
                let mut body = vec![0u8; len];
                let _ = reader.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).to_string();
                let (status, out) = handler(&method, &path, &bearer, &body);
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                    out.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    format!("http://{addr}")
}

const ACTIVE: &str = r#"{"tier":"aleph","status":"active","current_period_end":null,"cancel_at_period_end":false}"#;

fn user() -> AuthUser {
    AuthUser {
        id: "u1".into(),
        email: "member@example.test".into(),
        tier: "aleph".into(),
        role: "user".into(),
        display_name: String::new(),
    }
}

fn signed_in(base: String, access: &str, refresh: &str, expires: Option<Instant>) -> MembershipManager {
    let m = MembershipManager::with_base(base);
    {
        let mut g = m.state.lock().unwrap();
        g.session = Some(Session {
            access_token: access.into(),
            refresh_token: refresh.into(),
            user: user(),
            access_expires: expires,
        });
        g.last_status = Some(BillingStatus {
            tier: "aleph".into(),
            status: "active".into(),
            current_period_end: None,
            cancel_at_period_end: false,
            free_access: false,
        });
    }
    m
}

/// A server that rotates refresh tokens the way Sentinel does: `old-refresh`
/// works exactly once, and billing accepts only the new access token.
fn rotating_server(refresh_calls: Arc<AtomicUsize>) -> String {
    let used = Arc::new(StdMutex::new(false));
    serve(Arc::new(move |_m, path, bearer, body| {
        if path.starts_with("/api/v1/billing/status") {
            return if bearer == "new-access" {
                (200, ACTIVE.into())
            } else {
                (401, r#"{"error":"expired"}"#.into())
            };
        }
        if path.starts_with("/api/v1/auth/refresh") {
            refresh_calls.fetch_add(1, Ordering::SeqCst);
            // Long enough that two callers really overlap.
            std::thread::sleep(Duration::from_millis(150));
            let mut used = used.lock().unwrap();
            if body.contains("old-refresh") && !*used {
                *used = true;
                return (
                    200,
                    r#"{"access_token":"new-access","refresh_token":"new-refresh","expires_in":7200}"#
                        .into(),
                );
            }
            return (401, r#"{"error":"Invalid or expired refresh token"}"#.into());
        }
        (404, "{}".into())
    }))
}

#[test]
fn two_callers_hitting_401_together_spend_the_refresh_token_once() {
    // The UI's membership poll and the signal stream's 401 handler both call
    // refresh_status; with rotation, a second refresh must not present the
    // retired token (a rejection would sign the user out).
    let calls = Arc::new(AtomicUsize::new(0));
    let base = rotating_server(calls.clone());
    let m = signed_in(base, "old-access", "old-refresh", None);

    let (a, b) = tauri::async_runtime::block_on(async {
        tokio::join!(m.refresh_status(), m.refresh_status())
    });
    assert!(a.is_ok(), "first caller: {a:?}");
    assert!(b.is_ok(), "second caller: {b:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "refresh token spent twice");
    assert_eq!(m.access_token().as_deref(), Some("new-access"));
    assert!(m.view().active);
}

#[test]
fn a_refused_refresh_ends_the_session_instead_of_keeping_it_active() {
    // Revoked session: billing says 401, refresh says 401. The session and
    // its cached "active" billing status must go, or the trade gate would stay
    // open on a dead session.
    let base = serve(Arc::new(|_m, path, _b, _body| {
        if path.starts_with("/api/v1/auth/refresh") {
            (401, r#"{"error":"Invalid or expired refresh token"}"#.into())
        } else {
            (401, r#"{"error":"expired"}"#.into())
        }
    }));
    let m = signed_in(base, "dead-access", "dead-refresh", None);
    persist_session(&PersistedSession::from_session("dead-refresh".into(), &user()));

    let r = tauri::async_runtime::block_on(m.refresh_status());
    assert!(r.is_err());
    let view = m.view();
    assert!(!view.active, "gate stayed open on a revoked session");
    assert!(!view.authenticated);
    assert!(m.access_token().is_none());
    assert!(load_persisted_session().is_none(), "dead refresh token kept");
}

#[test]
fn a_refresh_that_cannot_reach_the_server_keeps_the_session() {
    // Network trouble is not a sign-out.
    let base = serve(Arc::new(|_m, path, _b, _body| {
        if path.starts_with("/api/v1/auth/refresh") {
            (503, r#"{"error":"down"}"#.into())
        } else {
            (401, r#"{"error":"expired"}"#.into())
        }
    }));
    let m = signed_in(base, "old-access", "old-refresh", None);
    assert!(tauri::async_runtime::block_on(m.refresh_status()).is_err());
    assert!(m.view().authenticated, "signed out over a 503");
    assert_eq!(m.access_token().as_deref(), Some("old-access"));
    // The access token only ran out; the server refused nothing. The last
    // status stands and is asked for again.
    assert!(m.view().active, "Live blocked over a 503");
    assert!(m.status_wanted());
}

// Cloudflare in front of the server answers 403 with an HTML page.
#[test]
fn an_html_403_on_refresh_does_not_sign_the_user_out() {
    let base = serve(Arc::new(|_m, path, _b, _body| {
        if path.starts_with("/api/v1/auth/refresh") {
            (403, "<!DOCTYPE html><title>Attention Required! | Cloudflare</title>".into())
        } else {
            (401, r#"{"error":"expired"}"#.into())
        }
    }));
    let m = signed_in(base.clone(), "old-access", "old-refresh", None);
    persist_session(&PersistedSession::from_session("old-refresh".into(), &user()));
    assert!(tauri::async_runtime::block_on(m.refresh_status()).is_err());
    assert!(m.view().authenticated && !m.view().session_ended);
    // The same at launch: the saved session is kept for the next try.
    let m = MembershipManager::with_base(base);
    let v = tauri::async_runtime::block_on(m.restore());
    assert!(v.resume_pending && !v.session_ended);
    assert!(load_persisted_session().is_some());
}

#[test]
fn only_a_401_or_the_servers_own_error_body_rejects_a_refresh() {
    use super::client::refresh_rejected;
    assert!(refresh_rejected(401, ""));
    assert!(refresh_rejected(403, r#"{"error":"Account suspended"}"#));
    assert!(refresh_rejected(400, r#"{"error":"Invalid refresh token"}"#));
    for body in ["<html>403</html>", "", "{}", r#"{"error":""}"#, r#"{"cloudflare_error":true,"status":403}"#] {
        assert!(!refresh_rejected(403, body), "{body}");
        assert!(!refresh_rejected(400, body), "{body}");
    }
    assert!(!refresh_rejected(500, r#"{"error":"down"}"#));
    assert!(!refresh_rejected(429, r#"{"error":"slow down"}"#));
}

#[test]
fn a_billing_read_that_failed_at_launch_is_wanted_again_until_it_answers() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let base = serve(Arc::new(move |_m, path, _b, _body| {
        if path.starts_with("/api/v1/billing/status") {
            return if seen.fetch_add(1, Ordering::SeqCst) == 0 { (502, "<html>".into()) } else { (200, ACTIVE.into()) };
        }
        if path.starts_with("/api/v1/auth/refresh") {
            return (200, r#"{"access_token":"a","refresh_token":"r","expires_in":7200}"#.into());
        }
        (200, r#"{"id":"u1","email":"member@example.test","tier":"aleph","role":"user","display_name":""}"#.into())
    }));
    let m = MembershipManager::with_base(base);
    assert!(!m.status_wanted(), "no session, nothing to ask for");
    persist_session(&PersistedSession::from_session("old".into(), &user()));
    let v = tauri::async_runtime::block_on(m.restore());
    assert!(v.authenticated && !v.active);
    assert!(m.status_wanted());
    tauri::async_runtime::block_on(m.refresh_status()).unwrap();
    assert!(m.view().active && !m.status_wanted());
}

#[test]
fn a_billing_answer_for_an_account_that_left_is_not_kept() {
    let m = signed_in("http://127.0.0.1:9".into(), "a", "r", None);
    m.state.lock().unwrap().last_status = None;
    let active: BillingStatus = serde_json::from_str(ACTIVE).unwrap();
    m.store_status("someone@example.test", active.clone());
    assert!(!m.view().active);
    m.store_status(&user().email, active);
    assert!(m.view().active);
}

#[test]
fn membership_retries_back_off_to_five_minutes() {
    let s: Vec<u64> = [1, 2, 3, 4, 5, 6, 7, 8, 40].map(|n| super::retry_wait(n).as_secs()).to_vec();
    assert_eq!(s, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
}

#[test]
fn an_access_token_about_to_expire_is_refreshed_before_use() {
    // Before, nothing refreshed the token until some request had already
    // failed with 401; long-lived users (relay socket, precheck feeds) kept
    // presenting the dead token.
    let calls = Arc::new(AtomicUsize::new(0));
    let base = rotating_server(calls.clone());
    let m = signed_in(
        base,
        "old-access",
        "old-refresh",
        Some(Instant::now() + Duration::from_secs(30)),
    );
    let t = tauri::async_runtime::block_on(m.fresh_access_token());
    assert_eq!(t.as_deref(), Some("new-access"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // Now an hour of life left: no refresh.
    let t = tauri::async_runtime::block_on(m.fresh_access_token());
    assert_eq!(t.as_deref(), Some("new-access"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_second_401_on_an_already_replaced_token_does_not_refresh_again() {
    let calls = Arc::new(AtomicUsize::new(0));
    let base = rotating_server(calls.clone());
    let m = signed_in(base, "old-access", "old-refresh", None);
    let first = tauri::async_runtime::block_on(m.refresh_after_unauthorized("old-access"));
    let late = tauri::async_runtime::block_on(m.refresh_after_unauthorized("old-access"));
    assert!(first && late);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn an_offline_launch_does_not_delete_the_saved_session() {
    // Port 9 on loopback: nothing listens, the refresh cannot be sent.
    let m = MembershipManager::with_base("http://127.0.0.1:9".into());
    persist_session(&PersistedSession::from_session("keep-me".into(), &user()));
    let view = tauri::async_runtime::block_on(m.restore());
    assert!(!view.authenticated);
    assert_eq!(
        load_persisted_session().map(|p| p.refresh_token).as_deref(),
        Some("keep-me"),
        "one start without network signed the user out for good"
    );
}

#[test]
fn a_refused_launch_refresh_deletes_the_saved_session() {
    let base = serve(Arc::new(|_m, _p, _b, _body| {
        (401, r#"{"error":"Invalid or expired refresh token"}"#.into())
    }));
    let m = MembershipManager::with_base(base);
    persist_session(&PersistedSession::from_session("revoked".into(), &user()));
    let view = tauri::async_runtime::block_on(m.restore());
    assert!(!view.authenticated);
    assert!(load_persisted_session().is_none());
}

/// A 2FA account the way Sentinel answers it: the password gives a challenge,
/// `123456` signs in, any other code is wrong, an unknown challenge has ended.
fn two_factor_server() -> String {
    serve(Arc::new(|_m, path, _b, body| {
        if path.starts_with("/api/v1/billing/status") {
            return (200, ACTIVE.into());
        }
        if path == "/api/v1/auth/login" {
            return (200, r#"{"two_factor_required":true,"challenge":"chal-1","expires_in":300}"#.into());
        }
        if path != "/api/v1/auth/login/2fa" || !body.contains("chal-1") || body.contains("ended") {
            return (401, r#"{"error":"Sign-in expired. Enter your password again"}"#.into());
        }
        if !body.contains("123456") {
            return (401, r#"{"error":"Invalid code"}"#.into());
        }
        (200, r#"{"access_token":"a","refresh_token":"r","expires_in":7200,
            "user":{"id":"1","email":"e","tier":"aleph","role":"user","display_name":""}}"#.into())
    }))
}

#[test]
fn a_two_factor_account_signs_in_with_password_then_code() {
    let m = MembershipManager::with_base(two_factor_server());
    let step = tauri::async_runtime::block_on(m.login("e", "p")).unwrap();
    assert!(step.two_factor_pending && !step.authenticated && !step.active);
    assert!(m.access_token().is_none(), "the password alone must not open a session");
    let wrong = tauri::async_runtime::block_on(m.login_code("000000")).unwrap_err();
    assert_eq!(wrong, super::client::TWO_FACTOR_WRONG_CODE);
    assert!(m.view().two_factor_pending, "a wrong code can be retried");
    let done = tauri::async_runtime::block_on(m.login_code(" 123456 ")).unwrap();
    assert!(done.authenticated && done.active && !done.two_factor_pending);
    assert_eq!(load_persisted_session().map(|p| p.refresh_token).as_deref(), Some("r"));
}

#[test]
fn an_ended_challenge_goes_back_to_the_password() {
    let m = MembershipManager::with_base(two_factor_server());
    let none = tauri::async_runtime::block_on(m.login_code("123456")).unwrap_err();
    assert_eq!(none, super::client::TWO_FACTOR_EXPIRED);
    tauri::async_runtime::block_on(m.login("e", "p")).unwrap();
    let ended = tauri::async_runtime::block_on(m.login_code("ended")).unwrap_err();
    assert_eq!(ended, super::client::TWO_FACTOR_EXPIRED);
    assert!(!m.view().two_factor_pending);
}

#[test]
fn a_code_step_without_network_keeps_the_challenge() {
    let m = MembershipManager::with_base("http://127.0.0.1:9".into());
    m.set_pending(Some("chal-1".into()));
    let e = tauri::async_runtime::block_on(m.login_code("123456")).unwrap_err();
    assert_eq!(e, "sentinelUnreachable");
    assert!(m.view().two_factor_pending);
}

#[test]
fn a_challenge_without_its_token_is_not_a_code_step() {
    use super::client::{parse_login_body, LoginStep};
    assert!(parse_login_body(r#"{"two_factor_required":true}"#).is_err());
    let ok = r#"{"access_token":"a","refresh_token":"r","expires_in":7200,
        "user":{"id":"1","email":"e","tier":"aleph","role":"user","display_name":""}}"#;
    assert!(matches!(parse_login_body(ok), Ok(LoginStep::Done(r)) if r.expires_in == Some(7200)));
}

#[test]
fn error_responses_become_stable_codes() {
    use super::client::error_code;
    assert_eq!(
        error_code(401, r#"{"error":"invalid credentials"}"#),
        "serverRejected|invalid credentials"
    );
    assert_eq!(error_code(503, "<html>bad gateway</html>"), "requestFailed|503");
    assert_eq!(error_code(500, r#"{"error":"  "}"#), "requestFailed|500");
}

// Launch calls restore twice at once (two mounts). The second call must not
// refresh with the token the first just retired, get 401, and delete the
// session the first one saved: that signed the user out on every launch.
#[test]
fn two_concurrent_launch_restores_keep_the_session() {
    let calls = Arc::new(AtomicUsize::new(0));
    let base = rotating_server(calls.clone());
    let m = Arc::new(MembershipManager::with_base(base));
    persist_session(&PersistedSession::from_session("old-refresh".into(), &user()));
    // Same thread (the test keychain is thread-local), truly concurrent.
    let (a, b) = tauri::async_runtime::block_on(async { tokio::join!(m.restore(), m.restore()) });
    assert!(a.authenticated && b.authenticated, "a concurrent launch restore signed the user out");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the retired refresh token was sent again");
    assert_eq!(
        load_persisted_session().map(|p| p.refresh_token).as_deref(),
        Some("new-refresh")
    );
}

// Two processes share the keychain entry (an installed app beside a dev or
// test build). When the other one rotates the refresh token, ours is retired:
// the refresh must adopt the newer saved token instead of signing everyone out.
#[test]
fn a_token_rotated_by_another_process_is_adopted_not_a_sign_out() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let base = serve(Arc::new(move |_m, path, _bearer, body| {
        if path.starts_with("/api/v1/auth/refresh") {
            seen.fetch_add(1, Ordering::SeqCst);
            return if body.contains("other-refresh") {
                (200, r#"{"access_token":"a3","refresh_token":"r3","expires_in":7200}"#.into())
            } else {
                (401, r#"{"error":"Invalid or expired refresh token"}"#.into())
            };
        }
        (404, "{}".into())
    }));
    let m = signed_in(base, "old-access", "old-refresh", None);
    persist_session(&PersistedSession::from_session("other-refresh".into(), &user()));
    let ok = tauri::async_runtime::block_on(m.refresh_after_unauthorized("old-access"));
    assert!(ok, "signed out although another process held a valid token");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(m.access_token().as_deref(), Some("a3"));
    assert_eq!(load_persisted_session().map(|p| p.refresh_token).as_deref(), Some("r3"));
}

#[test]
fn the_view_says_when_the_membership_was_last_read_and_forgets_it_on_sign_out() {
    let base = serve(Arc::new(|_m, path, _b, _body| {
        if path.starts_with("/api/v1/billing/status") {
            (200, r#"{"tier":"aleph","status":"active","current_period_end":null,"cancel_at_period_end":false}"#.into())
        } else {
            (404, "{}".into())
        }
    }));
    let m = signed_in(base, "access", "refresh", None);
    assert!(m.view().checked_at_ms.is_none(), "never read yet");
    let view = tauri::async_runtime::block_on(m.refresh_status()).unwrap();
    assert!(view.checked_at_ms.is_some_and(|t| t > 1_700_000_000_000));
    assert_eq!(view.billing_status.as_deref(), Some("active"));
    assert!(!view.admin);
    assert!(view.current_period_end.is_none());
    m.logout();
    let out = m.view();
    assert!(out.checked_at_ms.is_none() && out.billing_status.is_none());
}

/// The server's free period (EDGE_FREE_ACCESS): today it answers
/// `free_beta` / `active`; a later answer may keep tier `free` and only say
/// `free_access: true`. Both open the desk; plain free/none still does not.
#[test]
fn free_access_opens_the_desk_whatever_the_tier_says() {
    let parse = |body: &str| serde_json::from_str::<BillingStatus>(body).unwrap();
    let today = parse(r#"{"cancel_at_period_end":false,"current_period_end":null,"free_access":true,"free_access_until":null,"status":"active","tier":"free_beta"}"#);
    assert!(matches!(health_from_billing(&today), MembershipHealth::Active));
    let later = parse(r#"{"tier":"free","status":"none","current_period_end":null,"cancel_at_period_end":false,"free_access":true}"#);
    assert!(matches!(health_from_billing(&later), MembershipHealth::Active));
    // Unchanged: free/none without free access stays locked, also when the
    // field is absent (an older server) or false.
    let locked = parse(r#"{"tier":"free","status":"none","current_period_end":null,"cancel_at_period_end":false}"#);
    assert!(!locked.free_access);
    assert!(matches!(health_from_billing(&locked), MembershipHealth::Inactive));
    let off = parse(r#"{"tier":"free","status":"none","current_period_end":null,"cancel_at_period_end":false,"free_access":false}"#);
    assert!(matches!(health_from_billing(&off), MembershipHealth::Inactive));
    // A paid plan keeps its own rule.
    let paid = parse(ACTIVE);
    assert!(matches!(health_from_billing(&paid), MembershipHealth::Active));
}

#[test]
fn a_session_the_server_ended_says_so_until_the_next_sign_in_or_out() {
    let refuse = || serve(Arc::new(|_m, _p, _b, _body| (401, r#"{"error":"expired"}"#.into())));
    // While the app runs.
    let m = signed_in(refuse(), "dead-access", "dead-refresh", None);
    let _ = tauri::async_runtime::block_on(m.refresh_status());
    let v = m.view();
    assert!(v.session_ended && !v.authenticated && !v.active);
    m.logout();
    assert!(!m.view().session_ended);
    // At launch.
    let m = MembershipManager::with_base(refuse());
    persist_session(&PersistedSession::from_session("revoked".into(), &user()));
    assert!(tauri::async_runtime::block_on(m.restore()).session_ended);
    // Signing out by hand is not an ended session.
    let m = signed_in(refuse(), "a", "r", None);
    m.logout();
    assert!(!m.view().session_ended && !m.view().resume_pending);
}

#[test]
fn an_offline_launch_resumes_the_session_once_the_server_answers() {
    let m = MembershipManager::with_base("http://127.0.0.1:9".into());
    persist_session(&PersistedSession::from_session("old-refresh".into(), &user()));
    let v = tauri::async_runtime::block_on(m.restore());
    assert!(v.resume_pending && !v.session_ended && !v.authenticated && !v.active);
    m.state.lock().unwrap().base_url = rotating_server(Arc::new(AtomicUsize::new(0)));
    let v = tauri::async_runtime::block_on(m.restore());
    assert!(v.authenticated && v.active && !v.resume_pending);
}

#[test]
fn a_launch_without_an_account_sends_nothing() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let base = serve(Arc::new(move |_m, _p, _b, _body| {
        seen.fetch_add(1, Ordering::SeqCst);
        (200, "{}".into())
    }));
    let m = MembershipManager::with_base(base);
    let v = tauri::async_runtime::block_on(async {
        let v = m.restore().await;
        let _ = m.refresh_status().await;
        assert!(m.fresh_access_token().await.is_none());
        assert!(!m.refresh_after_unauthorized("x").await);
        v
    });
    assert!(!v.authenticated && !v.session_ended && !v.resume_pending);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn back_from_the_code_step_drops_the_challenge() {
    let m = MembershipManager::with_base(two_factor_server());
    tauri::async_runtime::block_on(m.login("e", "p")).unwrap();
    assert!(!m.cancel_code().two_factor_pending);
    assert!(!m.view().two_factor_pending);
}
