//! The same behaviour that `window/page.test.cjs` checks for the wry version.

use serde_json::json;

use crate::board::{Board, View};

fn view() -> View {
    let card =
        |id: &str| json!({"id": id, "title": id, "who": "Mara", "when": "31 Dec", "label": "home"});
    let lane = |name: &str, cards: Vec<serde_json::Value>| json!({"name": name, "hint": "", "cards": cards});
    serde_json::from_value(
        json!({"title": "Email triage", "note": "", "detail": null, "columns": [
            lane("Inbox", vec![card("a"), card("b"), card("c"), card("d")]),
            lane("Reply", vec![]), lane("Waiting", vec![]), lane("Done", vec![]),
        ]}),
    )
    .expect("the view is valid")
}

fn lanes(view: &View) -> String {
    let lane = |column: &crate::board::Column| {
        column
            .cards
            .iter()
            .map(|card| card.id.as_str())
            .collect::<String>()
    };
    view.columns.iter().map(lane).collect::<Vec<_>>().join("|")
}

/// Stands in for the script: takes the events and gives back one view for each.
fn answers(board: &mut Board, script: &mut View) -> Vec<View> {
    board
        .events
        .drain(..)
        .map(|event| {
            let id = event["card"].as_str().unwrap_or_default();
            match event["event"].as_str() {
                Some("moved") => {
                    let from = script
                        .columns
                        .iter_mut()
                        .find(|c| c.cards.iter().any(|card| card.id == id))
                        .expect("card");
                    let at = from
                        .cards
                        .iter()
                        .position(|card| card.id == id)
                        .expect("card");
                    let card = from.cards.remove(at);
                    let to = script
                        .columns
                        .iter_mut()
                        .find(|c| event["column"] == c.name.as_str())
                        .expect("column");
                    to.cards
                        .insert(event["position"].as_u64().expect("position") as usize, card);
                }
                Some("opened") => {
                    script.detail = serde_json::from_value(
                        json!({"card": id, "title": id, "body": format!("Text {id}"), "facts": []}),
                    )
                    .expect("detail")
                }
                _ => script.detail = None,
            }
            script.clone()
        })
        .collect()
}

fn settle(board: &mut Board, script: &mut View) {
    for view in answers(board, script) {
        board.receive(view);
    }
}

/// Lanes side by side, 100 wide. Cards are 40 high.
fn place(board: &mut Board) {
    for (at, column) in board.view.columns.iter().enumerate() {
        let left = at as f32 * 100.0;
        board.lanes.insert(at, [left, 0.0, 100.0, 400.0]);
        for (index, card) in column.cards.iter().enumerate() {
            board
                .cards
                .insert(card.id.clone(), [left, index as f32 * 40.0, 100.0, 40.0]);
        }
    }
}

#[test]
fn keys_select_move_and_undo() {
    let (mut board, mut script) = (Board::new(view()), view());
    assert_eq!(board.picked.as_deref(), Some("a"));
    board.step(0, 1);
    board.send_to("b", 1);
    settle(&mut board, &mut script);
    assert_eq!(
        (lanes(&board.view).as_str(), board.picked.as_deref()),
        ("acd|b||", Some("c"))
    );
    board.step(1, 0);
    assert_eq!(board.picked.as_deref(), Some("b"));
    board.undo();
    settle(&mut board, &mut script);
    assert_eq!(
        (lanes(&board.view).as_str(), board.picked.as_deref()),
        ("abcd|||", Some("b"))
    );
    board.send_to("b", 8);
    board.undo();
    assert_eq!(lanes(&board.view), "abcd|||");
    assert_eq!(lanes(&script), "abcd|||");
}

#[test]
fn quick_moves_stay_while_the_script_is_busy() {
    let (mut board, mut script) = (Board::new(view()), view());
    for column in [3, 3, 2] {
        let id = board.picked.clone().expect("a card is picked");
        board.send_to(&id, column);
    }
    let late = answers(&mut board, &mut script);
    assert_eq!(late.len(), 3);
    for view in late {
        assert_eq!(lanes(&board.view), "d||c|ba");
        board.receive(view);
    }
    assert_eq!(lanes(&board.view), "d||c|ba");
    assert_eq!(lanes(&script), "d||c|ba");
}

#[test]
fn sorting_an_open_card_opens_the_next_one() {
    let (mut board, mut script) = (Board::new(view()), view());
    board.open("a");
    settle(&mut board, &mut script);
    board.send_to("a", 3);
    settle(&mut board, &mut script);
    assert_eq!(board.opened.as_deref(), Some("b"));
    assert_eq!(
        board
            .view
            .detail
            .as_ref()
            .map(|detail| detail.body.as_str()),
        Some("Text b")
    );
    board.shut();
    settle(&mut board, &mut script);
    assert!(board.opened.is_none() && board.view.detail.is_none());
}

#[test]
fn dragging_drops_at_the_pointer_and_can_be_taken_back() {
    let (mut board, mut script) = (Board::new(view()), view());
    let mut drag = |board: &mut Board, from: [f32; 2], to: [f32; 2], keep: bool| {
        place(board);
        board.press(from[0], from[1]);
        board.hold(to[0], to[1], (to[0] - from[0]).hypot(to[1] - from[1]));
        board.release(keep);
        settle(board, &mut script);
        lanes(&board.view)
    };
    assert_eq!(
        drag(&mut board, [50.0, 20.0], [250.0, 30.0], true),
        "bcd||a|"
    );
    assert_eq!(
        drag(&mut board, [50.0, 20.0], [50.0, 72.0], true),
        "cbd||a|"
    );
    assert_eq!(
        drag(&mut board, [50.0, 20.0], [250.0, 30.0], false),
        "cbd||a|"
    );
    board.undo();
    board.undo();
    assert_eq!(lanes(&board.view), "abcd|||");
    assert!(board.opened.is_none() && board.drag.is_none());
}

#[test]
fn a_view_that_arrives_during_a_drag_waits_for_the_drop() {
    let mut board = Board::new(view());
    place(&mut board);
    board.press(50.0, 20.0);
    let mut newer = view();
    newer.columns[0].cards.pop();
    board.receive(newer);
    assert_eq!(lanes(&board.view), "abcd|||");
    board.release(false);
    assert_eq!(lanes(&board.view), "abc|||");
}
