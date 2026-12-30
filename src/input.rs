//! Questions a script asks a person: menus, yes or no, and a line of text.
//!
//! Besuch draws them on standard error and reads the keys from the terminal itself, so a
//! script's results can go into a pipe at the same time. The script only learns the answer.

use std::collections::BTreeSet;
use std::io::{self, BufRead, IsTerminal as _, Write as _};

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, read};
use crossterm::terminal::size;
use unicode_width::UnicodeWidthStr as _;

use crate::live::{RawMode, discard_input, is_interrupt, redraw};
use crate::output::width_of;
use crate::text::{clip, field};
use crate::theme::{Role, Theme};
use crate::view::Screen;

/// The narrowest terminal and the fewest rows that a drawn question needs.
const NARROWEST: u16 = 24;
const LOWEST: u16 = 8;
/// More rows than this are hard to overlook.
const MOST_ROWS: usize = 12;
const MAX_TEXT: usize = 4096;

/// The person pressed Ctrl+C, which ends the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// An answer, or `None` if the person cancelled or nobody is there.
pub type Answer<T> = Result<Option<T>, Stopped>;

/// What a key press leads to.
#[derive(Debug, PartialEq, Eq)]
enum Step<T> {
    Stay,
    Done(Option<T>),
    Stop,
}

/// Something that turns keys into an answer.
trait Question {
    type Value;

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step<Self::Value>;
    fn paste(&mut self, _: &str) {}
    /// The lines to draw, with room for `rows` choices.
    fn lines(&self, screen: Screen, rows: usize) -> Vec<String>;
    /// The one line that stays after the answer.
    fn summary(&self, value: Option<&Self::Value>) -> (String, String);
    /// Ask line by line, for screen readers and simple terminals.
    fn transcript(&self, input: &mut dyn BufRead, say: &mut dyn FnMut(&str))
    -> Option<Self::Value>;
}

/// Choose one or several of a list. Typing narrows the list down.
struct Menu {
    question: String,
    options: Vec<String>,
    many: bool,
    picked: BTreeSet<usize>,
    /// A position in the list as narrowed down.
    focus: usize,
    typed: String,
}

impl Menu {
    fn new(question: &str, options: &[String], many: bool, picked: BTreeSet<usize>) -> Self {
        Self {
            question: field(question),
            options: options.iter().map(|option| field(option)).collect(),
            many,
            picked,
            focus: 0,
            typed: String::new(),
        }
    }

    fn visible(&self) -> Vec<usize> {
        let typed = self.typed.to_lowercase();
        let mut found: Vec<(bool, usize)> = self
            .options
            .iter()
            .enumerate()
            .filter_map(|(index, option)| {
                let at = option.to_lowercase().find(&typed)?;
                Some((at > 0, index))
            })
            .collect();
        // Options that start with the text come first.
        found.sort_unstable();
        found.into_iter().map(|(_, index)| index).collect()
    }

    fn move_to(&mut self, focus: usize) {
        self.focus = focus.min(self.visible().len().saturating_sub(1));
    }
}

impl Question for Menu {
    type Value = Vec<usize>;

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step<Vec<usize>> {
        let control = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let focused = self.visible().get(self.focus).copied();
        match code {
            KeyCode::Up => self.move_to(self.focus.saturating_sub(1)),
            KeyCode::Down => self.move_to(self.focus.saturating_add(1)),
            KeyCode::PageUp => self.move_to(self.focus.saturating_sub(MOST_ROWS)),
            KeyCode::PageDown => self.move_to(self.focus.saturating_add(MOST_ROWS)),
            KeyCode::Home => self.move_to(0),
            KeyCode::End => self.move_to(usize::MAX),
            KeyCode::Char(' ') if self.many => {
                if let Some(index) = focused
                    && !self.picked.remove(&index)
                {
                    self.picked.insert(index);
                }
            }
            KeyCode::Char(ch) if !control => {
                self.typed.push(ch);
                self.focus = 0;
            }
            KeyCode::Backspace => {
                self.typed.pop();
                self.focus = 0;
            }
            KeyCode::Esc if !self.typed.is_empty() => {
                self.typed.clear();
                self.focus = 0;
            }
            KeyCode::Esc => return Step::Done(None),
            KeyCode::Enter if self.many => {
                return Step::Done(Some(self.picked.iter().copied().collect()));
            }
            KeyCode::Enter => {
                if let Some(index) = focused {
                    return Step::Done(Some(vec![index]));
                }
            }
            _ => {}
        }
        Step::Stay
    }

