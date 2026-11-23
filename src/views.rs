// SPDX-License-Identifier: GPL-3.0-only
//! Panel button, popup overview and settings page.

use cosmic::Element;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::theme;
use cosmic::widget::{
    self, button, column, container, divider, icon, row, settings, text, toggler,
};

use crate::app::{AiQuota, ConfigChange, Message, Page};
use crate::config::{DisplayMode, PanelWindows, ShowAs};
use crate::i18n::{self, tr};
use crate::icons;
use crate::model::{FetchError, ProviderKind, Severity, WindowKind};

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

fn severity_color(severity: Severity) -> Color {
    let theme = theme::active();
    let c = theme.cosmic();
    match severity {
        Severity::Normal => c.accent_color().into(),
        Severity::Warning => c.warning_color().into(),
        Severity::Critical => c.destructive_color().into(),
    }
}

fn fg() -> Color {
    theme::active().cosmic().on_bg_color().into()
}

fn dim(color: Color, factor: f32) -> Color {
    Color { a: color.a * factor, ..color }
}

/// Text colour of a value: severity colour when not normal, else the foreground.
fn value_color(severity: Severity, stale: bool) -> Color {
    let base = match severity {
        Severity::Normal => fg(),
        s => severity_color(s),
    };
    if stale { dim(base, 0.55) } else { base }
}

fn window_label_short(window: WindowKind) -> &'static str {
    match window {
        WindowKind::FiveHour => "5h",
        WindowKind::Week => tr("W", "W"),
    }
}

fn window_label(window: WindowKind) -> &'static str {
    match window {
        WindowKind::FiveHour => tr("5-Stunden-Fenster", "5-hour window"),
        WindowKind::Week => tr("Woche", "Week"),
    }
}

/// Horizontal bar; `frac` 0..=1. Uses fill portions, so it works with any width.
fn bar<'a>(frac: f32, color: Color, width: Length, girth: f32) -> Element<'a, Message> {
    let filled = (frac.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let radius = girth / 2.0;
    let mut inner = row![];
    if filled > 0 {
        inner = inner.push(
            container(widget::Space::new())
                .width(Length::FillPortion(filled))
                .height(Length::Fixed(girth))
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    border: Border { radius: radius.into(), ..Default::default() },
                    ..Default::default()
                }),
        );
    }
    if filled < 1000 {
        inner = inner.push(
            widget::Space::new()
                .width(Length::FillPortion(1000 - filled))
                .height(Length::Fixed(girth)),
        );
    }
    container(inner)
        .width(width)
        .height(Length::Fixed(girth))
        .style(move |theme: &cosmic::Theme| {
            let track: Color = theme.cosmic().background(theme.transparent).component.divider.into();
            container::Style {
                background: Some(Background::Color(track)),
                border: Border { radius: radius.into(), ..Default::default() },
                ..Default::default()
            }
        })
        .into()
}

