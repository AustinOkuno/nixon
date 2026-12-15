//! Backend → UI event names and payloads (docs/ARCHITECTURE.md, "Events").

use nixon_core::hotkey::Mode;
use nixon_core::pipeline::Outcome;
use serde::Serialize;

pub const PILL_STATE: &str = "pill-state";
pub const AUDIO_LEVEL: &str = "audio-level";
pub const DICTATION_RESULT: &str = "dictation-result";
pub const MODEL_PROGRESS: &str = "model-progress";
pub const HISTORY_CHANGED: &str = "history-changed";
pub const SETTINGS_CHANGED: &str = "settings-changed";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PillState {
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl PillState {
    pub fn idle() -> Self {
        Self {
            state: "idle",
            mode: None,
            message: None,
        }
    }
    pub fn recording(mode: Mode) -> Self {
        Self {
            state: "recording",
            mode: Some(mode_name(mode)),
            message: None,
        }
    }
    pub fn processing(mode: Mode) -> Self {
        Self {
            state: "processing",
            mode: Some(mode_name(mode)),
            message: None,
        }
    }
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            state: "error",
            mode: None,
            message: Some(message.into()),
        }
    }
}

pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::PushToTalk => "push-to-talk",
        Mode::HandsFree => "hands-free",
        Mode::Command => "command",
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct TimingsPayload {
    pub stt_ms: u64,
    pub llm_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct DictationResult {
    pub raw: String,
    pub text: String,
    pub used_llm: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub llm_note: Option<String>,
    pub timings: TimingsPayload,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl DictationResult {
    pub fn from_outcome(o: &Outcome, error: Option<String>) -> Self {
        Self {
            raw: o.raw.clone(),
            text: o.text.clone(),
            used_llm: o.used_llm,
            llm_note: o.llm_note.clone(),
            timings: TimingsPayload {
                stt_ms: o.timings.stt_ms,
                llm_ms: o.timings.llm_ms,
                total_ms: o.timings.total_ms,
            },
            error,
        }
    }

    pub fn failed(error: String) -> Self {
        Self {
            error: Some(error),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ModelProgress {
    pub name: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    /// Set once on the final event when the download failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pill_state_shapes() {
        assert_eq!(
            serde_json::to_value(PillState::idle()).unwrap(),
            json!({"state": "idle"})
        );
        assert_eq!(
            serde_json::to_value(PillState::recording(Mode::HandsFree)).unwrap(),
            json!({"state": "recording", "mode": "hands-free"})
        );
        assert_eq!(
            serde_json::to_value(PillState::error("no mic")).unwrap(),
            json!({"state": "error", "message": "no mic"})
        );
    }

    #[test]
    fn dictation_result_shape() {
        let o = Outcome {
            raw: "um hi".into(),
            text: "Hi.".into(),
            used_llm: true,
            ..Default::default()
        };
        let v = serde_json::to_value(DictationResult::from_outcome(&o, None)).unwrap();
        assert_eq!(
            v,
            json!({"raw": "um hi", "text": "Hi.", "used_llm": true,
                   "timings": {"stt_ms": 0, "llm_ms": 0, "total_ms": 0}})
        );
    }
}
