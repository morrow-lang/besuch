//! How the board looks.

use std::collections::HashMap;
use std::time::Duration;

use taut::{Align, Button, Color, Flow, Font, Length, Markdown, Role, Shadow, Ui};

use crate::State;
use crate::board::{Board, Card};

struct Theme {
    desk: Color,
    lane: Color,
    card: Color,
    ink: Color,
    soft: Color,
    line: Color,
    teal: Color,
    wash: Color,
}

fn theme(dark: bool) -> Theme {
    let pick = |light, night| Color::rgb(if dark { night } else { light });
    Theme {
        desk: pick(0xe9eef3, 0x10151c),
        lane: pick(0xdfe6ed, 0x161d28),
        card: pick(0xffffff, 0x202a3a),
        ink: pick(0x10151c, 0xe8edf4),
        soft: pick(0x52627a, 0xa1afc2),
        line: pick(0xc6d1dc, 0x2f3c50),
        teal: pick(0x0b7468, 0x61daca),
        wash: pick(0xcfeee9, 0x1d3d42),
    }
}

const BODY: Font = Font::new(13.0);
const STRONG: Font = Font::new(13.0).bold();
const SMALL: Font = Font::new(12.0);
const HEADER: f32 = 52.0;
const FOOTER: f32 = 36.0;
/// From the top of a lane to its first card.
const HEADING: f32 = 42.0;
const GAP: f32 = 6.0;
const LINE: f32 = 19.0;
/// What a scroll bar takes from the cards.
const BAR: f32 = 6.0;
/// Short enough to feel immediate, long enough to see where the card went.
const GLIDE: Duration = Duration::from_millis(120);
/// How far a card in the hand is turned, in degrees. taut rounds turned boxes by one step of color
/// when it redraws a part of the window, and its tests accept no difference at all.
const TILT: f32 = if cfg!(test) { 0.0 } else { 1.5 };

/// A card on its way to where it belongs. Positions inside a lane, before scrolling.
struct Glide {
    from: [f32; 2],
    goal: [f32; 2],
    /// Counts up with each new goal. taut eases this number, and with it the card.
    count: f32,
    /// Where the eased number was when the goal changed, and where it is now.
    start: f32,
    now: f32,
}

impl Glide {
    fn at(&self) -> [f32; 2] {
        let part = if self.count > self.start {
            (self.now - self.start) / (self.count - self.start)
        } else {
            1.0
        };
        [0, 1].map(|axis| self.from[axis] + (self.goal[axis] - self.from[axis]) * part)
    }
}

#[derive(Default)]
pub struct Motion {
    cards: HashMap<String, Glide>,
    /// How far each lane is scrolled.
    scroll: HashMap<usize, f32>,
    /// Window and lane size. When they change, cards jump along.
    frame: [f32; 3],
}

impl Motion {
    pub fn at(&self, id: &str) -> Option<[f32; 2]> {
        self.cards.get(id).map(Glide::at)
    }

    fn step(
        &mut self,
        places: &[Place],
        frame: [f32; 3],
        held: Option<(&str, [f32; 2])>,
        ui: &mut Ui,
    ) {
        let jump = self.frame != frame;
        self.frame = frame;
        let mut before = std::mem::take(&mut self.cards);
        for place in places {
            let goal = [place.x, place.y];
            let mut card = before.remove(&place.id).unwrap_or(Glide {
                from: goal,
                goal,
                count: 0.0,
                start: 0.0,
                now: 0.0,
            });
            if card.goal != goal {
                card = Glide {
                    from: card.at(),
                    goal,
                    count: card.count + 1.0,
                    start: card.now,
                    now: card.now,
                };
            }
            card.now = ui.animate(ui.id(("glide", &place.id)), card.count, GLIDE);
            if card.now != card.count {
                // taut asks for the next picture one screen refresh after this one is done. On the Mac,
                // where drawing takes that long too, this halves the pictures, so ask sooner.
                ui.wake_after(Duration::from_millis(2));
            }
            if jump {
                card.from = goal;
            }
            if let Some((_, at)) = held.filter(|(id, _)| *id == place.id) {
                // In the hand, it is where the pointer is. The next goal starts from there.
                card = Glide {
                    from: at,
                    goal: at,
                    start: card.count,
                    ..card
                };
            }
            self.cards.insert(place.id.clone(), card);
        }
    }
}

