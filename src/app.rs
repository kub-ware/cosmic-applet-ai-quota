// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use cosmic::app::{Core, Task};
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::window::Id;
use cosmic::iced::{Rectangle, Subscription, Vector};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::Element;

use crate::config::{Config, DisplayMode, PanelWindows, ShowAs};
use crate::i18n::{self, tr};
use crate::model::{FetchError, ProviderKind, Severity, Usage, WindowKind};
use crate::{cache, providers};

pub const APP_ID: &str = "KubWare.aiquota.CosmicApplet";
/// App ID used up to 0.1.x; its settings are taken over once.
const OLD_APP_ID: &str = "dev.aiquota.CosmicApplet";
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Overview,
    Settings,
}

#[derive(Debug, Default)]
pub struct ProviderState {
    pub usage: Option<Usage>,
    pub error: Option<FetchError>,
    pub loading: bool,
    failures: u32,
    retry_after: Option<DateTime<Utc>>,
    cred_mtime: Option<SystemTime>,
    pub offline_plan: Option<String>,
}

impl ProviderState {
    pub fn plan(&self) -> Option<&str> {
        self.usage
            .as_ref()
            .and_then(|u| u.plan.as_deref())
            .or(self.offline_plan.as_deref())
    }

    /// Error that requires the user to act in the CLI.
    fn needs_login(&self) -> bool {
        matches!(
            self.error,
            Some(FetchError::Expired | FetchError::NotLoggedIn | FetchError::Unauthorized)
        )
    }
}

#[derive(Clone, Debug)]
pub enum ConfigChange {
    Provider(ProviderKind, bool),
    InPanel(ProviderKind, bool),
    DisplayMode(DisplayMode),
    PanelWindows(PanelWindows),
    ShowAs(ShowAs),
    ColoredLogos(bool),
    RefreshSecs(u64),
    WarnPct(u8),
    CriticalPct(u8),
    Notify(bool),
}

#[derive(Clone, Debug)]
pub enum Message {
    /// Regular refresh interval elapsed.
    Tick,
    /// Every 30 s: update relative times, look for CLI re-logins.
    Clock,
    /// Manual refresh from the popup.
    Refresh,
    Fetched(ProviderKind, Result<Usage, FetchError>),
    ConfigChanged(Config),
    SetConfig(ConfigChange),
    ShowPage(Page),
    OpenUsagePages,
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    Noop,
}

pub struct AiQuota {
    pub(crate) core: Core,
    config_handler: Option<cosmic_config::Config>,
    pub(crate) config: Config,
    pub(crate) popup: Option<Id>,
    pub(crate) page: Page,
    pub(crate) providers: HashMap<ProviderKind, ProviderState>,
    pub(crate) now: DateTime<Utc>,
    notified: HashSet<(ProviderKind, WindowKind, i64)>,
}

impl AiQuota {
    pub fn state(&self, kind: ProviderKind) -> &ProviderState {
        &self.providers[&kind]
    }

    pub fn is_loading(&self) -> bool {
        self.config
            .enabled_providers()
            .any(|k| self.state(k).loading)
    }

    /// Most recent successful fetch over all enabled providers.
    pub fn last_update(&self) -> Option<DateTime<Utc>> {
        self.config
            .enabled_providers()
            .filter_map(|k| self.state(k).usage.as_ref().map(|u| u.fetched_at))
            .max()
    }

    /// Values older than this are shown greyed out.
    pub fn is_stale(&self, kind: ProviderKind) -> bool {
        let state = self.state(kind);
        let max_age = (self.config.refresh_interval() * 3).max(Duration::from_secs(15 * 60));
        match &state.usage {
            Some(u) => {
                state.error.is_some()
                    || (self.now - u.fetched_at).to_std().unwrap_or_default() > max_age
            }
            None => true,
        }
    }

    pub fn remaining(&self, kind: ProviderKind, window: WindowKind) -> Option<f32> {
        let usage = self.state(kind).usage.as_ref()?;
        Some(usage.window(window)?.effective_remaining(self.now))
    }

