//! The command line: `run`, `show` and `build`.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use morrow_tool::approvals::{Approval, Approvals};
use morrow_tool::fetch::{Location, Script};
use morrow_tool::host::execute;
use morrow_tool::payload::Payload;
use morrow_tool::permissions::{ANY, KINDS, Kind, Permissions, Rule};
use morrow_tool::plan::{Plan, plan};
use morrow_tool::{NAME, text::plain};

const USAGE: &str = "\
Run Morrow scripts with permissions you can read first.

Usage:
  morrow-tool run [options] <script> [args...]
  morrow-tool show [--allow <rule>] <script or built app>
  morrow-tool build [--allow <rule>] [-o <file>] <script>

<script> is a file, a folder with a main.mr, or a GitHub address such as
github.com/owner/repo, github.com/owner/repo/tool.mr@v1.0 or a pasted link.

Options:
  --allow <rule>   Grant a permission the script does not declare. Repeatable.
                   Rules: read <path>, write <path>, env <VARIABLE>, exec <program>,
                   stdin, clock. Use `args` as the path for files you name, `*` for all.
  -y, --yes        Allow this version of a remote script without asking
  -o <file>        Where to write the app (default: the script's name)
  -h, --help       Print help
  -V, --version    Print version
";

/// The static runner that `mise run dist` builds first. Empty in development builds.
const RUNNER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/runner"));

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    match dispatch(args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            // Compiler messages already start with `error[...]`.
            let label = if message.starts_with("error") {
                ""
            } else {
                "error: "
            };
            eprintln!("{label}{message}");
            ExitCode::from(2)
        }
    }
}

struct Options {
    source: String,
    allow: Permissions,
    yes: bool,
    output: Option<PathBuf>,
    rest: Vec<String>,
}

fn dispatch(mut args: impl Iterator<Item = String>) -> Result<u8, String> {
    let command = args.next().unwrap_or_default();
    match command.as_str() {
        "run" => run(options(args, "run")?),
        "show" => show(&options(args, "show")?),
        "build" => build(&options(args, "build")?),
        "" | "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(0)
        }
        "-V" | "--version" => {
            println!("{NAME} {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        other => Err(format!("unknown command `{}`; try --help", plain(other))),
    }
}

fn options(mut args: impl Iterator<Item = String>, command: &str) -> Result<Options, String> {
    let mut rules = Vec::new();
    let mut yes = false;
    let mut output = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--allow" => {
                let rule = args.next().ok_or("`--allow` needs a rule")?;
                rules.push(Rule::parse(&rule)?);
            }
            "-y" | "--yes" if command == "run" => yes = true,
            "-o" if command == "build" => {
                output = Some(PathBuf::from(args.next().ok_or("`-o` needs a file")?));
            }
            flag if flag.starts_with('-') => {
                return Err(format!("`{}` is not an option of `{command}`", plain(flag)));
            }
            _ => {
                let rest: Vec<String> = args.collect();
                if command != "run" && !rest.is_empty() {
                    return Err(format!(
                        "`{command}` takes one script; put options before it"
                    ));
                }
                return Ok(Options {
                    source: arg,
                    allow: Permissions::new(rules),
                    yes,
                    output,
                    rest,
                });
            }
        }
    }
    Err(format!("`{command}` needs a script; try --help"))
}

/// Load a script and work out what it can do. Nothing from the script runs here.
fn prepare(options: &Options) -> Result<(Script, Plan), String> {
    let script = Script::open(Location::parse(&options.source)?)?;
    let plan = plan(
        &script.entry,
        &script.origin,
        &options.allow,
        |name, max| script.module(name, max),
    )?;
    Ok((script, plan))
}

/// Refuse a remote script that starts programs, unless the person named them.
///
/// A started program is not limited by the script's permissions.
fn check_remote_exec(script: &Script, plan: &Plan, allow: &Permissions) -> Result<(), String> {
    let unnamed: Vec<&Rule> = plan
        .permissions
        .rules()
        .iter()
        .filter(|rule| rule.kind == Kind::Exec && !allow.contains(rule))
        .collect();
    if !script.remote || unnamed.is_empty() {
        return Ok(());
    }
    let flags = unnamed.iter().fold(String::new(), |mut text, rule| {
        let _ = write!(text, " --allow '{rule}'");
        text
    });
    Err(format!(
        "this script wants to run other programs, and those are not limited by its permissions.\n\
         If you trust it, add:{flags}"
    ))
}

fn run(options: Options) -> Result<u8, String> {
    let (script, plan) = prepare(&options)?;
    if script.remote {
        check_remote_exec(&script, &plan, &options.allow).map_err(|err| {
            format!(
                "{}\n{err}",
                summary(&script.origin, &plan.permissions, None)
            )
        })?;
        if !approved(&script, &plan, options.yes)? {
            eprintln!("Not run.");
            return Ok(1);
        }
    }
    Ok(execute(&plan.program, &plan.permissions, options.rest))
}

/// Whether the person allows this exact version, asking when they have not before.
fn approved(script: &Script, plan: &Plan, yes: bool) -> Result<bool, String> {
    let approvals = Approvals::open()?;
    let wanted = Approval {
        hash: plan.hash.clone(),
        permissions: plan.permissions.clone(),
    };
    let before = approvals.get(&script.id);
    if before.as_ref() == Some(&wanted) {
        return Ok(true);
    }
    eprintln!(
        "{}",
        summary(&script.origin, &plan.permissions, before.as_ref())
    );
    if !yes {
        if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
            return Err(String::from(
                "this version was not allowed yet, and there is no terminal to ask on.\n\
                 Run it once in a terminal, or add --yes",
            ));
        }
        eprint!("\nRun it? [y/N] ");
        let _ = io::stderr().flush();
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|err| format!("cannot read your answer: {err}"))?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            return Ok(false);
        }
    }
    if let Err(err) = approvals.save(&script.id, &wanted) {
        eprintln!("warning: cannot remember your answer: {err}");
    }
    Ok(true)
}

