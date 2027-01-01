//! Asks a person which permissions a script gets.
//!
//! Keys come from the terminal itself, never from piped input, so a pipe cannot answer.
//! Nothing of the script has run while this is on the screen.
//!
//! The focus moves through the permissions and then to the two answers. It starts on the answer
//! that runs nothing, so a habitual Enter is never a yes.

use std::io::{self, BufRead, IsTerminal as _, Write as _};

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, read};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, size};

use crate::danger::Level;
use crate::live::{RawMode, discard_input, redraw};
use crate::review::Review;
use crate::theme::Theme;
use crate::view::{Cursor, Heading, Screen, joined, needs_word};

/// What confirms critical danger.
pub const WORD: &str = "run";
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
    /// A permission, or after the last one "Don’t run" and "Run".
    focus: usize,
    typed: String,
    wrong: bool,
}

impl<'a> Prompt<'a> {
    fn new(review: &'a mut Review) -> Self {
        let focus = if needs_word(review.danger().level) {
            review.first_choice()
        } else {
            review.rows.len()
        };
        Self {
            review,
            focus,
            typed: String::new(),
            wrong: false,
        }
    }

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
            KeyCode::Char('y') if !control && level < Level::High => {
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
            KeyCode::Enter => match self.focus.checked_sub(self.review.rows.len()) {
                Some(0) => return Step::Done(Answer::Cancel),
                Some(_) => return Step::Done(Answer::Run),
                None => {}
            },
            _ => {}
        }
        Step::Stay
    }

    fn focus_on(&mut self, index: usize) {
        let answers = if needs_word(self.review.danger().level) {
            0
        } else {
            2
        };
        let places = self.review.rows.len().saturating_add(answers);
        self.focus = index.min(places.saturating_sub(1));
        self.clear();
    }

    fn clear(&mut self) {
        self.typed.clear();
        self.wrong = false;
    }

    fn lines(&self, screen: Screen, heading: Heading, height: u16) -> Option<Vec<String>> {
        let cursor = Cursor {
            focus: self.focus,
            typed: &self.typed,
            wrong: self.wrong,
        };
        screen.prompt(heading, self.review, cursor, height.into())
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
    let mut prompt = Prompt::new(review);
    let mut small = false;
    if !Theme::plain_mode() {
        // `None` means that the prompt does not fit.
        match live(theme, heading, &mut prompt) {
            Ok(Some(answer)) => return Some(answer),
            Ok(None) => small = true,
            Err(_) => return Some(Answer::Cancel),
        }
    }
    let input: Box<dyn BufRead> = if io::stdin().is_terminal() {
        Box::new(io::stdin().lock())
    } else {
        Box::new(io::BufReader::new(std::fs::File::open("/dev/tty").ok()?))
    };
    if small {
        let _ = io::stderr()
            .write_all(b"Make this terminal larger to choose with the arrow keys instead.\n");
    }
    Some(transcript(theme, heading, prompt.review, input, |text| {
        let _ = io::stderr().write_all(text.as_bytes());
    }))
}

fn live(theme: Theme, heading: Heading, prompt: &mut Prompt) -> io::Result<Option<Answer>> {
    let raw = RawMode::start()?;
    let mut drawn: Vec<usize> = Vec::new();
    loop {
        let (width, height) = size()?;
        let screen = Screen::new(theme, width);
        let lines = prompt
            .lines(screen, heading, height)
            .filter(|_| width >= NARROWEST);
        let Some(lines) = lines else {
            redraw(&mut drawn, &[], width)?;
            return Ok(None);
        };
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
                if lines.len() >= usize::from(height) {
                    lines = vec![screen.quiet(heading.subject(), &prompt.review.danger())];
                }
                lines.push(String::new());
                redraw(&mut drawn, &lines, width)?;
                drop(raw);
                return Ok(Some(answer));
            }
        }
    }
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
    let list = |review: &Review| {
        let mut lines = vec![crate::text::field(heading.subject())];
        for (index, row) in review.rows.iter().enumerate() {
            lines.push(screen.spoken(index.saturating_add(1), row));
        }
        lines.push(screen.spoken_verdict(&review.danger()));
        lines.extend(review.time.as_ref().map(|time| format!("Time: {time}")));
        joined(&lines)
    };
    say(&list(review));
    loop {
        let level = review.danger().level;
        let word = if level >= Level::High { WORD } else { "y" };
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
    const GIT: &str = "// allow: read *\n// optional: exec git\n";
    /// Critical.
    const ANY: &str = "// allow: write *\n";

    fn review(source: &str) -> Review {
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
            time: None,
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
    fn running_takes_a_choice_and_critical_danger_a_word() {
        for (source, keys, expected) in [
            // The focus starts on "Don’t run". Only low and medium danger have a short cut.
            (GIT, "\n", Step::Done(Answer::Cancel)),
            (GIT, "v\n", Step::Done(Answer::Run)),
            (GIT, "vvv\n", Step::Done(Answer::Run)),
            (GIT, "v^\n", Step::Done(Answer::Cancel)),
            (GIT, "y", Step::Done(Answer::Run)),
            (GIT, "Y", Step::Stay),
            (GIT, " ", Step::Stay),
            (GIT, "^\n", Step::Stay),
            (GIT, "^ ", Step::Rerated),
            (GIT, "^ y", Step::Stay),
            (GIT, "^ run\n", Step::Stay),
            (GIT, "^ v\n", Step::Done(Answer::Cancel)),
            (GIT, "^ vv\n", Step::Done(Answer::Run)),
            (GIT, "^  y", Step::Done(Answer::Run)),
            (ANY, "y", Step::Stay),
            (ANY, "\n", Step::Stay),
            (ANY, "vvv\n", Step::Stay),
            (ANY, "run", Step::Stay),
            (ANY, "run\n", Step::Done(Answer::Run)),
            (ANY, "rum<n\n", Step::Done(Answer::Run)),
            (ANY, "Run\n", Step::Stay),
            (ANY, "ru^n\n", Step::Stay),
            // Without the critical permission, the answers are back.
            (ANY, " vv\n", Step::Done(Answer::Run)),
        ] {
            let mut review = review(source);
            let mut prompt = Prompt::new(&mut review);
            assert_eq!(press(&mut prompt, keys), expected, "{source} {keys:?}");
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
            let mut review = review(GIT);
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