    pub fn severity(&self, remaining: f32) -> Severity {
        Severity::from_remaining(remaining, self.config.warn_pct, self.config.critical_pct)
    }

    /// Worst severity over all providers shown in the panel.
    pub fn worst_severity(&self) -> Severity {
        self.config
            .panel_providers()
            .flat_map(|k| {
                [WindowKind::FiveHour, WindowKind::Week]
                    .into_iter()
                    .filter_map(move |w| self.remaining(k, w))
            })
            .map(|r| self.severity(r))
            .max()
            .unwrap_or(Severity::Normal)
    }

    /// The number to display for a window according to the "show as" setting.
    pub fn display_value(&self, remaining: f32) -> f32 {
        match self.config.show_as {
            ShowAs::Remaining => remaining,
            ShowAs::Used => 100.0 - remaining,
        }
    }

    fn fetch(&mut self, kind: ProviderKind) -> Task<Message> {
        let state = self.providers.get_mut(&kind).expect("provider state");
        if state.loading {
            return Task::none();
        }
        state.loading = true;
        state.cred_mtime = providers::credentials_mtime(kind);
        cosmic::task::future(async move { Message::Fetched(kind, providers::fetch(kind).await) })
    }

    /// Fetch every enabled provider that is not backing off (or all, if `force`).
    fn fetch_due(&mut self, force: bool) -> Task<Message> {
        let now = Utc::now();
        let due: Vec<_> = self
            .config
            .enabled_providers()
            .filter(|k| force || self.state(*k).retry_after.is_none_or(|t| t <= now))
            .collect();
        Task::batch(due.into_iter().map(|k| self.fetch(k)))
    }

    fn on_fetched(&mut self, kind: ProviderKind, result: Result<Usage, FetchError>) -> Task<Message> {
        let interval = self.config.refresh_interval();
        let state = self.providers.get_mut(&kind).expect("provider state");
        state.loading = false;
        match result {
            Ok(usage) => {
                state.usage = Some(usage);
                state.error = None;
                state.failures = 0;
                state.retry_after = None;
                let snapshot: HashMap<_, _> = self
                    .providers
                    .iter()
                    .filter_map(|(k, s)| Some((*k, s.usage.clone()?)))
                    .collect();
                let notify = self.check_notifications(kind);
                Task::batch([
                    cosmic::task::future(async move {
                        cache::store(snapshot).await;
                        Message::Noop
                    }),
                    notify,
                ])
            }
            Err(err) => {
                tracing::info!("{} fetch failed: {err:?}", kind.short_name());
                state.failures = state.failures.saturating_add(1);
                let backoff = match &err {
                    // Nothing is requested for these until the credentials file changes.
                    FetchError::Expired | FetchError::NotLoggedIn => None,
                    FetchError::RateLimited(Some(secs)) => {
                        Some(Duration::from_secs(*secs).max(interval))
                    }
                    _ => Some(
                        interval
                            .saturating_mul(1 << state.failures.min(6))
                            .min(MAX_BACKOFF),
                    ),
                };
                state.retry_after = backoff
                    .and_then(|b| chrono::Duration::from_std(b).ok())
                    .map(|b| Utc::now() + b);
                state.error = Some(err);
                Task::none()
            }
        }
    }

    /// Desktop notification once per window and reset cycle when it gets critical.
    fn check_notifications(&mut self, kind: ProviderKind) -> Task<Message> {
        if !self.config.notify_on_critical {
            return Task::none();
        }
        let mut lines = Vec::new();
        for window in [WindowKind::FiveHour, WindowKind::Week] {
            let Some(remaining) = self.remaining(kind, window) else { continue };
            if self.severity(remaining) != Severity::Critical {
                continue;
            }
            let reset = self.state(kind).usage.as_ref().and_then(|u| u.window(window)?.resets_at);
            if !self.notified.insert((kind, window, reset.map_or(0, |r| r.timestamp()))) {
                continue;
            }
            let label = match window {
                WindowKind::FiveHour => tr("5-Stunden-Fenster", "5-hour window"),
                WindowKind::Week => tr("Wochenlimit", "Weekly limit"),
            };
            let mut line = format!("{label}: {} {}", i18n::percent(remaining), tr("übrig", "left"));
            if let Some(reset) = reset {
                line = format!("{line} · {}", i18n::reset_text(reset, self.now));
            }
            lines.push(line);
        }
        if lines.is_empty() {
            return Task::none();
        }
        let summary = format!("{} – {}", kind.name(), tr("Kontingent fast aufgebraucht", "quota almost used up"));
        let body = lines.join("\n");
        cosmic::task::future(async move {
            let _ = tokio::process::Command::new("notify-send")
                .args(["--app-name", "KI-Kontingent", "--icon", APP_ID, "--urgency", "normal"])
                .arg(summary)
                .arg(body)
                .status()
                .await;
            Message::Noop
        })
    }

