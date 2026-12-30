//! Keeps text from untrusted scripts from controlling the terminal.

use std::fmt::Write as _;

use unicode_width::UnicodeWidthChar as _;

use crate::theme::{Depth, Role, Theme};

/// Escape every control and text-direction character except line ends, for messages.
pub fn plain(text: &str) -> String {
    escape(text, |ch| ch == '\n' || !is_unsafe(ch))
}

/// Escape line ends too, for text that must stay inside one field.
pub fn field(text: &str) -> String {
    escape(text, |ch| !is_unsafe(ch))
}

/// A field in quotes that its own text cannot end.
pub fn quoted(text: &str) -> String {
    let text = field(text).replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{text}\"")
}

fn escape(text: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if keep(ch) {
            out.push(ch);
        } else {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(ch));
        }
    }
    out
}

/// Prepare script output for a terminal: keep bold and text colors, and remove every other
/// control. Those could move the cursor over earlier output or set the clipboard.
///
/// Basic red, yellow, blue, cyan and grey become the theme's colors, so scripts look right
/// on dark and light backgrounds.
pub fn terminal(text: &str, theme: Theme) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if let Some((params, after)) = style_sequence(rest) {
            if theme.depth != Depth::None {
                push_style(&mut out, params, theme);
            }
            rest = after;
            continue;
        }
        if matches!(ch, '\n' | '\t') || !is_unsafe(ch) {
            out.push(ch);
        }
        rest = rest.strip_prefix(ch).unwrap_or_default();
    }
    out
}

/// Remove colors and other text styles, and keep everything else, for pipes and files.
pub fn without_styles(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\u{1b}') {
        let (before, found) = rest.split_at(at);
        out.push_str(before);
        rest = style_sequence(found).map_or_else(
            || {
                out.push('\u{1b}');
                found.strip_prefix('\u{1b}').unwrap_or_default()
            },
            |(_, after)| after,
        );
    }
    out + rest
}

/// As much of `text` as fits into `room` terminal columns.
pub fn clip(text: &str, room: usize) -> &str {
    let mut used = 0_usize;
    for (at, ch) in text.char_indices() {
        used = used.saturating_add(ch.width().unwrap_or(0));
        if used > room {
            return text.get(..at).unwrap_or_default();
        }
    }
    text
}

/// Split `ESC [ <numbers> m` from the text after it.
fn style_sequence(text: &str) -> Option<(&str, &str)> {
    let body = text.strip_prefix("\u{1b}[")?;
    let after = body.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
    Some((body.strip_suffix(after)?, after.strip_prefix('m')?))
}

fn push_style(out: &mut String, params: &str, theme: Theme) {
    let mut codes = params.split(';').map(|code| code.parse().unwrap_or(0_u16));
    let mut kept: Vec<String> = Vec::new();
    while let Some(code) = codes.next() {
        match code {
            0 | 1 | 22 | 39 | 30 | 32 | 35 | 37 | 92 | 95 | 97 => kept.push(code.to_string()),
            31 | 91 => kept.push(theme.color(Role::Danger)),
            33 | 93 => kept.push(theme.color(Role::Caution)),
            34 | 36 | 94 | 96 => kept.push(theme.color(Role::Action)),
            90 => kept.push(theme.color(Role::Detail)),
            38 => {
                let count = match codes.next() {
                    Some(5) => 1,
                    Some(2) => 3,
                    _ => break,
                };
                let values: Vec<String> = codes
                    .by_ref()
                    .take(count)
                    .map(|value| value.min(255).to_string())
                    .collect();
                if values.len() == count {
                    let mode = if count == 1 { 5 } else { 2 };
                    kept.push(format!("38;{mode};{}", values.join(";")));
                }
            }
            _ => {}
        }
    }
    if !kept.is_empty() {
        let _ = write!(out, "\u{1b}[{}m", kept.join(";"));
    }
}

fn is_unsafe(ch: char) -> bool {
    ch.is_control()
        || matches!(u32::from(ch), 0x061C | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2069 | 0xFEFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Background;

    const COLOR: Theme = Theme {
        depth: Depth::Indexed,
        background: Background::Dark,
    };

    #[test]
    fn terminal_keeps_text_styles_and_drops_everything_else() {
        for (text, expected) in [
            ("\u{1b}[1;32mok\u{1b}[0m\n", "\u{1b}[1;32mok\u{1b}[0m\n"),
            ("\u{1b}[31mred\u{1b}[m", "\u{1b}[38;5;210mred\u{1b}[0m"),
            ("\u{1b}[38;2;1;2;3;44mx", "\u{1b}[38;2;1;2;3mx"),
            ("\u{1b}[8;41mhidden", "hidden"),
            ("a\u{1b}]52;c;cm0=\u{7}b", "a]52;c;cm0=b"),
            ("a\u{1b}[2Ab\rc", "a[2Abc"),
            ("a\u{9b}2Jb", "a2Jb"),
        ] {
            assert_eq!(terminal(text, COLOR), expected, "{text:?}");
        }
        assert_eq!(terminal("\u{1b}[1;31mred\u{1b}[0m", Theme::PLAIN), "red");
    }

    #[test]
    fn pipes_get_no_styles_but_all_other_bytes() {
        let text = "\u{1b}[1;31mred\u{1b}[0m\r\n\u{1b}[2J\u{1b}";
        assert_eq!(without_styles(text), "red\r\n\u{1b}[2J\u{1b}");
    }

    #[test]
    fn clip_counts_columns() {
        assert_eq!(clip("日本語", 5), "日本");
        assert_eq!(clip("abc", 5), "abc");
    }

    #[test]
    fn hidden_characters_become_visible() {
        assert_eq!(plain("a\u{1b}[31m\n\u{202e}b"), "a\\u{1b}[31m\n\\u{202e}b");
        assert_eq!(field("a\nb"), "a\\u{a}b");
    }
}
