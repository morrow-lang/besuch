//! A block of lines at the end of the terminal that can be drawn again, and raw keys.

use std::io::{self, Write as _};
use std::time::Duration;

use crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, KeyCode, KeyModifiers, poll, read,
};
use crossterm::terminal::{
    BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate, disable_raw_mode,
    enable_raw_mode,
};
use crossterm::{execute, queue};
use unicode_width::UnicodeWidthStr as _;

use crate::text::without_styles;

/// Raw keyboard input, undone on every way out.
#[derive(Debug)]
pub struct RawMode;

impl RawMode {
    pub fn start() -> io::Result<Self> {
        enable_raw_mode()?;
        let mode = Self;
        execute!(io::stderr(), EnableBracketedPaste, Hide)?;
        Ok(mode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = execute!(io::stderr(), DisableBracketedPaste, Show);
        let _ = disable_raw_mode();
    }
}

/// Forget keys pressed so far. They are no answer to a question that was not visible yet.
pub fn discard_input() -> io::Result<()> {
    while poll(Duration::ZERO)? {
        read()?;
    }
    Ok(())
}

/// Replace the lines drawn before with `lines`. `drawn` holds the width of each one, because a
/// narrower terminal shows a long line as several.
pub fn redraw(drawn: &mut Vec<usize>, lines: &[String], width: u16) -> io::Result<()> {
    let mut out = io::stderr().lock();
    let rows = drawn.iter().fold(0_usize, |rows, used| {
        rows.saturating_add(used.div_ceil(usize::from(width).max(1)).max(1))
    });
    queue!(out, BeginSynchronizedUpdate)?;
    if rows > 0 {
        queue!(out, MoveUp(u16::try_from(rows).unwrap_or(u16::MAX)))?;
    }
    queue!(out, MoveToColumn(0), Clear(ClearType::FromCursorDown))?;
    for line in lines {
        write!(out, "{}\r\n", line.trim_end())?;
    }
    queue!(out, EndSynchronizedUpdate)?;
    out.flush()?;
    *drawn = lines
        .iter()
        .map(|line| without_styles(line).width())
        .collect();
    Ok(())
}

/// Whether a key press means "stop the program".
pub const fn is_interrupt(code: KeyCode, modifiers: KeyModifiers) -> bool {
    modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c'))
}

/// The name a script sees for a key, or `None` for keys it cannot use.
pub fn key_name(code: KeyCode, modifiers: KeyModifiers) -> Option<String> {
    let name = match code {
        KeyCode::Char(' ') => "space",
        KeyCode::Char(ch) => {
            return Some(if modifiers.contains(KeyModifiers::CONTROL) {
                format!("ctrl+{}", ch.to_ascii_lowercase())
            } else {
                ch.to_string()
            });
        }
        KeyCode::Up => "up",
        KeyCode::Down => "down",
        KeyCode::Left => "left",
        KeyCode::Right => "right",
        KeyCode::Enter => "enter",
        KeyCode::Esc => "esc",
        KeyCode::Tab => "tab",
        KeyCode::BackTab => "shift+tab",
        KeyCode::Backspace => "backspace",
        KeyCode::Delete => "delete",
        KeyCode::Home => "home",
        KeyCode::End => "end",
        KeyCode::PageUp => "pageup",
        KeyCode::PageDown => "pagedown",
        _ => return None,
    };
    Some(name.to_owned())
}
