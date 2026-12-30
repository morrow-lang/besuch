//! Asks a person which permissions a script gets.
//!
//! Keys come from the terminal itself, never from piped input, so a pipe cannot answer.
//! Nothing of the script has run while this is on the screen.

use std::io::{self, BufRead, IsTerminal as _, Write as _};
use std::time::Duration;

use crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers, poll,
    read,
};
use crossterm::terminal::{
    BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate, disable_raw_mode,
    enable_raw_mode, size,
};
use crossterm::{execute, queue};
use unicode_width::UnicodeWidthStr as _;

use crate::review::Review;
use crate::text::without_styles;
use crate::theme::Theme;
use crate::view::{Heading, Screen, joined, needs_word};

const WORD: &str = "run";
const MAX_TYPED: usize = 16;
const NARROWEST: u16 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Run,
    Cancel,
}

/// What a key press leads to.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Stay,
    /// The rating changed, so keys typed before the new one was visible must not count.
    Rerated,
    Done(Answer),
}

/// The prompt's state, apart from the terminal.
struct Prompt<'a> {
    review: &'a mut Review,
    focus: usize,
    typed: String,
    wrong: bool,
}

impl Prompt<'_> {
    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step {
        let level = self.review.danger().level;
        let control = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match code {
            KeyCode::Char('c' | 'd') if control => return Step::Done(Answer::Cancel),
            KeyCode::Esc => return Step::Done(Answer::Cancel),
            KeyCode::Up => self.focus_on(self.focus.saturating_sub(1)),
            KeyCode::Down => self.focus_on(self.focus.saturating_add(1)),
            KeyCode::Char(' ') if !control => {
                self.review.toggle(self.focus);
                self.clear();
                if self.review.danger().level != level {
                    return Step::Rerated;
                }
            }
            KeyCode::Char('y') if !control && !needs_word(level) => {
                return Step::Done(Answer::Run);
            }
            KeyCode::Char(ch)
                if !control
                    && needs_word(level)
                    && ch.is_ascii_graphic()
                    && self.typed.len() < MAX_TYPED =>
            {
                self.typed.push(ch);
                self.wrong = false;
            }
            KeyCode::Backspace | KeyCode::Delete => {
                self.typed.pop();
            }
            KeyCode::Enter if needs_word(level) => {
                if self.typed == WORD {
                    return Step::Done(Answer::Run);
                }
                self.clear();
                self.wrong = true;
            }
            _ => {}
        }
        Step::Stay
    }

    fn focus_on(&mut self, index: usize) {
        self.focus = index.min(self.review.rows.len().saturating_sub(1));
        self.clear();
    }

    fn clear(&mut self) {
        self.typed.clear();
        self.wrong = false;
    }

    fn lines(&self, screen: Screen, heading: Heading) -> Vec<String> {
        let mut lines = vec![String::new()];
        lines.extend(screen.review(heading, self.review, Some(self.focus)));
        lines.push(String::new());
        lines.extend(screen.keys(self.review.danger().level, &self.typed, self.wrong));
        lines
    }
}

/// Raw keyboard input, undone on every way out.
struct RawMode;

impl RawMode {
    fn start() -> io::Result<Self> {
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

/// Let the person switch permissions in `review` and decide. Returns `None` when there is no
/// terminal to ask on.
pub fn ask(theme: Theme, heading: Heading, review: &mut Review) -> Option<Answer> {
    if !io::stderr().is_terminal() {
        return None;
    }
    // Keys pressed before the question appeared are no answer to it.
    enable_raw_mode().ok()?;
    let drained = discard_input();
    disable_raw_mode().ok()?;
    drained.ok()?;
    let mut prompt = Prompt {
        focus: review.first_choice(),
        review,
        typed: String::new(),
        wrong: false,
    };
    if !Theme::plain_mode() {
        // `None` means that the prompt does not fit.
        match live(theme, heading, &mut prompt) {
            Ok(Some(answer)) => return Some(answer),
            Ok(None) => {}
            Err(_) => return Some(Answer::Cancel),
        }
    }
    let input: Box<dyn BufRead> = if io::stdin().is_terminal() {
        Box::new(io::stdin().lock())
    } else {
        Box::new(io::BufReader::new(std::fs::File::open("/dev/tty").ok()?))
    };
    Some(transcript(theme, heading, prompt.review, input, |text| {
        let _ = io::stderr().write_all(text.as_bytes());
    }))
}

fn discard_input() -> io::Result<()> {
    while poll(Duration::ZERO)? {
        read()?;
    }
    Ok(())
}

fn live(theme: Theme, heading: Heading, prompt: &mut Prompt) -> io::Result<Option<Answer>> {
    let raw = RawMode::start()?;
    let mut drawn: Vec<usize> = Vec::new();
    loop {
        let (width, height) = size()?;
        let screen = Screen::new(theme, width);
        let lines = prompt.lines(screen, heading);
        if width < NARROWEST || lines.len() >= usize::from(height) {
            redraw(&mut drawn, &[], width)?;
            return Ok(None);
        }
        redraw(&mut drawn, &lines, width)?;
        let step = match read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                prompt.key(key.code, key.modifiers)
            }
            Event::Resize(..) => {
                prompt.clear();
                Step::Stay
            }
            _ => Step::Stay,
        };
        match step {
            Step::Stay => {}
            Step::Rerated => discard_input()?,
            Step::Done(answer) => {
                let mut lines = vec![String::new()];
                lines.extend(screen.review(heading, prompt.review, None));
                lines.push(String::new());
                redraw(&mut drawn, &lines, width)?;
                drop(raw);
                return Ok(Some(answer));
            }
        }
    }
}

