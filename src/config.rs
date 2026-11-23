// SPDX-License-Identifier: GPL-3.0-only

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

use crate::model::{ProviderKind, WindowKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    /// A single symbolic icon in the panel.
    Icon,
    /// Percentages for each enabled provider.
    #[default]
    Percent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelWindows {
    #[default]
    Both,
    FiveHour,
    Week,
}

impl PanelWindows {
    pub fn windows(self) -> &'static [WindowKind] {
        match self {
            PanelWindows::Both => &[WindowKind::FiveHour, WindowKind::Week],
            PanelWindows::FiveHour => &[WindowKind::FiveHour],
            PanelWindows::Week => &[WindowKind::Week],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShowAs {
    #[default]
    Remaining,
    Used,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
pub struct Config {
    pub claude_enabled: bool,
    pub codex_enabled: bool,
    /// Shown in the panel (in addition to being enabled, i.e. in the popup).
    pub claude_in_panel: bool,
    pub codex_in_panel: bool,
    pub display_mode: DisplayMode,
    pub panel_windows: PanelWindows,
    pub show_as: ShowAs,
    pub colored_logos: bool,
    pub refresh_secs: u64,
    pub warn_pct: u8,
    pub critical_pct: u8,
    pub notify_on_critical: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            claude_enabled: true,
            codex_enabled: true,
            claude_in_panel: true,
            codex_in_panel: true,
            display_mode: DisplayMode::Percent,
            panel_windows: PanelWindows::Both,
            show_as: ShowAs::Remaining,
            colored_logos: true,
            refresh_secs: 300,
            warn_pct: 25,
            critical_pct: 10,
            notify_on_critical: false,
        }
    }
}

impl Config {
    pub fn is_enabled(&self, kind: ProviderKind) -> bool {
        match kind {
            ProviderKind::Claude => self.claude_enabled,
            ProviderKind::Codex => self.codex_enabled,
        }
    }

    pub fn is_in_panel(&self, kind: ProviderKind) -> bool {
        self.is_enabled(kind)
            && match kind {
                ProviderKind::Claude => self.claude_in_panel,
                ProviderKind::Codex => self.codex_in_panel,
            }
    }

    /// Providers shown in the panel: enabled and selected for the panel.
    pub fn panel_providers(&self) -> impl Iterator<Item = ProviderKind> + '_ {
        ProviderKind::ALL.into_iter().filter(|k| self.is_in_panel(*k))
    }

    pub fn enabled_providers(&self) -> impl Iterator<Item = ProviderKind> + '_ {
        ProviderKind::ALL.into_iter().filter(|k| self.is_enabled(*k))
    }

    /// Refresh interval, never below one minute to be gentle on the endpoints.
    pub fn refresh_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.refresh_secs.max(60))
    }
}
