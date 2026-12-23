//! OKX request signing (docs-v5 "REST Authentication", read 8 Dec 2026):
//! `OK-ACCESS-SIGN` = Base64(HMAC-SHA256(secret, timestamp + METHOD +
//! requestPath + body)), where requestPath carries the query string of a
//! GET and body is the exact JSON text sent with a POST. The timestamp is
//! ISO 8601 UTC with milliseconds (`2020-12-08T09:08:57.715Z`); OKX refuses
//! one more than 30 s from its clock with 50102.

use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// The signature header value for one request (pure).
pub fn sign(secret: &str, timestamp: &str, method: &str, path_and_query: &str, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts a key of any length");
    mac.update(timestamp.as_bytes());
    mac.update(method.as_bytes());
    mac.update(path_and_query.as_bytes());
    mac.update(body.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
}

/// Unix ms -> `YYYY-MM-DDTHH:MM:SS.mmmZ` (pure, proleptic Gregorian UTC).
pub fn iso_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let millis = ms % 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    // T5. The docs give the inputs of their example (secret, timestamp,
    // request) but no signature; these were computed independently with
    // Python's hmac/hashlib/base64 over the same bytes.
    const DOC_SECRET: &str = "22582BD0CFF14C41EDBF1AB98506286D";

    #[test]
    fn the_signature_matches_an_independent_computation_of_the_doc_example() {
        let ts = "2020-12-08T09:08:57.715Z";
        assert_eq!(sign(DOC_SECRET, ts, "GET", "/api/v5/account/balance?ccy=BTC", ""), "HiZhvSfMtWJA3uUIVXV3a/bSXNPCWvYFXoGCVS8V4zY=");
        let body = r#"{"instId":"BTC-USDT-SWAP","tdMode":"isolated","side":"buy","ordType":"market","sz":"0.1"}"#;
        assert_eq!(sign(DOC_SECRET, ts, "POST", "/api/v5/trade/order", body), "4CpvPGaeqlUBPnECETI2tdcFsE+S1LlvQQiuLkxatwY=");
        // The query is part of what is signed.
        assert_ne!(sign(DOC_SECRET, ts, "GET", "/api/v5/account/balance", ""), sign(DOC_SECRET, ts, "GET", "/api/v5/account/balance?ccy=BTC", ""));
    }

    #[test]
    fn timestamps_are_iso_8601_utc_with_milliseconds() {
        assert_eq!(iso_ms(1_607_418_537_715), "2020-12-08T09:08:57.715Z");
        assert_eq!(iso_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_ms(951_782_400_005), "2000-02-29T00:00:00.005Z");
        assert_eq!(iso_ms(1_798_761_599_999), "2026-12-31T23:59:59.999Z");
    }
}