/// Replace the lines drawn before with `lines`. `drawn` holds the width of each one, because a
/// narrower terminal shows a long line as several.
fn redraw(drawn: &mut Vec<usize>, lines: &[String], width: u16) -> io::Result<()> {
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

/// The same decision line by line, for screen readers and terminals that cannot redraw.
fn transcript(
    theme: Theme,
    heading: Heading,
    review: &mut Review,
    mut input: impl BufRead,
    mut say: impl FnMut(&str),
) -> Answer {
    let screen = Screen {
        theme: Theme::PLAIN,
        ..Screen::new(theme, 80)
    };
    let origin = match heading {
        Heading::Script(origin) | Heading::Update(origin) | Heading::Defaults(origin) => origin,
        Heading::Built { file, .. } | Heading::App { file, .. } => file,
    };
    let list = |review: &Review| {
        let mut lines = vec![crate::text::field(origin)];
        for (index, row) in review.rows.iter().enumerate() {
            lines.push(screen.spoken(index.saturating_add(1), row));
        }
        lines.push(screen.spoken_verdict(&review.danger()));
        joined(&lines)
    };
    say(&list(review));
    loop {
        let level = review.danger().level;
        let word = if needs_word(level) { WORD } else { "y" };
        say(&format!(
            "Type {word} to allow this, a number to switch a permission, list, or cancel: "
        ));
        let mut line = String::new();
        if !matches!(input.read_line(&mut line), Ok(count) if count > 0) {
            say("\n");
            return Answer::Cancel;
        }
        match line.trim() {
            "" | "cancel" => return Answer::Cancel,
            "list" => say(&list(review)),
            answer if answer == word => return Answer::Run,
            answer => {
                let index = answer
                    .parse::<usize>()
                    .ok()
                    .and_then(|number| number.checked_sub(1))
                    .filter(|index| *index < review.rows.len());
                let Some(index) = index else { continue };
                review.toggle(index);
                if let Some(row) = review.rows.get(index) {
                    say(&joined(&[
                        screen.spoken(index.saturating_add(1), row),
                        screen.spoken_verdict(&review.danger()),
                    ]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::danger::Place;
    use crate::permissions::Declaration;
    use crate::review::Row;

    /// `read *` is on (medium) and `exec git` is off (high once switched on).
    fn review() -> Review {
        let source = "// allow: read *\n// optional: exec git\n";
        Review {
            rows: Declaration::from_source(source)
                .unwrap()
                .into_iter()
                .map(|declaration| Row {
                    on: !declaration.optional,
                    new: false,
                    uses: Vec::new(),
                    declaration,
                })
                .collect(),
            place: Place::default(),
        }
    }

    fn press(prompt: &mut Prompt, keys: &str) -> Step {
        let mut last = Step::Stay;
        for ch in keys.chars() {
            let code = match ch {
                '\n' => KeyCode::Enter,
                '^' => KeyCode::Up,
                'v' => KeyCode::Down,
                '<' => KeyCode::Backspace,
                ch => KeyCode::Char(ch),
            };
            last = prompt.key(code, KeyModifiers::NONE);
        }
        last
    }

    #[test]
    fn high_danger_needs_the_whole_word() {
        for (keys, expected) in [
            ("y", Step::Done(Answer::Run)),
            ("Y", Step::Stay),
            ("\n", Step::Stay),
            ("v ", Step::Rerated),
            ("v y", Step::Stay),
            ("v run", Step::Stay),
            ("v run\n", Step::Done(Answer::Run)),
            ("v rum<n\n", Step::Done(Answer::Run)),
            ("v Run\n", Step::Stay),
            ("v ru^n\n", Step::Stay),
            ("v run  y", Step::Stay),
            ("v  y", Step::Done(Answer::Run)),
        ] {
            let mut review = review();
            let mut prompt = Prompt {
                review: &mut review,
                focus: 0,
                typed: String::new(),
                wrong: false,
            };
            assert_eq!(press(&mut prompt, keys), expected, "{keys:?}");
        }
    }

    #[test]
    fn the_transcript_asks_again_after_a_change() {
        for (input, expected, git) in [
            ("y\n", Answer::Run, false),
            ("2\ny\nrun\n", Answer::Run, true),
            ("2\ny\n", Answer::Cancel, true),
            ("9\nlist\n\n", Answer::Cancel, false),
            ("run\n", Answer::Cancel, false),
        ] {
            let mut review = review();
            let mut said = String::new();
            let answer = transcript(
                Theme::PLAIN,
                Heading::Script("a.mr"),
                &mut review,
                input.as_bytes(),
                |text| said.push_str(text),
            );
            assert_eq!((answer, review.rows[1].on), (expected, git), "{input:?}");
            assert!(said.contains("Danger: medium."), "{said}");
        }
    }
}
