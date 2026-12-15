//! Developer mode: spoken code formatting ("camel case user id" -> userId,
//! "at file utils dot ts" -> @utils.ts). OWNER: text agent. Implementation TODO.

/// Apply spoken code-formatting commands. Only called when developer mode is on or the
/// focused app is a code editor / AI IDE.
pub fn apply(text: &str) -> String {
    text.to_string()
}
