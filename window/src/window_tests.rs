//! Drives the whole window without a screen, as a person would.

use serde_json::{Value, json};
use taut::testing::Trial;
use taut::{Button, Event, Mods, Point, Role};

use crate::board::View;
use crate::draw::escape;
use crate::{State, describe};

fn view() -> View {
    let card = |id: &str| json!({"id": id, "title": format!("Title {id}"), "who": id, "when": "31 Dec", "label": "home"});
    serde_json::from_value(
        json!({"title": "Email triage", "note": "Invented", "columns": [
        {"name": "Inbox", "hint": "Empty.", "cards": [card("a"), card("b"), card("c")]},
        {"name": "Reply", "hint": "Answer these.", "cards": []},
        {"name": "Done", "hint": "Forget these.", "cards": []},
    ], "detail": {"card": "a", "title": "Title a", "facts": [], "body": "Hello *you*"}}),
    )
    .expect("the view is valid")
}

fn open() -> Trial<State> {
    let mut trial = Trial::new(State::new(view()), describe);
    trial.resize(1200.0, 760.0, 1.0);
    trial
}

fn events(trial: &mut Trial<State>) -> Vec<Value> {
    trial.app.board.events.drain(..).collect()
}

fn moved(card: &str, column: &str, position: usize) -> Value {
    json!({"event": "moved", "card": card, "column": column, "position": position})
}

#[test]
fn keys_move_open_undo_and_close() {
    let mut trial = open();
    trial.key("Down");
    trial.type_text("2");
    assert_eq!(events(&mut trial), [moved("b", "Reply", 0)]);
    trial.key("Ctrl+Z");
    assert_eq!(events(&mut trial), [moved("b", "Inbox", 1)]);
    trial.key("Enter");
    trial.key("Escape");
    assert_eq!(
        events(&mut trial),
        [
            json!({"event": "opened", "card": "b"}),
            json!({"event": "shut"})
        ]
    );
}

#[test]
fn a_click_opens_and_buttons_move_and_close() {
    let mut trial = open();
    trial.press(Role::Row, "c: Title c");
    assert_eq!(
        events(&mut trial),
        [json!({"event": "opened", "card": "c"})]
    );
    trial.press(Role::Button, "Move to Done");
    assert_eq!(
        events(&mut trial),
        [
            moved("c", "Done", 0),
            json!({"event": "opened", "card": "b"})
        ]
    );
    trial.press(Role::Button, "Close");
    assert_eq!(events(&mut trial), [json!({"event": "shut"})]);
}

#[test]
fn dragging_drops_in_the_lane_and_escape_takes_it_back() {
    let mut trial = open();
    let from = trial.center_of(Role::Row, "a: Title a");
    let to = Point { x: 600.0, y: 300.0 };
    trial.drag(from, to);
    assert_eq!(events(&mut trial), [moved("a", "Reply", 0)]);
    assert!(trial.app.board.opened.is_none(), "a drop is not a click");

    let from = trial.center_of(Role::Row, "b: Title b");
    trial.event(Event::Move(from));
    trial.event(Event::Press(Button::Left, Mods::NONE));
    trial.event(Event::Move(to));
    assert!(
        trial
            .app
            .board
            .drag
            .as_ref()
            .is_some_and(|drag| drag.moving && drag.column == 1)
    );
    trial.key("Escape");
    trial.event(Event::Release(Button::Left));
    assert_eq!(events(&mut trial), Vec::<Value>::new());
    assert!(trial.app.board.opened.is_none());
}

#[test]
fn a_drop_in_the_same_lane_sorts() {
    let mut trial = open();
    let from = trial.center_of(Role::Row, "a: Title a");
    let over = trial.center_of(Role::Row, "b: Title b");
    trial.drag(
        from,
        Point {
            y: over.y + 8.0,
            ..over
        },
    );
    assert_eq!(events(&mut trial), [moved("a", "Inbox", 1)]);
    assert!(trial.app.board.opened.is_none(), "a drop is not a click");
}

#[test]
fn a_moved_card_glides_to_its_lane() {
    let mut trial = open();
    let across = |trial: &Trial<State>| trial.app.motion.at("a").expect("the card is there")[0];
    let start = across(&trial);
    trial.type_text("3");
    let mut way = vec![start];
    // It has to feel immediate: all the way in 150 ms.
    for _ in 0..15 {
        trial.wait(std::time::Duration::from_millis(10));
        way.push(across(&trial));
        if way.len() == 4
            && let Some(folder) = std::env::var_os("BESUCH_PICTURES")
        {
            trial.save_png(std::path::Path::new(&folder).join("glide.png"));
        }
    }
    let lanes = &trial.app.board.lanes;
    assert!(way.windows(2).all(|pair| pair[0] <= pair[1]), "{way:?}");
    assert!(
        way.iter()
            .any(|at| *at > start + 50.0 && *at < lanes[&2][0]),
        "{way:?}"
    );
    assert_eq!(way.last().copied(), Some(lanes[&2][0] + 8.0));
}

#[test]
fn text_from_the_script_stays_text() {
    assert_eq!(
        escape("a *b*\nc\n\n  [x](y)"),
        "a \\*b\\*\\\nc\n\n\u{a0}\u{a0}\\[x\\]\\(y\\)"
    );
    let mut trial = open();
    trial.key("Enter");
    assert!(trial.dump().contains("Hello *you*"), "{}", trial.dump());
}

/// `BESUCH_PICTURES=<folder> cargo test pictures` saves how the window looks with the system's font.
#[test]
fn pictures() {
    let Some(folder) = std::env::var_os("BESUCH_PICTURES").map(std::path::PathBuf::from) else {
        return;
    };
    let text =
        std::fs::read_to_string(folder.join("view.json")).expect("view.json is in the folder");
    let mut trial = Trial::new(
        State::new(serde_json::from_str(&text).expect("the view is valid")),
        describe,
    );
    trial.ui.set_text_system(taut::platform::system_text());
    trial.resize(1200.0, 760.0, 2.0);
    trial.save_png(folder.join("board.png"));
    trial.key("Enter");
    trial.save_png(folder.join("open.png"));
    trial.resize(760.0, 600.0, 2.0);
    trial.save_png(folder.join("narrow.png"));
    trial.key("Escape");
    trial.resize(1200.0, 760.0, 2.0);
    let from = trial.center_of(Role::Row, "Tomasz Wrona: Re: Offer for the garden shed");
    trial.event(Event::Move(from));
    trial.event(Event::Press(Button::Left, Mods::NONE));
    trial.event(Event::Move(Point { x: 560.0, y: 240.0 }));
    trial.save_png(folder.join("drag.png"));
}
