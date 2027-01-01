//! The windows of Besuch.
//!
//! With `ask`, it draws the question before a script runs instead. See `ask.rs`.
//!
//! Besuch starts this program and talks to it in lines of JSON: one view per line on stdin, one JSON
//! event per line on stdout. The window closes when stdin ends.

mod ask;
#[cfg(test)]
mod ask_tests;
mod board;
#[cfg(test)]
mod board_tests;
mod draw;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac;
#[cfg(test)]
mod window_tests;

use std::io::{BufRead as _, Write as _};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use taut::{Key, Mods, Ui, Window};

use board::{Board, View};

pub struct State {
    board: Board,
    views: Option<Receiver<View>>,
    motion: draw::Motion,
    /// Scroll to the selected card, because a key selected it.
    reveal: bool,
    #[cfg(target_os = "macos")]
    dressed: bool,
    /// Where the pointer took a card.
    grabbed: [f32; 2],
    /// A drag just ended, which is not also a click.
    dropped: bool,
    /// What the detail shows, kept because taut keeps the selection in it.
    body: draw::Body,
}

impl State {
    fn new(view: View) -> Self {
        Self {
            board: Board::new(view),
            views: None,
            motion: draw::Motion::default(),
            reveal: false,
            #[cfg(target_os = "macos")]
            dressed: false,
            grabbed: [0.0; 2],
            dropped: false,
            body: draw::Body::default(),
        }
    }

    fn receive(&mut self, ui: &mut Ui) {
        while let Some(views) = &self.views {
            match views.try_recv() {
                Ok(view) => self.board.receive(view),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    ui.quit();
                    break;
                }
            }
        }
    }

    /// Tell the script what happened.
    fn flush(&mut self, ui: &mut Ui) {
        // Without a script, a test reads the events.
        if self.views.is_none() {
            return;
        }
        let mut out = std::io::stdout().lock();
        for event in self.board.events.drain(..) {
            if writeln!(out, "{event}").and_then(|()| out.flush()).is_err() {
                ui.quit();
            }
        }
    }
}

fn keys(state: &mut State, ui: &mut Ui) {
    let board = &mut state.board;
    if board.drag.is_some() {
        if ui.key(Key::Escape, Mods::NONE) {
            board.release(false);
        }
        return;
    }
    let before = board.picked.clone();
    for (key, across, down) in [
        (Key::Up, 0, -1),
        (Key::Down, 0, 1),
        (Key::Left, -1, 0),
        (Key::Right, 1, 0),
    ] {
        if ui.key(key, Mods::NONE) {
            board.step(across, down);
        }
    }
    if ui.keys("Ctrl+Z") {
        board.undo();
    }
    if ui.key(Key::Escape, Mods::NONE) {
        board.shut();
    }
    if ui.key(Key::Enter, Mods::NONE)
        && let Some(id) = board.picked.clone()
    {
        board.open(&id);
    }
    let typed = ui.typed();
    for key in typed.chars() {
        let Some(id) = board.picked.clone() else {
            break;
        };
        match key.to_digit(10) {
            Some(number) if number > 0 => board.send_to(&id, number as usize - 1),
            None if key == ' ' => board.open(&id),
            _ => {}
        }
    }
    if before != board.picked || !typed.is_empty() {
        state.reveal = true;
        ui.rerun();
    }
}

pub fn describe(state: &mut State, ui: &mut Ui) {
    #[cfg(target_os = "macos")]
    if !state.dressed
        && let Some(window) = ui.native_window_handle()
    {
        mac::show_buttons(window);
        state.dressed = true;
    }
    state.receive(ui);
    draw::pointer(state, ui);
    draw::view(state, ui);
    keys(state, ui);
    state.flush(ui);
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("ask") {
        return ask::main();
    }
    // The first view comes before the window, so it never shows empty.
    let first = std::io::stdin().lock().lines().next().and_then(Result::ok);
    let Some(view) = first.and_then(|line| serde_json::from_str::<View>(&line).ok()) else {
        return;
    };
    let title = view.title.clone();
    let mut state = State::new(view);
    let (sender, views) = channel();
    state.views = Some(views);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(view) = serde_json::from_str(&line)
                && sender.send(view).is_err()
            {
                return;
            }
            taut::Waker.wake();
        }
        drop(sender);
        taut::Waker.wake();
    });
    let window = Window {
        title: &title,
        width: 1200.0,
        height: 760.0,
        min_width: 720.0,
        min_height: 420.0,
        // On the Mac, the header is the title bar.
        frameless: cfg!(target_os = "macos"),
        ..Default::default()
    };
    taut::run(window, move |ui| describe(&mut state, ui));
}
