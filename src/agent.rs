//! Notices when a coding agent starts Besuch, and how far the person lets agents go.
//!
//! This keeps an agent that follows its instructions within the person's limit. An agent with
//! a shell can clear these variables or start a program without Besuch, so it is no sandbox.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::danger::Level;
use crate::text::plain;

/// Variables that agent programs set for the commands they start. Left out are variables that
/// editors also set in the terminals people type in.
pub const MARKERS: [&str; 12] = [
    "AI_AGENT",
    "CLAUDE_CODE_CHILD_SESSION",
    "CODEX_THREAD_ID",
    "CODEX_CI",
    "CODEX_SANDBOX",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "COPILOT_CLI",
    "COPILOT_AGENT_SESSION_ID",
    "OPENCODE",
    "ANTIGRAVITY_AGENT",
    "AUGMENT_AGENT",
];

/// The limit when the person has not set one.
const DEFAULT: Level = Level::Low;
const SETTING: &str = "agent-limit";

/// A coding agent that started Besuch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agent {
    /// The variable that gave it away.
    pub marker: &'static str,
    /// The highest danger it may run without asking the person.
    pub limit: Level,
}

/// The variable that shows a coding agent started this process, if any.
pub fn marker() -> Option<&'static str> {
    let is_set = |name: &&str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    MARKERS.into_iter().find(is_set)
}

impl Agent {
    /// The agent that started this process, if any. Settings that cannot be read are an error,
    /// because guessing could allow more than the person wants.
    pub fn here() -> Result<Option<Self>, String> {
        let Some(marker) = marker() else {
            return Ok(None);
        };
        let limit = agent_limit()?;
        Ok(Some(Self { marker, limit }))
    }

    /// An agent that will start Besuch later, for questions before that.
    pub fn assumed() -> Result<Self, String> {
        Ok(Self {
            marker: MARKERS[0],
            limit: agent_limit()?,
        })
    }
}

/// The highest danger agents may run without asking, from the person's settings.
pub fn agent_limit() -> Result<Level, String> {
    let path = settings_file()?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("Cannot read {}: {err}", shown(&path))),
    };
    limit(&text).map_err(|err| format!("{}: {err}", shown(&path)))
}

/// `settings.toml` in `$XDG_CONFIG_HOME/besuch`, or in `~/.config/besuch`.
pub fn settings_file() -> Result<PathBuf, String> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .map(|config| config.join(crate::NAME).join("settings.toml"))
        .ok_or_else(|| String::from("cannot find your home folder"))
}

fn shown(path: &std::path::Path) -> String {
    plain(&path.display().to_string())
}

/// Read the limit. The file is TOML with one possible key, so this accepts just that much.
fn limit(text: &str) -> Result<Level, String> {
    let mut found = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.split_once('#').map_or(line, |(before, _)| before);
        if line.trim().is_empty() {
            continue;
        }
        let number = index.saturating_add(1);
        let level = line
            .split_once('=')
            .filter(|(key, _)| key.trim() == SETTING)
            .and_then(|(_, value)| value.trim().strip_prefix('"')?.strip_suffix('"'))
            .and_then(Level::parse)
            .ok_or_else(|| {
                format!(
                    "line {number} is not a setting.\nWrite {SETTING} = \"low\", or harmless, \
                     medium, high or critical."
                )
            })?;
        if found.replace(level).is_some() {
            return Err(format!("line {number} sets {SETTING} again"));
        }
    }
    Ok(found.unwrap_or(DEFAULT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_limit() {
        for (text, expected) in [
            ("", Level::Low),
            ("# nothing set\n\n", Level::Low),
            ("agent-limit = \"harmless\"\n", Level::Harmless),
            ("agent-limit=\"high\" # my own machine", Level::High),
        ] {
            assert_eq!(limit(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn a_setting_it_does_not_understand_is_an_error() {
        for text in [
            "agent-limit = high",
            "agent-limit = \"hihg\"",
            "agent_limit = \"low\"",
            "[agent]\nlimit = \"low\"",
            "agent-limit = \"low\"\nagent-limit = \"critical\"",
        ] {
            assert!(limit(text).is_err(), "{text}");
        }
    }
}
