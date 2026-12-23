//! The dry run's report: per step pass/fail with timestamps, exchange order
//! ids, read-back values and error codes. Saved locally as JSON plus a plain
//! text summary. Never key material: every string is redacted against the
//! key, secret and passphrase before it is saved or returned.

use serde::{Deserialize, Serialize};

use crate::exchange::model::BinanceKeyCheckError as XErr;
use crate::exchange::venue::ccxt::ResolvedEndpoint;

/// One check inside a step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

/// One step of the run (`n` 1 to 10; the cleanup is 0).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct StepRecord {
    pub n: u8,
    pub id: String,
    pub passed: bool,
    pub started_ms: u64,
    pub finished_ms: u64,
    /// Exchange order ids (fills, stops) this step sent or read.
    pub order_ids: Vec<String>,
    /// What was read back, in order (name, value).
    pub read_back: Vec<(String, String)>,
    pub checks: Vec<Check>,
    /// The exchange's error, with its code.
    pub error: Option<String>,
}

impl StepRecord {
    pub fn start(n: u8, id: &str, now: u64) -> Self {
        Self { n, id: id.into(), started_ms: now, ..Self::default() }
    }

    pub fn finish(&mut self, passed: bool, now: u64) {
        self.passed = passed && self.checks.iter().all(|c| c.passed);
        self.finished_ms = now;
    }

    /// Records a check; returns whether it passed.
    pub fn check(&mut self, name: &str, passed: bool, detail: impl Into<String>) -> bool {
        self.checks.push(Check { name: name.into(), passed, detail: detail.into() });
        passed
    }

    /// Records a failed call with the exchange's error; returns false.
    pub fn fail_err(&mut self, name: &str, e: &XErr) -> bool {
        let text = super::err_text(e);
        self.error = Some(text.clone());
        self.check(name, false, text)
    }

    pub fn read(&mut self, name: &str, value: impl Into<String>) {
        self.read_back.push((name.into(), value.into()));
    }

    pub fn order(&mut self, id: impl Into<String>) {
        self.order_ids.push(id.into());
    }

