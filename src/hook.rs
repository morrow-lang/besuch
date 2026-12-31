//! Reads the shell command that an agent program is about to run, and writes the question.
//!
//! Claude Code starts a program before every command and lets it ask the person:
//! <https://code.claude.com/docs/en/hooks#pretooluse>. The extension for pi, `src/pi.ts`, asks
//! by itself and needs only the text.

use std::path::PathBuf;

use serde_json::{Value, json};

/// A shell command that an agent program is about to run.
#[derive(Debug)]
pub struct Request {
    pub command: String,
    pub folder: PathBuf,
    /// For Claude Code, every field of the tool, because an answer has to repeat them.
    input: Option<Value>,
}

impl Request {
    /// Read what Claude Code sends. `None` if there is nothing to ask about.
    ///
    /// Cursor runs the hooks of Claude Code too, but with "Run Everything" it approves the
    /// question itself. In bypass mode the person has turned questions off, and the program around Claude Code
    /// may answer them itself. A yes would then prove nothing.
    pub fn from_claude_code(text: &str) -> Option<Self> {
        let request: Value = serde_json::from_str(text).ok()?;
        let field = |name: &str| request.get(name)?.as_str();
        if field("hook_event_name")? != "PreToolUse"
            || field("tool_name")? != "Bash"
            || field("permission_mode")? == "bypassPermissions"
            || request.get("cursor_version").is_some()
        {
            return None;
        }
        let input = request.get("tool_input")?.clone();
        Some(Self {
            command: input.get("command")?.as_str()?.to_owned(),
            folder: field("cwd")?.into(),
            input: Some(input),
        })
    }

    pub fn from_pi(text: &str) -> Option<Self> {
        let request: Value = serde_json::from_str(text).ok()?;
        let field = |name: &str| request.get(name)?.as_str();
        Some(Self {
            command: field("command")?.to_owned(),
            folder: field("folder")?.into(),
            input: None,
        })
    }

    /// Ask the person, and run `command` instead if they agree.
    pub fn ask(self, text: &str, command: String) -> String {
        let Some(mut input) = self.input else {
            return json!({"text": text, "command": command}).to_string();
        };
        if let Some(fields) = input.as_object_mut() {
            fields.insert(String::from("command"), Value::String(command));
        }
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": text,
                "updatedInput": input,
            }
        })
        .to_string()
    }
}
