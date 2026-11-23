// SPDX-License-Identifier: GPL-3.0-only
//! Claude (Pro/Max) via the OAuth token of Claude Code.

use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::{capitalize, credentials_path, http, network_error, status_error};
use crate::model::{FetchError, ProviderKind, QuotaWindow, Usage};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";

#[derive(Deserialize)]
struct CredentialsFile {
    #[serde(rename = "claudeAiOauth")]
    oauth: Option<Credentials>,
}

#[derive(Deserialize)]
pub struct Credentials {
    #[serde(rename = "accessToken")]
    access_token: String,
    /// Milliseconds since the epoch.
    #[serde(rename = "expiresAt")]
    expires_at: Option<i64>,
    #[serde(rename = "subscriptionType")]
    subscription_type: Option<String>,
    #[serde(rename = "rateLimitTier")]
    rate_limit_tier: Option<String>,
}

impl Credentials {
    fn is_expired(&self) -> bool {
        self.expires_at
            .is_some_and(|ms| ms <= Utc::now().timestamp_millis() + 30_000)
    }

    /// "Pro", "Max 5x", "Max 20x", "Team", …
    pub fn plan(&self) -> Option<String> {
        let sub = self.subscription_type.as_deref()?;
        let mut plan = capitalize(sub);
        if let Some(tier) = self.rate_limit_tier.as_deref() {
            for mult in ["5x", "20x"] {
                if tier.ends_with(&format!("_{mult}")) {
                    plan = format!("{plan} {mult}");
                }
            }
        }
        Some(plan)
    }
}

pub fn read_credentials() -> Result<Credentials, FetchError> {
    let path = credentials_path(ProviderKind::Claude).ok_or(FetchError::NotLoggedIn)?;
    let data = std::fs::read(path).map_err(|_| FetchError::NotLoggedIn)?;
    serde_json::from_slice::<CredentialsFile>(&data)
        .ok()
        .and_then(|f| f.oauth)
        .ok_or(FetchError::NotLoggedIn)
}

#[derive(Deserialize)]
struct ApiWindow {
    utilization: Option<f32>,
    resets_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct ApiUsage {
    five_hour: Option<ApiWindow>,
    seven_day: Option<ApiWindow>,
}

impl From<ApiWindow> for Option<QuotaWindow> {
    fn from(w: ApiWindow) -> Self {
        Some(QuotaWindow { used_pct: w.utilization?, resets_at: w.resets_at })
    }
}

fn parse(body: &[u8], plan: Option<String>) -> Result<Usage, FetchError> {
    let api: ApiUsage =
        serde_json::from_slice(body).map_err(|e| FetchError::Format(e.to_string()))?;
    Ok(Usage {
        five_hour: api.five_hour.and_then(Into::into),
        week: api.seven_day.and_then(Into::into),
        plan,
        fetched_at: Utc::now(),
    })
}

pub async fn fetch() -> Result<Usage, FetchError> {
    let creds = read_credentials()?;
    if creds.is_expired() {
        return Err(FetchError::Expired);
    }
    let resp = http()
        .get(USAGE_URL)
        .bearer_auth(&creds.access_token)
        .header("anthropic-beta", OAUTH_BETA)
        .send()
        .await
        .map_err(network_error)?;
    if let Some(err) = status_error(&resp) {
        return Err(err);
    }
    let body = resp.bytes().await.map_err(network_error)?;
    parse(&body, creds.plan())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usage_response() {
        let body = br#"{
            "five_hour": {"utilization": 9.0, "resets_at": "2026-11-24T01:49:59.621035+00:00", "limit_dollars": null},
            "seven_day": {"utilization": 30.0, "resets_at": "2026-11-28T05:59:59.621100+00:00"},
            "seven_day_opus": null,
            "limits": []
        }"#;
        let u = parse(body, Some("Pro".into())).unwrap();
        assert_eq!(u.five_hour.as_ref().unwrap().used_pct, 9.0);
        assert_eq!(u.week.as_ref().unwrap().used_pct, 30.0);
        assert!(u.week.unwrap().resets_at.is_some());
    }

    #[test]
    fn tolerates_missing_windows() {
        let u = parse(br#"{"five_hour": null}"#, None).unwrap();
        assert!(u.five_hour.is_none() && u.week.is_none());
    }

    #[test]
    fn plan_names() {
        let c = |sub: &str, tier: &str| Credentials {
            access_token: String::new(),
            expires_at: None,
            subscription_type: Some(sub.into()),
            rate_limit_tier: Some(tier.into()),
        };
        assert_eq!(c("pro", "default_claude_ai").plan().unwrap(), "Pro");
        assert_eq!(c("max", "default_claude_max_5x").plan().unwrap(), "Max 5x");
        assert_eq!(c("max", "default_claude_max_20x").plan().unwrap(), "Max 20x");
    }
}
