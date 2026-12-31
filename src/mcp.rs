//! A tool server for agent programs that cannot ask from a hook, such as Codex.
//!
//! It speaks MCP over standard input and output, one JSON message per line. Its only tool asks
//! the person about a script through the agent program, and stores a yes. The agent then runs
//! the script with `besuch run`, which applies the limit as always:
//! <https://modelcontextprotocol.io/specification/2025-06-18/client/elicitation>.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

const TOOL: &str = "ask_person";
/// Revisions with the same questions. The first is offered to programs that want another one.
const VERSIONS: [&str; 2] = ["2025-06-18", "2025-11-25"];

/// What the person has to decide.
pub struct Question {
    pub text: String,
    /// Too dangerous for a yes. The person types `run`, as in a terminal.
    pub needs_word: bool,
    /// Stores the yes.
    pub approve: Box<dyn FnOnce() -> Result<(), String>>,
}

/// Answers for the agent when nobody has to be asked.
pub enum Outcome {
    Ask(Question),
    Tell(String),
}

struct Server<R, W> {
    input: R,
    output: W,
    /// Whether the program can show questions.
    can_ask: bool,
    asked: u64,
}

/// Serve until the input ends. `judge` gets the folder and the words after `besuch run`.
pub fn serve(
    input: impl BufRead,
    output: impl Write,
    judge: impl Fn(&str, Vec<String>) -> Result<Outcome, String>,
) -> io::Result<()> {
    let mut server = Server {
        input,
        output,
        can_ask: false,
        asked: 0,
    };
    while let Some(message) = server.read()? {
        if message.get("method").and_then(Value::as_str) == Some("tools/call") {
            let result = server.call(&message, &judge)?;
            server.reply(&message, &result)?;
        } else {
            server.answer(&message)?;
        }
    }
    Ok(())
}

impl<R: BufRead, W: Write> Server<R, W> {
    /// The next message, or `None` at the end. Lines that are not JSON are skipped.
    fn read(&mut self) -> io::Result<Option<Value>> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.input.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            if let Ok(message) = serde_json::from_str(&line) {
                return Ok(Some(message));
            }
        }
    }

    fn send(&mut self, message: &Value) -> io::Result<()> {
        writeln!(self.output, "{message}")?;
        self.output.flush()
    }

    fn reply(&mut self, request: &Value, result: &Value) -> io::Result<()> {
        let id = request.get("id").unwrap_or(&Value::Null);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// Everything except the tool itself.
    fn answer(&mut self, message: &Value) -> io::Result<()> {
        let (Some(method), Some(id)) = (
            message.get("method").and_then(Value::as_str),
            message.get("id"),
        ) else {
            return Ok(());
        };
        match method {
            "initialize" => {
                self.can_ask = message
                    .pointer("/params/capabilities/elicitation")
                    .is_some();
                let wanted = message.pointer("/params/protocolVersion");
                let version = VERSIONS
                    .into_iter()
                    .find(|version| wanted.and_then(Value::as_str) == Some(version))
                    .unwrap_or("2025-06-18");
                self.reply(
                    message,
                    &json!({
                        "protocolVersion": version,
                        "capabilities": {"tools": {}},
                        "serverInfo": {
                            "name": crate::NAME,
                            "version": env!("CARGO_PKG_VERSION"),
                        },
                        "instructions": "When `besuch run` refuses a script because of the limit \
                            for agents, call ask_person with the same words. If the person says \
                            yes, run the command again.",
                    }),
                )
            }
            "ping" => self.reply(message, &json!({})),
            "tools/list" => self.reply(message, &json!({"tools": [tool()]})),
            _ => self.send(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": "unknown method"},
            })),
        }
    }

    fn call(
        &mut self,
        message: &Value,
        judge: impl Fn(&str, Vec<String>) -> Result<Outcome, String>,
    ) -> io::Result<Value> {
        let Some((folder, args)) = arguments(message) else {
            return Ok(said(
                "Give the folder as an absolute path, and args as text.",
                true,
            ));
        };
        let question = match judge(&folder, args) {
            Ok(Outcome::Ask(question)) => question,
            Ok(Outcome::Tell(text)) => return Ok(said(&text, false)),
            Err(text) => return Ok(said(&text, true)),
        };
        if !self.can_ask {
            return Ok(said(
                "This program cannot show the question. Ask the person to run the script in \
                 their own terminal and to answer there.",
                true,
            ));
        }
        if !self.ask(message.get("id"), &question)? {
            return Ok(said(
                "The person did not say yes here. Do not run this script or look for another way. \
                 They can still approve it in their own terminal.",
                true,
            ));
        }
        Ok(match (question.approve)() {
            Ok(()) => said(
                "The person said yes. Run the same `besuch run` command now.",
                false,
            ),
            Err(text) => said(&text, true),
        })
    }

    /// Show the question and wait. Anything but the expected answer is a no, also from a
    /// program that accepts everything without showing it.
    fn ask(&mut self, call: Option<&Value>, question: &Question) -> io::Result<bool> {
        self.asked = self.asked.saturating_add(1);
        let id = format!("besuch-{}", self.asked);
        let (expected, answer) = if question.needs_word {
            (
                "run",
                json!({"type": "string", "title": "Type run to allow this", "maxLength": 16}),
            )
        } else {
            (
                "yes",
                json!({"type": "string", "title": "Allow this?", "enum": ["no", "yes"]}),
            )
        };
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "elicitation/create",
            "params": {
                "message": question.text,
                "requestedSchema": {
                    "type": "object",
                    "properties": {"answer": answer},
                    "required": ["answer"],
                },
            },
        }))?;
        while let Some(message) = self.read()? {
            if message.get("id").and_then(Value::as_str) == Some(&id)
                && message.get("method").is_none()
            {
                let text = |path: &str| message.pointer(path).and_then(Value::as_str);
                return Ok(text("/result/action") == Some("accept")
                    && text("/result/content/answer") == Some(expected));
            }
            match message.get("method").and_then(Value::as_str) {
                Some("notifications/cancelled") if message.pointer("/params/requestId") == call => {
                    return Ok(false);
                }
                Some("tools/call") => {
                    let busy = said("Another question is still open. Try again later.", true);
                    self.reply(&message, &busy)?;
                }
                _ => self.answer(&message)?,
            }
        }
        Ok(false)
    }
}