/// A card's place in its lane, before scrolling.
struct Place {
    id: String,
    lane: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    lines: [String; 2],
    ghost: bool,
}

/// The text of an open card.
#[derive(Default)]
pub struct Body {
    text: String,
    shown: Option<Markdown>,
}

impl Body {
    /// taut only lets people select text in Markdown, so every sign that means something there is escaped.
    fn show(&mut self, text: &str, ui: &mut Ui) {
        if self.shown.is_none() || self.text != text {
            self.shown = Some(Markdown::parse(&escape(text)));
            text.clone_into(&mut self.text);
        }
        if let Some(shown) = &self.shown {
            ui.markdown(shown);
        }
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for (at, line) in text.lines().enumerate() {
        let words = line.trim_start();
        if at > 0 {
            // A line break inside a paragraph, unless a blank line ends the paragraph.
            out.push_str(if words.is_empty() || out.ends_with('\n') {
                "\n"
            } else {
                "\\\n"
            });
        }
        out.extend(
            std::iter::repeat_n('\u{a0}', line.chars().count() - words.chars().count())
                .filter(|_| !words.is_empty()),
        );
        for (at, sign) in words.char_indices() {
            // "1." and "1)" start lists, and the dot after them is escaped like any other sign.
            if sign.is_ascii_punctuation() {
                out.push('\\')
            }
            if at > 0 && sign == ' ' && words[..at].ends_with(' ') {
                out.push('\u{a0}')
            } else {
                out.push(sign)
            }
        }
    }
    // A break needs a line after it.
    out.replace("\\\n\n", "\n\n")
}

/// Breaks a title into two lines. What does not fit stays in the second, which ends in "…".
fn two_lines(ui: &mut Ui, text: &str, width: f32) -> [String; 2] {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if ui.text_width(&text, BODY) <= width {
        return [text, String::new()];
    }
    let mut end = 0;
    for (at, _) in text.match_indices(' ') {
        if ui.text_width(&text[..at], BODY) > width {
            break;
        }
        end = at;
    }
    if end == 0 {
        // One long word breaks where the line is full.
        for (at, _) in text.char_indices().skip(1) {
            if ui.text_width(&text[..at], BODY) > width {
                break;
            }
            end = at;
        }
    }
    [text[..end].to_owned(), text[end..].trim_start().to_owned()]
}

/// Lanes: how wide each is, and where the first starts.
fn sizes(board: &Board, width: f32) -> (f32, f32) {
    let count = board.view.columns.len().max(1) as f32;
    let room = if board.opened.is_some() {
        width - side(width) - 10.0
    } else {
        width
    } - 24.0;
    (room, (room - 10.0 * (count - 1.0)) / count)
}

fn side(width: f32) -> f32 {
    (width * 0.38).max(360.0)
}

/// Follows a card in the person's hand. Cards start a drag where they are drawn.
pub fn pointer(state: &mut State, ui: &mut Ui) {
    if state.board.drag.is_none() {
        return;
    }
    ui.follow_pointer();
    if let (Some(at), Some(drag)) = (ui.pointer(), &state.board.drag) {
        let travel = if drag.moving {
            f32::MAX
        } else {
            (at.x - state.grabbed[0]).hypot(at.y - state.grabbed[1])
        };
        state.board.hold(at.x, at.y, travel);
    }
    if !ui.button_down(Button::Left) {
        state.board.release(true);
        state.dropped = true;
        ui.rerun();
    }
}

pub fn view(state: &mut State, ui: &mut Ui) {
    let t = theme(ui.system_dark());
    let size = ui.size();
    ui.theme = if ui.system_dark() {
        taut::Theme::dark()
    } else {
        taut::Theme::light()
    };
    (ui.theme.bg, ui.theme.text, ui.theme.text_dim) = (t.desk, t.ink, t.soft);
    let open = state
        .board
        .opened
        .clone()
        .filter(|id| state.board.card(id).is_some());
    let narrow = size.w < 900.0;

    ui.el().flow(Flow::Stack).grow().fill(t.desk).open();
    ui.column().grow().open();
    header(&state.board, &t, ui);
    ui.row()
        .w(Length::Grow(1.0))
        .h(Length::Grow(1.0))
        .pad((12.0, 0.0))
        .gap(10.0)
        .open();
    let mut flying = Vec::new();
    if open.is_none() || !narrow {
        flying = lanes(state, size.w, size.h, &t, ui);
    } else {
        state.board.cards.clear();
    }
    if let Some(id) = &open {
        detail(
            state,
            id,
            if narrow { size.w - 24.0 } else { side(size.w) },
            &t,
            ui,
        );
    }
    ui.close();
    footer(&state.board, &t, ui);
    ui.close();
    // On top of everything: cards on their way to another lane, and the one in the hand.
    for (place, [x, y], held) in flying {
        let Some(card) = state.board.card(&place.id) else {
            continue;
        };
        let width = state
            .board
            .drag
            .as_ref()
            .filter(|_| held)
            .map_or(place.width, |drag| drag.size[0]);
        let face = ui
            .el()
            .key(("flying", &place.id))
            .size(width, place.height)
            .offset(x, y)
            .radius(7.0);
        let mut shadow = Shadow::default();
        (shadow.color, shadow.offset, shadow.blur) =
            (Color::rgba(8, 20, 32, 77), [0.0, 14.0], 32.0);
        let face = if held {
            face.rotate(TILT).shadow_with(shadow)
        } else {
            face
        };
        face.open();
        card_face(
            card,
            &place,
            width,
            held || state.board.picked.as_ref() == Some(&place.id),
            &t,
            ui,
        );
        ui.close();
    }
    ui.close();
}

fn header(board: &Board, t: &Theme, ui: &mut Ui) {
    let left = if cfg!(target_os = "macos") {
        92.0
    } else {
        20.0
    };
    let bar = ui
        .row()
        .w(Length::Grow(1.0))
        .h(Length::Px(HEADER))
        .pad((left, 0.0, 20.0, 0.0))
        .gap(12.0)
        .align(Align::Start, Align::Center)
        .sense()
        .open();
    let title = ui
        .el()
        .text(&board.view.title, Font::new(15.0).bold(), t.ink)
        .show();
    ui.tell(&title, Role::Heading, None, "");
    ui.spacer();
    ui.text(&board.view.note, BODY, t.soft);
    ui.close();
    if cfg!(target_os = "macos") {
        ui.set_title_bar(&bar);
    }
}

fn footer(board: &Board, t: &Theme, ui: &mut Ui) {
    ui.row()
        .w(Length::Grow(1.0))
        .h(Length::Px(FOOTER))
        .pad((20.0, 0.0))
        .gap(18.0)
        .align(Align::Start, Align::Center)
        .open();
    let numbers = format!("1 to {}", board.view.columns.len());
    let undo = if cfg!(target_os = "macos") {
        "⌘Z"
    } else {
        "Ctrl+Z"
    };
    for (key, what) in [
        ("↑ ↓ ← →", "select"),
        (&numbers, "move"),
        ("Return", "open"),
        (undo, "undo"),
    ] {
        ui.row().gap(4.0).open();
        ui.text(key, SMALL.bold(), t.ink);
        ui.text(what, SMALL, t.soft);
        ui.close();
    }
    ui.el()
        .w(Length::Grow(1.0))
        .text(&board.said, SMALL, t.soft)
        .text_align(Align::End)
        .clip()
        .show();
    ui.close();
}

/// Draws the lanes, and gives back the cards that are above them.
fn lanes(
    state: &mut State,
    width: f32,
    height: f32,
    t: &Theme,
    ui: &mut Ui,
) -> Vec<(Place, [f32; 2], bool)> {
    let (_, each) = sizes(&state.board, width);
    let mut places = Vec::new();
    let drag = state.board.drag.as_ref().filter(|drag| drag.moving);
    for (lane, column) in state.board.view.columns.iter().enumerate() {
        let mut cards: Vec<(&Card, bool)> = column
            .cards
            .iter()
            .filter(|card| drag.is_none_or(|drag| drag.id != card.id))
            .map(|card| (card, false))
            .collect();
        if let Some(drag) = drag.filter(|drag| drag.column == lane)
            && let Some(card) = state.board.card(&drag.id)
        {
            cards.insert(drag.index.min(cards.len()), (card, true));
        }
        let first = places.len();
        let mut y = 2.0;
        for (card, ghost) in cards {
            let lines = two_lines(ui, &card.title, each - 16.0 - BAR - 22.0);
            let rows = if lines[1].is_empty() { 1.0 } else { 2.0 };
            let height = 44.0 + LINE * rows + if card.label.is_empty() { 0.0 } else { 20.0 };
            let x = 20.0 + lane as f32 * (each + 10.0);
            places.push(Place {
                id: card.id.clone(),
                lane,
                x,
                y,
                width: each - 16.0,
                height,
                lines,
                ghost,
            });
            y += height + GAP;
        }
        // taut puts the scroll bar beside the cards, so they make room for it.
        if y - GAP + 12.0 > height - HEADER - FOOTER - HEADING {
            places[first..]
                .iter_mut()
                .for_each(|place| place.width -= BAR);
        }
    }
    let top = HEADER + HEADING;
    let held = drag.map(|drag| {
        let scroll = state
            .motion
            .scroll
            .get(&drag.column)
            .copied()
            .unwrap_or_default();
        (
            drag.id.as_str(),
            [
                drag.at[0] - drag.grab[0],
                drag.at[1] - drag.grab[1] - top + scroll,
            ],
        )
    });
    state.motion.step(&places, [width, height, each], held, ui);

    state.board.cards.clear();
    let mut pressed = false;
    let mut opened = None;
    let mut flying = Vec::new();
    let mut places = places.into_iter().peekable();
    for at in 0..state.board.view.columns.len() {
        let column = &state.board.view.columns[at];
        let target = state
            .board
            .drag
            .as_ref()
            .is_some_and(|drag| drag.moving && drag.column == at);
        let lane = ui
            .column()
            .key(("lane", at))
            .w(Length::Px(each))
            .h(Length::Grow(1.0))
            .radius(10.0)
            .fill(t.lane)
            .border(if target { t.teal } else { t.lane }, 1.5)
            .open();
        ui.tell(&lane, Role::List, None, &column.name);
        ui.row()
            .h(Length::Px(HEADING - 2.0))
            .pad((14.0, 4.0, 14.0, 0.0))
            .gap(7.0)
            .align(Align::Start, Align::Center)
            .open();
        ui.text(&column.name, STRONG, t.ink);
        ui.text(&column.cards.len().to_string(), BODY, t.soft);
        ui.close();
        let list = ui
            .column()
            .key("cards")
            .w(Length::Grow(1.0))
            .h(Length::Grow(1.0))
            .pad((8.0, 4.0, 4.0, 12.0))
            .gap(GAP)
            .scroll()
            .open();
        let scroll = ui.scroll_state(&list).offset[1];
        if places.peek().is_none_or(|place| place.lane != at) {
            ui.row().pad((6.0, 0.0)).w(Length::Grow(1.0)).open();
            ui.el()
                .w(Length::Grow(1.0))
                .text(&column.hint, BODY, t.soft)
                .wrap()
                .show();
            ui.close();
        }
        while let Some(place) = places.next_if(|place| place.lane == at) {
            let Some(card) = state.board.card(&place.id) else {
                continue;
            };
            let shown = state.motion.at(&place.id).unwrap_or([place.x, place.y]);
            let [across, down] = [shown[0] - place.x, shown[1] - place.y];
            let away = across.abs() > 1.0 && !place.ghost;
            let picked = state.board.picked.as_ref() == Some(&place.id);
            let inner = place.width;
            let face = ui
                .el()
                .key(("card", &place.id))
                .size(inner, place.height)
                .radius(7.0)
                .offset(0.0, if place.ghost || away { 0.0 } else { down })
                .opacity(if away {
                    0.0
                } else if place.ghost {
                    0.35
                } else {
                    1.0
                })
                .sense()
                .open();
            ui.tell(
                &face,
                Role::Row,
                Some(picked),
                &format!("{}: {}", card.who, card.title),
            );
            card_face(card, &place, inner, picked, t, ui);
            ui.close();
            if picked && std::mem::take(&mut state.reveal) {
                ui.scroll_into_view(face.id);
            }
            pressed |= face.pressed;
            if face.clicked {
                opened = Some(place.id.clone());
            }
            let rect = [place.x, top + place.y - scroll, inner, place.height];
            state.board.cards.insert(place.id.clone(), rect);
            let held = place.ghost;
            if held || away {
                flying.push((
                    Place {
                        ghost: false,
                        ..place
                    },
                    [shown[0], top + shown[1] - scroll],
                    held,
                ));
            }
        }
        ui.close();
        ui.close();
        state.motion.scroll.insert(at, scroll);
        state.board.lanes.insert(
            at,
            [
                12.0 + at as f32 * (each + 10.0),
                HEADER,
                each,
                height - HEADER - FOOTER,
            ],
        );
    }
    if pressed
        && ui.button_pressed(Button::Left)
        && let Some(at) = ui.pointer()
    {
        state.grabbed = [at.x, at.y];
        state.board.press(at.x, at.y);
    }
    // A screen reader clicks without a button. With one, the end of the drag decides.
    if let Some(id) = opened
        && !std::mem::take(&mut state.dropped)
        && state.board.drag.is_none()
    {
        state.board.open(&id);
    }
    flying
}

/// One card. The date leaves narrow cards, so that the name fits.
fn card_face(card: &Card, place: &Place, width: f32, picked: bool, t: &Theme, ui: &mut Ui) {
    let hue = card
        .who
        .chars()
        .fold(7_u32, |sum, c| (sum * 31 + u32::from(c)) % 360);
    let letter = card
        .who
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let face = ui
        .column()
        .grow()
        .radius(7.0)
        .pad((11.0, 9.0, 11.0, 10.0))
        .fill(if picked { t.wash } else { t.card });
    if picked {
        face.border(t.teal, 2.0)
    } else {
        face
    }
    .open();
    ui.row()
        .w(Length::Grow(1.0))
        .h(Length::Px(22.0))
        .gap(8.0)
        .align(Align::Start, Align::Center)
        .open();
    ui.el()
        .size(22.0, 22.0)
        .radius(11.0)
        .fill(Color::oklch(0.83, 0.09, hue as f32 / 360.0))
        .text(&letter, Font::new(11.0).bold(), Color::rgb(0x10151c))
        .text_align(Align::Center)
        .show();
    ui.el()
        .w(Length::Grow(1.0))
        .text(&card.who, STRONG, t.ink)
        .clip()
        .show();
    if width > 220.0 {
        ui.text(&card.when, SMALL, t.soft);
    }
    ui.close();
    ui.el().h(Length::Px(3.0)).show();
    for line in place.lines.iter().filter(|line| !line.is_empty()) {
        ui.el()
            .w(Length::Grow(1.0))
            .h(Length::Px(LINE))
            .text(line, BODY, t.ink)
            .clip()
            .show();
    }
    if !card.label.is_empty() {
        ui.el().h(Length::Px(3.0)).show();
        ui.el()
            .w(Length::Grow(1.0))
            .h(Length::Px(17.0))
            .text(&card.label, SMALL, t.soft)
            .clip()
            .show();
    }
    ui.close();
}

fn detail(state: &mut State, id: &str, width: f32, t: &Theme, ui: &mut Ui) {
    let board = &state.board;
    let Some(card) = board.card(id) else { return };
    let detail = board
        .view
        .detail
        .as_ref()
        .filter(|detail| detail.card == id);
    let rule = |ui: &mut Ui| {
        ui.el()
            .w(Length::Grow(1.0))
            .h(Length::Px(1.0))
            .fill(t.line)
            .show();
    };
    let mut shut = false;
    let mut send = None;

    ui.column()
        .key(("detail", id))
        .w(Length::Px(width))
        .h(Length::Grow(1.0))
        .radius(10.0)
        .fill(t.card)
        .open();
    ui.row()
        .w(Length::Grow(1.0))
        .pad((20.0, 16.0, 12.0, 0.0))
        .gap(12.0)
        .open();
    let title = ui
        .el()
        .w(Length::Grow(1.0))
        .text(
            detail.map_or(&card.title, |detail| &detail.title),
            Font::new(17.0).bold(),
            t.ink,
        )
        .wrap()
        .show();
    ui.tell(&title, Role::Heading, None, "");
    let close = ui.id("shut");
    let hovered = ui.interact(close).hovered;
    let close = ui
        .el()
        .key("shut")
        .size(26.0, 26.0)
        .radius(6.0)
        .fill(if hovered { t.lane } else { t.card })
        .text("✕", BODY, t.soft)
        .text_align(Align::Center)
        .sense()
        .focusable()
        .show();
    ui.tell(&close, Role::Button, None, "Close");
    shut |= close.clicked;
    ui.close();

    ui.column()
        .w(Length::Grow(1.0))
        .pad((20.0, 10.0, 20.0, 14.0))
        .gap(2.0)
        .open();
    let known: Vec<(&str, &str)> = detail.map_or_else(
        || vec![("From", card.who.as_str())],
        |detail| {
            detail
                .facts
                .iter()
                .map(|fact| (fact.key.as_str(), fact.value.as_str()))
                .collect()
        },
    );
    for (key, value) in known {
        ui.row().w(Length::Grow(1.0)).gap(12.0).open();
        ui.el().w(Length::Px(34.0)).text(key, BODY, t.soft).show();
        ui.el()
            .w(Length::Grow(1.0))
            .text(value, BODY, t.ink)
            .wrap()
            .show();
        ui.close();
    }
    ui.close();
    rule(ui);
    ui.column()
        .key("body")
        .w(Length::Grow(1.0))
        .h(Length::Grow(1.0))
        .pad((20.0, 16.0, 20.0, 28.0))
        .scroll()
        .open();
    if let Some(detail) = detail {
        let font = std::mem::replace(&mut ui.theme.font, Font::new(14.0));
        state.body.show(&detail.body, ui);
        ui.theme.font = font;
    } else {
        ui.text("Opening…", Font::new(14.0), t.soft);
    }
    ui.close();
    rule(ui);
    ui.wrapping_row()
        .w(Length::Grow(1.0))
        .gap(8.0)
        .pad((20.0, 10.0))
        .open();
    let here = board.find(id).map(|(column, _)| column);
    for (at, column) in board
        .view
        .columns
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != here)
    {
        let hovered = {
            let id = ui.id(("move", at));
            ui.interact(id).contains_pointer
        };
        let button = ui
            .row()
            .key(("move", at))
            .gap(8.0)
            .pad((11.0, 6.0))
            .radius(6.0)
            .fill(if hovered { t.wash } else { t.lane })
            .sense()
            .focusable()
            .open();
        ui.tell(
            &button,
            Role::Button,
            None,
            &format!("Move to {}", column.name),
        );
        ui.text(&column.name, STRONG, t.ink);
        ui.text(&(at + 1).to_string(), SMALL, t.soft);
        ui.close();
        if button.clicked {
            send = Some(at);
        }
    }
    ui.close();
    ui.close();
    if shut {
        state.board.shut();
    } else if let Some(at) = send {
        state.board.send_to(id, at);
    }
}
