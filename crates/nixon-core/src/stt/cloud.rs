//! OpenAI-compatible `/audio/transcriptions` client (Groq, OpenAI, local faster-whisper
//! servers such as speaches).

use std::time::Duration;

use serde_json::Value;

use super::{SttOptions, Transcriber, Transcript};
use crate::audio::{self, AudioClip};
use crate::{Error, Result};

/// Env var read when `api_key` is empty.
pub const API_KEY_ENV: &str = "NIXON_STT_API_KEY";
const TIMEOUT: Duration = Duration::from_secs(30);
const BOUNDARY: &str = "----nixon-stt-7f3a9c1e5b2d4086";

pub struct CloudTranscriber {
    pub url: String,
    pub model: String,
    pub api_key: String,
}

impl CloudTranscriber {
    /// `api_key`, else `NIXON_STT_API_KEY`, else none (local servers often need no key).
    pub fn resolved_api_key(&self) -> Option<String> {
        Some(self.api_key.trim().to_string())
            .filter(|k| !k.is_empty())
            .or_else(|| std::env::var(API_KEY_ENV).ok())
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
    }
}

/// `Content-Type` header value matching [`multipart_body`].
pub fn content_type() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// multipart/form-data body: `file` (audio.wav), `model`, `response_format=json`, and
/// `language` (omitted for "auto"/empty) and `prompt` (omitted when empty).
pub fn multipart_body(wav: &[u8], model: &str, opts: &SttOptions) -> Vec<u8> {
    let mut b = Vec::with_capacity(wav.len() + 1024);
    let field = |b: &mut Vec<u8>, name: &str, value: &str| {
        b.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    field(&mut b, "model", model);
    field(&mut b, "response_format", "json");
    let lang = opts.language.trim();
    if !lang.is_empty() && !lang.eq_ignore_ascii_case("auto") {
        field(&mut b, "language", lang);
    }
    let prompt = opts.prompt.trim();
    if !prompt.is_empty() {
        field(&mut b, "prompt", prompt);
    }
    b.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    b.extend_from_slice(wav);
    b.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    b
}

/// Parse `{"text": ..., "language"?: ...}`.
pub fn parse_response(body: &str) -> Result<Transcript> {
    let v: Value = serde_json::from_str(body)
        .map_err(|_| Error::Stt(format!("unexpected response: {}", snippet(body))))?;
    let text = v
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Stt(format!("response has no text: {}", snippet(body))))?;
    Ok(Transcript {
        text: text.trim().to_string(),
        language: v
            .get("language")
            .and_then(Value::as_str)
            .filter(|l| !l.is_empty())
            .map(str::to_string),
    })
}

/// Human-readable error for a non-2xx response.
pub fn http_error(status: u16, body: &str) -> Error {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| snippet(body));
    let hint = match status {
        401 | 403 => format!("API key rejected (set it in Settings or {API_KEY_ENV})"),
        413 => "recording too large for the provider; dictate shorter clips".into(),
        429 => "rate limited by the provider; wait a moment or switch to local STT".into(),
        _ => "request failed".into(),
    };
    Error::Stt(format!("HTTP {status}: {hint}: {detail}"))
}

fn snippet(s: &str) -> String {
    s.trim().chars().take(200).collect()
}

