// SPDX-License-Identifier: GPL-3.0-only

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The supported subscription providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    Claude,
    Codex,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 2] = [ProviderKind::Claude, ProviderKind::Codex];

    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::Claude => "Claude",
            ProviderKind::Codex => "ChatGPT · Codex",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            ProviderKind::Claude => "Claude",
            ProviderKind::Codex => "Codex",
        }
    }

    pub fn usage_url(self) -> &'static str {
        match self {
            ProviderKind::Claude => "https://claude.ai/settings/usage",
            ProviderKind::Codex => "https://chatgpt.com/codex/settings/usage",
        }
    }

    pub fn cli_command(self) -> &'static str {
        match self {
            ProviderKind::Claude => "claude",
            ProviderKind::Codex => "codex",
        }
    }
}

/// Which of the two rolling limits a value belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowKind {
    FiveHour,
    Week,
}

/// One rate-limit window as reported by the provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    /// Consumed share in percent (0–100).
    pub used_pct: f32,
    pub resets_at: Option<DateTime<Utc>>,
}

impl QuotaWindow {
    /// Used percentage, taking an already-passed reset into account.
    pub fn effective_used(&self, now: DateTime<Utc>) -> f32 {
        match self.resets_at {
            Some(reset) if reset <= now => 0.0,
            _ => self.used_pct.clamp(0.0, 100.0),
        }
    }

    pub fn effective_remaining(&self, now: DateTime<Utc>) -> f32 {
        100.0 - self.effective_used(now)
    }
}

/// A successful usage snapshot of one provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub five_hour: Option<QuotaWindow>,
    pub week: Option<QuotaWindow>,
    pub plan: Option<String>,
    pub fetched_at: DateTime<Utc>,
}

impl Usage {
    pub fn window(&self, kind: WindowKind) -> Option<&QuotaWindow> {
        match kind {
            WindowKind::FiveHour => self.five_hour.as_ref(),
            WindowKind::Week => self.week.as_ref(),
        }
    }
}

/// Reasons a fetch can fail. Kept small and cloneable for the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum FetchError {
    /// Credentials file missing or without OAuth tokens.
    NotLoggedIn,
    /// Access token expired; the CLI has to be started once to refresh it.
    Expired,
    /// Server rejected the token.
    Unauthorized,
    /// HTTP 429, optional retry-after in seconds.
    RateLimited(Option<u64>),
    Network(String),
    Format(String),
}

/// Colour state of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Normal,
    Warning,
    Critical,
}

impl Severity {
    pub fn from_remaining(remaining: f32, warn_pct: u8, critical_pct: u8) -> Self {
        if remaining < f32::from(critical_pct) {
            Severity::Critical
        } else if remaining < f32::from(warn_pct) {
            Severity::Warning
        } else {
            Severity::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn passed_reset_counts_as_full() {
        let now = Utc::now();
        let w = QuotaWindow { used_pct: 80.0, resets_at: Some(now - Duration::minutes(1)) };
        assert_eq!(w.effective_remaining(now), 100.0);
        let w = QuotaWindow { used_pct: 80.0, resets_at: Some(now + Duration::minutes(1)) };
        assert_eq!(w.effective_remaining(now), 20.0);
    }

    #[test]
    fn severity_thresholds() {
        assert_eq!(Severity::from_remaining(30.0, 25, 10), Severity::Normal);
        assert_eq!(Severity::from_remaining(20.0, 25, 10), Severity::Warning);
        assert_eq!(Severity::from_remaining(5.0, 25, 10), Severity::Critical);
    }
}
