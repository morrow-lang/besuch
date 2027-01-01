//! What the person chose in `settings.toml`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::danger::Level;
use crate::text::plain;

const AGENT_LIMIT: &str = "agent-limit";
const ASK: &str = "ask";
const AGENT_ASK: &str = "agent-ask";

/// Where Besuch asks about a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ask {
    #[default]
    Terminal,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// The highest danger agents may run without asking.
    pub agent_limit: Level,
    pub ask: Ask,
    /// Whether a window asks the person when an agent wants more than its limit. Off by default,
    /// because an agent that controls the mouse could answer.
    pub agent_window: bool,
}

impl Settings {
    pub fn read() -> Result<Self, String> {
        let path = file()?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(format!("Cannot read {}: {err}", shown(&path))),
        };
        Self::parse(&text).map_err(|err| format!("{}: {err}", shown(&path)))
    }

    /// The file is TOML with three possible keys, so this accepts just that much.
    fn parse(text: &str) -> Result<Self, String> {
        let mut limit = None;
        let mut ask = None;
        let mut agent_ask = None;
        for (index, line) in text.lines().enumerate() {
            let line = line.split_once('#').map_or(line, |(before, _)| before);
            if line.trim().is_empty() {
                continue;
            }
            let number = index.saturating_add(1);
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            let value = value
                .trim()
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'));
            let again = match key.trim() {
                AGENT_LIMIT => value
                    .and_then(Level::parse)
                    .map(|level| limit.replace(level).is_some()),
                ASK => match value {
                    Some("terminal") => Some(Ask::Terminal),
                    Some("window") => Some(Ask::Window),
                    _ => None,
                }
                .map(|place| ask.replace(place).is_some()),
                AGENT_ASK => match value {
                    Some("never") => Some(false),
                    Some("window") => Some(true),
                    _ => None,
                }
                .map(|window| agent_ask.replace(window).is_some()),
                _ => None,
            };
            match again {
                Some(false) => {}
                Some(true) => return Err(format!("line {number} sets {} again", key.trim())),
                None => {
                    return Err(format!(
                        "line {number} is not a setting.\nWrite {AGENT_LIMIT} = \"low\", or \
                         harmless, medium, high or critical.\nWrite {ASK} = \"terminal\", or \
                         window.\nWrite {AGENT_ASK} = \"never\", or window."
                    ));
                }
            }
        }
        Ok(Self {
            agent_limit: limit.unwrap_or(Level::Low),
            ask: ask.unwrap_or_default(),
            agent_window: agent_ask.unwrap_or_default(),
        })
    }
}

/// `settings.toml` in `$XDG_CONFIG_HOME/besuch`, or in `~/.config/besuch`.
pub fn file() -> Result<PathBuf, String> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .map(|config| config.join(crate::NAME).join("settings.toml"))
        .ok_or_else(|| String::from("cannot find your home folder"))
}

fn shown(path: &Path) -> String {
    plain(&path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_setting() {
        for (text, agent_limit, ask, agent_window) in [
            ("", Level::Low, Ask::Terminal, false),
            ("# nothing set\n\n", Level::Low, Ask::Terminal, false),
            (
                "agent-limit = \"harmless\"\n",
                Level::Harmless,
                Ask::Terminal,
                false,
            ),
            (
                "ask = \"window\"\nagent-limit=\"high\" # my own machine",
                Level::High,
                Ask::Window,
                false,
            ),
            ("agent-ask = \"window\"", Level::Low, Ask::Terminal, true),
            ("agent-ask = \"never\"", Level::Low, Ask::Terminal, false),
        ] {
            let expected = Settings {
                agent_limit,
                ask,
                agent_window,
            };
            assert_eq!(Settings::parse(text), Ok(expected), "{text}");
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
            "ask",
            "ask = window",
            "ask = \"browser\"",
            "ask = \"window\"\nask = \"window\"",
            "agent-ask = \"terminal\"",
            "agent-ask = true",
        ] {
            assert!(Settings::parse(text).is_err(), "{text}");
        }
    }
}
