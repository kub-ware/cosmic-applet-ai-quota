// SPDX-License-Identifier: GPL-3.0-only
//! Minimal German/English localisation.

use std::sync::LazyLock;

use chrono::{DateTime, Local, Locale, Utc};

static GERMAN: LazyLock<bool> = LazyLock::new(|| {
    ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .is_some_and(|v| v.starts_with("de"))
});

pub fn is_german() -> bool {
    *GERMAN
}

/// Pick the German or English variant of a string.
pub fn tr(de: &'static str, en: &'static str) -> &'static str {
    if is_german() { de } else { en }
}

fn locale() -> Locale {
    if is_german() { Locale::de_DE } else { Locale::en_US }
}

/// "2 Std. 14 Min." / "2h 14m"
pub fn duration(secs: i64) -> String {
    let secs = secs.max(0);
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    match (is_german(), days, hours) {
        (true, d, h) if d > 0 => format!("{d} T. {h} Std."),
        (true, _, h) if h > 0 => format!("{h} Std. {mins} Min."),
        (true, _, _) => format!("{mins} Min."),
        (false, d, h) if d > 0 => format!("{d}d {h}h"),
        (false, _, h) if h > 0 => format!("{h}h {mins}m"),
        (false, _, _) => format!("{mins}m"),
    }
}

/// Human readable reset time.
/// Within 24 h: "Reset in 2 Std. 14 Min. · 00:12 Uhr", else "Reset Do., 26. Nov. 09:00".
pub fn reset_text(reset: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let local = reset.with_timezone(&Local);
    let secs = (reset - now).num_seconds();
    if secs <= 0 {
        return tr("Zurückgesetzt", "Reset").to_string();
    }
    if secs < 86_400 {
        let clock = local.format("%H:%M");
        if is_german() {
            format!("Reset in {} · {clock} Uhr", duration(secs))
        } else {
            format!("Resets in {} · {clock}", duration(secs))
        }
    } else if is_german() {
        format!("Reset {}", local.format_localized("%a, %-d. %b %H:%M", locale()))
    } else {
        format!("Resets {}", local.format_localized("%a, %b %-d %H:%M", locale()))
    }
}

/// "vor 3 Min." / "3m ago"
pub fn ago(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - then).num_seconds();
    if secs < 60 {
        return tr("gerade eben", "just now").to_string();
    }
    if is_german() {
        format!("vor {}", duration(secs))
    } else {
        format!("{} ago", duration(secs))
    }
}

pub fn percent(v: f32) -> String {
    if is_german() {
        format!("{:.0} %", v)
    } else {
        format!("{:.0}%", v)
    }
}
