//! Everything a script shows: its output, and one status line that later output replaces.

use std::io::{self, IsTerminal as _, Write as _};
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyEventKind, poll, read};
use crossterm::terminal::size;

use crate::live::{RawMode, is_interrupt, key_name, redraw};
use crate::text::{
    ascii_drawing, clip, field, fit, has_unicode, measure, terminal, without_styles,
};
use crate::theme::{Depth, Theme};

const STATUS_EVERY: Duration = Duration::from_millis(100);
const PIPE_WIDTH: u16 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

#[derive(Debug)]
pub struct Output {
    out: Option<Theme>,
    err: Option<Theme>,
    /// When the visible status line was drawn.
    status: Option<Instant>,
    /// The width of each line that `draw` put on the screen last.
    frame: Vec<usize>,
    /// Held between keys, so that nothing typed in the meantime appears on the screen.
    raw: Option<RawMode>,
    unicode: bool,
}

/// What `key` waited for.
#[derive(Debug, PartialEq, Eq)]
pub enum Pressed {
    Key(String),
    /// The time was over first.
    Nothing,
    /// Nobody can press keys here.
    Nobody,
    /// Ctrl+C.
    Stop,
}

impl Output {
    pub fn new() -> Self {
        // A pipe with forced color still gets the full filter: it may end in a terminal.
        let theme = |theme: Theme, terminal: bool| {
            (terminal || theme.depth != Depth::None).then_some(theme)
        };
        let (out, err) = (io::stdout(), io::stderr());
        Self {
            out: theme(Theme::detect(&out), out.is_terminal()),
            err: theme(Theme::detect(&err), err.is_terminal()),
            status: None,
            frame: Vec::new(),
            raw: None,
            unicode: has_unicode(),
        }
    }

    pub fn write(&mut self, stream: Stream, text: &str, newline: bool) {
        self.settle();
        let theme = match stream {
            Stream::Out => self.out,
            Stream::Err => self.err,
        };
        let mut text = theme.map_or_else(|| without_styles(text), |theme| self.shown(text, theme));
        if newline {
            text.push('\n');
        }
        send(stream, &text);
    }

    /// Replace the status line. An empty message removes it. Too frequent updates are
    /// skipped, so a script can call this for every item.
    pub fn status(&mut self, message: &str) {
        if message.is_empty() {
            self.clear_status();
            return;
        }
        self.leave_frame();
        let recent = self.status.is_some_and(|at| at.elapsed() < STATUS_EVERY);
        if recent || !io::stderr().is_terminal() || Theme::plain_mode() {
            return;
        }
        let room = usize::from(width_of(&io::stderr())).saturating_sub(4);
        send(
            Stream::Err,
            &format!("\r\u{1b}[K  {}", clip(&field(message), room)),
        );
        self.status = Some(Instant::now());
    }

    fn shown(&self, text: &str, theme: Theme) -> String {
        let text = terminal(text, theme);
        if self.unicode {
            text
        } else {
            ascii_drawing(&text)
        }
    }

    /// Keep the last frame on the screen and continue below it.
    fn leave_frame(&mut self) {
        self.raw = None;
        self.frame.clear();
    }

    /// Get the terminal ready for ordinary output or another question.
    pub fn settle(&mut self) {
        self.clear_status();
        self.leave_frame();
    }

    /// Give the keyboard back, for example while another program runs. Ctrl+C works again.
    pub fn release(&mut self) {
        self.raw = None;
    }

    /// Whether a person can see frames and press keys.
    pub fn is_live() -> bool {
        crate::input::someone_is_there() && !Theme::plain_mode()
    }

    /// Show `frame` in place of the one before. Lines that do not fit are cut.
    pub fn draw(&mut self, frame: &str) {
        if !io::stderr().is_terminal() || Theme::plain_mode() {
            return;
        }
        let (Some(theme), Ok((width, height))) = (self.err, size()) else {
            return;
        };
        self.clear_status();
        // The cursor needs the last row, and the last column could wrap.
        let (columns, rows) = (width.saturating_sub(1), height.saturating_sub(1));
        let frame = self.shown(&frame.replace('\t', "    "), theme);
        let lines: Vec<String> = frame
            .split('\n')
            .take(rows.into())
            .map(|line| {
                if measure(line) > columns.into() {
                    fit(line, columns.into())
                } else {
                    line.to_owned()
                }
            })
            .collect();
        // A terminal that went away is not the script's fault.
        let _ = redraw(&mut self.frame, &lines, width);
    }

    /// Wait up to `wait` for a key, or without a limit.
    pub fn key(&mut self, wait: Option<Duration>) -> Pressed {
        if !Self::is_live() {
            return Pressed::Nobody;
        }
        if self.raw.is_none() {
            self.raw = RawMode::start().ok();
        }
        let until = wait.and_then(|wait| Instant::now().checked_add(wait));
        loop {
            if let Some(until) = until {
                match poll(until.saturating_duration_since(Instant::now())) {
                    Ok(true) => {}
                    Ok(false) => return Pressed::Nothing,
                    Err(_) => return Pressed::Nobody,
                }
            }
            match read() {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    if is_interrupt(key.code, key.modifiers) {
                        return Pressed::Stop;
                    }
                    if let Some(name) = key_name(key.code, key.modifiers) {
                        return Pressed::Key(name);
                    }
                }
                Ok(Event::Resize(..)) => return Pressed::Key(String::from("resize")),
                Ok(_) => {}
                Err(_) => return Pressed::Nobody,
            }
        }
    }

    fn clear_status(&mut self) {
        if self.status.take().is_some() {
            send(Stream::Err, "\r\u{1b}[K");
        }
    }

    /// Leave the terminal without a status line and in its normal style.
    pub fn finish(&mut self) {
        self.settle();
        for (stream, theme) in [(Stream::Out, self.out), (Stream::Err, self.err)] {
            if theme.is_some_and(|theme| theme.depth != Depth::None) {
                send(stream, "\u{1b}[0m");
            }
        }
    }
}

impl Default for Output {
    fn default() -> Self {
        Self::new()
    }
}

/// The width of standard output, or 80 in a pipe.
pub fn width() -> u16 {
    width_of(&io::stdout())
}

#[cfg(unix)]
pub fn width_of(stream: &impl std::os::fd::AsFd) -> u16 {
    terminal_size::terminal_size_of(stream).map_or(PIPE_WIDTH, |(width, _)| width.0)
}

#[cfg(windows)]
pub fn width_of(stream: &impl std::os::windows::io::AsHandle) -> u16 {
    terminal_size::terminal_size_of(stream).map_or(PIPE_WIDTH, |(width, _)| width.0)
}

fn send(stream: Stream, text: &str) {
    // A closed pipe is not the script's fault, and there is nowhere to report it.
    let _ = match stream {
        Stream::Out => {
            let mut out = io::stdout().lock();
            out.write_all(text.as_bytes()).and_then(|()| out.flush())
        }
        Stream::Err => io::stderr().lock().write_all(text.as_bytes()),
    };
}
