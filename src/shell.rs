//! Finds `besuch run` in a shell command, to ask about it before the shell runs it.
//!
//! This reads only plain commands. Anything the shell would expand or nest gives no answer,
//! and then nobody is asked and `besuch run` applies the limit alone. A wrong reading does no
//! harm either: the answer counts only for the script and code that were shown.

use std::path::PathBuf;

/// One `besuch run` in a command.
#[derive(Debug, PartialEq, Eq)]
pub struct Call {
    /// What follows `besuch run`.
    pub args: Vec<String>,
    /// Where the command changes to before, relative to where it starts.
    pub folder: PathBuf,
    /// The byte position right after `run`.
    pub end: usize,
}

#[derive(Debug, Default)]
struct Word {
    text: String,
    end: usize,
    /// The shell would put something else here, such as a variable's value.
    expands: bool,
}

/// The only `besuch run` in `command`, if there is exactly one and it is plain.
pub fn find(command: &str) -> Option<Call> {
    let mut found = None;
    let mut folder = PathBuf::new();
    for words in split(command)? {
        let mut words = words.into_iter();
        let (Some(program), Some(second)) = (words.next(), words.next()) else {
            continue;
        };
        if program.expands {
            continue;
        }
        if program.text == "cd" && found.is_none() {
            if second.expands || second.text.starts_with('-') {
                return None;
            }
            folder.push(&second.text);
        }
        if program.text == crate::NAME && second.text == "run" {
            let args: Option<Vec<String>> = words
                .map(|word| (!word.expands).then_some(word.text))
                .collect();
            let call = Call {
                args: args?,
                folder: folder.clone(),
                end: second.end,
            };
            if found.replace(call).is_some() {
                return None;
            }
        }
    }
    found
}

/// Split into commands and words. `None` for anything nested, such as `$(...)` or a loop's
/// parentheses.
fn split(command: &str) -> Option<Vec<Vec<Word>>> {
    let mut commands = vec![Vec::new()];
    let mut word: Option<Word> = None;
    let mut skip_next = false;
    let mut chars = command.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        match ch {
            '`' | '(' | ')' => return None,
            ' ' | '\t' | '\n' | ';' | '|' | '&' | '<' | '>' => {
                if let Some(mut done) = word.take() {
                    done.end = at;
                    // The number in `2>` belongs to the redirection.
                    let number = matches!(ch, '<' | '>')
                        && done.text.chars().all(|digit| digit.is_ascii_digit());
                    if !std::mem::take(&mut skip_next) && !number {
                        commands.last_mut()?.push(done);
                    }
                }
                match ch {
                    ' ' | '\t' => {}
                    '<' | '>' => {
                        while let Some((_, next)) =
                            chars.next_if(|(_, next)| matches!(next, '<' | '>' | '&' | '|'))
                        {
                            // The lines after `<<` are not commands.
                            if next == '<' {
                                return None;
                            }
                        }
                        skip_next = true;
                    }
                    _ => {
                        skip_next = false;
                        commands.push(Vec::new());
                    }
                }
            }
            '#' if word.is_none() => while chars.next_if(|(_, next)| *next != '\n').is_some() {},
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()?.1 {
                        '\'' => break,
                        ch => word.text.push(ch),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()?.1 {
                        '"' => break,
                        '`' => return None,
                        '$' => {
                            if chars.peek().is_some_and(|(_, next)| *next == '(') {
                                return None;
                            }
                            word.expands = true;
                        }
                        '\\' => match chars.next()?.1 {
                            '\n' => {}
                            ch @ ('"' | '\\' | '$' | '`') => word.text.push(ch),
                            ch => word.text.extend(['\\', ch]),
                        },
                        ch => word.text.push(ch),
                    }
                }
            }
            '\\' => match chars.next()?.1 {
                '\n' => {}
                ch => word.get_or_insert_default().text.push(ch),
            },
            ch => {
                let word = word.get_or_insert_default();
                word.expands |= matches!(ch, '$' | '*' | '?' | '[' | '{' | '~');
                word.text.push(ch);
            }
        }
    }
    if let Some(mut done) = word
        && !skip_next
    {
        done.end = command.len();
        commands.last_mut()?.push(done);
    }
    Some(commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(command: &str) -> Option<String> {
        find(command).map(|call| {
            assert!(command.get(..call.end).unwrap().ends_with("run"));
            format!("{}|{}", call.folder.display(), call.args.join("|"))
        })
    }

    #[test]
    fn reads_the_commands_agents_write() {
        for (command, expected) in [
            ("besuch run r.mr a.md", "|r.mr|a.md"),
            (
                "besuch  run r.mr 'a b.md' \"c \\\"d\"",
                "|r.mr|a b.md|c \"d",
            ),
            ("cd /tmp/x && besuch run r.mr", "/tmp/x|r.mr"),
            ("cd a; cd b; besuch run r.mr", "a/b|r.mr"),
            ("besuch run r.mr a.md 2>&1 | head -5", "|r.mr|a.md"),
            ("besuch run r.mr > out.txt a.md", "|r.mr|a.md"),
            (
                "besuch run --allow 'exec git' r.mr",
                "|--allow|exec git|r.mr",
            ),
            ("# Count\nbesuch run \\\n  r.mr", "|r.mr"),
            ("ls *.md; besuch run r.mr", "|r.mr"),
            ("besuch run r.mr a#b", "|r.mr|a#b"),
        ] {
            assert_eq!(read(command).as_deref(), Some(expected), "{command}");
        }
    }

    #[test]
    fn gives_no_answer_when_the_shell_decides() {
        for command in [
            "besuch show r.mr",
            "echo besuch run r.mr",
            "echo 'besuch run r.mr'",
            "besuch run r.mr $FILE",
            "besuch run r.mr \"$FILE\"",
            "besuch run r.mr *.md",
            "besuch run ~/r.mr",
            "besuch run $(cat name)",
            "besuch run \"`cat name`\"",
            "(besuch run r.mr)",
            "cat <<END\nbesuch run r.mr\nEND",
            "cd $HOME && besuch run r.mr",
            "besuch run a.mr && besuch run b.mr",
            "besuch run 'r.mr",
            "besuch",
        ] {
            assert_eq!(read(command), None, "{command}");
        }
    }
}