    fn lines(&self, screen: Screen, rows: usize) -> Vec<String> {
        let theme = screen.theme;
        let mut title = format!("  {}", theme.paint(Role::Ink, &self.question));
        if !self.typed.is_empty() {
            title = title + "  " + &theme.paint(Role::Action, &self.typed);
        }
        let mut lines = vec![title];
        let visible = self.visible();
        // Keep the focused row away from the edge, so the next one is in sight.
        let last_start = visible.len().saturating_sub(rows);
        let start = self.focus.saturating_sub(rows / 2).min(last_start);
        let room = screen.width.saturating_sub(8);
        for (at, index) in visible.iter().enumerate().skip(start).take(rows) {
            let focused = at == self.focus;
            let text = self.options.get(*index).map_or("", |text| clip(text, room));
            let mark = match (self.many, self.picked.contains(index)) {
                (false, _) => String::new(),
                (true, true) => theme.paint(Role::Ink, "■") + " ",
                (true, false) => theme.paint(Role::Detail, "□") + " ",
            };
            let (arrow, text) = if focused {
                (theme.paint(Role::Action, "›"), theme.paint(Role::Ink, text))
            } else {
                (String::from(" "), text.to_owned())
            };
            lines.push(format!("  {arrow} {mark}{text}"));
        }
        let hidden = visible.len().saturating_sub(rows);
        if visible.is_empty() {
            lines.push(format!(
                "    {}",
                theme.paint(Role::Detail, "Nothing fits.")
            ));
        } else if hidden > 0 {
            let more = format!("{} of {}", self.focus.saturating_add(1), visible.len());
            lines.push(format!("    {}", theme.paint(Role::Detail, &more)));
        }
        lines.push(String::new());
        lines.push(if self.many {
            hints(
                theme,
                &[("Space", "pick"), ("Enter", "done"), ("Esc", "cancel")],
            )
        } else {
            hints(
                theme,
                &[("Enter", "choose"), ("a-z", "search"), ("Esc", "cancel")],
            )
        });
        lines
    }

    fn summary(&self, value: Option<&Vec<usize>>) -> (String, String) {
        let answer = value.map_or_else(
            || String::from("cancelled"),
            |picked| {
                let names: Vec<_> = picked
                    .iter()
                    .filter_map(|index| self.options.get(*index).map(String::as_str))
                    .collect();
                if names.is_empty() {
                    String::from("none")
                } else {
                    names.join(", ")
                }
            },
        );
        (self.question.clone(), answer)
    }

    fn transcript(&self, input: &mut dyn BufRead, say: &mut dyn FnMut(&str)) -> Option<Vec<usize>> {
        say(&format!("{}\n", self.question));
        for (index, option) in self.options.iter().enumerate() {
            let picked = if self.picked.contains(&index) {
                ", picked"
            } else {
                ""
            };
            say(&format!("{}. {option}{picked}\n", index.saturating_add(1)));
        }
        loop {
            say(if self.many {
                "Type the numbers you want with spaces between them, none, or cancel: "
            } else {
                "Type a number, or cancel: "
            });
            let line = line(input)?;
            match line.as_str() {
                "" | "cancel" => return None,
                "none" if self.many => return Some(Vec::new()),
                _ => {}
            }
            let numbers: Option<BTreeSet<usize>> = line
                .split_whitespace()
                .map(|word| {
                    let index = word.parse::<usize>().ok()?.checked_sub(1)?;
                    (index < self.options.len()).then_some(index)
                })
                .collect();
            if let Some(numbers) = numbers
                && (self.many || numbers.len() == 1)
            {
                return Some(numbers.into_iter().collect());
            }
        }
    }
}

