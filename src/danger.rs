//! Rates how much damage a script could do with the access it gets.
//!
//! The rating looks only at access, never at what the author says, and it does not guess
//! whether the script means harm.

use std::path::{Path, PathBuf};

use crate::host::{real_paths, resolve};
use crate::permissions::{ANY, Kind, Permissions, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Harmless,
    Low,
    Medium,
    High,
    Critical,
}

pub const LEVELS: [Level; 5] = [
    Level::Harmless,
    Level::Low,
    Level::Medium,
    Level::High,
    Level::Critical,
];

impl Level {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Harmless => "harmless",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        LEVELS.into_iter().find(|level| level.word() == word)
    }
}

/// A rating with its explanation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Danger {
    pub level: Level,
    /// The access that decided the level.
    pub reason: String,
    pub worst_case: String,
}

/// What the rating needs to know about the computer.
#[derive(Debug, Clone, Default)]
pub struct Place {
    pub home: Option<PathBuf>,
    /// The script's arguments, which `args` rules refer to.
    pub args: Vec<String>,
}

impl Place {
    pub fn here(args: &[String]) -> Self {
        Self {
            home: std::env::home_dir().and_then(|home| resolve(&home)),
            args: args.to_vec(),
        }
    }
}

/// Rate `allowed`. The worst single permission decides.
///
/// Reading rates low or medium because a script has no network: what it reads can only reach
/// the screen, the files it may write, or a program it may start. Starting programs already
/// rates high on its own.
pub fn rate(allowed: &Permissions, place: &Place) -> Danger {
    let mut worst = Danger {
        level: Level::Harmless,
        reason: String::from("It can only print text."),
        worst_case: String::from("Misleading text on your screen."),
    };
    for rule in allowed.rules() {
        let danger = rate_rule(rule, place);
        if danger.level > worst.level {
            worst = danger;
        }
    }
    if worst.level == Level::Harmless && !allowed.rules().is_empty() {
        worst.reason = String::from("It can only print text and see the time or your input.");
    }
    worst
}

/// What stays out of reach, as the end of "It can’t". `None` if Besuch cannot promise that: a
/// started program can do anything, and so can someone who changes your shell settings.
pub fn out_of_reach(allowed: &Permissions, place: &Place) -> Option<String> {
    let rules = allowed.rules();
    if rate(allowed, place).level > Level::Medium {
        return None;
    }
    // Whether rules of one kind reach nothing, a few files or a lot.
    let reach = |kind: Kind| {
        let same = rules.iter().filter(|rule| rule.kind == kind);
        same.map(|rule| widest(&rule.scope, place)).max()
    };
    let write = match reach(Kind::Write) {
        None if reach(Kind::Read).is_none() => Some("change"),
        None => Some("change files"),
        Some(Area::Small) => Some("change other files"),
        Some(_) => None,
    };
    let read = match reach(Kind::Read) {
        None => Some("read files"),
        Some(Area::Small) if write == Some("change files") => Some("read others"),
        Some(Area::Small) => Some("read other files"),
        Some(_) => None,
    };
    let mut parts = vec!["go online", "run programs"];
    parts.extend(write);
    parts.extend(read);
    let last = parts.pop()?;
    Some(format!("{} or {last}", parts.join(", ")))
}

fn rate_rule(rule: &Rule, place: &Place) -> Danger {
    let scope = rule.scope.as_str();
    let (level, reason, worst_case) = match rule.kind {
        Kind::Stdin | Kind::Clock | Kind::Window => (
            Level::Harmless,
            String::new(),
            "Misleading text on your screen.",
        ),
        Kind::Env if scope == ANY || is_secret(scope) => (
            Level::Medium,
            if scope == ANY {
                String::from("It can read all variables, which may include keys.")
            } else {
                format!("It can read {scope}, which looks like a secret.")
            },
            "Your keys end up on screen or in a file it writes.",
        ),
        Kind::Env => (
            Level::Low,
            format!("It can read the environment variable {scope}."),
            "The value ends up on the screen.",
        ),
        Kind::Exec if scope == ANY || runs_anything(scope) => (
            Level::Critical,
            if scope == ANY {
                String::from("It can start any program.")
            } else {
                format!("It can start {scope}, which can run any command.")
            },
            "It takes over your account: files, keys and logins.",
        ),
        Kind::Exec => (
            Level::High,
            format!("It can start {scope}, which Besuch cannot limit."),
            "It could delete your files or send them to someone.",
        ),
        Kind::Read => match widest(scope, place) {
            Area::Small => (
                Level::Low,
                format!("It can read {}.", covered(scope)),
                "Their contents end up on the screen.",
            ),
            Area::Sensitive | Area::Everything => (
                Level::Medium,
                String::from("It can read private files such as your keys."),
                "Your keys end up on screen or in a file it writes.",
            ),
        },
        Kind::Write => match widest(scope, place) {
            Area::Small => (
                Level::Medium,
                format!("It can change and delete {}.", covered(scope)),
                "Lost work, or changed code that you run later.",
            ),
            Area::Sensitive | Area::Everything => (
                Level::Critical,
                String::from("It can change files that control your account."),
                "It takes over your account: files, keys and logins.",
            ),
        },
    };
    Danger {
        level,
        reason,
        worst_case: worst_case.to_owned(),
    }
}