    fn apply_change(&mut self, change: ConfigChange) -> Task<Message> {
        let Some(h) = self.config_handler.clone() else {
            return Task::none();
        };
        let c = &mut self.config;
        let result = match change {
            ConfigChange::Provider(ProviderKind::Claude, v) => c.set_claude_enabled(&h, v),
            ConfigChange::Provider(ProviderKind::Codex, v) => c.set_codex_enabled(&h, v),
            ConfigChange::InPanel(ProviderKind::Claude, v) => c.set_claude_in_panel(&h, v),
            ConfigChange::InPanel(ProviderKind::Codex, v) => c.set_codex_in_panel(&h, v),
            ConfigChange::DisplayMode(v) => c.set_display_mode(&h, v),
            ConfigChange::PanelWindows(v) => c.set_panel_windows(&h, v),
            ConfigChange::ShowAs(v) => c.set_show_as(&h, v),
            ConfigChange::ColoredLogos(v) => c.set_colored_logos(&h, v),
            ConfigChange::RefreshSecs(v) => c.set_refresh_secs(&h, v),
            ConfigChange::WarnPct(v) => c.set_warn_pct(&h, v),
            ConfigChange::CriticalPct(v) => c.set_critical_pct(&h, v),
            ConfigChange::Notify(v) => c.set_notify_on_critical(&h, v),
        };
        if let Err(err) = result {
            tracing::error!("failed to save config: {err}");
        }
        // A freshly enabled provider should show data right away.
        self.fetch_missing()
    }

    fn fetch_missing(&mut self) -> Task<Message> {
        let missing: Vec<_> = self
            .config
            .enabled_providers()
            .filter(|k| {
                let s = self.state(*k);
                s.usage.is_none() && s.error.is_none() && !s.loading
            })
            .collect();
        Task::batch(missing.into_iter().map(|k| self.fetch(k)))
    }

    /// Message that opens or closes the popup, anchored at the clicked button.
    pub fn toggle_popup(&self, offset: Vector, bounds: Rectangle) -> Message {
        if let Some(id) = self.popup {
            return Message::Surface(destroy_popup(id));
        }
        Message::Surface(app_popup::<AiQuota>(
            |_| Default::default(),
            move |state: &mut AiQuota| {
                let new_id = Id::unique();
                state.popup = Some(new_id);
                state.page = Page::Overview;
                let mut settings = state.core.applet.get_popup_settings(
                    state.core.main_window_id().unwrap(),
                    new_id,
                    None,
                    None,
                    None,
                );
                settings.positioner.anchor_rect = Rectangle {
                    x: (bounds.x - offset.x) as i32,
                    y: (bounds.y - offset.y) as i32,
                    width: bounds.width as i32,
                    height: bounds.height as i32,
                };
                settings
            },
            Some(Box::new(|state: &AiQuota| {
                state.popup_view().map(cosmic::Action::App)
            })),
        ))
    }
}