    fn redact(&mut self, secrets: &[&str]) {
        let r = |s: &mut String| *s = redact_text(s, secrets);
        r(&mut self.id);
        self.order_ids.iter_mut().for_each(r);
        for (k, v) in &mut self.read_back {
            r(k);
            r(v);
        }
        for c in &mut self.checks {
            r(&mut c.name);
            r(&mut c.detail);
        }
        if let Some(e) = &mut self.error {
            r(e);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DryRunReport {
    pub venue: String,
    pub symbol: String,
    pub app_version: String,
    pub started_ms: u64,
    pub finished_ms: u64,
    /// Where the venue's client sent every request (checked before the run).
    pub endpoint: Option<EndpointRecord>,
    pub qty: f64,
    pub price_at_start: f64,
    pub passed: bool,
    pub steps: Vec<StepRecord>,
    /// Present when a failure made the run close what it opened.
    pub cleanup: Option<StepRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EndpointRecord {
    pub hosts: Vec<String>,
    pub simulated_header: bool,
    pub sandbox_option: bool,
}

impl DryRunReport {
    pub fn new(venue: &str, symbol: &str, app_version: &str, endpoint: ResolvedEndpoint, now: u64) -> Self {
        Self {
            venue: venue.into(),
            symbol: symbol.into(),
            app_version: app_version.into(),
            started_ms: now,
            endpoint: Some(EndpointRecord { hosts: endpoint.hosts, simulated_header: endpoint.simulated_header, sandbox_option: endpoint.sandbox_option }),
            ..Self::default()
        }
    }

    /// The step that failed first, if any.
    pub fn failed_step(&self) -> Option<&StepRecord> {
        self.steps.iter().find(|s| !s.passed)
    }

    /// Removes every occurrence of each secret (key, secret, passphrase)
    /// from every string of the report.
    pub fn redact(&mut self, secrets: &[&str]) {
        self.venue = redact_text(&self.venue, secrets);
        if let Some(e) = &mut self.endpoint {
            e.hosts.iter_mut().for_each(|h| *h = redact_text(h, secrets));
        }
        self.steps.iter_mut().for_each(|s| s.redact(secrets));
        if let Some(c) = &mut self.cleanup {
            c.redact(secrets);
        }
    }

    /// The plain text summary saved beside the JSON.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let verdict = if self.passed { "PASSED" } else { "FAILED" };
        out.push_str(&format!("ribqa bot venue dry run: {} {} {verdict}\n", self.venue, self.symbol));
        out.push_str(&format!("app {}  started {}  finished {}\n", self.app_version, iso(self.started_ms), iso(self.finished_ms)));
        if let Some(e) = &self.endpoint {
            let mut sw = Vec::new();
            if e.simulated_header {
                sw.push("x-simulated-trading: 1");
            }
            if e.sandbox_option {
                sw.push("demo mode (PAPTRADING)");
            }
            out.push_str(&format!("endpoint {} {}\n", e.hosts.join(", "), sw.join(", ")));
        }
        out.push_str(&format!("leg size {} at price {}\n\n", self.qty, self.price_at_start));
        let mut write_step = |s: &StepRecord| {
            let label = if s.n == 0 { "cleanup".to_string() } else { format!("{}. {}", s.n, s.id) };
            out.push_str(&format!("{label:<16} {}  {}\n", if s.passed { "PASS" } else { "FAIL" }, iso(s.started_ms)));
            for c in &s.checks {
                out.push_str(&format!("    [{}] {}: {}\n", if c.passed { "ok" } else { "XX" }, c.name, c.detail));
            }
            for (k, v) in &s.read_back {
                out.push_str(&format!("    read {k}: {v}\n"));
            }
            if !s.order_ids.is_empty() {
                out.push_str(&format!("    orders: {}\n", s.order_ids.join(", ")));
            }
            if let Some(e) = &s.error {
                out.push_str(&format!("    error: {e}\n"));
            }
        };
        for s in &self.steps {
            write_step(s);
        }
        if let Some(c) = &self.cleanup {
            write_step(c);
        }
        out.push_str(&format!("\n{} of {} steps passed\n", self.steps.iter().filter(|s| s.passed).count(), super::STEPS));
        if let Some(f) = self.failed_step() {
            out.push_str(&format!("first failure: step {} ({})\n", f.n, f.id));
        }
        out
    }
}

/// `s` with each non-empty secret replaced.
pub fn redact_text(s: &str, secrets: &[&str]) -> String {
    let mut out = s.to_string();
    for sec in secrets.iter().filter(|x| x.len() >= 4) {
        out = out.replace(sec, "[redacted]");
    }
    out
}

/// UTC time of `ms` as `2026-12-10T12:34:56Z` (no date crate needed).
pub fn iso(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// The report files of `venue` under `dir`: the latest JSON (read by the
/// app), and the dated JSON + summary kept for the release decision.
pub fn file_names(venue: &str, started_ms: u64) -> (String, String, String) {
    (format!("{venue}-latest.json"), format!("{venue}-{started_ms}.json"), format!("{venue}-{started_ms}.txt"))
}

pub fn save(dir: &std::path::Path, r: &DryRunReport) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(r).map_err(std::io::Error::other)?;
    let (latest, dated, text) = file_names(&r.venue, r.started_ms);
    std::fs::write(dir.join(dated), &json)?;
    std::fs::write(dir.join(text), r.summary())?;
    std::fs::write(dir.join(latest), &json)
}

pub fn load_latest(dir: &std::path::Path, venue: &str) -> Option<DryRunReport> {
    let raw = std::fs::read_to_string(dir.join(file_names(venue, 0).0)).ok()?;
    serde_json::from_str(&raw).ok()
}