fn logo<'a>(kind: ProviderKind, colored: bool, size: u16) -> Element<'a, Message> {
    icon(icons::provider(kind, colored)).size(size).into()
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

impl AiQuota {
    pub fn panel_view(&self) -> Element<'_, Message> {
        let use_icon = self.config.display_mode == DisplayMode::Icon
            || self.config.panel_providers().next().is_none();

        let btn = if use_icon {
            self.core
                .applet
                .button_from_element(self.panel_icon(), true)
        } else {
            let (major, minor) = self.core.applet.suggested_padding(true);
            let (_, h) = self.core.applet.suggested_size(true);
            let horizontal = self.core.applet.is_horizontal();
            let content = self.panel_percent();
            if horizontal {
                button::custom(container(content).center_y(Length::Fill))
                    .padding([0, major])
                    .height(Length::Fixed(f32::from(h + 2 * minor)))
                    .class(theme::Button::AppletIcon)
            } else {
                button::custom(container(content).center_x(Length::Fill))
                    .padding([major, 0])
                    .width(Length::Fixed(f32::from(h + 2 * minor + 8)))
                    .class(theme::Button::AppletIcon)
            }
        };

        let btn = btn.on_press_with_rectangle(|offset, bounds| self.toggle_popup(offset, bounds));

        let tooltip = self.core.applet.applet_tooltip::<Message>(
            btn,
            self.tooltip_text(),
            self.popup.is_some(),
            Message::Surface,
            None,
        );
        // The panel sizes the applet surface from this; without it a
        // variable-width applet stays empty.
        self.core.applet.autosize_window(tooltip).into()
    }

    /// Gauge icon with a status dot when something is low.
    fn panel_icon(&self) -> Element<'_, Message> {
        let (size, _) = self.core.applet.suggested_size(true);
        let gauge = icon(icons::app())
            .size(size)
            .class(theme::Svg::Custom(std::rc::Rc::new(|theme: &cosmic::Theme| {
                cosmic::iced::widget::svg::Style { color: Some(theme.cosmic().on_bg_color().into()) }
            })));

        let severity = self.worst_severity();
        if severity == Severity::Normal {
            return gauge.into();
        }
        let dot_color = severity_color(severity);
        let dot = container(widget::Space::new().width(7).height(7)).style(move |theme: &cosmic::Theme| {
            container::Style {
                background: Some(Background::Color(dot_color)),
                border: Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: theme.cosmic().background(theme.transparent).base.into(),
                },
                ..Default::default()
            }
        });
        cosmic::iced::widget::stack![
            container(gauge).center(Length::Fill),
            container(dot).align_right(Length::Fill).align_top(Length::Fill),
        ]
        .width(Length::Fixed(f32::from(size)))
        .height(Length::Fixed(f32::from(size)))
        .into()
    }

    fn panel_percent(&self) -> Element<'_, Message> {
        let (_, h) = self.core.applet.suggested_size(true);
        let horizontal = self.core.applet.is_horizontal();
        let windows = self.config.panel_windows.windows();
        let large = h >= 20;
        let font_size = if large { 13 } else { 12 };
        let logo_size = if large { 18 } else { 15 };
        let colored = self.config.colored_logos;

        let mut segments: Vec<Element<'_, Message>> = Vec::new();
        for kind in self.config.panel_providers() {
            let stale = self.is_stale(kind);
            let values: Vec<(WindowKind, Option<f32>)> =
                windows.iter().map(|w| (*w, self.remaining(kind, *w))).collect();

            if horizontal && self.state(kind).usage.is_none() {
                // No data at all (e.g. login expired): keep it compact.
                segments.push(
                    row![
                        logo(kind, colored, logo_size),
                        text("–").size(font_size).class(theme::Text::Color(dim(fg(), 0.55))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                );
            } else if horizontal {
                let mut texts = row![].spacing(10).align_y(Alignment::Center);
                let mut bars = row![].spacing(10);
                for (window, remaining) in &values {
                    let (value, color, frac) = match remaining {
                        Some(r) => {
                            let sev = self.severity(*r);
                            (
                                i18n::percent(self.display_value(*r)),
                                value_color(sev, stale),
                                self.display_value(*r) / 100.0,
                            )
                        }
                        None => ("–".to_string(), dim(fg(), 0.55), 0.0),
                    };
                    let bar_color = match remaining {
                        Some(r) if !stale => severity_color(self.severity(*r)),
                        _ => dim(fg(), 0.4),
                    };
                    let item = row![
                        text(window_label_short(*window)).size(font_size).wrapping(cosmic::iced::widget::text::Wrapping::None).class(theme::Text::Color(dim(fg(), 0.65))),
                        text(value).size(font_size).wrapping(cosmic::iced::widget::text::Wrapping::None).font(cosmic::font::semibold()).class(theme::Text::Color(color)),
                    ]
                    .spacing(4)
                    .width(Length::Fixed(if large { 64.0 } else { 58.0 }));
                    texts = texts.push(item);
                    bars = bars.push(bar(frac, bar_color, Length::Fixed(if large { 64.0 } else { 58.0 }), 3.0));
                }
                let numbers: Element<'_, Message> = if large {
                    column![texts, bars].spacing(3).into()
                } else {
                    texts.into()
                };
                segments.push(
                    row![logo(kind, colored, logo_size), numbers]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into(),
                );
            } else {
                let mut col = column![logo(kind, colored, logo_size)]
                    .spacing(1)
                    .align_x(Alignment::Center);
                for (_, remaining) in &values {
                    let (value, color) = match remaining {
                        Some(r) => (
                            format!("{:.0}", self.display_value(*r)),
                            value_color(self.severity(*r), stale),
                        ),
                        None => ("–".to_string(), dim(fg(), 0.55)),
                    };
                    col = col.push(
                        text(value).size(12).wrapping(cosmic::iced::widget::text::Wrapping::None).font(cosmic::font::semibold()).class(theme::Text::Color(color)),
                    );
                }
                segments.push(col.into());
            }
        }

        if horizontal {
            row(segments).spacing(14).align_y(Alignment::Center).into()
        } else {
            column(segments).spacing(8).align_x(Alignment::Center).into()
        }
    }

    fn tooltip_text(&self) -> String {
        let mut lines = vec![tr("KI-Kontingent", "AI quota").to_string()];
        for kind in self.config.panel_providers() {
            let fmt = |w| {
                self.remaining(kind, w)
                    .map_or("–".into(), |r| i18n::percent(self.display_value(r)))
            };
            let suffix = match self.config.show_as {
                ShowAs::Remaining => tr("übrig", "left"),
                ShowAs::Used => tr("verbraucht", "used"),
            };
            lines.push(format!(
                "{}: 5h {} · {} {} {suffix}",
                kind.short_name(),
                fmt(WindowKind::FiveHour),
                tr("Woche", "week"),
                fmt(WindowKind::Week),
            ));
        }
        lines.join("\n")
    }
}

