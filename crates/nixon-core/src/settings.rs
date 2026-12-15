//! User settings. Stored as one JSON blob in the `settings` table (see `store`).
//! Every field has a default so old settings files keep loading after upgrades.

use serde::{Deserialize, Serialize};

use crate::context::AppCategory;
use crate::styles::Tone;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Push-to-talk chord, e.g. "Ctrl+Meta" (Windows: Ctrl+Win). Modifier-only chords are allowed.
    pub hotkey: String,
    /// Chord for command mode (edit selected text with a spoken instruction).
    pub command_hotkey: String,
    /// Max gap between two taps of `hotkey` that starts hands-free mode.
    pub double_tap_ms: u64,
    /// Input device name; `None` = system default.
    pub microphone: Option<String>,
    pub sounds: bool,
    pub launch_at_login: bool,
    pub pill_position: PillPosition,
    /// BCP-47-ish language hint ("en", "es") or "auto".
    pub language: String,
    pub stt: SttSettings,
    pub llm: LlmSettings,
    pub styles: StyleSettings,
    pub app_overrides: Vec<AppOverride>,
    pub privacy: PrivacySettings,
    pub whisper_mode: bool,
    pub developer_mode: bool,
    /// Read text near the cursor (via a select-all-free method) for context. Off by default.
    pub read_nearby_text: bool,
    /// After inserting, check whether the user corrected names or terms in the field and add
    /// them to the dictionary. Reads the field only transiently, never stores its text.
    pub learn_from_edits: bool,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: default_hotkey().into(),
            command_hotkey: default_command_hotkey().into(),
            double_tap_ms: 350,
            microphone: None,
            sounds: true,
            launch_at_login: false,
            pill_position: PillPosition::BottomCenter,
            language: "auto".into(),
            stt: SttSettings::default(),
            llm: LlmSettings::default(),
            styles: StyleSettings::default(),
            app_overrides: Vec::new(),
            privacy: PrivacySettings::default(),
            whisper_mode: false,
            developer_mode: false,
            read_nearby_text: false,
            learn_from_edits: true,
            onboarded: false,
        }
    }
}

pub fn default_hotkey() -> &'static str {
    "Ctrl+Meta"
}

pub fn default_command_hotkey() -> &'static str {
    "Ctrl+Alt"
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PillPosition {
    BottomCenter,
    TopCenter,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SttSettings {
    pub provider: SttProvider,
    /// Local model file name inside the models dir, e.g. "ggml-base.bin" (multilingual, auto-detects language).
    pub local_model: String,
    /// OpenAI-compatible transcription endpoint (Groq, OpenAI, a local faster-whisper server...).
    pub cloud_url: String,
    pub cloud_model: String,
    /// Read from env var NIXON_STT_API_KEY when empty.
    pub cloud_api_key: String,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            provider: SttProvider::Local,
            local_model: "ggml-base.bin".into(),
            cloud_url: "https://api.groq.com/openai/v1/audio/transcriptions".into(),
            cloud_model: "whisper-large-v3-turbo".into(),
            cloud_api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SttProvider {
    Local,
    Cloud,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LlmSettings {
    pub provider: LlmProvider,
    /// Path or name of the Claude Code CLI binary.
    pub claude_bin: String,
    /// Model alias passed to `claude --model`. Haiku is the fastest.
    pub claude_model: String,
    /// OpenAI-compatible chat endpoint (Ollama: http://localhost:11434/v1/chat/completions).
    pub openai_url: String,
    pub openai_model: String,
    pub openai_api_key: String,
    /// If the LLM has not answered by then, insert the rule-based cleanup instead.
    pub timeout_ms: u64,
}

impl Default for LlmSettings {
    fn default() -> Self {
        Self {
            provider: LlmProvider::ClaudeCli,
            claude_bin: "claude".into(),
            claude_model: "haiku".into(),
            openai_url: "http://localhost:11434/v1/chat/completions".into(),
            openai_model: "llama3.2".into(),
            openai_api_key: String::new(),
            timeout_ms: 6000,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LlmProvider {
    /// Claude Code CLI on the user's subscription (`claude -p`).
    ClaudeCli,
    /// Any OpenAI-compatible chat endpoint, including local Ollama.
    OpenAiCompatible,
    /// Rule-based cleanup only. Fastest, fully offline, less polished.
    RulesOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StyleSettings {
    pub personal: Tone,
    pub work: Tone,
    pub email: Tone,
    pub other: Tone,
}

impl Default for StyleSettings {
    fn default() -> Self {
        Self {
            personal: Tone::Casual,
            work: Tone::Formal,
            email: Tone::Formal,
            other: Tone::Formal,
        }
    }
}

/// Force a category (and optionally a tone) for a given app, matched case-insensitively
/// against the process name or window title.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppOverride {
    pub matcher: String,
    pub category: AppCategory,
    #[serde(default)]
    pub tone: Option<Tone>,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PrivacySettings {
    /// Never send anything off the machine: forces local STT and Ollama/rules LLM.
    pub local_only: bool,
    /// Do not write history rows at all.
    pub zero_retention: bool,
    /// Keep the WAV of each dictation (off by default).
    pub store_audio: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults() {
        let s: Settings =
            serde_json::from_str(r#"{"hotkey":"Ctrl+Space","llm":{"timeout_ms":100}}"#).unwrap();
        assert_eq!(s.hotkey, "Ctrl+Space");
        assert_eq!(s.llm.timeout_ms, 100);
        assert_eq!(s.llm.claude_model, "haiku");
        assert_eq!(s.double_tap_ms, 350);
        assert!(
            s.learn_from_edits,
            "older settings files turn edit learning on"
        );
    }

    #[test]
    fn roundtrip() {
        let s = Settings::default();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s, back);
    }
}