/// What a script can and cannot do, in words. `before` marks what an update added.
fn summary(origin: &str, permissions: &Permissions, before: Option<&Approval>) -> String {
    let mut text = String::new();
    let _ = match before {
        None => writeln!(text, "{} can:", plain(origin)),
        Some(before) if before.permissions == *permissions => writeln!(
            text,
            "{} has new code since you last allowed it. It can still only:",
            plain(origin)
        ),
        Some(_) => writeln!(
            text,
            "{} wants different permissions than you last allowed. It can:",
            plain(origin)
        ),
    };
    text.push_str("  print text\n");
    for rule in permissions.rules() {
        let scope = if rule.scope.is_empty() {
            String::new()
        } else {
            format!(": {}", rule.describe())
        };
        let new = before.is_some_and(|before| !before.permissions.contains(rule));
        let mark = if new { "  <- NEW" } else { "" };
        let _ = writeln!(text, "  {}{scope}{mark}", rule.kind.title());
    }
    let mut cannot = vec!["use the network"];
    cannot.extend(
        KINDS
            .into_iter()
            .filter(|kind| *kind != Kind::Clock && !permissions.has(*kind))
            .map(Kind::title),
    );
    if permissions.has(Kind::Exec) {
        text.push_str("The programs it runs can do anything you can do.\n");
        return text.trim_end().to_owned();
    }
    let _ = write!(text, "It cannot {}.", cannot.join(", "));
    let everything = |kind| permissions.scopes(kind).any(|scope| scope == ANY);
    if everything(Kind::Write) {
        text.push_str("\nWARNING: changing any file is enough to take over your account.");
    }
    text
}

fn show(options: &Options) -> Result<u8, String> {
    let path = Path::new(&options.source);
    if path.is_file()
        && let Some((payload, runner_len)) = read_payload(path)?
    {
        println!("{}", summary(&payload.origin, &payload.permissions, None));
        let genuine = runner().is_ok_and(|runner| {
            fs::read(path).is_ok_and(|bytes| bytes.starts_with(&runner))
                && u64::try_from(runner.len()) == Ok(runner_len)
        });
        if !genuine {
            println!(
                "WARNING: this app was not built by this version of {NAME}, so the list above\n\
                 is only what the file claims."
            );
        }
        return Ok(0);
    }
    let (script, plan) = prepare(options)?;
    println!("{}", summary(&script.origin, &plan.permissions, None));
    println!("Source hash: {}", plan.hash);
    Ok(0)
}

fn read_payload(path: &Path) -> Result<Option<(Payload, u64)>, String> {
    fs::File::open(path)
        .and_then(|mut file| Payload::read(&mut file))
        .map_err(|err| format!("`{}`: {err}", plain(&path.display().to_string())))
}

/// The runner built into this command, or the one beside it in a development build.
fn runner() -> Result<Vec<u8>, String> {
    if !RUNNER.is_empty() {
        return Ok(RUNNER.to_vec());
    }
    let path = std::env::current_exe()
        .map_err(|err| err.to_string())?
        .with_file_name(format!("{NAME}-runner"));
    fs::read(&path).map_err(|err| format!("cannot read `{}`: {err}", path.display()))
}

fn build(options: &Options) -> Result<u8, String> {
    if !cfg!(target_os = "linux") {
        return Err(String::from("`build` works only on Linux so far"));
    }
    let (script, plan) = prepare(options)?;
    check_remote_exec(&script, &plan, &options.allow)?;
    let output = options
        .output
        .clone()
        .map_or_else(|| default_output(&script.id), Ok)?;
    // Replace an earlier build, but no other file.
    if fs::symlink_metadata(&output).is_ok()
        && !(output.is_file() && read_payload(&output)?.is_some())
    {
        return Err(format!(
            "`{}` already exists and is not an app built by {NAME}",
            output.display()
        ));
    }
    let payload = Payload {
        bytecode: morrow::encode(&plan.program),
        origin: script.origin,
        hash: plan.hash,
        permissions: plan.permissions,
    };
    let mut bytes = runner()?;
    bytes.extend(payload.encode());
    write_app(&output, &bytes).map_err(|err| format!("`{}`: {err}", output.display()))?;
    println!("{}", summary(&payload.origin, &payload.permissions, None));
    println!(
        "Built {} ({} KB).",
        output.display(),
        bytes.len().div_ceil(1000)
    );
    Ok(0)
}

fn default_output(id: &str) -> Result<PathBuf, String> {
    let path = Path::new(id);
    let stem = path.file_stem().unwrap_or_default();
    let name = if stem == "main" {
        path.parent().and_then(Path::file_name)
    } else {
        Some(stem)
    };
    name.map(PathBuf::from)
        .ok_or_else(|| String::from("name the app with -o"))
}

/// Write beside `output` and rename, so a running app or a failed build leaves no damage.
fn write_app(output: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = output.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = output.with_file_name(name);
    let done = fs::write(&temporary, bytes)
        .and_then(|()| make_executable(&temporary))
        .and_then(|()| fs::rename(&temporary, output));
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    done
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> io::Result<()> {
    Ok(())
}
