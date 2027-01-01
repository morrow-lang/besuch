//! Notices when a coding agent starts Besuch, and how far the person lets agents go.
//!
//! This keeps an agent that follows its instructions within the person's limit. An agent with
//! a shell can clear these variables or start a program without Besuch, so it is no sandbox.

use crate::danger::Level;
use crate::settings::Settings;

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

/// A coding agent that started Besuch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agent {
    /// The variable that gave it away.
    pub marker: &'static str,
    /// The highest danger it may run without asking the person.
    pub limit: Level,
    /// Whether the person wants a window for what goes beyond the limit.
    pub window: bool,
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
        Self::with(marker).map(Some)
    }

    fn with(marker: &'static str) -> Result<Self, String> {
        let settings = Settings::read()?;
        Ok(Self {
            marker,
            limit: settings.agent_limit,
            window: settings.agent_window,
        })
    }

    /// An agent that will start Besuch later, for questions before that.
    pub fn assumed() -> Result<Self, String> {
        Self::with(MARKERS[0])
    }
}
