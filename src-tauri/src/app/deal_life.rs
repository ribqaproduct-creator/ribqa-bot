//! Deal life (`deal_life`): what became of the paper farm's DCA deals that
//! stayed open for 1, 3, 7 and 14 days, open ones included. Counted on the
//! server and published at ribqa.com. Read-only: shown next to the age of an
//! open deal, never acted on.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const PATH: &str = "/downloads/aleph-edge/deal-life.json";
const CACHE_MS: u64 = 60 * 60_000;

fn url_on(base: &str) -> String {
    format!("{}{PATH}", base.trim_end_matches('/'))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DealMark {
    /// "long" or "short".
    pub side: String,
    /// The deals counted here stayed open longer than this.
    pub hours: u32,
    pub deals: u32,
    pub profit: u32,
    pub loss: u32,
    pub open: u32,
    /// Enough deals, coins and months to print shares (the server's rule).
    pub enough: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DealLife {
    pub data_end: String,
    /// "YYYY-MM": the first month counted.
    pub first_month: String,
    pub marks: Vec<DealMark>,
}

/// The file as it arrives: each mark read on its own.
#[derive(Deserialize)]
struct RawDealLife {
    data_end: String,
    first_month: String,
    marks: Vec<serde_json::Value>,
}

/// Counts that do not add up, or count nothing, are not shown.
fn usable(m: &DealMark) -> bool {
    m.deals > 0 && u64::from(m.profit) + u64::from(m.loss) + u64::from(m.open) == u64::from(m.deals)
}

/// Bad marks are left out; the others stay. No marks at all means the farm is
/// still collecting, so a file whose marks are all bad is refused instead.
pub fn parse(body: &str) -> Result<DealLife, String> {
    let raw: RawDealLife = serde_json::from_str(body).map_err(|_| "liveUnavailable".to_string())?;
    let sent = raw.marks.len();
    let marks: Vec<DealMark> = raw.marks.into_iter().filter_map(|m| serde_json::from_value(m).ok()).filter(usable).collect();
    if marks.is_empty() && sent > 0 {
        return Err("liveUnavailable".into());
    }
    Ok(DealLife { data_end: raw.data_end, first_month: raw.first_month, marks })
}

fn cache() -> &'static Mutex<Option<(u64, DealLife)>> {
    static C: OnceLock<Mutex<Option<(u64, DealLife)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub async fn deal_life() -> Result<DealLife, String> {
    let now = crate::bot::engine::now_ms();
    if let Some((at, v)) = cache().lock().expect("deal life cache").clone() {
        if now.saturating_sub(at) < CACHE_MS {
            return Ok(v);
        }
    }
    let failed = |_| "liveUnavailable".to_string();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(15)).build().map_err(failed)?;
    let resp = client.get(url_on(&super::endpoints::api_base())).send().await.map_err(failed)?;
    let body = resp.error_for_status().map_err(failed)?.text().await.map_err(failed)?;
    let v = parse(&body)?;
    *cache().lock().expect("deal life cache") = Some((now, v.clone()));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_server_file() {
        let v = parse(
            r#"{"version":1,"data_end":"2027-02-01T00:00:00Z","first_month":"2027-01","marks":[
            {"side":"long","hours":72,"deals":40,"profit":26,"loss":2,"open":12,"enough":true}]}"#,
        )
        .unwrap();
        assert_eq!(v.marks[0].open, 12);
        assert!(serde_json::to_string(&v).unwrap().contains("\"firstMonth\":\"2027-01\""));
        assert!(parse(r#"{"data_end":"x","first_month":"2027-01","marks":[]}"#).unwrap().marks.is_empty(), "collecting");
        assert_eq!(url_on("https://ribqa.com/"), "https://ribqa.com/downloads/aleph-edge/deal-life.json");
    }

    #[test]
    fn junk_and_counts_that_do_not_add_up_are_refused() {
        assert_eq!(parse("<html>").unwrap_err(), "liveUnavailable");
        let off = r#"{"data_end":"x","first_month":"2027-01","marks":[{"side":"long","hours":72,"deals":40,"profit":26,"loss":2,"open":1,"enough":true}]}"#;
        assert_eq!(parse(off).unwrap_err(), "liveUnavailable");
    }

    #[test]
    fn one_bad_mark_does_not_hide_the_others() {
        let v = parse(
            r#"{"data_end":"x","first_month":"2027-01","marks":[
            {"side":"long","hours":336,"deals":0,"profit":0,"loss":0,"open":0,"enough":false},
            {"side":"long","hours":72},
            {"side":"short","hours":24,"deals":3,"profit":1,"loss":1,"open":1,"enough":false}]}"#,
        )
        .unwrap();
        assert_eq!(v.marks.len(), 1);
        assert_eq!((v.marks[0].side.as_str(), v.marks[0].deals), ("short", 3));
    }
}
