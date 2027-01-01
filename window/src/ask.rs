//! The question before a script runs: what it may do, how dangerous that is, and two answers.
//!
//! Started as `besuch-window ask`. This only draws what Besuch sends and reports clicks. Besuch
//! rates the access and decides what counts as an answer. Keys never answer with a yes unless the
//! person moved to the button first, because this window can appear while they type elsewhere.

use std::io::{BufRead as _, Write as _};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use taut::{Align, Color, Font, Key, Length, Mods, Role, Ui, Window};

const WIDTH: f32 = 600.0;
/// Clicks and keys right after the window appears were meant for something else.
const CALM: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Tone {
    Calm,
    Caution,
    Danger,
}

#[derive(Deserialize)]
pub struct Question {
    seen: u32,
    name: String,
    origin: String,
    changed: Option<String>,
    /// The arguments, if a coding agent wants to run the script.
    agent: Option<String>,
    rows: Vec<Row>,
    /// How many of the five cells are full.
    filled: usize,
    level: String,
    tone: Tone,
    reason: String,
    worst: String,
    cannot: Option<String>,
    time: Option<String>,
    /// A yes needs the word "run".
    word: bool,
}

#[derive(Deserialize)]
struct Row {
    icon: String,
    action: String,
    scope: String,
    places: String,
    author: Option<String>,
    tone: Tone,
    optional: bool,
    new: bool,
    on: bool,
}

pub struct State {
    question: Question,
    questions: Option<Receiver<Question>>,
    pub typed: String,
    pub since: Option<Instant>,
    pub events: Vec<Value>,
}

impl State {
    pub fn new(question: Question) -> Self {
        Self {
            question,
            questions: None,
            typed: String::new(),
            since: None,
            events: Vec::new(),
        }
    }

    pub fn show(&mut self, question: Question) {
        self.question = question;
        self.typed.clear();
    }

    fn receive(&mut self, ui: &mut Ui) {
        while let Some(questions) = &self.questions {
            match questions.try_recv() {
                Ok(question) => self.show(question),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    ui.quit();
                    break;
                }
            }
        }
    }

    fn flush(&mut self, ui: &mut Ui) {
        // Without Besuch, a test reads the events.
        if self.questions.is_none() {
            return;
        }
        let mut out = std::io::stdout().lock();
        for event in self.events.drain(..) {
            if writeln!(out, "{event}").and_then(|()| out.flush()).is_err() {
                ui.quit();
            }
        }
    }
}

struct Theme {
    page: Color,
    panel: Color,
    ink: Color,
    soft: Color,
    line: Color,
    calm: Color,
    caution: Color,
    danger: Color,
    on_tone: Color,
}

impl Theme {
    fn of(&self, tone: Tone) -> Color {
        match tone {
            Tone::Calm => self.calm,
            Tone::Caution => self.caution,
            Tone::Danger => self.danger,
        }
    }
}

/// The colors of Besuch's terminal design.
fn theme(dark: bool) -> Theme {
    let pick = |light, night| Color::rgb(if dark { night } else { light });
    Theme {
        page: pick(0xf4f7fa, 0x10151c),
        panel: pick(0xffffff, 0x1a2230),
        ink: pick(0x172133, 0xe8edf4),
        soft: pick(0x505d71, 0xa1afc2),
        line: pick(0xd5dde6, 0x2c384a),
        calm: pick(0x006960, 0x61daca),
        caution: pick(0x875000, 0xf5bf63),
        danger: pick(0xaf2726, 0xff897f),
        on_tone: pick(0xffffff, 0x10151c),
    }
}

const TITLE: Font = Font::new(21.0).bold();
const BODY: Font = Font::new(13.5);
const STRONG: Font = Font::new(13.5).bold();
const SMALL: Font = Font::new(12.0);
const WIDE: Length = Length::Grow(1.0);

pub fn describe(state: &mut State, ui: &mut Ui) {
    let first = state.since.is_none();
    state.since.get_or_insert_with(Instant::now);
    state.receive(ui);
    let dark = ui.system_dark();
    let t = theme(dark);
    ui.theme = if dark {
        taut::Theme::dark()
    } else {
        taut::Theme::light()
    };
    (
        ui.theme.bg,
        ui.theme.text,
        ui.theme.text_dim,
        ui.theme.accent,
        ui.theme.on_accent,
    ) = (t.page, t.ink, t.soft, t.calm, t.on_tone);
    (
        ui.theme.raised,
        ui.theme.hover,
        ui.theme.line,
        ui.theme.line_strong,
    ) = (t.panel, t.line, t.soft, t.line);
    (ui.theme.font, ui.theme.control_height) = (BODY, 34.0);

    let mut said = None;
    ui.column().grow().fill(t.page).open();
    heading(&state.question, &t, ui);
    ui.column()
        .key("rows")
        .w(WIDE)
        .h(WIDE)
        .pad((24.0, 0.0))
        .scroll()
        .open();
    ui.column()
        .w(WIDE)
        .radius(10.0)
        .fill(t.panel)
        .border(t.line, 1.0)
        .open();
    for (at, row) in state.question.rows.iter().enumerate() {
        if at > 0 {
            ui.el().w(WIDE).h(Length::Px(1.0)).fill(t.line).show();
        }
        if permission(at, row, &t, ui) {
            said = Some(json!({"event": "switch", "row": at, "seen": state.question.seen}));
        }
    }
    ui.close();
    ui.close();
    verdict(&state.question, &t, ui);
    if let Some(answer) = answers(state, first, &t, ui) {
        said = Some(answer);
    }
    ui.close();
    if ui.key(Key::Escape, Mods::NONE) {
        said = Some(json!({"event": "cancel"}));
    }
    if state.since.is_some_and(|since| since.elapsed() >= CALM) {
        state.events.extend(said);
    }
    if first {
        state.events.push(json!({"event": "shown"}));
    }
    state.flush(ui);
}

