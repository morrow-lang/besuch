use std::time::{Duration, Instant};

use serde_json::{Value, json};
use taut::{Role, testing::Trial};

use crate::ask::{State, describe};

fn question(seen: u32, critical: bool) -> Value {
    json!({
        "seen": seen, "name": "report.mr", "origin": "github.com/mara/tools/report.mr@a819dada78", "changed": null,
        "filled": if critical { 5 } else { 3 }, "level": if critical { "Critical" } else { "Medium" },
        "tone": if critical { "danger" } else { "caution" },
        "reason": "It can read any file.", "worst": "Private files on your screen.",
        "cannot": "go online, run programs or change files.", "time": "Usually about 2 s.", "word": critical,
        "rows": [
            {"icon": "📖", "action": "Read files", "scope": "any file", "places": "report.mr:12", "author": "“it counts lines”",
             "tone": "caution", "optional": false, "new": false, "on": true},
            {"icon": "🚀", "action": "Run program", "scope": "\"git\"", "places": "report.mr:31 +2", "author": "“it shows who changed each file”",
             "tone": "danger", "optional": true, "new": true, "on": false},
        ],
    })
}

fn open(critical: bool) -> Trial<State> {
    let state =
        State::new(serde_json::from_value(question(0, critical)).expect("the question is valid"));
    let mut trial = Trial::new(state, describe);
    trial.resize(600.0, 520.0, 1.0);
    assert_eq!(events(&mut trial), [json!({"event": "shown"})]);
    trial
}

/// As if the window had been open for a while.
fn calm(mut trial: Trial<State>) -> Trial<State> {
    trial.app.since = Instant::now().checked_sub(Duration::from_secs(5));
    trial
}

fn events(trial: &mut Trial<State>) -> Vec<Value> {
    std::mem::take(&mut trial.app.events)
}

#[test]
fn nothing_counts_right_after_the_window_appears() {
    let mut trial = open(false);
    trial.press(Role::Button, "Run");
    trial.key("Enter");
    trial.key("Escape");
    assert_eq!(events(&mut trial), [] as [Value; 0]);
}

#[test]
fn a_yes_takes_a_click_or_a_move() {
    let no = json!({"event": "cancel"});
    let yes = json!({"event": "run", "seen": 0, "word": null});
    for (keys, expected) in [
        (&["Enter"][..], &no),
        (&["Space"], &no),
        (&["Escape"], &no),
        (&["Tab", "Enter"], &yes),
    ] {
        let mut trial = calm(open(false));
        for key in keys {
            trial.key(key);
        }
        assert_eq!(
            events(&mut trial),
            std::slice::from_ref(expected),
            "{keys:?}"
        );
    }
    let mut trial = calm(open(false));
    trial.type_text("y");
    trial.type_text("run");
    assert_eq!(events(&mut trial), [] as [Value; 0]);
    trial.press(Role::Button, "Run");
    assert_eq!(events(&mut trial), [yes]);
}

#[test]
fn a_switch_asks_besuch_for_the_new_rating() {
    let mut trial = calm(open(false));
    trial.press(Role::Switch, "Run program \"git\"");
    assert_eq!(
        events(&mut trial),
        [json!({"event": "switch", "row": 1, "seen": 0})]
    );
    trial
        .app
        .show(serde_json::from_value(question(1, false)).expect("the question is valid"));
    trial.run();
    trial.press(Role::Button, "Run");
    assert_eq!(
        events(&mut trial),
        [json!({"event": "run", "seen": 1, "word": null})]
    );
}

#[test]
fn critical_danger_needs_the_word() {
    let mut trial = calm(open(true));
    trial.press(Role::Button, "Run");
    assert_eq!(events(&mut trial), [] as [Value; 0]);
    trial.fill("Type run to allow this", "run");
    trial.press(Role::Button, "Run");
    assert_eq!(
        events(&mut trial),
        [json!({"event": "run", "seen": 0, "word": "run"})]
    );
    // A new rating takes the word back.
    trial
        .app
        .show(serde_json::from_value(question(1, true)).expect("the question is valid"));
    trial.run();
    trial.press(Role::Button, "Run");
    assert_eq!(events(&mut trial), [] as [Value; 0]);
}

#[test]
fn the_window_says_that_an_agent_asks() {
    let mut asked = question(0, false);
    asked["agent"] = json!("README.md --all");
    let state = State::new(serde_json::from_value(asked).expect("the question is valid"));
    let mut trial = Trial::new(state, describe);
    trial.resize(600.0, 560.0, 1.0);
    let text = trial.dump();
    assert!(text.contains("A coding agent wants to run this."), "{text}");
    assert!(text.contains("README.md --all"), "{text}");
    assert!(!open(false).dump().contains("coding agent"));
}
