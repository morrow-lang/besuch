//! Keeps text from untrusted scripts from controlling the terminal.

use std::fmt::Write as _;

/// Escape every control and text-direction character, so `text` can appear in a prompt.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\n' || !is_unsafe(ch) {
            out.push(ch);
        } else {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(ch));
        }
    }
    out
}

/// Remove control sequences from script output, except colors (`ESC [ ... m`), tabs and line
/// ends. Other sequences could move the cursor over earlier output or set the clipboard.
pub fn terminal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if let Some(style) = color_sequence(rest) {
            out.push_str(style);
            rest = rest.strip_prefix(style).unwrap_or_default();
            continue;
        }
        if matches!(ch, '\n' | '\r' | '\t') || !is_unsafe(ch) {
            out.push(ch);
        }
        rest = rest.strip_prefix(ch).unwrap_or_default();
    }
    out
}

fn color_sequence(text: &str) -> Option<&str> {
    let params = text.strip_prefix("\u{1b}[")?;
    let after = params.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
    let after = after.strip_prefix('m')?;
    text.strip_suffix(after)
}

fn is_unsafe(ch: char) -> bool {
    ch.is_control()
        || matches!(u32::from(ch), 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2069 | 0xFEFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_keeps_colors_and_drops_everything_else() {
        assert_eq!(
            terminal("\u{1b}[1;31mred\u{1b}[0m\n"),
            "\u{1b}[1;31mred\u{1b}[0m\n"
        );
        assert_eq!(terminal("a\u{1b}]52;c;cm0=\u{7}b"), "a]52;c;cm0=b");
        assert_eq!(terminal("a\u{1b}[2Ab"), "a[2Ab");
        assert_eq!(terminal("a\u{9b}2Jb"), "a2Jb");
    }

    #[test]
    fn plain_shows_hidden_characters() {
        assert_eq!(plain("a\u{1b}[31m\u{202e}b"), "a\\u{1b}[31m\\u{202e}b");
    }
}
