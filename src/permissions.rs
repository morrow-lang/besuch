//! What a script may do, written as comment lines at the top of the file:
//!
//! ```text
//! // allow: read args because it counts lines in these files
//! // optional: exec git because it shows who changed each file
//! ```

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
    Window,
}

pub const KINDS: [Kind; 7] = [
    Kind::Read,
    Kind::Write,
    Kind::Env,
    Kind::Exec,
    Kind::Stdin,
    Kind::Clock,
    Kind::Window,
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
            Self::Window => "window",
        }
    }

    pub const fn action(self) -> &'static str {
        match self {
            Self::Read => "Read files",
            Self::Write => "Change files",
            Self::Env => "Read variable",
            Self::Exec => "Run program",
            Self::Stdin => "Read your input",
            Self::Clock => "See current time",
            Self::Window => "Open a window",
        }
    }

    /// A rule to show as an example in a fix.
    pub const fn example_rule(self) -> &'static str {
        match self {
            Self::Read => "read args",
            Self::Write => "write ./out",
            Self::Env => "env LANG",
            Self::Exec => "exec git",
            Self::Stdin => "stdin",
            Self::Clock => "clock",
            Self::Window => "window",
        }
    }

    const fn takes_scope(self) -> bool {
        !matches!(self, Self::Stdin | Self::Clock | Self::Window)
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
                "unknown permission `{shown}`: use read, write, env, exec, stdin, clock or window"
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

    /// The scope in words. Names and paths are quoted, so they cannot pose as the words here.
    pub fn describe(&self) -> String {
        match (self.kind, self.scope.as_str()) {
            (Kind::Read | Kind::Write, ANY) => String::from("any file"),
            (Kind::Env, ANY) => String::from("all variables including secrets"),
            (Kind::Exec, ANY) => String::from("any program"),
            (Kind::Read | Kind::Write, ARGS) => String::from("files named on the command line"),
            (Kind::Read | Kind::Write, "." | "./") => String::from("the current folder"),
            (_, "") => String::new(),
            (_, scope) => crate::text::quoted(scope),
        }
    }

    pub fn is_wildcard(&self) -> bool {
        self.scope == ANY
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
}

/// One line in which the author asks for access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub rule: Rule,
    /// The author says the script also works without it.
    pub optional: bool,
    /// The author's own words. Untrusted: always show them as a quote.
    pub reason: Option<String>,
}

const MAX_REASON: usize = 120;

impl Declaration {
    fn parse(text: &str, optional: bool) -> Result<Self, String> {
        let (rule, reason) = text
            .split_once(" because ")
            .map_or((text, None), |(rule, reason)| (rule, Some(reason.trim())));
        if reason.is_some_and(|reason| reason.chars().count() > MAX_REASON) {
            return Err(format!("the reason is longer than {MAX_REASON} characters"));
        }
        Ok(Self {
            rule: Rule::parse(rule)?,
            optional,
            reason: reason
                .filter(|reason| !reason.is_empty())
                .map(crate::text::field),
        })
    }

    /// Read the `// allow:` and `// optional:` lines above the first line of code.
    pub fn from_source(source: &str) -> Result<Vec<Self>, String> {
        let mut found: Vec<Self> = Vec::new();
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            let shebang = index == 0 && line.starts_with("#!");
            if !(line.is_empty() || shebang || line.starts_with("//")) {
                break;
            }
            let comment = line.trim_start_matches('/').trim_start();
            let (text, optional) = match (
                comment.strip_prefix("allow:"),
                comment.strip_prefix("optional:"),
            ) {
                (Some(text), _) => (text, false),
                (None, Some(text)) => (text, true),
                (None, None) => continue,
            };
            let at = |err: String| format!("line {}: {err}", index.saturating_add(1));
            let declaration = Self::parse(text, optional).map_err(at)?;
            if found.iter().any(|known| known.rule == declaration.rule) {
                return Err(at(format!("`{}` is declared twice", declaration.rule)));
            }
            found.push(declaration);
        }
        Ok(found)
    }
}

/// What a person decided about each permission a script asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    pub allowed: Permissions,
    /// Asked for but refused. Such a call returns an ordinary error to the script.
    pub blocked: Permissions,
}

impl Decision {
    pub fn to_lines(&self) -> String {
        let lines = |mark: char, rules: &Permissions| {
            rules
                .rules()
                .iter()
                .fold(String::new(), |text, rule| format!("{text}{mark} {rule}\n"))
        };
        lines('+', &self.allowed) + &lines('-', &self.blocked)
    }

    pub fn from_lines(text: &str) -> Result<Self, String> {
        let (mut allowed, mut blocked) = (Vec::new(), Vec::new());
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("+", rule)) => allowed.push(Rule::parse(rule)?),
                Some(("-", rule)) => blocked.push(Rule::parse(rule)?),
                _ => return Err(String::from("unreadable permission")),
            }
        }
        Ok(Self {
            allowed: Permissions::new(allowed),
            blocked: Permissions::new(blocked),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_header_and_stops_at_code() {
        let source = "#!/usr/bin/env x\n// allow: read ./my docs because it counts them\n\
                      /// About.\n\n// optional: exec git\nimport sys\n// allow: write *\n";
        let found = Declaration::from_source(source).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].rule.to_string(), "read ./my docs");
        assert_eq!(found[0].reason.as_deref(), Some("it counts them"));
        assert_eq!(
            (found[1].rule.to_string().as_str(), found[1].optional),
            ("exec git", true)
        );
        assert!(Declaration::from_source("// allow: clock\n// optional: clock\n").is_err());
    }

    #[test]
    fn reasons_cannot_control_the_terminal() {
        let found = Declaration::from_source("// allow: clock because \u{1b}[2Jok\n").unwrap();
        assert_eq!(found[0].reason.as_deref(), Some("\\u{1b}[2Jok"));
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

    #[test]
    fn decisions_round_trip() {
        let lines = "+ read ./my docs\n- exec git\n";
        assert_eq!(Decision::from_lines(lines).unwrap().to_lines(), lines);
        assert!(Decision::from_lines("read ./x\n").is_err());
    }
}