const fn covered(scope: &str) -> &'static str {
    match scope.as_bytes() {
        b"args" => "the files you name on the command line",
        _ => "the files listed above",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Area {
    Small,
    /// Settings, keys or programs that start by themselves.
    Sensitive,
    /// Your home folder or more.
    Everything,
}

fn widest(scope: &str, place: &Place) -> Area {
    if scope == ANY {
        return Area::Everything;
    }
    // A path that cannot be resolved cannot be judged either, so assume the worst.
    real_paths(scope, &place.args).map_or(Area::Everything, |paths| {
        paths
            .iter()
            .map(|path| area(path, place.home.as_deref()))
            .max()
            .unwrap_or(Area::Small)
    })
}

fn area(path: &Path, home: Option<&Path>) -> Area {
    // The last five are macOS, where `/etc` and `/var` are links into `/private`.
    const SYSTEM: [&str; 17] = [
        "/bin",
        "/boot",
        "/dev",
        "/etc",
        "/lib",
        "/opt",
        "/proc",
        "/root",
        "/sbin",
        "/sys",
        "/usr",
        "/var",
        "/Applications",
        "/Library",
        "/System",
        "/private/etc",
        "/private/var",
    ];
    // Temporary files, which any program may leave there. The last two are macOS.
    const TEMPORARY: [&str; 3] = ["/var/tmp", "/private/var/tmp", "/private/var/folders"];
    // Where macOS mounts the volume with the home folders.
    const DATA: &str = "/System/Volumes/Data";
    let path = path
        .strip_prefix(DATA)
        .map_or_else(|_| path.to_path_buf(), |below| Path::new("/").join(below));
    let home = home.map(|home| {
        home.strip_prefix(DATA)
            .map_or_else(|_| home.to_path_buf(), |below| Path::new("/").join(below))
    });
    let (path, home) = (path.as_path(), home.as_deref());
    if path.parent().is_none() || home.is_some_and(|home| home.starts_with(path)) {
        return Area::Everything;
    }
    let within = |folders: &[&str]| folders.iter().any(|folder| path.starts_with(folder));
    if within(&SYSTEM) && !within(&TEMPORARY) {
        return Area::Sensitive;
    }
    // Hidden entries in the home folder hold settings, keys and startup files. On macOS,
    // `Library` does too.
    let settings = home
        .and_then(|home| path.strip_prefix(home).ok())
        .and_then(|below| below.components().next())
        .is_some_and(|first| {
            let name = first.as_os_str();
            name.to_string_lossy().starts_with('.')
                || (cfg!(target_os = "macos") && name.eq_ignore_ascii_case("Library"))
        });
    // Git runs the programs in `.git/hooks`.
    let git = path
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"));
    if settings || git || home.is_some_and(|home| path.starts_with(home.join("bin"))) {
        return Area::Sensitive;
    }
    Area::Small
}

fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    [
        "TOKEN",
        "KEY",
        "SECRET",
        "PASS",
        "CREDENTIAL",
        "AUTH",
        "COOKIE",
        "SESSION",
    ]
    .iter()
    .any(|part| name.contains(part))
}