fn heading(question: &Question, t: &Theme, ui: &mut Ui) {
    ui.column()
        .w(WIDE)
        .pad((24.0, 22.0, 24.0, 16.0))
        .gap(4.0)
        .open();
    let title = ui
        .el()
        .w(WIDE)
        .text(&format!("Run {}?", question.name), TITLE, t.ink)
        .wrap()
        .show();
    ui.tell(&title, Role::Heading, None, "");
    if question.origin != question.name {
        ui.el()
            .w(WIDE)
            .text(&question.origin, SMALL, t.soft)
            .wrap()
            .show();
    }
    if let Some(changed) = &question.changed {
        ui.el()
            .w(WIDE)
            .text(changed, STRONG, t.caution)
            .wrap()
            .show();
    }
    if let Some(arguments) = &question.agent {
        ui.el()
            .w(WIDE)
            .text("A coding agent wants to run this.", STRONG, t.caution)
            .wrap()
            .show();
        ui.el()
            .w(WIDE)
            .text(
                "Your yes also counts for later runs, until the code changes.",
                BODY,
                t.ink,
            )
            .wrap()
            .show();
        if !arguments.is_empty() {
            let arguments = format!("Arguments: {arguments}");
            ui.el()
                .w(WIDE)
                .text(&arguments, SMALL, t.soft)
                .wrap()
                .show();
        }
    }
    let asks = match question.rows.len() {
        1 => String::from("It asks for 1 permission. Switch it off if you don’t want it."),
        many => format!("It asks for {many} permissions. Switch off what you don’t want."),
    };
    ui.el().h(Length::Px(4.0)).show();
    ui.el().w(WIDE).text(&asks, BODY, t.ink).wrap().show();
    ui.close();
}

/// One permission. Says whether the person used its switch.
fn permission(at: usize, row: &Row, t: &Theme, ui: &mut Ui) -> bool {
    let ink = |color| if row.on { color } else { t.soft };
    ui.row()
        .key(("row", at))
        .w(WIDE)
        .pad((14.0, 12.0))
        .gap(12.0)
        .align(Align::Start, Align::Start)
        .open();
    ui.column().pad((0.0, 2.0, 0.0, 0.0)).open();
    let mut on = row.on;
    let switch = ui.switch(&mut on, "");
    ui.tell(
        &switch,
        Role::Switch,
        Some(row.on),
        &format!("{} {}", row.action, row.scope),
    );
    ui.close();
    ui.el()
        .w(Length::Px(20.0))
        .text(&row.icon, Font::new(15.0), t.ink)
        .opacity(if row.on { 1.0 } else { 0.5 })
        .show();
    ui.column().w(WIDE).gap(3.0).open();
    ui.wrapping_row().w(WIDE).gap(8.0).open();
    ui.text(
        &row.action,
        STRONG,
        ink(if row.tone == Tone::Calm {
            t.ink
        } else {
            t.of(row.tone)
        }),
    );
    if !row.scope.is_empty() {
        ui.el()
            .text(&row.scope, BODY, ink(t.ink))
            .wrap()
            .shrink(1)
            .show();
    }
    if row.new {
        badge("new", t.caution, t, ui);
    }
    if row.optional {
        ui.text("optional", SMALL, t.soft);
    }
    ui.close();
    if let Some(author) = &row.author {
        ui.el()
            .w(WIDE)
            .text(&format!("Author: {author}"), SMALL, t.soft)
            .wrap()
            .show();
    }
    ui.close();
    ui.text(&row.places, SMALL, t.soft);
    ui.close();
    switch.clicked
}

fn badge(text: &str, color: Color, t: &Theme, ui: &mut Ui) {
    ui.el()
        .pad((7.0, 1.0))
        .radius(5.0)
        .fill(color)
        .text(text, SMALL.bold(), t.on_tone)
        .show();
}

