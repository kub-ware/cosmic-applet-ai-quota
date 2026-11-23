// SPDX-License-Identifier: GPL-3.0-only
//! Data sources. Both endpoints are the (undocumented) ones the official CLIs use.
//! Tokens are only ever read from the CLI credential files, never refreshed,
//! written or logged.

pub mod claude;
pub mod codex;

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use crate::model::{FetchError, ProviderKind, Usage};

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(concat!("cosmic-applet-ai-quota/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .expect("failed to build HTTP client")
});

pub fn http() -> &'static reqwest::Client {
    &HTTP
}

pub async fn fetch(kind: ProviderKind) -> Result<Usage, FetchError> {
    match kind {
        ProviderKind::Claude => claude::fetch().await,
        ProviderKind::Codex => codex::fetch().await,
    }
}

/// Path of the credentials file the provider's CLI maintains.
pub fn credentials_path(kind: ProviderKind) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(match kind {
        ProviderKind::Claude => std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".claude"))
            .join(".credentials.json"),
        ProviderKind::Codex => std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("auth.json"),
    })
}

/// Modification time of the credentials file, used to notice CLI re-logins.
pub fn credentials_mtime(kind: ProviderKind) -> Option<SystemTime> {
    std::fs::metadata(credentials_path(kind)?).ok()?.modified().ok()
}

/// Plan name that can be determined offline (without a request).
pub fn offline_plan(kind: ProviderKind) -> Option<String> {
    match kind {
        ProviderKind::Claude => claude::read_credentials().ok().and_then(|c| c.plan()),
        ProviderKind::Codex => codex::read_credentials().ok().and_then(|c| c.plan),
    }
}

/// Map common HTTP status codes to [`FetchError`].
fn status_error(resp: &reqwest::Response) -> Option<FetchError> {
    let status = resp.status();
    if status.is_success() {
        return None;
    }
    Some(match status.as_u16() {
        401 | 403 => FetchError::Unauthorized,
        429 => FetchError::RateLimited(
            resp.headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok()),
        ),
        code => FetchError::Network(format!("HTTP {code}")),
    })
}

fn network_error(err: reqwest::Error) -> FetchError {
    if err.is_decode() {
        FetchError::Format(err.to_string())
    } else {
        FetchError::Network(err.without_url().to_string())
    }
}

/// Upper-case the first letter ("plus" → "Plus").
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}
