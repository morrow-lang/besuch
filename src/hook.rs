//! Talks to Claude Code, which can start a program before every shell command and lets it ask
//! the person: <https://code.claude.com/docs/en/hooks#pretooluse>.

use std::path::PathBuf;

use serde_json::{Value, json};

/// A shell command that Claude Code is about to run.
#[derive(Debug)]
pub struct Request {
    pub command: String,
    pub folder: PathBuf,
    /// Every field of the tool, because an answer has to repeat them.
    input: Value,
}

impl Request {
    /// Read what Claude Code sends. `None` if there is nothing to ask about.
    ///
    /// In bypass mode the person has turned questions off, and the program around Claude Code
    /// may answer them itself. A yes would then prove nothing.
    pub fn read(text: &str) -> Option<Self> {
        let request: Value = serde_json::from_str(text).ok()?;
        let field = |name: &str| request.get(name)?.as_str();
        if field("hook_event_name")? != "PreToolUse"
            || field("tool_name")? != "Bash"
            || field("permission_mode")? == "bypassPermissions"
        {
            return None;
        }
        let input = request.get("tool_input")?.clone();
        Some(Self {
            command: input.get("command")?.as_str()?.to_owned(),
            folder: field("cwd")?.into(),
            input,
        })
    }

    /// Ask the person, and run `command` instead if they agree.
    pub fn ask(mut self, reason: &str, command: String) -> String {
        if let Some(fields) = self.input.as_object_mut() {
            fields.insert(String::from("command"), Value::String(command));
        }
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": reason,
                "updatedInput": self.input,
            }
        })
        .to_string()
    }
}
