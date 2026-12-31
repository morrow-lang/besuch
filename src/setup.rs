//! Connects agent programs to Besuch, so that they ask the person about a script.
//!
//! Only programs belong here that never answer such a question themselves. Cursor does with
//! "Run Everything", and a hook cannot tell that it is on.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

use crate::NAME;
use crate::text::plain;

const PI_EXTENSION: &str = include_str!("pi.ts");
/// The first line of every version of the extension.
const PI_MARK: &str = "// Written by `besuch setup pi`.";
const CLAUDE_HOOK: &str = "besuch hook claude-code";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    ClaudeCode,
    Codex,
    Pi,
}

pub const PROGRAMS: [Program; 3] = [Program::ClaudeCode, Program::Codex, Program::Pi];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The program is not on this computer.
    Absent,
    Missing,
    /// Set up by another version of Besuch.
    Old,
    Ready,
}

impl Program {
    /// The name on the command line.
    pub const fn word(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Pi => "pi",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Pi => "pi",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        PROGRAMS
            .into_iter()
            .find(|program| program.word() == word)
            .or_else(|| (word == "claude").then_some(Self::ClaudeCode))
    }

    const fn command(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Pi => "pi",
        }
    }

    pub fn state(self) -> Result<State, String> {
        if !on_path(self.command()) {
            return Ok(State::Absent);
        }
        let ready = match self {
            Self::ClaudeCode => {
                let path = self.file()?;
                has_hook(&settings(&path)?)
            }
            Self::Codex => codex(&["mcp", "get", NAME])?,
            Self::Pi => match read(&self.file()?)? {
                Some(text) if text == PI_EXTENSION => true,
                Some(text) if text.starts_with(PI_MARK) => return Ok(State::Old),
                _ => false,
            },
        };
        Ok(if ready { State::Ready } else { State::Missing })
    }

    /// Set the program up. Returns what changed.
    pub fn add(self) -> Result<String, String> {
        let file = self.file()?;
        match self {
            Self::ClaudeCode => {
                let mut settings = settings(&file)?;
                add_hook(&mut settings).ok_or_else(|| {
                    format!("{} has hooks in a form Besuch does not know.", shown(&file))
                })?;
                write(&file, &pretty(&settings))?;
            }
            Self::Codex => {
                if !codex(&["mcp", "add", NAME, "--", NAME, "mcp"])? {
                    return Err(String::from("`codex mcp add` failed."));
                }
            }
            Self::Pi => {
                own_extension(&file)?;
                write(&file, PI_EXTENSION)?;
            }
        }
        Ok(shown(&file))
    }

    /// Undo `add`.
    pub fn remove(self) -> Result<String, String> {
        let file = self.file()?;
        match self {
            Self::ClaudeCode => {
                let mut settings = settings(&file)?;
                remove_hook(&mut settings);
                write(&file, &pretty(&settings))?;
            }
            Self::Codex => {
                if !codex(&["mcp", "remove", NAME])? {
                    return Err(String::from("`codex mcp remove` failed."));
                }
            }
            Self::Pi => {
                own_extension(&file)?;
                fs::remove_file(&file).map_err(|err| format!("{}: {err}", shown(&file)))?;
            }
        }
        Ok(shown(&file))
    }

    /// The file that holds the setup.
    fn file(self) -> Result<PathBuf, String> {
        let (variable, folder, file) = match self {
            Self::ClaudeCode => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
            Self::Codex => ("CODEX_HOME", ".codex", "config.toml"),
            Self::Pi => ("PI_CODING_AGENT_DIR", ".pi/agent", "extensions/besuch.ts"),
        };
        env::var_os(variable)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|home| home.join(folder)))
            .map(|folder| folder.join(file))
            .ok_or_else(|| String::from("cannot find your home folder"))
    }
}

/// Whether agent programs can start `name`.
pub fn on_path(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|folder| folder.join(name).is_file()))
}

