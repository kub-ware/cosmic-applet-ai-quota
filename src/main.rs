// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod cache;
mod config;
mod i18n;
mod icons;
mod model;
mod providers;
mod views;

fn main() -> cosmic::iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,cosmic_applet_ai_quota=info".into()),
        )
        .init();
    cosmic::applet::run::<app::AiQuota>(())
}
