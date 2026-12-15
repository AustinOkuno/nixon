//! What app is the user dictating into? Decides tone, formatting and code-awareness.

use serde::{Deserialize, Serialize};

use crate::settings::AppOverride;

/// Snapshot of the focused window, captured by the shell when recording starts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AppContext {
    /// Executable name, e.g. "slack.exe", "code", "thunderbird".
    pub process: String,
    pub window_title: String,
    /// Optional text near the cursor or visible on screen, used for name spelling and continuity.
    pub nearby_text: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum AppCategory {
    PersonalMessage,
    WorkMessage,
    Email,
    Code,
    AiChat,
    Document,
    Other,
}

impl AppCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::PersonalMessage => "a personal chat app",
            Self::WorkMessage => "a work chat app",
            Self::Email => "an email client",
            Self::Code => "a code editor or terminal",
            Self::AiChat => "an AI assistant chat box",
            Self::Document => "a document editor",
            Self::Other => "a text field",
        }
    }
}

/// Keyword table: (needle in lowercase process or title, category). First match wins,
/// so more specific needles come first.
const RULES: &[(&str, AppCategory)] = &[
    // AI chats (often in browsers, so match on title too)
    ("claude", AppCategory::AiChat),
    ("chatgpt", AppCategory::AiChat),
    ("gemini", AppCategory::AiChat),
    ("perplexity", AppCategory::AiChat),
    // Code
    ("cursor", AppCategory::Code),
    ("windsurf", AppCategory::Code),
    ("visual studio code", AppCategory::Code),
    ("code.exe", AppCategory::Code),
    ("vscodium", AppCategory::Code),
    ("zed", AppCategory::Code),
    ("jetbrains", AppCategory::Code),
    ("idea", AppCategory::Code),
    ("pycharm", AppCategory::Code),
    ("rustrover", AppCategory::Code),
    ("nvim", AppCategory::Code),
    ("vim", AppCategory::Code),
    ("emacs", AppCategory::Code),
    ("sublime", AppCategory::Code),
    ("terminal", AppCategory::Code),
    ("konsole", AppCategory::Code),
    ("alacritty", AppCategory::Code),
    ("kitty", AppCategory::Code),
    ("wezterm", AppCategory::Code),
    ("powershell", AppCategory::Code),
    ("windowsterminal", AppCategory::Code),
    ("cmd.exe", AppCategory::Code),
    ("github", AppCategory::Code),
    // Email
    ("outlook", AppCategory::Email),
    ("thunderbird", AppCategory::Email),
    ("gmail", AppCategory::Email),
    ("mail", AppCategory::Email),
    ("proton", AppCategory::Email),
    // Work chat
    ("slack", AppCategory::WorkMessage),
    ("teams", AppCategory::WorkMessage),
    ("mattermost", AppCategory::WorkMessage),
    ("linear", AppCategory::WorkMessage),
    ("jira", AppCategory::WorkMessage),
    // Personal chat
    ("discord", AppCategory::PersonalMessage),
    ("whatsapp", AppCategory::PersonalMessage),
    ("telegram", AppCategory::PersonalMessage),
    ("signal", AppCategory::PersonalMessage),
    ("messenger", AppCategory::PersonalMessage),
    ("messages", AppCategory::PersonalMessage),
    ("instagram", AppCategory::PersonalMessage),
    // Documents
    ("word", AppCategory::Document),
    ("libreoffice", AppCategory::Document),
    ("google docs", AppCategory::Document),
    ("notion", AppCategory::Document),
    ("obsidian", AppCategory::Document),
    ("onenote", AppCategory::Document),
];

/// Returns the user's override for this app, if any.
pub fn find_override<'a>(
    ctx: &AppContext,
    overrides: &'a [AppOverride],
) -> Option<&'a AppOverride> {
    let process = ctx.process.to_lowercase();
    let title = ctx.window_title.to_lowercase();
    overrides.iter().find(|o| {
        let m = o.matcher.trim().to_lowercase();
        !m.is_empty() && (process.contains(&m) || title.contains(&m))
    })
}

pub fn classify(ctx: &AppContext, overrides: &[AppOverride]) -> AppCategory {
    if let Some(o) = find_override(ctx, overrides) {
        return o.category;
    }
    let process = ctx.process.to_lowercase();
    let title = ctx.window_title.to_lowercase();
    // Process name is more reliable than title (a browser title contains page text).
    for (needle, cat) in RULES {
        if process.contains(needle) {
            return *cat;
        }
    }
    for (needle, cat) in RULES {
        if title.contains(needle) {
            return *cat;
        }
    }
    AppCategory::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(p: &str, t: &str) -> AppContext {
        AppContext {
            process: p.into(),
            window_title: t.into(),
            nearby_text: None,
        }
    }

    #[test]
    fn classifies_common_apps() {
        assert_eq!(
            classify(&ctx("slack.exe", "general"), &[]),
            AppCategory::WorkMessage
        );
        assert_eq!(
            classify(&ctx("Code.exe", "main.rs - nixon"), &[]),
            AppCategory::Code
        );
        assert_eq!(
            classify(&ctx("thunderbird", "Inbox"), &[]),
            AppCategory::Email
        );
        assert_eq!(
            classify(&ctx("firefox", "Inbox - Gmail"), &[]),
            AppCategory::Email
        );
        assert_eq!(
            classify(&ctx("chrome.exe", "Claude"), &[]),
            AppCategory::AiChat
        );
        assert_eq!(
            classify(&ctx("Discord", "friends"), &[]),
            AppCategory::PersonalMessage
        );
        assert_eq!(
            classify(&ctx("gedit", "notes.txt"), &[]),
            AppCategory::Other
        );
    }

    #[test]
    fn process_beats_title() {
        // Slack window whose title mentions gmail stays a work chat.
        assert_eq!(
            classify(&ctx("slack", "re: gmail outage"), &[]),
            AppCategory::WorkMessage
        );
    }

    #[test]
    fn override_wins() {
        let o = vec![AppOverride {
            matcher: "Slack".into(),
            category: AppCategory::PersonalMessage,
            tone: None,
            disabled: false,
        }];
        assert_eq!(
            classify(&ctx("slack", ""), &o),
            AppCategory::PersonalMessage
        );
    }
}
