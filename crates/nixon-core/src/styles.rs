//! Tone per app category ("Styles"). Personal, work, email and other each get a tone.

use serde::{Deserialize, Serialize};

use crate::context::{find_override, AppCategory, AppContext};
use crate::settings::Settings;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    /// Full capitalization and punctuation.
    Formal,
    /// Capitalized sentences, lighter punctuation (no trailing period on one-liners).
    Casual,
    /// Lowercase, minimal punctuation, like texting.
    VeryCasual,
    /// Like casual, with more exclamation where the speaker sounds excited.
    Excited,
}

impl Tone {
    pub fn instruction(self) -> &'static str {
        match self {
            Tone::Formal => "Use full sentences with standard capitalization and punctuation.",
            Tone::Casual => {
                "Keep it casual: capitalize sentences, but drop the final period of a single short sentence."
            }
            Tone::VeryCasual => "Write like a text message: all lowercase, minimal punctuation, no final period.",
            Tone::Excited => "Keep it casual and upbeat; use an exclamation mark where the speaker sounds excited.",
        }
    }
}

/// Resolve the tone for the focused app: per-app override, else the category style.
pub fn tone_for(ctx: &AppContext, category: AppCategory, settings: &Settings) -> Tone {
    if let Some(t) = find_override(ctx, &settings.app_overrides).and_then(|o| o.tone) {
        return t;
    }
    let s = &settings.styles;
    match category {
        AppCategory::PersonalMessage => s.personal,
        AppCategory::WorkMessage => s.work,
        AppCategory::Email => s.email,
        // Code, AI chats and documents read best formal; the "other" bucket is user-configurable.
        AppCategory::Code | AppCategory::AiChat | AppCategory::Document => Tone::Formal,
        AppCategory::Other => s.other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppOverride;

    #[test]
    fn category_styles() {
        let s = Settings::default();
        let c = AppContext::default();
        assert_eq!(tone_for(&c, AppCategory::PersonalMessage, &s), Tone::Casual);
        assert_eq!(tone_for(&c, AppCategory::Email, &s), Tone::Formal);
    }

    #[test]
    fn override_tone() {
        let mut s = Settings::default();
        s.app_overrides.push(AppOverride {
            matcher: "discord".into(),
            category: AppCategory::PersonalMessage,
            tone: Some(Tone::VeryCasual),
            disabled: false,
        });
        let c = AppContext {
            process: "Discord".into(),
            ..Default::default()
        };
        assert_eq!(
            tone_for(&c, AppCategory::PersonalMessage, &s),
            Tone::VeryCasual
        );
    }
}
