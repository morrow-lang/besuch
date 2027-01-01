//! The window of a script, drawn by the separate program `besuch-window`.
//!
//! A webview needs the main thread, unsafe code and system libraries. Keeping it in its own
//! program leaves Besuch a single static file. Both speak JSON, one line per message.

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use morrow::HostValue;
use serde_json::{Value, json};

const PROGRAM: &str = "besuch-window";

#[derive(Debug, Default)]
pub struct Window {
    state: State,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Unopened,
    Open(Box<Open>),
    Closed,
}

/// The running window program.
#[derive(Debug)]
pub struct Open {
    child: Child,
    views: ChildStdin,
    events: BufReader<ChildStdout>,
}

impl Window {
    /// Show `view` and wait for the next event. `None` once the window is closed.
    pub fn show(&mut self, view: &str) -> Result<Option<HostValue>, String> {
        if matches!(self.state, State::Unopened) {
            self.state = State::Open(Box::new(Open::start(&[])?));
        }
        let State::Open(open) = &mut self.state else {
            return Ok(None);
        };
        let event = open
            .show(view)
            .and_then(|()| open.event())
            .and_then(|answer| event(&answer));
        if event.is_none() {
            self.state = State::Closed;
        }
        Ok(event)
    }
}

impl Open {
    pub fn start(args: &[&str]) -> Result<Self, String> {
        // Only the one installed beside Besuch: a program of that name elsewhere could be anyone's.
        let program = std::env::current_exe()
            .ok()
            .and_then(|besuch| besuch.canonicalize().ok())
            .map(|besuch| besuch.with_file_name(PROGRAM))
            .filter(|program| program.is_file())
            .ok_or_else(|| format!("cannot open a window: `{PROGRAM}` is not installed"))?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| format!("cannot open a window: {err}"))?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (views, events) = pipes.ok_or("cannot open a window")?;
        Ok(Self {
            child,
            views,
            events: BufReader::new(events),
        })
    }

    /// Draw `view`. `None` once the window is closed.
    pub fn show(&mut self, view: &str) -> Option<()> {
        writeln!(self.views, "{view}").ok()?;
        self.views.flush().ok()
    }

    /// Wait for what happens next. `None` once the window is closed.
    pub fn event(&mut self) -> Option<Value> {
        let mut line = String::new();
        self.events.read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // The window is only a view, so nothing is lost.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn event(event: &Value) -> Option<HostValue> {
    let text = |key: &str| Some(HostValue::String(event.get(key)?.as_str()?.to_owned()));
    let (name, fields) = match event.get("event")?.as_str()? {
        "moved" => {
            let position = HostValue::Int(event.get("position")?.as_i64()?);
            ("Moved", vec![text("card")?, text("column")?, position])
        }
        "opened" => ("Opened", vec![text("card")?]),
        "shut" => ("Shut", Vec::new()),
        _ => return None,
    };
    Some(HostValue::Variant {
        type_name: String::from("window.Event"),
        variant_name: String::from(name),
        fields,
    })
}

/// A `window.Board` as one line of JSON.
pub fn board(value: &HostValue) -> Option<String> {
    let [title, columns, note, detail] = record(value)? else {
        return None;
    };
    let columns = list(columns, |column| {
        let [name, hint, cards] = record(column)? else {
            return None;
        };
        let cards = list(cards, |card| {
            named(card, &["id", "title", "who", "when", "label"])
        })?;
        Some(json!({"name": text(name)?, "hint": text(hint)?, "cards": cards}))
    })?;
    let detail = match detail {
        HostValue::Variant { fields, .. } => fields.first(),
        _ => return None,
    };
    let detail = match detail.map(record) {
        None => Value::Null,
        Some(Some([card, title, body, facts])) => json!({
            "card": text(card)?,
            "title": text(title)?,
            "facts": list(facts, |fact| named(fact, &["key", "value"]))?,
            "body": text(body)?,
        }),
        Some(_) => return None,
    };
    let view = json!({
        "title": text(title)?, "note": text(note)?, "columns": columns, "detail": detail,
    });
    Some(view.to_string())
}

fn record(value: &HostValue) -> Option<&[HostValue]> {
    match value {
        HostValue::Record { fields, .. } => Some(fields),
        _ => None,
    }
}

fn text(value: &HostValue) -> Option<&str> {
    match value {
        HostValue::String(text) => Some(text),
        _ => None,
    }
}

fn list(value: &HostValue, item: impl Fn(&HostValue) -> Option<Value>) -> Option<Value> {
    match value {
        HostValue::List(items) => items
            .iter()
            .map(item)
            .collect::<Option<_>>()
            .map(Value::Array),
        _ => None,
    }
}

/// A record of texts with these field names, in order.
fn named(value: &HostValue, names: &[&str]) -> Option<Value> {
    let fields = record(value)?;
    let pairs = names.iter().zip(fields);
    pairs
        .map(|(name, field)| Some(((*name).to_owned(), Value::from(text(field)?))))
        .collect::<Option<_>>()
        .map(Value::Object)
}