// ---------------------------------------------------------------------------
// Popup
// ---------------------------------------------------------------------------

fn card_style(theme: &cosmic::Theme) -> container::Style {
    let c = theme.cosmic();
    let primary = c.primary(theme.transparent);
    container::Style {
        background: Some(Background::Color(primary.base.into())),
        text_color: Some(primary.on.into()),
        border: Border { radius: c.corner_radii.radius_s.into(), ..Default::default() },
        ..Default::default()
    }
}

fn badge<'a>(label: String) -> Element<'a, Message> {
    container(text::caption(label).font(cosmic::font::semibold()))
        .padding([2, 10])
        .style(|theme: &cosmic::Theme| {
            let c = theme.cosmic();
            container::Style {
                background: Some(Background::Color(c.primary(theme.transparent).component.base.into())),
                border: Border { radius: 10.0.into(), ..Default::default() },
                ..Default::default()
            }
        })
        .into()
}

fn error_text(err: &FetchError, kind: ProviderKind) -> String {
    let cli = kind.cli_command();
    match err {
        FetchError::Expired => {
            format!("{} `{cli}` {}", tr("Anmeldung abgelaufen –", "Login expired – run"), tr("einmal starten.", "once."))
        }
        FetchError::NotLoggedIn => {
            format!("{} `{cli}` {}", tr("Nicht angemeldet –", "Not logged in – run"), tr("starten und einloggen.", "and log in."))
        }
        FetchError::Unauthorized => {
            format!("{} `{cli}` {}", tr("Zugriff verweigert – in", "Access denied – log in again in"), tr("neu anmelden.", ""))
                .trim_end()
                .to_string()
        }
        FetchError::RateLimited(_) => {
            tr("Zu viele Anfragen – neuer Versuch später.", "Rate limited – retrying later.").to_string()
        }
        FetchError::Network(e) => format!("{} ({e})", tr("Keine Verbindung", "No connection")),
        FetchError::Format(_) => {
            tr("Unerwartete Antwort des Servers.", "Unexpected server response.").to_string()
        }
    }
}