/// The rating, always in view, however many permissions there are.
fn verdict(question: &Question, t: &Theme, ui: &mut Ui) {
    let color = t.of(question.tone);
    ui.column().w(WIDE).pad((24.0, 16.0, 24.0, 0.0)).open();
    ui.column()
        .w(WIDE)
        .pad((16.0, 14.0))
        .gap(8.0)
        .radius(10.0)
        .fill(color.with_alpha(0.1))
        .border(color.with_alpha(0.45), 1.0)
        .open();
    ui.row()
        .w(WIDE)
        .gap(4.0)
        .align(Align::Start, Align::Center)
        .open();
    for cell in 0..5 {
        ui.el()
            .size(22.0, 7.0)
            .radius(3.5)
            .fill(if cell < question.filled {
                color
            } else {
                t.line
            })
            .show();
    }
    ui.el().w(Length::Px(6.0)).show();
    ui.text(
        &format!("{} danger", question.level),
        Font::new(15.0).bold(),
        color,
    );
    ui.close();
    ui.el()
        .w(WIDE)
        .text(&question.reason, STRONG, t.ink)
        .wrap()
        .show();
    let facts = [
        ("Worst case", Some(&question.worst)),
        ("It can’t", question.cannot.as_ref()),
        ("Time", question.time.as_ref()),
    ];
    for (label, text) in facts {
        let Some(text) = text else { continue };
        ui.row().w(WIDE).gap(10.0).open();
        ui.el().w(Length::Px(76.0)).text(label, BODY, t.soft).show();
        ui.el().w(WIDE).text(text, BODY, t.ink).wrap().show();
        ui.close();
    }
    ui.close();
    ui.close();
}

fn answers(state: &mut State, first: bool, t: &Theme, ui: &mut Ui) -> Option<Value> {
    let question = &state.question;
    let mut said = None;
    ui.row()
        .w(WIDE)
        .pad((24.0, 16.0, 24.0, 20.0))
        .gap(10.0)
        .align(Align::End, Align::Center)
        .open();
    let mut entered = false;
    if question.word {
        ui.el().text("Type run to allow this:", BODY, t.ink).show();
        ui.row().w(Length::Px(90.0)).open();
        let field = ui.text_box(&mut state.typed, "");
        ui.tell(&field, Role::TextBox, None, "Type run to allow this");
        ui.close();
        entered = field.focused && ui.key(Key::Enter, Mods::NONE);
    }
    ui.el().w(WIDE).show();
    let no = ui.button("Don’t run");
    if first {
        // Enter is a no until the person moves.
        ui.set_focus(no.id);
    }
    if no.clicked {
        said = Some(json!({"event": "cancel"}));
    }
    let ready = !question.word || state.typed == "run";
    (ui.theme.accent, ui.theme.on_accent) = (
        t.of(if question.tone == Tone::Danger {
            Tone::Danger
        } else {
            Tone::Calm
        }),
        t.on_tone,
    );
    ui.row().opacity(if ready { 1.0 } else { 0.4 }).open();
    let yes = ui.primary_button("Run");
    ui.close();
    if ready && (yes.clicked || entered) {
        said = Some(
            json!({"event": "run", "seen": question.seen, "word": question.word.then_some(&state.typed)}),
        );
    }
    ui.close();
    said
}

/// High enough for a usual question. More permissions than that scroll.
fn height(question: &Question) -> f32 {
    let lines = |text: &str, room: usize| text.chars().count().div_ceil(room).max(1) as f32;
    let rows: f32 = question
        .rows
        .iter()
        .map(|row| {
            let beside = row.action.chars().count()
                + row.scope.chars().count()
                + row.places.chars().count()
                + 12;
            25.0 + 19.0 * beside.div_ceil(66) as f32
                + row
                    .author
                    .as_ref()
                    .map_or(0.0, |author| 3.0 + 16.0 * lines(author, 62))
        })
        .sum();
    // "It can’t" comes and goes with the switches, so it always gets its room.
    let facts = [
        Some(&question.worst),
        Some(question.cannot.as_ref().unwrap_or(&question.name)),
        question.time.as_ref(),
    ];
    let facts: f32 = facts
        .into_iter()
        .flatten()
        .map(|text| 8.0 + 18.0 * lines(text, 60))
        .sum();
    let changed = if question.changed.is_some() {
        23.0
    } else {
        0.0
    };
    let agent = question.agent.as_ref().map_or(0.0, |arguments| {
        42.0 + if arguments.is_empty() {
            0.0
        } else {
            4.0 + 16.0 * lines(arguments, 72)
        }
    });
    (104.0
        + agent
        + if question.origin == question.name {
            0.0
        } else {
            4.0 + 16.0 * lines(&question.origin, 88)
        }
        + changed
        + rows
        + 76.0
        + facts
        + 70.0)
        .clamp(380.0, 760.0)
}

pub fn main() {
    let first = std::io::stdin().lock().lines().next().and_then(Result::ok);
    let Some(question) = first.and_then(|line| serde_json::from_str::<Question>(&line).ok()) else {
        return;
    };
    let height = height(&question);
    let mut state = State::new(question);
    let (sender, questions) = channel();
    state.questions = Some(questions);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(question) = serde_json::from_str(&line)
                && sender.send(question).is_err()
            {
                return;
            }
            taut::Waker.wake();
        }
        drop(sender);
        taut::Waker.wake();
    });
    let window = Window {
        title: "Besuch",
        width: WIDTH,
        height,
        min_width: 460.0,
        min_height: 380.0,
        ..Default::default()
    };
    taut::run(window, move |ui| describe(&mut state, ui));
}