/// Shells, interpreters and tools whose normal job is to run or fetch other code.
fn runs_anything(program: &str) -> bool {
    const NAMES: [&str; 34] = [
        "ash",
        "bash",
        "besuch",
        "bun",
        "busybox",
        "cargo",
        "cmd",
        "csh",
        "dash",
        "deno",
        "doas",
        "docker",
        "env",
        "fish",
        "go",
        "ksh",
        "lua",
        "make",
        "nix",
        "node",
        "npm",
        "npx",
        "nu",
        "perl",
        "php",
        "pip",
        "podman",
        "powershell",
        "pwsh",
        "python",
        "ruby",
        "sh",
        "ssh",
        "sudo",
    ];
    let name = program.rsplit('/').next().unwrap_or(program);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    // `python3.14` and `node22` are the same programs.
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    NAMES.contains(&name)
        || matches!(
            name,
            "zsh" | "tcsh" | "xargs" | "uv" | "uvx" | "pnpm" | "yarn"
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_kept_promises_are_shown() {
        for (rules, expected) in [
            (
                "clock",
                Some("go online, run programs, change or read files"),
            ),
            (
                "read args",
                Some("go online, run programs, change files or read others"),
            ),
            (
                "read args\nread *",
                Some("go online, run programs or change files"),
            ),
            (
                "write args",
                Some("go online, run programs, change other files or read files"),
            ),
            (
                "read *\nenv *",
                Some("go online, run programs or change files"),
            ),
            ("exec git", None),
            ("read args\nexec git", None),
            ("write *", None),
        ] {
            let place = Place {
                args: vec![String::from("/work/a.txt")],
                ..Place::default()
            };
            let found = out_of_reach(&Permissions::from_lines(rules).unwrap(), &place);
            assert_eq!(found.as_deref(), expected, "{rules}");
        }
    }

    use super::*;

    fn level(rules: &str, args: &[&str]) -> Level {
        let place = Place {
            // As in `Place::here`. On macOS, `/home` is a link.
            home: resolve(Path::new("/home/ada")),
            args: args.iter().map(|arg| String::from(*arg)).collect(),
        };
        rate(&Permissions::from_lines(rules).unwrap(), &place).level
    }

    #[test]
    fn rates_by_the_worst_access() {
        for (rules, expected) in [
            ("", Level::Harmless),
            ("clock\nstdin", Level::Harmless),
            ("read /home/ada/code", Level::Low),
            ("env EDITOR", Level::Low),
            ("env GITHUB_TOKEN", Level::Medium),
            ("read /home/ada/.ssh", Level::Medium),
            ("read *", Level::Medium),
            (
                "read /home/ada/code\nwrite /home/ada/code/out",
                Level::Medium,
            ),
            ("exec git", Level::High),
            ("exec python3.14", Level::Critical),
            ("exec /bin/zsh", Level::Critical),
            ("write /home/ada/.config/app", Level::Critical),
            ("write /home/ada/code/.git", Level::Critical),
            ("write /home", Level::Critical),
            ("write /", Level::Critical),
            ("clock\nread *\nexec *", Level::Critical),
        ] {
            assert_eq!(level(rules, &[]), expected, "{rules}");
        }
    }

    #[test]
    fn named_files_count_with_their_real_location() {
        assert_eq!(
            level("write args", &["/home/ada/code/a.txt"]),
            Level::Medium
        );
        assert_eq!(level("write args", &["/home/ada/.bashrc"]), Level::Critical);
        assert_eq!(level("read args", &["/home/ada"]), Level::Medium);
    }

    #[test]
    fn temporary_files_are_not_system_files() {
        let area = |path: &str| area(Path::new(path), None);
        assert_eq!(area("/tmp/out"), Area::Small);
        assert_eq!(area("/var/tmp/out"), Area::Small);
        assert_eq!(area("/private/var/tmp/out"), Area::Small);
        assert_eq!(area("/var/tmpfiles"), Area::Sensitive);
        assert_eq!(area("/var/lib/app"), Area::Sensitive);
    }

    #[test]
    fn knows_the_folders_of_macos() {
        let home = Path::new("/Users/ada");
        let area = |path: &str| area(Path::new(path), Some(home));
        assert_eq!(area("/Users/ada/code"), Area::Small);
        assert_eq!(area("/System/Volumes/Data/Users/ada/code"), Area::Small);
        assert_eq!(area("/private/var/folders/x/T/out"), Area::Small);
        assert_eq!(area("/private/tmp/out"), Area::Small);
        for path in [
            "/private/etc/hosts",
            "/private/var/db",
            "/Applications/Mail.app",
            "/System/Volumes/Data/Users/ada/.zshrc",
            "/Users/ada/code/.GIT/hooks",
        ] {
            assert_eq!(area(path), Area::Sensitive, "{path}");
        }
        assert_eq!(area("/Users"), Area::Everything);
        assert_eq!(
            area("/Users/ada/Library/LaunchAgents/x.plist") == Area::Sensitive,
            cfg!(target_os = "macos")
        );
    }
}