fn segmented<'a, T: Copy + PartialEq + 'static>(
    options: &[(T, &'static str)],
    selected: T,
    on_select: impl Fn(T) -> ConfigChange,
) -> Element<'a, Message> {
    let buttons = options.iter().map(|(value, label)| {
        let is_selected = *value == selected;
        button::custom(
            text::body(*label)
                .align_x(cosmic::iced::alignment::Horizontal::Center)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding([5, 8])
        .class(if is_selected { theme::Button::Suggested } else { theme::Button::Text })
        .on_press(Message::SetConfig(on_select(*value)))
        .into()
    });
    container(row(buttons).spacing(4))
        .padding(3)
        .style(|theme: &cosmic::Theme| {
            let c = theme.cosmic();
            container::Style {
                background: Some(Background::Color(c.background(theme.transparent).component.base.into())),
                border: Border { radius: c.corner_radii.radius_xl.into(), ..Default::default() },
                ..Default::default()
            }
        })
        .into()
}

impl AiQuota {
    pub fn popup_view(&self) -> Element<'_, Message> {
        let content = match self.page {
            Page::Overview => self.overview(),
            Page::Settings => self.settings_page(),
        };
        self.core
            .applet
            .popup_container(container(content).padding(12))
            .into()
    }

    fn overview(&self) -> Element<'_, Message> {
        let updated = if self.is_loading() {
            tr("Aktualisiere …", "Refreshing …").to_string()
        } else {
            match self.last_update() {
                Some(t) => format!("{} {}", tr("Aktualisiert", "Updated"), i18n::ago(t, self.now)),
                None => tr("Noch keine Daten", "No data yet").to_string(),
            }
        };

        let header = row![
            icon(icons::app()).size(22),
            column![
                text::title4(tr("KI-Kontingent", "AI quota")),
                text::caption(updated),
            ]
            .width(Length::Fill),
            button::icon(icon::from_name("view-refresh-symbolic"))
                .extra_small()
                .tooltip(tr("Aktualisieren", "Refresh"))
                .on_press_maybe((!self.is_loading()).then_some(Message::Refresh)),
        ]
        .spacing(10)
        .padding([0, 4])
        .align_y(Alignment::Center);

        let mut col = column![header].spacing(12);

        let mut any = false;
        for kind in self.config.enabled_providers() {
            any = true;
            col = col.push(self.provider_card(kind));
        }
        if !any {
            col = col.push(
                container(text::body(tr(
                    "Keine Dienste aktiviert. In den Einstellungen auswählen.",
                    "No services enabled. Choose them in the settings.",
                )))
                .padding(12),
            );
        }

        col = col.push(divider::horizontal::default());

        let menu_item = |icon_name: &'static str, label: &'static str, msg: Message, chevron: bool| {
            let mut r = row![
                icon::from_name(icon_name).size(16).symbolic(true),
                text::body(label).width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if chevron {
                r = r.push(icon::from_name("go-next-symbolic").size(14).symbolic(true));
            }
            cosmic::applet::menu_button(r).on_press(msg)
        };

        col = col.push(
            column![
                menu_item(
                    "web-browser-symbolic",
                    tr("Nutzung im Browser öffnen", "Open usage in browser"),
                    Message::OpenUsagePages,
                    false,
                ),
                menu_item(
                    "emblem-system-symbolic",
                    tr("Einstellungen …", "Settings …"),
                    Message::ShowPage(Page::Settings),
                    true,
                ),
            ]
            .spacing(2),
        );

        col.into()
    }

    fn provider_card(&self, kind: ProviderKind) -> Element<'_, Message> {
        let state = self.state(kind);
        let stale = self.is_stale(kind);

        let mut head = row![
            logo(kind, self.config.colored_logos, 22),
            text::heading(kind.name()).width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if let Some(plan) = state.plan() {
            head = head.push(badge(plan.to_string()));
        }

        let mut col = column![head].spacing(14);

        match &state.usage {
            Some(usage) => {
                for window in [WindowKind::FiveHour, WindowKind::Week] {
                    let Some(w) = usage.window(window) else { continue };
                    let remaining = w.effective_remaining(self.now);
                    let sev = self.severity(remaining);
                    let shown = self.display_value(remaining);
                    let suffix = match self.config.show_as {
                        ShowAs::Remaining => tr("übrig", "left"),
                        ShowAs::Used => tr("verbraucht", "used"),
                    };
                    let value_col = match sev {
                        Severity::Normal if !stale => fg(),
                        s => value_color(s, stale),
                    };
                    let bar_col = if stale { dim(fg(), 0.4) } else { severity_color(sev) };
                    let caption = w
                        .resets_at
                        .map(|r| i18n::reset_text(r, self.now))
                        .unwrap_or_default();
                    col = col.push(
                        column![
                            row![
                                text::body(window_label(window)).width(Length::Fill),
                                text::body(format!("{} {suffix}", i18n::percent(shown)))
                                    .font(cosmic::font::bold())
                                    .class(theme::Text::Color(value_col)),
                            ],
                            bar(shown / 100.0, bar_col, Length::Fill, 6.0),
                            text::caption(caption).class(theme::Text::Color(dim(fg(), 0.7))),
                        ]
                        .spacing(6),
                    );
                }
                if stale {
                    col = col.push(
                        text::caption(format!(
                            "{} {}",
                            tr("Stand:", "As of"),
                            i18n::ago(usage.fetched_at, self.now)
                        ))
                        .class(theme::Text::Color(dim(fg(), 0.7))),
                    );
                }
            }
            None if state.loading => {
                col = col.push(text::caption(tr("Lade …", "Loading …")));
            }
            None => {}
        }

        if let Some(err) = &state.error {
            col = col.push(
                row![
                    icon::from_name("dialog-warning-symbolic").size(16).symbolic(true),
                    text::caption(error_text(err, kind)).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        container(col).padding([14, 16]).width(Length::Fill).style(card_style).into()
    }

    // -----------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------

    fn settings_page(&self) -> Element<'_, Message> {
        let cfg = &self.config;

        let header = row![
            button::icon(icon::from_name("go-previous-symbolic"))
                .extra_small()
                .tooltip(tr("Zurück", "Back"))
                .on_press(Message::ShowPage(Page::Overview)),
            text::title4(tr("Einstellungen", "Settings")),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        // Services
        let mut services = settings::section().title(tr("Dienste", "Services"));
        for kind in ProviderKind::ALL {
            let path = match kind {
                ProviderKind::Claude => "~/.claude",
                ProviderKind::Codex => "~/.codex",
            };
            let subtitle = match self.state(kind).plan() {
                Some(plan) => format!("{path} · {plan}"),
                None => path.to_string(),
            };
            services = services.add(settings::item_row(vec![
                logo(kind, cfg.colored_logos, 20),
                column![text::body(kind.name()), text::caption(subtitle)]
                    .width(Length::Fill)
                    .into(),
                toggler(cfg.is_enabled(kind))
                    .on_toggle(move |v| Message::SetConfig(ConfigChange::Provider(kind, v)))
                    .into(),
            ]));
        }

        // Panel
        let labelled = |label: &'static str, control: Element<'static, Message>| -> Element<'static, Message> {
            column![text::body(label), control].spacing(8).into()
        };
        // Which enabled services appear in the panel (all of them stay in this menu).
        let mut panel = settings::section().title(tr("Panel", "Panel"));
        for kind in cfg.enabled_providers() {
            panel = panel.add(settings::item_row(vec![
                logo(kind, cfg.colored_logos, 20),
                column![
                    text::body(kind.name()),
                    text::caption(tr("Im Panel anzeigen", "Show in panel")),
                ]
                .width(Length::Fill)
                .into(),
                toggler(cfg.is_in_panel(kind))
                    .on_toggle(move |v| Message::SetConfig(ConfigChange::InPanel(kind, v)))
                    .into(),
            ]));
        }
        let panel = panel
            .add(labelled(
                tr("Anzeige", "Display"),
                segmented(
                    &[
                        (DisplayMode::Icon, tr("Nur Icon", "Icon only")),
                        (DisplayMode::Percent, tr("Prozent je Dienst", "Percent per service")),
                    ],
                    cfg.display_mode,
                    ConfigChange::DisplayMode,
                ),
            ))
            .add(labelled(
                tr("Im Panel zeigen", "Show in panel"),
                segmented(
                    &[
                        (PanelWindows::Both, tr("Beide", "Both")),
                        (PanelWindows::FiveHour, tr("5 Std.", "5 h")),
                        (PanelWindows::Week, tr("Woche", "Week")),
                    ],
                    cfg.panel_windows,
                    ConfigChange::PanelWindows,
                ),
            ))
            .add(labelled(
                tr("Wert", "Value"),
                segmented(
                    &[
                        (ShowAs::Remaining, tr("Verbleibend", "Remaining")),
                        (ShowAs::Used, tr("Verbraucht", "Used")),
                    ],
                    cfg.show_as,
                    ConfigChange::ShowAs,
                ),
            ))
            .add(settings::item_row(vec![
                column![
                    text::body(tr("Farbige Logos", "Coloured logos")),
                    text::caption(tr("Aus = Panel-Vordergrundfarbe", "Off = panel foreground colour")),
                ]
                .width(Length::Fill)
                .into(),
                toggler(cfg.colored_logos)
                    .on_toggle(|v| Message::SetConfig(ConfigChange::ColoredLogos(v)))
                    .into(),
            ]));

        // Refresh & warnings
        let refresh = settings::section()
            .title(tr("Aktualisierung & Warnungen", "Refresh & warnings"))
            .add(labelled(
                tr("Intervall", "Interval"),
                segmented(
                    &[(60, "1 min"), (300, "5 min"), (600, "10 min"), (900, "15 min")],
                    cfg.refresh_secs,
                    ConfigChange::RefreshSecs,
                ),
            ))
            .add(labelled(
                tr("Warnung unter", "Warn below"),
                segmented(
                    &[(15, "15 %"), (25, "25 %"), (35, "35 %"), (50, "50 %")],
                    cfg.warn_pct,
                    ConfigChange::WarnPct,
                ),
            ))
            .add(labelled(
                tr("Kritisch unter", "Critical below"),
                segmented(
                    &[(5, "5 %"), (10, "10 %"), (15, "15 %")],
                    cfg.critical_pct,
                    ConfigChange::CriticalPct,
                ),
            ))
            .add(settings::item_row(vec![
                column![
                    text::body(tr("Benachrichtigen", "Notify")),
                    text::caption(tr("Wenn ein Limit kritisch wird", "When a limit gets critical")),
                ]
                .width(Length::Fill)
                .into(),
                toggler(cfg.notify_on_critical)
                    .on_toggle(|v| Message::SetConfig(ConfigChange::Notify(v)))
                    .into(),
            ]));

        let body = column![services, panel, refresh].spacing(14);

        column![
            header,
            widget::scrollable(body).height(Length::Shrink),
        ]
        .spacing(14)
        .into()
    }
}