/// Yes or no. There is no preset answer, so Enter alone does nothing.
struct Confirm(String);

impl Question for Confirm {
    type Value = bool;

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step<bool> {
        if modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return Step::Stay;
        }
        match code {
            KeyCode::Char('y' | 'Y') => Step::Done(Some(true)),
            KeyCode::Char('n' | 'N') => Step::Done(Some(false)),
            KeyCode::Esc => Step::Done(None),
            _ => Step::Stay,
        }
    }

    fn lines(&self, screen: Screen, _: usize) -> Vec<String> {
        vec![
            format!("  {}", screen.theme.paint(Role::Ink, &self.0)),
            String::new(),
            hints(
                screen.theme,
                &[("y", "yes"), ("n", "no"), ("Esc", "cancel")],
            ),
        ]
    }

    fn summary(&self, value: Option<&bool>) -> (String, String) {
        let answer = match value {
            Some(true) => "yes",
            Some(false) => "no",
            None => "cancelled",
        };
        (self.0.clone(), answer.to_owned())
    }

    fn transcript(&self, input: &mut dyn BufRead, say: &mut dyn FnMut(&str)) -> Option<bool> {
        loop {
            say(&format!("{} Type y, n or cancel: ", self.0));
            match line(input)?.as_str() {
                "y" | "yes" => return Some(true),
                "n" | "no" => return Some(false),
                "" | "cancel" => return None,
                _ => {}
            }
        }
    }
}

/// One line of text.
struct Line {
    question: String,
    text: String,
}

impl Question for Line {
    type Value = String;

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step<String> {
        let control = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match code {
            KeyCode::Char('u') if control => self.text.clear(),
            KeyCode::Char('w') if control => {
                let kept = self.text.trim_end();
                let end = kept.rfind(' ').map_or(0, |at| at.saturating_add(1));
                self.text.truncate(end);
            }
            KeyCode::Char(ch) if !control => self.paste(ch.encode_utf8(&mut [0; 4])),
            KeyCode::Backspace => {
                self.text.pop();
            }
            KeyCode::Enter => return Step::Done(Some(self.text.clone())),
            KeyCode::Esc => return Step::Done(None),
            _ => {}
        }
        Step::Stay
    }

    fn paste(&mut self, text: &str) {
        let kept = text.chars().filter(|ch| !ch.is_control());
        for ch in kept {
            if self.text.len() < MAX_TEXT {
                self.text.push(ch);
            }
        }
    }

    fn lines(&self, screen: Screen, _: usize) -> Vec<String> {
        // Show the end of a long text, which is where typing happens.
        let shown = field(&self.text);
        let room = screen.width.saturating_sub(8);
        let mut skip = 0_usize;
        while shown.chars().skip(skip).collect::<String>().width() > room {
            skip = skip.saturating_add(1);
        }
        let shown: String = shown.chars().skip(skip).collect();
        let theme = screen.theme;
        vec![
            format!("  {}", theme.paint(Role::Ink, &self.question)),
            format!(
                "  {} {shown}{}",
                theme.paint(Role::Action, "›"),
                theme.paint(Role::Action, "▏")
            ),
            String::new(),
            hints(theme, &[("Enter", "done"), ("Esc", "cancel")]),
        ]
    }

    fn summary(&self, value: Option<&String>) -> (String, String) {
        let answer = value.map_or_else(|| String::from("cancelled"), |text| field(text));
        (self.question.clone(), answer)
    }

    fn transcript(&self, input: &mut dyn BufRead, say: &mut dyn FnMut(&str)) -> Option<String> {
        let preset = if self.text.is_empty() {
            String::new()
        } else {
            format!(" [{}]", field(&self.text))
        };
        say(&format!("{}{preset} ", self.question));
        let answer = line(input)?;
        Some(if answer.is_empty() {
            self.text.clone()
        } else {
            answer
        })
    }
}

