//! OpenAI-compatible chat completions (Ollama, LM Studio, llama.cpp server, OpenAI, Groq...).

use std::time::Duration;

use serde_json::{json, Value};

use super::{Llm, Prepared};
use crate::{Error, Result};

pub struct OpenAiCompatible {
    pub url: String,
    pub model: String,
    pub api_key: String,
}

impl Llm for OpenAiCompatible {
    fn prepare(&self, system: &str) -> Result<Box<dyn Prepared>> {
        Ok(Box::new(PreparedChat {
            url: self.url.clone(),
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            system: system.to_string(),
        }))
    }
}

struct PreparedChat {
    url: String,
    model: String,
    api_key: String,
    system: String,
}

pub fn request_body(model: &str, system: &str, user: &str) -> Value {
    json!({
        "model": model,
        "temperature": 0,
        "stream": false,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ]
    })
}

pub fn parse_response(v: &Value) -> Result<String> {
    v.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Llm(format!("unexpected response: {v}")))
}

impl Prepared for PreparedChat {
    fn finish(self: Box<Self>, user: &str, timeout: Duration) -> Result<String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into();
        let mut req = agent.post(&self.url);
        if !self.api_key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {}", self.api_key));
        }
        let mut resp = req
            .send_json(request_body(&self.model, &self.system, user))
            .map_err(|e| Error::Llm(e.to_string()))?;
        let status = resp.status();
        let v: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| Error::Llm(e.to_string()))?;
        if !status.is_success() {
            return Err(Error::Llm(format!("HTTP {status}: {v}")));
        }
        parse_response(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_and_parse() {
        let b = request_body("m", "s", "u");
        assert_eq!(b["messages"][1]["content"], "u");
        let r = json!({"choices":[{"message":{"content":"ok"}}]});
        assert_eq!(parse_response(&r).unwrap(), "ok");
        assert!(parse_response(&json!({})).is_err());
    }
}
