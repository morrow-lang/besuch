//! What a script may do, written as `// allow: <kind> [scope]` lines at the top of the file.

use std::fmt;

/// Something outside the script that needs permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Read,
    Write,
    Env,
    Exec,
    Stdin,
    Clock,
}

pub const KINDS: [Kind; 6] = [
    Kind::Read,
    Kind::Write,
    Kind::Env,
    Kind::Exec,
    Kind::Stdin,
    Kind::Clock,
];

impl Kind {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Env => "env",
            Self::Exec => "exec",
            Self::Stdin => "stdin",
            Self::Clock => "clock",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Read => "read files",
            Self::Write => "change files",
            Self::Env => "read environment variables",
            Self::Exec => "run other programs",
            Self::Stdin => "read what you pipe or type in",
            Self::Clock => "see the current time",
        }
    }

    const fn takes_scope(self) -> bool {
        !matches!(self, Self::Stdin | Self::Clock)
    }
}

/// One permission: a kind and, for most kinds, where it applies.
///
/// A scope is `*` for everything, `args` for files named on the command line, or a path,
/// variable or program name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rule {
    pub kind: Kind,
    pub scope: String,
}

pub const ANY: &str = "*";
pub const ARGS: &str = "args";

impl Rule {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let (word, scope) = text
            .split_once(char::is_whitespace)
            .map_or((text, ""), |(word, scope)| (word, scope.trim()));
        let shown = crate::text::plain(text);
        let Some(kind) = KINDS.into_iter().find(|kind| kind.word() == word) else {
            return Err(format!(
                "unknown permission `{shown}`: use read, write, env, exec, stdin or clock"
            ));
        };
        if kind.takes_scope() == scope.is_empty() {
            return Err(if scope.is_empty() {
                format!("`{word}` needs a scope, such as `{word} {}`", example(kind))
            } else {
                format!("`{word}` takes no scope, but `{shown}` has one")
            });
        }
        let readable = |c: char| c.is_ascii_graphic() || c == ' ' || c.is_alphanumeric();
        if !scope.chars().all(readable) {
            return Err(format!(
                "`{shown}` contains characters that are hard to read"
            ));
        }
        // Names must be unambiguous, so no look-alike letters.
        if matches!(kind, Kind::Env | Kind::Exec) && !scope.chars().all(|c| c.is_ascii_graphic()) {
            return Err(format!("`{shown}` must name one {}", example_noun(kind)));
        }
        Ok(Self {
            kind,
            scope: scope.to_owned(),
        })
    }

    /// The scope in words, for a prompt.
    pub fn describe(&self) -> String {
        match (self.kind, self.scope.as_str()) {
            (Kind::Read | Kind::Write, ANY) => String::from("ANY file on this computer"),
            (Kind::Env, ANY) => String::from("ALL of them, including any passwords or keys"),
            (Kind::Exec, ANY) => String::from("ANY program"),
            (Kind::Read | Kind::Write, ARGS) => String::from("files and folders you name"),
            (Kind::Read | Kind::Write, "." | "./") => String::from("the current folder"),
            (_, scope) => scope.to_owned(),
        }
    }
}

const fn example(kind: Kind) -> &'static str {
    match kind {
        Kind::Read | Kind::Write => "./",
        Kind::Env => "HOME",
        _ => "git",
    }
}

const fn example_noun(kind: Kind) -> &'static str {
    match kind {
        Kind::Env => "variable",
        _ => "program",
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.word())?;
        if !self.scope.is_empty() {
            write!(f, " {}", self.scope)?;
        }
        Ok(())
    }
}

/// A sorted set of rules without duplicates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions(Vec<Rule>);

impl Permissions {
    pub fn new(rules: impl IntoIterator<Item = Rule>) -> Self {
        let mut rules: Vec<Rule> = rules.into_iter().collect();
        rules.sort();
        rules.dedup();
        Self(rules)
    }

    /// Read the `// allow:` lines above the first line of code.
    pub fn from_source(source: &str) -> Result<Self, String> {
        let mut rules = Vec::new();
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            let shebang = index == 0 && line.starts_with("#!");
            if !(line.is_empty() || shebang || line.starts_with("//")) {
                break;
            }
            let comment = line.trim_start_matches('/').trim_start();
            if let Some(rule) = comment.strip_prefix("allow:") {
                rules.push(
                    Rule::parse(rule)
                        .map_err(|err| format!("line {}: {err}", index.saturating_add(1)))?,
                );
            }
        }
        Ok(Self::new(rules))
    }

    /// Read rules written one per line by [`Self::to_lines`].
    pub fn from_lines(text: &str) -> Result<Self, String> {
        text.lines()
            .map(Rule::parse)
            .collect::<Result<Vec<_>, _>>()
            .map(Self::new)
    }

    pub fn to_lines(&self) -> String {
        self.0
            .iter()
            .fold(String::new(), |text, rule| text + &rule.to_string() + "\n")
    }

    pub fn rules(&self) -> &[Rule] {
        &self.0
    }

    pub fn scopes(&self, kind: Kind) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(move |rule| rule.kind == kind)
            .map(|rule| rule.scope.as_str())
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.scopes(kind).next().is_some()
    }

    pub fn contains(&self, rule: &Rule) -> bool {
        self.0.contains(rule)
    }

    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self::new(self.0.iter().chain(&other.0).cloned())
    }

    #[must_use]
    pub fn only(&self, keep: impl Fn(Kind) -> bool) -> Self {
        Self::new(self.0.iter().filter(|rule| keep(rule.kind)).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_header_and_stops_at_code() {
        let source = "#!/usr/bin/env x\n// allow: read ./my docs\n/// About.\n\n// allow: exec git\n\
                      import sys\n// allow: write *\n";
        let found = Permissions::from_source(source).unwrap();
        assert_eq!(found.to_lines(), "read ./my docs\nexec git\n");
        assert_eq!(Permissions::from_lines(&found.to_lines()).unwrap(), found);
    }

    #[test]
    fn rejects_unclear_rules() {
        for bad in [
            "",
            "network x",
            "read",
            "clock now",
            "exec git push",
            "read ./\u{202e}x",
            "exec g\u{456}t",
        ] {
            assert!(Rule::parse(bad).is_err(), "{bad}");
        }
    }
}
