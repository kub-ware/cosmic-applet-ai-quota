// SPDX-License-Identifier: GPL-3.0-only
//! Last successful snapshot per provider, so values survive restarts and
//! expired logins. Contains only percentages and timestamps, no tokens.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::model::{ProviderKind, Usage};

fn path() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("cosmic-applet-ai-quota").join("usage.json"))
}

pub fn load() -> HashMap<ProviderKind, Usage> {
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default()
}

pub async fn store(data: HashMap<ProviderKind, Usage>) {
    let Some(path) = path() else { return };
    let Ok(json) = serde_json::to_vec_pretty(&data) else { return };
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    let tmp = path.with_extension("json.tmp");
    if tokio::fs::write(&tmp, json).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, &path).await;
    }
}
