//! Which OKX account a key belongs to, and what the app does with it (owner
//! decisions, 8 Dec 2026). The API cannot tell the region (`account/config`
//! has no region field), so the user picks it in the key form, and the host
//! check (`endpoints::okx_rest_base`) keeps signed requests on the global
//! hosts: a key made on my.okx.com or app.okx.com is refused there and the
//! key check reports a rejected key.
//!
//! | Region | Host | App rule |
//! |---|---|---|
//! | Global (okx.com) | openapi.okx.com / www.okx.com | Live after the preflight |
//! | Global, Türkiye resident | the same | Stored; live closed by `TURKEY_LIVE_ALLOWED` until legal advice |
//! | EEA (my.okx.com) | eea.okx.com | Refused: no USDT perpetuals; X-Perps out of scope. The TESTNET build takes demo keys (22 Dec 2026) |
//! | US / AU (app.okx.com) | us.okx.com | Refused: derivatives restricted |
//! | OKX TR (tr.okx.com) | tr.okx.com | Refused: spot only |

/// Turkish residents on the global site: live orders stay closed until the
/// owner has Turkish legal advice. One switch, default off.
pub const TURKEY_LIVE_ALLOWED: bool = false;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Global,
    GlobalTurkey,
    Eea,
    UsAu,
    OkxTr,
}

impl Region {
    /// The stored form (`ExchangeCredential::region`, the key form's value).
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "global" => Self::Global,
            "global_tr" => Self::GlobalTurkey,
            "eea" => Self::Eea,
            "us_au" => Self::UsAu,
            "tr" => Self::OkxTr,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::GlobalTurkey => "global_tr",
            Self::Eea => "eea",
            Self::UsAu => "us_au",
            Self::OkxTr => "tr",
        }
    }
}

/// UI codes (`errors.<code>`).
pub const REGION_MISSING: &str = "okxRegionMissing";
pub const REGION_REFUSED: &str = "okxRegionRefused";
pub const TURKEY_CLOSED: &str = "okxTurkeyLiveClosed";

/// EEA keys work in the TESTNET build alone, where OKX is always demo.
fn eea_demo() -> bool {
    crate::app::endpoints::testnet_identity()
}

/// Why a key of this region may not be stored at all, or None.
pub fn add_refusal(region: Option<&str>) -> Option<String> {
    add_refusal_in(region, eea_demo())
}

fn add_refusal_in(region: Option<&str>, eea_demo: bool) -> Option<String> {
    match region.and_then(Region::parse) {
        None => Some(REGION_MISSING.to_string()),
        Some(Region::Eea) if eea_demo => None,
        Some(Region::Global | Region::GlobalTurkey) => None,
        Some(r) => Some(format!("{REGION_REFUSED}|{}", r.as_str())),
    }
}

/// Why a key of this region may not send orders, or None.
/// A key stored before regions existed has none and must be added again.
pub fn live_refusal(region: Option<&str>, turkey_allowed: bool) -> Option<String> {
    live_refusal_in(region, turkey_allowed, eea_demo())
}

fn live_refusal_in(region: Option<&str>, turkey_allowed: bool, eea_demo: bool) -> Option<String> {
    match region.and_then(Region::parse) {
        Some(Region::Eea) if eea_demo => None,
        Some(Region::Global) => None,
        Some(Region::GlobalTurkey) if turkey_allowed => None,
        Some(Region::GlobalTurkey) => Some(TURKEY_CLOSED.to_string()),
        Some(r) => Some(format!("{REGION_REFUSED}|{}", r.as_str())),
        None => Some(REGION_MISSING.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_global_site_trades_and_turkey_waits_for_the_switch() {
        assert_eq!(live_refusal(Some("global"), false), None);
        assert_eq!(live_refusal(Some("global_tr"), false).as_deref(), Some("okxTurkeyLiveClosed"));
        assert_eq!(live_refusal(Some("global_tr"), true), None, "one switch opens it");
        assert!(!TURKEY_LIVE_ALLOWED, "closed until legal advice");
        for r in ["eea", "us_au", "tr"] {
            assert_eq!(live_refusal(Some(r), true), Some(format!("okxRegionRefused|{r}")));
            assert_eq!(add_refusal(Some(r)), Some(format!("okxRegionRefused|{r}")), "{r} is refused at the key form");
        }
        // The TESTNET build: EEA demo keys only, the other sites stay refused.
        assert_eq!(add_refusal_in(Some("eea"), true), None);
        assert_eq!(live_refusal_in(Some("eea"), false, true), None);
        for r in ["us_au", "tr"] {
            assert_eq!(add_refusal_in(Some(r), true), Some(format!("okxRegionRefused|{r}")));
            assert_eq!(live_refusal_in(Some(r), true, true), Some(format!("okxRegionRefused|{r}")));
        }
        assert_eq!(live_refusal(None, true).as_deref(), Some("okxRegionMissing"));
        assert_eq!(live_refusal(Some("mars"), true).as_deref(), Some("okxRegionMissing"));
        assert_eq!(add_refusal(Some("global")), None);
        assert_eq!(add_refusal(Some("global_tr")), None, "stored, live stays closed");
        assert_eq!(add_refusal(None).as_deref(), Some("okxRegionMissing"));
        for r in [Region::Global, Region::GlobalTurkey, Region::Eea, Region::UsAu, Region::OkxTr] {
            assert_eq!(Region::parse(r.as_str()), Some(r));
        }
    }
}
