//! Everything a script shows: its output, and one status line that later output replaces.

use std::io::{self, IsTerminal as _, Write as _};
use std::time::{Duration, Instant};

use crate::text::{clip, field, terminal, without_styles};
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
        }
    }

    pub fn write(&mut self, stream: Stream, text: &str, newline: bool) {
        self.clear_status();
        let theme = match stream {
            Stream::Out => self.out,
            Stream::Err => self.err,
        };
        let mut text = theme.map_or_else(|| without_styles(text), |theme| terminal(text, theme));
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

    fn clear_status(&mut self) {
        if self.status.take().is_some() {
            send(Stream::Err, "\r\u{1b}[K");
        }
    }

    /// Leave the terminal without a status line and in its normal style.
    pub fn finish(&mut self) {
        self.clear_status();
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