fn arguments(message: &Value) -> Option<(String, Vec<String>)> {
    if message.pointer("/params/name")?.as_str()? != TOOL {
        return None;
    }
    let input = message.pointer("/params/arguments")?;
    let folder = input.get("folder")?.as_str()?;
    let args: Option<Vec<String>> = input
        .get("args")?
        .as_array()?
        .iter()
        .map(|word| word.as_str().map(str::to_owned))
        .collect();
    folder.starts_with('/').then_some(())?;
    Some((folder.to_owned(), args?))
}

fn said(text: &str, failed: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": failed})
}

fn tool() -> Value {
    json!({
        "name": TOOL,
        "title": "Ask about a script",
        "description": "Ask the person whether you may run a Besuch script that is above the \
            limit for agents. Use it only after `besuch run` refused the script because of that \
            limit. This does not run the script. After a yes, run the same command again.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "folder": {
                    "type": "string",
                    "description": "The absolute path of the folder where you run the command",
                },
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "The words after `besuch run`, one item each, such as \
                        [\"--allow\", \"exec git\", \"report.mr\", \"README.md\"]",
                },
            },
            "required": ["folder", "args"],
        },
        // The question itself is the safeguard. Without this, some programs ask twice.
        "annotations": {"readOnlyHint": true, "openWorldHint": false},
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    const START: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{"elicitation":{}}}}"#;
    const CALL: &str = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"ask_person","arguments":{"folder":"/work","args":["r.mr"]}}}"#;

    /// What the server writes for these lines, and whether a yes was stored.
    fn talk(needs_word: bool, lines: &[&str]) -> (Vec<Value>, bool) {
        let stored = Rc::new(Cell::new(false));
        let mut output = Vec::new();
        serve(lines.join("\n").as_bytes(), &mut output, |folder, args| {
            assert_eq!((folder, args), ("/work", vec![String::from("r.mr")]));
            let stored = Rc::clone(&stored);
            Ok(Outcome::Ask(Question {
                text: String::from("Danger: high"),
                needs_word,
                approve: Box::new(move || {
                    stored.set(true);
                    Ok(())
                }),
            }))
        })
        .unwrap();
        let messages = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (messages, stored.get())
    }

    fn answered(needs_word: bool, result: &str) -> bool {
        let answer = format!(r#"{{"jsonrpc":"2.0","id":"besuch-1","result":{result}}}"#);
        let (messages, stored) = talk(needs_word, &[START, CALL, &answer]);
        assert_eq!(messages[0]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(messages[1]["method"], "elicitation/create");
        assert_eq!(messages[1]["params"]["message"], "Danger: high");
        assert_eq!(messages[2]["id"], 7);
        assert_eq!(messages[2]["result"]["isError"], !stored);
        stored
    }

    #[test]
    fn only_the_expected_answer_counts() {
        assert!(answered(
            true,
            r#"{"action":"accept","content":{"answer":"run"}}"#
        ));
        assert!(answered(
            false,
            r#"{"action":"accept","content":{"answer":"yes"}}"#
        ));
        for no in [
            r#"{"action":"accept","content":{"answer":"yes"}}"#,
            r#"{"action":"accept","content":{"answer":""}}"#,
            // A program that accepts everything without showing it.
            r#"{"action":"accept","content":{}}"#,
            r#"{"action":"accept"}"#,
            r#"{"action":"decline","content":{"answer":"run"}}"#,
            r#"{"action":"cancel"}"#,
            "null",
        ] {
            assert!(!answered(true, no), "{no}");
        }
        assert!(!answered(
            false,
            r#"{"action":"accept","content":{"answer":"no"}}"#
        ));
    }

    #[test]
    fn nothing_is_stored_without_an_answer() {
        let blind = START.replace(r#""elicitation":{}"#, "");
        let (messages, stored) = talk(true, &[&blind, CALL]);
        assert!(
            !stored && messages.len() == 2,
            "it cannot ask: {messages:?}"
        );
        assert_eq!(messages[1]["result"]["isError"], true);

        let cancel =
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#;
        let late = r#"{"jsonrpc":"2.0","id":"besuch-1","result":{"action":"accept","content":{"answer":"run"}}}"#;
        assert!(!talk(true, &[START, CALL, cancel, late]).1);
        assert!(!talk(true, &[START, CALL]).1, "the program ended");

        // Other messages while the question is open neither answer it nor open a second one.
        let ping = r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#;
        let second = CALL.replace(":7", ":9");
        let (messages, stored) = talk(true, &[START, CALL, ping, "junk", &second, late]);
        assert!(stored);
        let ids: Vec<_> = messages.iter().map(|message| &message["id"]).collect();
        assert_eq!(
            ids,
            [
                &json!(0),
                &json!("besuch-1"),
                &json!(8),
                &json!(9),
                &json!(7)
            ]
        );
        assert_eq!(messages[3]["result"]["isError"], true);
    }
}