fn shown(path: &Path) -> String {
    let short = env::home_dir().and_then(|home| {
        let rest = path.strip_prefix(home).ok()?;
        Some(format!("~/{}", rest.display()))
    });
    plain(&short.unwrap_or_else(|| path.display().to_string()))
}

/// Run `codex`, which edits its own settings. Returns whether it succeeded.
fn codex(args: &[&str]) -> Result<bool, String> {
    Command::new("codex")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .map_err(|err| format!("Cannot start codex: {err}"))
}

fn own_extension(file: &Path) -> Result<(), String> {
    match read(file)? {
        Some(text) if !text.starts_with(PI_MARK) => Err(format!(
            "{} is not from Besuch, so it stays as it is.",
            shown(file)
        )),
        _ => Ok(()),
    }
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{}: {err}", shown(path))),
    }
}

/// Replace a file in one step. A link stays a link, and the file keeps its permissions.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let done = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&temporary, text))
        .and_then(|()| {
            fs::metadata(&path).map_or(Ok(()), |old| {
                fs::set_permissions(&temporary, old.permissions())
            })
        })
        .and_then(|()| fs::rename(&temporary, &path));
    done.map_err(|err| {
        let _ = fs::remove_file(&temporary);
        format!("Cannot write {}: {err}", shown(&path))
    })
}

fn settings(path: &Path) -> Result<Value, String> {
    let text = read(path)?.unwrap_or_default();
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    serde_json::from_str(&text).map_err(|err| format!("{} is not valid JSON: {err}", shown(path)))
}

fn pretty(settings: &Value) -> String {
    format!("{settings:#}\n")
}

fn is_ours(hook: &Value) -> bool {
    hook.get("command").and_then(Value::as_str) == Some(CLAUDE_HOOK)
}

fn has_hook(settings: &Value) -> bool {
    settings
        .pointer("/hooks/PreToolUse")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|group| group.get("hooks")?.as_array())
        .flatten()
        .any(is_ours)
}

/// `None` if the settings have another form than Claude Code documents.
fn add_hook(settings: &mut Value) -> Option<()> {
    if has_hook(settings) {
        return Some(());
    }
    settings
        .as_object_mut()?
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()?
        .entry("PreToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()?
        .push(json!({
            "matcher": "Bash",
            "hooks": [{
                "type": "command",
                "command": CLAUDE_HOOK,
                "if": "Bash(besuch *)",
                "timeout": 60,
            }],
        }));
    Some(())
}

/// Remove the hook, and the lists that are empty without it.
fn remove_hook(settings: &mut Value) {
    if !has_hook(settings) {
        return;
    }
    let Some(events) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(groups) = events.get_mut("PreToolUse").and_then(Value::as_array_mut) {
        groups.retain_mut(|group| {
            let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = hooks.len();
            hooks.retain(|hook| !is_ours(hook));
            hooks.len() == before || !hooks.is_empty()
        });
        if groups.is_empty() {
            events.shift_remove("PreToolUse");
        }
    }
    if events.is_empty()
        && let Some(settings) = settings.as_object_mut()
    {
        settings.shift_remove("hooks");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_comes_and_goes_without_other_changes() {
        for before in [
            json!({}),
            json!({"zeta": 1, "alpha": [1.5, null], "model": "opus"}),
            json!({"hooks": {"SessionStart": [{"hooks": [{"command": "x"}]}]}, "theme": "a"}),
            json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"command": "x"}]}]}}),
        ] {
            let mut settings = before.clone();
            add_hook(&mut settings).unwrap();
            assert!(has_hook(&settings));
            let once = settings.clone();
            add_hook(&mut settings).unwrap();
            assert_eq!(settings, once, "adding twice changes nothing");
            remove_hook(&mut settings);
            assert_eq!(pretty(&settings), pretty(&before));
        }
        for odd in [
            json!([]),
            json!({"hooks": []}),
            json!({"hooks": {"PreToolUse": {}}}),
        ] {
            assert_eq!(add_hook(&mut odd.clone()), None, "{odd}");
        }
    }
}