impl Transcriber for CloudTranscriber {
    fn transcribe(&self, clip: &AudioClip, opts: &SttOptions) -> Result<Transcript> {
        let body = multipart_body(&audio::encode_wav(clip), &self.model, opts);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into();
        let mut req = agent
            .post(&self.url)
            .header("Content-Type", &content_type());
        if let Some(key) = self.resolved_api_key() {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        let mut resp = req
            .send(&body[..])
            .map_err(|e| Error::Stt(format!("{}: {e}", self.url)))?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Stt(e.to_string()))?;
        if !(200..300).contains(&status) {
            return Err(http_error(status, &text));
        }
        let mut t = parse_response(&text)?;
        t.text = super::drop_hallucination(&t.text);
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(language: &str, prompt: &str) -> SttOptions {
        SttOptions {
            language: language.into(),
            prompt: prompt.into(),
        }
    }

    #[test]
    fn body_has_all_fields() {
        let wav = b"RIFF\x00\x01fakewav";
        let b = multipart_body(wav, "whisper-large-v3-turbo", &opts("de", "Nixon, Tauri"));
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with(&format!("--{BOUNDARY}\r\n")));
        assert!(s.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo\r\n"));
        assert!(s.contains("name=\"response_format\"\r\n\r\njson\r\n"));
        assert!(s.contains("name=\"language\"\r\n\r\nde\r\n"));
        assert!(s.contains("name=\"prompt\"\r\n\r\nNixon, Tauri\r\n"));
        assert!(
            s.contains("name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n")
        );
        assert!(s.ends_with(&format!("\r\n--{BOUNDARY}--\r\n")));
        // Binary file payload kept byte-exact.
        assert!(b.windows(wav.len()).any(|w| w == wav));
        assert!(content_type().ends_with(BOUNDARY));
    }

    #[test]
    fn body_omits_auto_language_and_empty_prompt() {
        for lang in ["auto", "AUTO", ""] {
            let s =
                String::from_utf8_lossy(&multipart_body(b"x", "m", &opts(lang, " "))).into_owned();
            assert!(!s.contains("name=\"language\""), "{lang}");
            assert!(!s.contains("name=\"prompt\""));
        }
    }

    #[test]
    fn parses_text_and_language() {
        let t = parse_response(r#"{"text":" Hello world. ","language":"en"}"#).unwrap();
        assert_eq!(t.text, "Hello world.");
        assert_eq!(t.language.as_deref(), Some("en"));
        let t = parse_response(r#"{"text":"Hallo","x_groq":{"id":"1"}}"#).unwrap();
        assert_eq!(t.language, None);
        assert!(parse_response("<html>bad gateway</html>").is_err());
        assert!(parse_response(r#"{"error":"nope"}"#).is_err());
    }

    #[test]
    fn http_errors_are_actionable() {
        let e = http_error(401, r#"{"error":{"message":"Invalid API Key"}}"#).to_string();
        assert!(e.contains("401") && e.contains("API key") && e.contains("Invalid API Key"));
        assert!(e.contains(API_KEY_ENV));
        assert!(http_error(413, "too big").to_string().contains("too large"));
        assert!(http_error(429, "").to_string().contains("rate limited"));
        assert!(http_error(500, "oops").to_string().contains("oops"));
    }

    #[test]
    fn api_key_prefers_struct() {
        let t = CloudTranscriber {
            url: String::new(),
            model: String::new(),
            api_key: " sk-1 ".into(),
        };
        assert_eq!(t.resolved_api_key().as_deref(), Some("sk-1"));
    }

    #[test]
    fn posts_to_local_server() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/v1/audio/transcriptions",
            listener.local_addr().unwrap()
        );
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            // Read until the closing boundary arrives.
            while !String::from_utf8_lossy(&req).contains(&format!("--{BOUNDARY}--")) {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
            }
            let body = r#"{"text":"hi there","language":"en"}"#;
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&req).into_owned()
        });
        let t = CloudTranscriber {
            url,
            model: "m".into(),
            api_key: "k".into(),
        };
        let clip = AudioClip {
            samples: vec![0.1; 1600],
            sample_rate: 16000,
        };
        let tr = t.transcribe(&clip, &opts("auto", "")).unwrap();
        assert_eq!(tr.text, "hi there");
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /v1/audio/transcriptions"));
        let lower = req.to_lowercase();
        assert!(lower.contains("authorization: bearer k"));
        assert!(lower.contains("content-type: multipart/form-data; boundary="));
    }
}