fn hints(theme: Theme, keys: &[(&str, &str)]) -> String {
    let shown: Vec<_> = keys
        .iter()
        .map(|(key, does)| theme.paint(Role::Action, key) + " " + does)
        .collect();
    format!("  {}", shown.join("    "))
}

/// The next line without its end, or `None` when the input is closed.
fn line(input: &mut dyn BufRead) -> Option<String> {
    let mut line = String::new();
    let count = input.read_line(&mut line).ok()?;
    (count > 0).then(|| line.trim().to_owned())
}

/// The position of the chosen option.
pub fn choose(question: &str, options: &[String]) -> Answer<usize> {
    if options.is_empty() {
        return Ok(None);
    }
    let menu = Menu::new(question, options, false, BTreeSet::new());
    Ok(ask(menu)?.and_then(|picked| picked.first().copied()))
}

/// The positions of all picked options, in the order of the list.
pub fn choose_many(
    question: &str,
    options: &[String],
    picked: BTreeSet<usize>,
) -> Answer<Vec<usize>> {
    if options.is_empty() {
        return Ok(None);
    }
    ask(Menu::new(question, options, true, picked))
}

pub fn confirm(question: &str) -> Answer<bool> {
    ask(Confirm(field(question)))
}

pub fn text(question: &str, preset: &str) -> Answer<String> {
    let mut question = Line {
        question: field(question),
        text: String::new(),
    };
    question.paste(preset);
    ask(question)
}

/// Whether a person can answer: there is a terminal for the question and for the keys.
pub fn someone_is_there() -> bool {
    io::stderr().is_terminal() && (io::stdin().is_terminal() || terminal().is_some())
}

fn terminal() -> Option<std::fs::File> {
    std::fs::File::open("/dev/tty").ok()
}

fn ask<Q: Question>(mut question: Q) -> Answer<Q::Value> {
    if !someone_is_there() {
        return Ok(None);
    }
    let theme = Theme::detect(&io::stderr());
    let fits = size().is_ok_and(|(width, height)| width >= NARROWEST && height >= LOWEST);
    if fits && !Theme::plain_mode() {
        return live(&mut question, theme).unwrap_or(Ok(None));
    }
    let mut input: Box<dyn BufRead> = if io::stdin().is_terminal() {
        Box::new(io::stdin().lock())
    } else {
        let Some(terminal) = terminal() else {
            return Ok(None);
        };
        Box::new(io::BufReader::new(terminal))
    };
    Ok(question.transcript(&mut *input, &mut |text| {
        let _ = io::stderr().write_all(text.as_bytes());
    }))
}

