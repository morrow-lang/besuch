//! Colors with one meaning each, from `design/DESIGN.md`.

use std::io::IsTerminal;

use terminal_colorsaurus::{QueryOptions, ThemeMode, theme_mode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Headings and switched-on states.
    Ink,
    /// Locations, quotes and switched-off states.
    Detail,
    /// Keys and focus.
    Action,
    /// Medium danger, new or blocked permissions, notes.
    Caution,
    /// High and critical danger, failures.
    Danger,
}

const ROLES: usize = 5;

/// True color, 256-color index and basic color for each role, on dark and on light.
const DARK: [([u8; 3], u8, u8); ROLES] = [
    ([0xE8, 0xED, 0xF4], 255, 97),
    ([0xA1, 0xAF, 0xC2], 146, 37),
    ([0x61, 0xDA, 0xCA], 80, 96),
    ([0xF5, 0xBF, 0x63], 222, 93),
    ([0xFF, 0x89, 0x7F], 210, 91),
];
const LIGHT: [([u8; 3], u8, u8); ROLES] = [
    ([0x17, 0x21, 0x33], 234, 30),
    ([0x50, 0x5D, 0x71], 240, 30),
    ([0x00, 0x69, 0x60], 23, 34),
    ([0x87, 0x50, 0x00], 94, 30),
    ([0xAF, 0x27, 0x26], 124, 31),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    None,
    Basic,
    Indexed,
    True,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    Dark,
    Light,
    /// Use the terminal's own basic colors, which its theme makes readable.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub depth: Depth,
    pub background: Background,
}

impl Theme {
    pub const PLAIN: Self = Self {
        depth: Depth::None,
        background: Background::Unknown,
    };

    /// The theme for `stream`, from the environment alone.
    pub fn detect(stream: &impl IsTerminal) -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let term = var("TERM");
        let forced = var("CLICOLOR_FORCE") == "1";
        if !var("NO_COLOR").is_empty() || !(forced || stream.is_terminal() && term != "dumb") {
            return Self::PLAIN;
        }
        let depth = if matches!(var("COLORTERM").as_str(), "truecolor" | "24bit") {
            Depth::True
        } else if term.contains("256color") {
            Depth::Indexed
        } else {
            Depth::Basic
        };
        let background = match var("BESUCH_THEME").as_str() {
            "dark" => Background::Dark,
            "light" => Background::Light,
            // Some terminals set `COLORFGBG` to `<text>;<background>`.
            _ => match var("COLORFGBG").rsplit(';').next().map(str::parse::<u8>) {
                Some(Ok(7 | 15)) => Background::Light,
                Some(Ok(0..=6 | 8)) => Background::Dark,
                _ => Background::Unknown,
            },
        };
        Self { depth, background }
    }

    /// Ask the terminal for its background if the environment does not tell. Only for the
    /// command's own screens: the answer arrives as keyboard input.
    #[must_use]
    pub fn with_background(self) -> Self {
        if self.depth == Depth::None || self.background != Background::Unknown {
            return self;
        }
        let background = match theme_mode(QueryOptions::default()) {
            Ok(ThemeMode::Dark) => Background::Dark,
            Ok(ThemeMode::Light) => Background::Light,
            Err(_) => Background::Unknown,
        };
        Self { background, ..self }
    }

    /// Whether to avoid redrawing: for screen readers and very simple terminals.
    pub fn plain_mode() -> bool {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        var("BESUCH_PLAIN") == "1" || var("TERM") == "dumb"
    }

    pub fn paint(self, role: Role, text: &str) -> String {
        if self.depth == Depth::None || text.is_empty() {
            return text.to_owned();
        }
        let bold = if role == Role::Detail { "" } else { "1;" };
        format!("\u{1b}[{bold}{}m{text}\u{1b}[0m", self.color(role))
    }

    /// A label on a background of its color. Without colors, just the words.
    pub fn badge(self, role: Role, text: &str) -> String {
        if self.depth == Depth::None {
            return text.to_owned();
        }
        // Swapping text and background keeps the contrast that the palette was checked for.
        format!("\u{1b}[1;7;{}m {text} \u{1b}[0m", self.color(role))
    }

    /// The color part of a style sequence.
    pub fn color(self, role: Role) -> String {
        let table = match self.background {
            Background::Dark => &DARK,
            Background::Light => &LIGHT,
            Background::Unknown => {
                return String::from(match role {
                    Role::Ink => "39",
                    // Not 90: some themes give it the color of the background.
                    Role::Detail => "2",
                    Role::Action => "36",
                    Role::Caution => "33",
                    Role::Danger => "31",
                });
            }
        };
        let index = match role {
            Role::Ink => 0,
            Role::Detail => 1,
            Role::Action => 2,
            Role::Caution => 3,
            Role::Danger => 4,
        };
        table
            .get(index)
            .map_or_else(String::new, |([r, g, b], indexed, basic)| {
                match self.depth {
                    Depth::True => format!("38;2;{r};{g};{b}"),
                    Depth::Indexed => format!("38;5;{indexed}"),
                    Depth::Basic | Depth::None => basic.to_string(),
                }
            })
    }
}