/// Copy the settings of the old app ID, if there are no settings for the new one yet.
fn migrate_old_config() {
    let Some(base) = dirs::config_dir().map(|d| d.join("cosmic")) else { return };
    let (old, new) = (base.join(OLD_APP_ID), base.join(APP_ID));
    if !old.is_dir() || new.exists() {
        return;
    }
    let Ok(versions) = std::fs::read_dir(&old) else { return };
    for version in versions.flatten() {
        let target = new.join(version.file_name());
        let Ok(files) = std::fs::read_dir(version.path()) else { continue };
        if std::fs::create_dir_all(&target).is_err() {
            continue;
        }
        for file in files.flatten() {
            let _ = std::fs::copy(file.path(), target.join(file.file_name()));
        }
    }
    tracing::info!("took over settings from {OLD_APP_ID}");
}

impl cosmic::Application for AiQuota {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: ()) -> (Self, Task<Message>) {
        migrate_old_config();
        let config_handler = cosmic_config::Config::new(APP_ID, Config::VERSION).ok();
        let config = config_handler
            .as_ref()
            .map(|h| Config::get_entry(h).unwrap_or_else(|(_, c)| c))
            .unwrap_or_default();

        let mut cached = cache::load();
        let providers = ProviderKind::ALL
            .into_iter()
            .map(|k| {
                let state = ProviderState {
                    usage: cached.remove(&k),
                    offline_plan: providers::offline_plan(k),
                    ..Default::default()
                };
                (k, state)
            })
            .collect();

        let mut app = AiQuota {
            core,
            config_handler,
            config,
            popup: None,
            page: Page::Overview,
            providers,
            now: Utc::now(),
            notified: HashSet::new(),
        };
        let task = app.fetch_due(true);
        (app, task)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            cosmic::iced::time::every(self.config.refresh_interval()).map(|_| Message::Tick),
            cosmic::iced::time::every(Duration::from_secs(30)).map(|_| Message::Clock),
            self.core
                .watch_config::<Config>(APP_ID)
                .map(|update| Message::ConfigChanged(update.config)),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.now = Utc::now();
                return self.fetch_due(false);
            }
            Message::Clock => {
                self.now = Utc::now();
                // Pick up a re-login / token refresh done by the CLI.
                let relogged: Vec<_> = self
                    .config
                    .enabled_providers()
                    .filter(|k| {
                        let s = self.state(*k);
                        !s.loading
                            && (s.needs_login() || s.usage.is_none())
                            && providers::credentials_mtime(*k) != s.cred_mtime
                    })
                    .collect();
                return Task::batch(relogged.into_iter().map(|k| {
                    let s = self.providers.get_mut(&k).expect("provider state");
                    s.offline_plan = providers::offline_plan(k);
                    s.retry_after = None;
                    self.fetch(k)
                }));
            }
            Message::Refresh => {
                self.now = Utc::now();
                return self.fetch_due(true);
            }
            Message::Fetched(kind, result) => {
                self.now = Utc::now();
                return self.on_fetched(kind, result);
            }
            Message::ConfigChanged(config) => {
                if config != self.config {
                    self.config = config;
                    return self.fetch_missing();
                }
            }
            Message::SetConfig(change) => return self.apply_change(change),
            Message::ShowPage(page) => self.page = page,
            Message::OpenUsagePages => {
                let urls: Vec<_> = self.config.enabled_providers().map(|k| k.usage_url()).collect();
                let close = self.popup.map(|id| cosmic::task::message(cosmic::Action::Surface(destroy_popup(id))));
                let open = cosmic::task::future(async move {
                    for url in urls {
                        let _ = tokio::process::Command::new("xdg-open").arg(url).status().await;
                    }
                    Message::Noop
                });
                return Task::batch([open].into_iter().chain(close));
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.page = Page::Overview;
                }
            }
            Message::Surface(action) => {
                // Opening the popup: refresh if the data is older than a minute.
                let refresh = if self.popup.is_none()
                    && self
                        .last_update()
                        .is_none_or(|t| Utc::now() - t > chrono::Duration::seconds(60))
                {
                    self.now = Utc::now();
                    self.fetch_due(false)
                } else {
                    Task::none()
                };
                return Task::batch([
                    cosmic::task::message(cosmic::Action::Surface(action)),
                    refresh,
                ]);
            }
            Message::Noop => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        self.panel_view()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        "".into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
