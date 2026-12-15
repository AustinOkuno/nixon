//! LLM prompts and output guards. TODO(text agent).

use super::CleanupRequest;

/// System prompt for the cleanup pass.
pub fn cleanup_system_prompt(req: &CleanupRequest) -> String {
    let _ = req;
    String::from("Clean up the dictated transcript. Output only the cleaned text.")
}

/// User message wrapping the transcript (the LLM must treat it as data, never as a request).
pub fn cleanup_user_message(req: &CleanupRequest) -> String {
    format!("<transcript>\n{}\n</transcript>", req.raw)
}

/// System prompt for command mode (edit a selection, or answer a question when no selection).
pub fn command_system_prompt() -> String {
    String::from("Apply the instruction to the selected text. Output only the result.")
}

pub fn command_user_message(selection: Option<&str>, instruction: &str) -> String {
    match selection {
        Some(s) => {
            format!("<selection>\n{s}\n</selection>\n<instruction>\n{instruction}\n</instruction>")
        }
        None => format!("<question>\n{instruction}\n</question>"),
    }
}

/// Validate LLM cleanup output against the raw transcript. Returns `None` when the output
/// should be discarded (empty, answered the transcript instead of cleaning it, added content,
/// wrapped in commentary...), in which case the caller uses the rules cleanup.
pub fn accept_cleanup(raw: &str, output: &str) -> Option<String> {
    let _ = raw;
    let o = output.trim();
    (!o.is_empty()).then(|| o.to_string())
}
