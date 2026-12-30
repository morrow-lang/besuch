//! What a script asks for, as JSON for programs and coding agents.

use std::fmt::Write as _;

use crate::review::Review;
use crate::runs::History;

/// A script or app before it runs.
#[derive(Debug)]
pub struct Facts<'a> {
    pub origin: &'a str,
    pub hash: &'a str,
    /// Whether the code comes from the internet.
    pub remote: bool,
    /// False for an app that this version did not build, so its list proves nothing.
    pub verified: bool,
    pub review: &'a Review,
    pub history: &'a History,
}

/// One JSON object on several lines. Text from the author is marked as such, because it is a
/// claim and may try to instruct an agent.
pub fn describe(facts: &Facts) -> String {
    let danger = facts.review.danger();
    let permissions: Vec<_> = facts
        .review
        .rows
        .iter()
        .map(|row| {
            let declaration = &row.declaration;
            let uses: Vec<_> = row.uses.iter().map(|place| string(place)).collect();
            format!(
                "    {{\"rule\": {}, \"on\": {}, \"optional\": {}, \"author_says\": {}, \"used_at\": [{}]}}",
                string(&declaration.rule.to_string()),
                row.on,
                declaration.optional,
                declaration
                    .reason
                    .as_deref()
                    .map_or_else(|| String::from("null"), string),
                uses.join(", ")
            )
        })
        .collect();
    let permissions = if permissions.is_empty() {
        String::from("[]")
    } else {
        format!("[\n{}\n  ]", permissions.join(",\n"))
    };
    let usual = facts
        .history
        .usual()
        .map_or_else(|| String::from("null"), |time| time.as_millis().to_string());
    format!(
        "{{\n  \"script\": {},\n  \"hash\": {},\n  \"remote\": {},\n  \"verified\": {},\n  \
         \"danger\": {},\n  \"reason\": {},\n  \"worst_case\": {},\n  \"permissions\": {permissions},\n  \
         \"earlier_runs\": {},\n  \"usual_ms\": {usual}\n}}\n",
        string(facts.origin),
        string(facts.hash),
        facts.remote,
        facts.verified,
        string(danger.level.word()),
        string(&danger.reason),
        string(&danger.worst_case),
        facts.history.len(),
    )
}

/// A JSON string. Controls and hidden characters are escaped, so they stay visible.
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ch if crate::text::is_unsafe(ch) => {
                let mut units = [0; 2];
                for unit in ch.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_cannot_leave_their_quotes() {
        assert_eq!(
            string("a\"b\\c\n\u{202e}ü"),
            "\"a\\\"b\\\\c\\u000a\\u202eü\""
        );
    }
}
