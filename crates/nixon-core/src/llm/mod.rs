//! LLM backends for cleanup and command mode.
//!
//! Latency trick: the pipeline calls [`Llm::prepare`] when the hotkey goes down, so a
//! backend with a slow start (the Claude Code CLI spawns a Node process) can boot while
//! the user is still speaking. [`Prepared::finish`] then only sends the transcript.

pub mod claude_cli;
pub mod openai;

use std::time::Duration;

use crate::Result;

pub trait Llm: Send + Sync {
    /// Start a request whose system prompt is already known. Must be cheap to drop unused.
    fn prepare(&self, system: &str) -> Result<Box<dyn Prepared>>;

    /// One-shot convenience.
    fn complete(&self, system: &str, user: &str, timeout: Duration) -> Result<String> {
        self.prepare(system)?.finish(user, timeout)
    }
}

pub trait Prepared: Send {
    fn finish(self: Box<Self>, user: &str, timeout: Duration) -> Result<String>;
}

/// Used for `LlmProvider::RulesOnly` and in tests: always fails, so callers fall back to rules.
pub struct NoLlm;

impl Llm for NoLlm {
    fn prepare(&self, _system: &str) -> Result<Box<dyn Prepared>> {
        Err(crate::Error::Llm("LLM disabled".into()))
    }
}
