// SPDX-License-Identifier: GPL-3.0-only

use cosmic::widget::icon;

use crate::model::ProviderKind;

const APP: &[u8] = include_bytes!("../res/icons/KubWare.aiquota.CosmicApplet-symbolic.svg");
const CLAUDE: &[u8] = include_bytes!("../res/icons/claude.svg");
const CLAUDE_SYMBOLIC: &[u8] = include_bytes!("../res/icons/claude-symbolic.svg");
const OPENAI_SYMBOLIC: &[u8] = include_bytes!("../res/icons/openai-symbolic.svg");

pub fn app() -> icon::Handle {
    icon::from_svg_bytes(APP).symbolic(true)
}

/// Provider logo. `colored` only affects Claude – the OpenAI mark is monochrome
/// and always follows the foreground colour.
pub fn provider(kind: ProviderKind, colored: bool) -> icon::Handle {
    match (kind, colored) {
        (ProviderKind::Claude, true) => icon::from_svg_bytes(CLAUDE),
        (ProviderKind::Claude, false) => icon::from_svg_bytes(CLAUDE_SYMBOLIC).symbolic(true),
        (ProviderKind::Codex, _) => icon::from_svg_bytes(OPENAI_SYMBOLIC).symbolic(true),
    }
}
