//! Asks the same question as `prompt`, in a window.
//!
//! The window program only draws the question and reports clicks. The switches, the rating and
//! the rule for critical danger stay here, so both ways to ask follow the same rules.

use serde_json::Value;

use crate::prompt::{Answer, WORD};
use crate::review::Review;
use crate::view::{Heading, needs_word, window_question};
use crate::window::Open;

/// Let the person switch permissions in `review` and decide. An error means that no window
/// appeared, so nobody was asked.
///
/// `agent` has the arguments of a script that a coding agent wants to run.
pub fn ask(
    heading: Heading,
    review: &mut Review,
    agent: Option<&[String]>,
) -> Result<Answer, String> {
    // Over SSH, a window could open on a screen that nobody is looking at.
    if std::env::var_os("SSH_CONNECTION").is_some() {
        return Err(String::from("cannot open a window over SSH"));
    }
    let mut window = Open::start(&["ask"])?;
    let mut seen = 0_u32;
    let question = window_question(heading, review, agent, seen);
    let shown = window
        .show(&question.to_string())
        .and_then(|()| window.event());
    if shown.as_ref().and_then(name) != Some("shown") {
        return Err(String::from("cannot open a window"));
    }
    // From here on, a window that closes or says something odd is a no.
    while let Some(event) = window.event() {
        if let Some(answer) = step(review, seen, &event) {
            return Ok(answer);
        }
        seen = seen.saturating_add(1);
        let question = window_question(heading, review, agent, seen);
        if window.show(&question.to_string()).is_none() {
            break;
        }
    }
    Ok(Answer::Cancel)
}

fn name(event: &Value) -> Option<&str> {
    event.get("event")?.as_str()
}

/// What an event leads to. `None` asks again with the new state.
fn step(review: &mut Review, seen: u32, event: &Value) -> Option<Answer> {
    let current = event.get("seen").and_then(Value::as_u64) == Some(u64::from(seen));
    match name(event) {
        // An answer to an older rating is none.
        Some("switch" | "run") if !current => None,
        Some("switch") => {
            let index = event.get("row").and_then(Value::as_u64)?;
            review.toggle(usize::try_from(index).ok()?);
            None
        }
        Some("run") => {
            let word = event.get("word").and_then(Value::as_str);
            let enough = !needs_word(review.danger().level) || word == Some(WORD);
            enough.then_some(Answer::Run)
        }
        _ => Some(Answer::Cancel),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::danger::Place;
    use crate::permissions::Declaration;
    use crate::review::Row;

    fn review(source: &str) -> Review {
        let rows = Declaration::from_source(source).unwrap().into_iter();
        Review {
            rows: rows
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

    #[test]
    fn only_an_answer_to_the_question_on_screen_counts() {
        let mut medium = review("// allow: read *\n// optional: exec git\n");
        let run = |seen: u32| json!({"event": "run", "seen": seen});
        assert_eq!(step(&mut medium, 0, &run(0)), Some(Answer::Run));
        let switch = json!({"event": "switch", "row": 1, "seen": 0});
        assert_eq!(step(&mut medium, 0, &switch), None);
        assert!(medium.rows[1].on);
        // These were sent before the higher rating was on screen.
        assert_eq!(step(&mut medium, 1, &run(0)), None);
        assert_eq!(step(&mut medium, 1, &switch), None);
        assert!(medium.rows[1].on);
        assert_eq!(step(&mut medium, 1, &run(1)), Some(Answer::Run));
        for odd in [json!({"event": "cancel"}), json!({}), json!("run")] {
            assert_eq!(step(&mut medium, 1, &odd), Some(Answer::Cancel), "{odd}");
        }
    }

    #[test]
    fn critical_danger_needs_the_word() {
        let mut critical = review("// allow: write *\n");
        for (word, expected) in [
            (json!(null), None),
            (json!("Run"), None),
            (json!("run"), Some(Answer::Run)),
        ] {
            let event = json!({"event": "run", "seen": 0, "word": word});
            assert_eq!(step(&mut critical, 0, &event), expected, "{word}");
        }
    }

    #[test]
    fn the_window_gets_harmless_text() {
        let review = review("// allow: exec git because it \u{202e}lies “well”\n");
        let text = window_question(
            Heading::Script("a/b\u{1b}[2J.mr"),
            &review,
            Some(&[String::from("\u{1b}]0;x"), "long".repeat(200)]),
            0,
        )
        .to_string();
        assert!(
            !text.contains('\u{202e}') && !text.contains("\\u001b"),
            "{text}"
        );
        assert!(text.contains("lies \\\"well\\\"”"), "{text}");
        // Endless arguments must not push the rating out of the window.
        assert!(text.contains('…') && text.len() < 1500, "{text}");
    }
}
