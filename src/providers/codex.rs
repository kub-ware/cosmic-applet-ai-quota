// SPDX-License-Identifier: GPL-3.0-only
//! ChatGPT / Codex (Plus/Pro/Team) via the ChatGPT login of the Codex CLI.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::{capitalize, credentials_path, http, network_error, status_error};
use crate::model::{FetchError, ProviderKind, QuotaWindow, Usage};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
/// Windows up to this length count as the short (5 h) window.
const SHORT_WINDOW_MAX_SECS: i64 = 12 * 3600;

#[derive(Deserialize)]
struct AuthFile {
    tokens: Option<Tokens>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    id_token: Option<String>,
    account_id: Option<String>,
}

pub struct Credentials {
    access_token: String,
    account_id: Option<String>,
    /// `exp` claim of the access token.
    expires_at: Option<i64>,
    pub plan: Option<String>,
}

/// Decode the (unverified) payload of a JWT – only used for `exp` and plan display.
fn jwt_claims(token: &str) -> Option<serde_json::Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn read_credentials() -> Result<Credentials, FetchError> {
    let path = credentials_path(ProviderKind::Codex).ok_or(FetchError::NotLoggedIn)?;
    let data = std::fs::read(path).map_err(|_| FetchError::NotLoggedIn)?;
    let tokens = serde_json::from_slice::<AuthFile>(&data)
        .ok()
        .and_then(|f| f.tokens)
        .ok_or(FetchError::NotLoggedIn)?;

    let expires_at = jwt_claims(&tokens.access_token).and_then(|c| c["exp"].as_i64());
    let plan = tokens
        .id_token
        .as_deref()
        .and_then(jwt_claims)
        .and_then(|c| {
            c["https://api.openai.com/auth"]["chatgpt_plan_type"]
                .as_str()
                .map(capitalize)
        });

    Ok(Credentials {
        access_token: tokens.access_token,
        account_id: tokens.account_id,
        expires_at,
        plan,
    })
}

#[derive(Deserialize)]
struct ApiWindow {
    used_percent: f32,
    limit_window_seconds: Option<i64>,
    reset_after_seconds: Option<i64>,
    reset_at: Option<i64>,
}

#[derive(Deserialize)]
struct ApiRateLimit {
    primary_window: Option<ApiWindow>,
    secondary_window: Option<ApiWindow>,
}

#[derive(Deserialize)]
struct ApiUsage {
    plan_type: Option<String>,
    rate_limit: Option<ApiRateLimit>,
}

impl ApiWindow {
    fn into_window(self, now: DateTime<Utc>) -> QuotaWindow {
        let resets_at = self
            .reset_at
            .and_then(|ts| DateTime::from_timestamp(ts, 0))
            .or_else(|| self.reset_after_seconds.map(|s| now + chrono::Duration::seconds(s)));
        QuotaWindow { used_pct: self.used_percent, resets_at }
    }

    fn is_short(&self) -> Option<bool> {
        self.limit_window_seconds.map(|s| s <= SHORT_WINDOW_MAX_SECS)
    }
}

fn parse(body: &[u8], fallback_plan: Option<String>) -> Result<Usage, FetchError> {
    let api: ApiUsage =
        serde_json::from_slice(body).map_err(|e| FetchError::Format(e.to_string()))?;
    let now = Utc::now();
    let (mut five_hour, mut week) = (None, None);
    if let Some(rl) = api.rate_limit {
        // Normally primary = 5 h and secondary = week; trust the window length if given.
        for (w, default_short) in [(rl.primary_window, true), (rl.secondary_window, false)] {
            let Some(w) = w else { continue };
            let short = w.is_short().unwrap_or(default_short);
            let slot = if short { &mut five_hour } else { &mut week };
            if slot.is_none() {
                *slot = Some(w.into_window(now));
            }
        }
    }
    Ok(Usage {
        five_hour,
        week,
        plan: api.plan_type.as_deref().map(capitalize).or(fallback_plan),
        fetched_at: now,
    })
}

pub async fn fetch() -> Result<Usage, FetchError> {
    let creds = read_credentials()?;
    if creds
        .expires_at
        .is_some_and(|exp| exp <= Utc::now().timestamp() + 30)
    {
        return Err(FetchError::Expired);
    }
    let mut req = http().get(USAGE_URL).bearer_auth(&creds.access_token);
    if let Some(id) = &creds.account_id {
        req = req.header("ChatGPT-Account-Id", id);
    }
    let resp = req.send().await.map_err(network_error)?;
    if let Some(err) = status_error(&resp) {
        // An expired token is reported as 401 with code "token_expired".
        return Err(match err {
            FetchError::Unauthorized => {
                let body = resp.text().await.unwrap_or_default();
                if body.contains("token_expired") {
                    FetchError::Expired
                } else {
                    FetchError::Unauthorized
                }
            }
            other => other,
        });
    }
    let body = resp.bytes().await.map_err(network_error)?;
    parse(&body, creds.plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usage_response() {
        let body = br#"{
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true, "limit_reached": false,
                "primary_window": {"used_percent": 82, "limit_window_seconds": 18000, "reset_after_seconds": 2820, "reset_at": 1795470000},
                "secondary_window": {"used_percent": 27, "limit_window_seconds": 604800, "reset_after_seconds": 400000, "reset_at": 1795870000}
            },
            "credits": null
        }"#;
        let u = parse(body, None).unwrap();
        assert_eq!(u.plan.as_deref(), Some("Plus"));
        assert_eq!(u.five_hour.as_ref().unwrap().used_pct, 82.0);
        assert_eq!(u.week.as_ref().unwrap().used_pct, 27.0);
        assert_eq!(u.five_hour.unwrap().resets_at.unwrap().timestamp(), 1795470000);
    }

    #[test]
    fn uses_window_length_and_reset_after() {
        let body = br#"{"rate_limit": {
            "primary_window": {"used_percent": 10, "limit_window_seconds": 604800, "reset_after_seconds": 60}
        }}"#;
        let u = parse(body, Some("Pro".into())).unwrap();
        assert!(u.five_hour.is_none());
        assert!(u.week.unwrap().resets_at.is_some());
        assert_eq!(u.plan.as_deref(), Some("Pro"));
    }

    #[test]
    fn decodes_jwt_payload() {
        // {"exp":1700000000} base64url without padding
        let token = "x.eyJleHAiOjE3MDAwMDAwMDB9.y";
        assert_eq!(jwt_claims(token).unwrap()["exp"].as_i64(), Some(1_700_000_000));
    }
}