fn live<Q: Question>(question: &mut Q, theme: Theme) -> io::Result<Answer<Q::Value>> {
    let raw = RawMode::start()?;
    discard_input()?;
    let mut drawn = Vec::new();
    loop {
        let (width, height) = size()?;
        let screen = Screen::new(theme, width_of(&io::stderr()));
        let rows = usize::from(height).saturating_sub(6).clamp(1, MOST_ROWS);
        let lines: Vec<_> = question
            .lines(screen, rows)
            .iter()
            .map(|line| screen.glyphs(line))
            .collect();
        redraw(&mut drawn, &lines, width)?;
        let step = match read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if is_interrupt(key.code, key.modifiers) {
                    Step::Stop
                } else {
                    question.key(key.code, key.modifiers)
                }
            }
            Event::Paste(text) => {
                question.paste(&text);
                Step::Stay
            }
            _ => Step::Stay,
        };
        let answer = match step {
            Step::Stay => continue,
            Step::Done(value) => Ok(value),
            Step::Stop => Err(Stopped),
        };
        let (asked, answered) = question.summary(answer.as_ref().ok().and_then(Option::as_ref));
        let room = screen
            .width
            .saturating_sub(5)
            .saturating_sub(asked.width())
            .max(8);
        let summary = format!(
            "  {}  {}",
            theme.paint(Role::Ink, &asked),
            theme.paint(Role::Detail, clip(&answered, room))
        );
        redraw(&mut drawn, &[screen.glyphs(&summary)], width)?;
        drop(raw);
        return Ok(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press<Q: Question>(question: &mut Q, keys: &str) -> Step<Q::Value> {
        let mut last = Step::Stay;
        for ch in keys.chars() {
            let code = match ch {
                '\n' => KeyCode::Enter,
                '^' => KeyCode::Up,
                '_' => KeyCode::Down,
                '<' => KeyCode::Backspace,
                '!' => KeyCode::Esc,
                ch => KeyCode::Char(ch),
            };
            last = question.key(code, KeyModifiers::NONE);
        }
        last
    }

    fn menu(many: bool) -> Menu {
        let options = ["Apple", "Pear", "Grape"].map(String::from);
        Menu::new("Fruit?", &options, many, BTreeSet::from([0]))
    }

    #[test]
    fn typing_narrows_a_menu_and_keeps_the_original_positions() {
        for (keys, expected) in [
            ("\n", Step::Done(Some(vec![0]))),
            ("__\n", Step::Done(Some(vec![2]))),
            ("_____^\n", Step::Done(Some(vec![1]))),
            ("P\n", Step::Done(Some(vec![1]))),
            ("AP_\n", Step::Done(Some(vec![2]))),
            ("zz\n", Step::Stay),
            ("zz!\n", Step::Done(Some(vec![0]))),
            ("!", Step::Done(None)),
        ] {
            assert_eq!(press(&mut menu(false), keys), expected, "{keys:?}");
        }
        for (keys, expected) in [
            ("\n", vec![0]),
            (" \n", vec![]),
            ("_ _ \n", vec![0, 1, 2]),
            ("pear \n", vec![0, 1]),
        ] {
            let step = press(&mut menu(true), keys);
            assert_eq!(step, Step::Done(Some(expected)), "{keys:?}");
        }
    }

    #[test]
    fn a_long_menu_scrolls_with_the_focus() {
        let options: Vec<_> = (0..40).map(|n| format!("item {n}")).collect();
        let mut menu = Menu::new("Which?", &options, false, BTreeSet::new());
        let screen = Screen::new(Theme::PLAIN, 60);
        for (moves, first, focused) in [(0, "item 0", "item 0"), (20, "item 18", "item 20")] {
            menu.focus = moves;
            let lines = menu.lines(screen, 5);
            assert!(lines[1].ends_with(first), "{lines:?}");
            let arrow = lines.iter().find(|line| line.contains('›')).unwrap();
            assert!(arrow.ends_with(focused), "{lines:?}");
            assert!(lines[6].contains("of 40"), "{lines:?}");
        }
    }

    #[test]
    fn yes_and_no_need_their_own_key() {
        for (keys, expected) in [
            ("\n", Step::Stay),
            ("y", Step::Done(Some(true))),
            ("xn", Step::Done(Some(false))),
            ("!", Step::Done(None)),
        ] {
            assert_eq!(
                press(&mut Confirm("Sure?".into()), keys),
                expected,
                "{keys:?}"
            );
        }
    }

    #[test]
    fn text_is_edited_at_its_end_and_holds_no_controls() {
        let mut question = Line {
            question: "Name?".into(),
            text: "Ada".into(),
        };
        question.paste(" L\u{1b}[31m\n!");
        let step = press(&mut question, "<x\n");
        assert_eq!(step, Step::Done(Some("Ada L[31mx".into())));
    }

    #[test]
    fn questions_work_line_by_line() {
        for (many, input, expected) in [
            (false, "9\n1 2\n3\n", Some(vec![2])),
            (false, "cancel\n", None),
            (false, "", None),
            (true, "3 1\n", Some(vec![0, 2])),
            (true, "none\n", Some(vec![])),
        ] {
            let mut said = String::new();
            let answer =
                menu(many).transcript(&mut input.as_bytes(), &mut |text| said.push_str(text));
            assert_eq!(answer, expected, "{input:?}");
            assert!(said.contains("2. Pear\n"), "{said}");
        }
    }
}
