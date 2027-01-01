//! The command line: `run`, `show` and `build`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use besuch::agent::Agent;
use besuch::approvals::{Approval, Approvals};
use besuch::danger::{Level, Place};
use besuch::dialog;
use besuch::fetch::{Location, Script};
use besuch::hook::Request;
use besuch::host::{FUEL, execute};
use besuch::json::{Facts, describe};
use besuch::mcp::{Outcome, Question, serve};
use besuch::output::width_of;
use besuch::payload::Payload;
use besuch::permissions::{Declaration, Kind, Permissions, Rule};
use besuch::plan::{Plan, Refusal, plan};
use besuch::prompt::{Answer, ask};
use besuch::review::{Optional, Review, Row};
use besuch::runs::{History, Runs};
use besuch::settings::{Ask, Settings};
use besuch::setup::{PROGRAMS, Program, State, on_path};
use besuch::shell;
use besuch::theme::Theme;
use besuch::tickets::Tickets;
use besuch::view::{self, Heading, Screen, joined};
use besuch::{NAME, text::plain};

const HELP: [(&str, &[(&str, &str)]); 4] = [
    (
        "Commands",
        &[
            (
                "besuch run <script> [args...]",
                "Run with the access you choose",
            ),
            (
                "besuch show <script or app> [args...]",
                "See permissions, danger and usual time without running",
            ),
            (
                "besuch build <script>",
                "Make one executable with fixed access",
            ),
            (
                "besuch setup [program...]",
                "Connect Claude Code, Codex, pi or Antigravity, so an agent can get your approval",
            ),
        ],
    ),
    (
        "Examples",
        &[
            ("besuch run github.com/owner/repo/tool.mr@v1.2", ""),
            ("besuch run --block \"exec git\" ./report.mr README.md", ""),
            ("besuch build -o ./bin/report ./report.mr", ""),
        ],
    ),
    (
        "Options",
        &[
            (
                "--allow <rule>",
                "Switch a permission on, even one the script does not ask for",
            ),
            ("--block <rule>", "Switch a permission off"),
            ("--review", "Ask again, to change earlier choices (run)"),
            (
                "--accept <level>",
                "Run without a question up to low, medium, high or critical danger (run)",
            ),
            ("-y, --yes", "Same as --accept medium (run)"),
            (
                "--ticket <id>",
                "Use the one-time approval from an agent program's question (run)",
            ),
            ("--stats", "Say how much time and memory the run took (run)"),
            ("--json", "Print the facts for a program or an agent (show)"),
            ("-o <file>", "Where to write the app (build)"),
            ("--remove", "Disconnect the programs again (setup)"),
            ("-h, --help", "Show help"),
            ("-V, --version", "Print the version"),
        ],
    ),
    (
        "Rules",
        &[
            (
                "read <path>, write <path>",
                "\"args\" as the path means the files you name",
            ),
            ("env <variable>, exec <program>", "\"*\" means all of them"),
            ("stdin, clock", ""),
        ],
    ),
];

/// The static runner that `mise run dist` builds first. Empty in development builds.
const RUNNER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/runner"));

/// Claude Code sends the whole shell command, which can contain a file.
const MAX_REQUEST: u64 = 1 << 24;

/// Why the command stopped before a script ran.
enum Failure {
    Text(String),
    Refused {
        origin: String,
        missing: BTreeMap<Kind, Vec<String>>,
    },
}

impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Failure {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    match dispatch(args) {
        Ok(code) => ExitCode::from(code),
        Err(failure) => {
            let screen = err_screen();
            match failure {
                // Compiler messages bring their own layout.
                Failure::Text(text) if text.starts_with("error[") => say(&[text]),
                Failure::Text(text) => say(&screen.error(&text)),
                Failure::Refused { origin, missing } => say(&screen.refused(&origin, &missing)),
            }
            ExitCode::from(2)
        }
    }
}

fn err_screen() -> Screen {
    let stream = io::stderr();
    Screen::new(Theme::detect(&stream).with_background(), width_of(&stream))
}

fn out_screen() -> Screen {
    let stream = io::stdout();
    Screen::new(Theme::detect(&stream).with_background(), width_of(&stream))
}

/// Write lines to standard error, where everything but results goes.
fn say(lines: &[String]) {
    let _ = io::stderr().write_all(joined(lines).as_bytes());
}

fn print(lines: &[String]) {
    let _ = io::stdout().write_all(joined(lines).as_bytes());
}

#[derive(Default)]
struct Options {
    source: String,
    allow: Vec<Rule>,
    block: Vec<Rule>,
    /// Run without a question up to this danger.
    accept: Option<Level>,
    review: bool,
    /// A person's answer from another program.
    ticket: Option<String>,
    stats: bool,
    json: bool,
    output: Option<PathBuf>,
    rest: Vec<String>,
}

fn dispatch(mut args: impl Iterator<Item = String>) -> Result<u8, Failure> {
    let command = args.next().unwrap_or_default();
    match command.as_str() {
        "run" => options(args, "run")?.map_or_else(|| Ok(help()), run),
        "show" => options(args, "show")?.map_or_else(|| Ok(help()), |options| show(&options)),
        "build" => options(args, "build")?.map_or_else(|| Ok(help()), |options| build(&options)),
        "hook" => Ok(hook(args.next().as_deref())),
        "mcp" => mcp(),
        "setup" => setup(args),
        "" | "-h" | "--help" | "help" => Ok(help()),
        "-V" | "--version" => {
            print(&[format!("{NAME} {}", env!("CARGO_PKG_VERSION"))]);
            Ok(0)
        }
        other => Err(format!(
            "There is no command `{}`.\nUse run, show or build. `{NAME} --help` explains them.",
            plain(other)
        )
        .into()),
    }
}

fn help() -> u8 {
    let text = out_screen().help(
        "Run Morrow scripts and choose what they may do.",
        &HELP,
        "A script is a file, a folder with a main.mr, or a GitHub address.",
    );
    let _ = io::stdout().write_all(text.as_bytes());
    0
}

/// Read the options of `command`. Returns `None` when the person asks for help.
fn options(
    mut args: impl Iterator<Item = String>,
    command: &str,
) -> Result<Option<Options>, Failure> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--allow" | "--block" => {
                let rule = args.next().ok_or_else(|| {
                    format!("`{arg}` needs a rule.\nFor example: {arg} \"exec git\"")
                })?;
                let rule = Rule::parse(&rule)?;
                if arg == "--allow" {
                    options.allow.push(rule);
                } else {
                    options.block.push(rule);
                }
            }
            "-y" | "--yes" if command == "run" => options.accept = Some(Level::Medium),
            "--accept" if command == "run" => {
                let level = args.next().unwrap_or_default();
                options.accept = Some(Level::parse(&level).ok_or(
                    "`--accept` needs a danger level.\nUse low, medium, high or critical.",
                )?);
            }
            "--review" if command == "run" => options.review = true,
            "--ticket" if command == "run" => {
                options.ticket = Some(args.next().ok_or("`--ticket` needs an id.")?);
            }
            "--stats" if command == "run" => options.stats = true,
            "--json" if command == "show" => options.json = true,
            "-o" if command == "build" => {
                let file = args
                    .next()
                    .ok_or("`-o` needs a file name.\nFor example: -o ./report")?;
                options.output = Some(PathBuf::from(file));
            }
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "`{command}` has no option `{}`.\n`{NAME} --help` lists them. \
                     Options for the script go after its name.",
                    plain(flag)
                )
                .into());
            }
            _ => {
                options.source = arg;
                options.rest = args.collect();
                if command == "build" && !options.rest.is_empty() {
                    return Err(
                        format!("`{command}` takes one script.\nPut options before it.").into(),
                    );
                }
                return Ok(Some(options));
            }
        }
    }
    Err(format!("`{command}` needs a script.\nFor example: {NAME} {command} ./report.mr").into())
}

/// Load a script and work out what it can do. Nothing from the script runs here.
fn prepare(options: &Options) -> Result<(Script, Plan), Failure> {
    let script = Script::open(Location::parse(&options.source)?)?;
    let plan = plan(
        &script.entry,
        &script.origin,
        &options.allow,
        |name, max| script.module(name, max),
    )
    .map_err(|refusal| match refusal {
        Refusal::Undeclared(missing) => Failure::Refused {
            origin: script.origin.clone(),
            missing,
        },
        Refusal::Other(text) => text.into(),
    })?;
    Ok((script, plan))
}

/// Switches in their starting position. Optional permissions start on only when a person runs
/// a script from this computer.
fn review(
    options: &Options,
    agent: Option<Agent>,
    script: &Script,
    plan: &Plan,
    before: Option<&Approval>,
) -> Result<Review, String> {
    let optional = if script.remote || agent.is_some() {
        Optional::Off
    } else {
        Optional::On
    };
    let place = Place::here(&options.rest);
    Review::new(
        plan,
        place,
        optional,
        before,
        &options.allow,
        &options.block,
    )
}

fn run(options: Options) -> Result<u8, Failure> {
    let agent = Agent::here()?;
    let (script, plan) = prepare(&options)?;
    let approvals = Approvals::open()?;
    let ticket = match &options.ticket {
        Some(ticket) => Tickets::open()?.take(ticket, &script.id),
        None => None,
    };
    let by_ticket = ticket.is_some();
    let before = ticket.or_else(|| approvals.get(&script.id));
    let mut review = review(&options, agent, &script, &plan, before.as_ref())?;
    let runs = Runs::open()?;
    let history = runs.get(&script.id);
    review.time = history.describe();
    // An owner may edit a script on this computer without being asked again. An agent may not:
    // it could change what the person agreed to.
    let hash = (script.remote || agent.is_some()).then_some(plan.hash.as_str());
    let decide_now = options.review || !review.is_answered_by(before.as_ref(), hash);
    if decide_now
        && let Some(code) = decide(&options, agent, &script, &plan, &approvals, &mut review)
    {
        return Ok(code);
    }
    if by_ticket && !decide_now {
        remember(&approvals, &script, &review.answer(&plan.hash));
    }
    let alarm = history.alarm();
    let finished = execute(
        &plan.program,
        &review.decision(),
        options.rest,
        alarm.as_ref(),
    );
    // A failed run often ends early, so it says nothing about the usual time.
    if finished.code == 0 {
        // Losing one measurement does no harm.
        let _ = runs.add(&script.id, finished.cost);
    }
    if options.stats {
        say(&[err_screen().stats(&finished.cost, FUEL)]);
    }
    if !finished.blocked.is_empty() && io::stderr().is_terminal() {
        let used = |row: &&Row| finished.blocked.contains(&row.declaration.rule);
        let mut lines = vec![String::new()];
        lines.extend(err_screen().blocked(review.rows.iter().filter(used), decide_now));
        say(&lines);
    }
    Ok(finished.code)
}

/// Get a decision about an unknown or changed script. Returns an exit code if it must not run.
fn decide(
    options: &Options,
    agent: Option<Agent>,
    script: &Script,
    plan: &Plan,
    approvals: &Approvals,
    review: &mut Review,
) -> Option<u8> {
    let terminal = io::stderr().is_terminal();
    let changed = approvals
        .get(&script.id)
        .is_some_and(|before| before.hash != plan.hash);
    let heading = |name| {
        if changed {
            Heading::Update(name)
        } else {
            Heading::Script(name)
        }
    };
    // A window stands apart from the folder in which someone typed the name.
    let home = review.place.home.as_ref().filter(|_| !script.remote);
    let in_home = home.and_then(|home| Path::new(&script.id).strip_prefix(home).ok());
    let address = match in_home {
        Some(path) => format!("~/{}", path.display()),
        None if script.remote => script.origin.clone(),
        None => script.id.clone(),
    };
    let whole = heading(&address);
    let heading = heading(&script.origin);
    let level = review.danger().level;
    let accept = agent.map_or(options.accept, |agent| {
        Some(
            options
                .accept
                .map_or(agent.limit, |level| level.min(agent.limit)),
        )
    });
    let accepted = accept.is_some_and(|accept| level <= accept);
    // Switches that are off are worth showing, unless the person set them with --block.
    let offers = review
        .rows
        .iter()
        .any(|row| !row.on && !options.block.contains(&row.declaration.rule));
    let no_question = level == Level::Harmless && !(offers && terminal);
    if !options.review && (accepted || no_question) {
        if terminal {
            say(&[err_screen().quiet(&script.origin, &review.danger())]);
        }
        if accepted {
            return None;
        }
    } else {
        let screen = err_screen();
        // Some agent programs run commands in a terminal, where the agent could answer. A window
        // is out of its reach unless it controls the mouse, so the person has to want that.
        let answer = match agent {
            Some(agent) if agent.window => dialog::ask(whole, review, Some(&options.rest)).ok(),
            Some(_) => None,
            None => ask_person(screen, heading, whole, review),
        };
        match answer {
            Some(Answer::Run) => {}
            Some(Answer::Cancel) => {
                say(&[String::from(if agent.is_some() {
                    "  Not run. The person said no. Ask them before you try again."
                } else {
                    "  Not run."
                })]);
                return Some(1);
            }
            None => {
                let mut lines = screen.review(heading, review, None);
                lines.push(String::new());
                let note = agent.filter(|agent| level > agent.limit).map_or_else(
                    || {
                        format!(
                            "Not run. Review these permissions in a terminal.\n\
                             To run it without a question, add --accept {}.",
                            level.word()
                        )
                    },
                    |agent| {
                        format!(
                            "Not run. {}\n\
                             If you have the Besuch tool ask_person, call it now. Otherwise ask \
                             the person to run this in their own terminal, without --accept, \
                             and to answer the question there. Then an agent can run it too, \
                             until its code changes.",
                            over_limit(agent)
                        )
                    },
                );
                lines.extend(screen.note(&note));
                say(&lines);
                return Some(2);
            }
        }
    }
    remember(approvals, script, &review.answer(&plan.hash));
    None
}

/// Ask in the window if the person wants that, and otherwise or if there is none in the terminal.
fn ask_person(
    screen: Screen,
    heading: Heading,
    whole: Heading,
    review: &mut Review,
) -> Option<Answer> {
    let terminal = io::stderr().is_terminal();
    let asked = match Settings::read() {
        Ok(settings) if settings.ask == Ask::Terminal => None,
        Ok(_) => {
            if terminal {
                say(&screen.note("Waiting for your answer in the window."));
            }
            Some(dialog::ask(whole, review, None))
        }
        Err(err) => Some(Err(err)),
    };
    match asked {
        Some(Ok(answer)) => {
            if terminal {
                // The terminal keeps what was decided, as it does without a window.
                let mut lines = vec![String::new()];
                lines.extend(screen.review(heading, review, None));
                lines.push(String::new());
                say(&lines);
            }
            return Some(answer);
        }
        Some(Err(err)) => say(&screen.note(&format!("{err}.\nAsking here instead."))),
        None => {}
    }
    ask(screen.theme, heading, review)
}

fn remember(approvals: &Approvals, script: &Script, answer: &Approval) {
    if let Err(err) = approvals.save(&script.id, answer) {
        say(&err_screen().note(&format!("Cannot remember your answer: {err}")));
    }
}

/// Let an agent program ask the person about a script above the limit for agents.
///
/// This only carries the question. `run` applies the limit, so staying silent is always safe.
/// It never returns 2, which would block the agent's command, whatever it is.
fn hook(program: Option<&str>) -> u8 {
    let request = match program {
        Some("claude-code") => Request::from_claude_code,
        Some("pi") => Request::from_pi,
        _ => {
            say(&err_screen()
                .error("`hook` is for agent programs.\n`besuch setup` connects them to Besuch."));
            return 1;
        }
    };
    let mut text = String::new();
    let read = io::stdin().take(MAX_REQUEST).read_to_string(&mut text);
    if read.is_ok()
        && let Some(answer) = request(&text).and_then(question)
    {
        print(&[answer]);
    }
    0
}

/// The question for a shell command, or `None` if there is nothing to ask.
fn question(request: Request) -> Option<String> {
    let call = shell::find(&request.command)?;
    let pending = pending(&request.folder.join(&call.folder), call.args).ok()??;
    // Critical access needs a typed word, and this question has only a yes.
    if pending.answer.level == Level::Critical {
        return None;
    }
    let ticket = Tickets::open()
        .ok()?
        .create(&pending.id, &pending.answer)
        .ok()?;
    let (start, rest) = request.command.split_at_checked(call.end)?;
    let command = format!("{start} --ticket {ticket}{rest}");
    Some(request.ask(pending.text.trim_end(), command))
}

/// A run above the limit for agents that the person has not approved.
struct Pending {
    id: String,
    /// What a yes means.
    answer: Approval,
    text: String,
}

/// Judge `besuch run` with `args` in `folder`, as an agent would start it. `None` if it would
/// run without a question.
fn pending(folder: &Path, args: Vec<String>) -> Result<Option<Pending>, Failure> {
    let agent = Agent::assumed()?;
    std::env::set_current_dir(folder)
        .map_err(|err| format!("`{}`: {err}", plain(&folder.display().to_string())))?;
    let Some(options) = options(args.into_iter(), "run")? else {
        return Ok(None);
    };
    if options.review || options.ticket.is_some() {
        return Err("`--review` and `--ticket` cannot be used here.".into());
    }
    let (script, plan) = prepare(&options)?;
    let before = Approvals::open()?.get(&script.id);
    let mut review = review(&options, Some(agent), &script, &plan, before.as_ref())?;
    if review.danger().level <= agent.limit
        || review.is_answered_by(before.as_ref(), Some(&plan.hash))
    {
        return Ok(None);
    }
    review.time = Runs::open()?.get(&script.id).describe();
    Ok(Some(Pending {
        text: view::question(&script.origin, &review, agent.limit),
        answer: review.answer(&plan.hash),
        id: script.id,
    }))
}

/// Connect agent programs, or show which ones are connected.
fn setup(args: impl Iterator<Item = String>) -> Result<u8, Failure> {
    let mut programs = Vec::new();
    let mut remove = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(help()),
            "--remove" => remove = true,
            word => programs.push(Program::parse(word).ok_or_else(|| {
                format!(
                    "Besuch cannot set up `{}`.\nUse claude-code, codex, pi or antigravity.",
                    plain(word)
                )
            })?),
        }
    }
    let screen = out_screen();
    if programs.is_empty() {
        if remove {
            return Err(
                "`--remove` needs a program.\nUse claude-code, codex, pi or antigravity.".into(),
            );
        }
        let mut states = Vec::new();
        for program in PROGRAMS {
            states.push((program, program.state()?));
        }
        print(&screen.programs(&states));
        return Ok(0);
    }
    if !remove && !on_path(NAME) {
        return Err(format!(
            "Agent programs would not find {NAME}.\nMove it into a folder on your PATH first."
        )
        .into());
    }
    let mut lines = Vec::new();
    for program in programs {
        let state = program.state()?;
        let title = program.title();
        lines.push(match (state, remove) {
            (State::Absent, _) => return Err(format!("{title} is not installed here.").into()),
            (State::Ready, false) => format!("{title} is already set up."),
            (State::Missing, true) => format!("{title} was not set up."),
            (_, false) if !program.asks() => format!(
                "{title} now sees which scripts you approved. It cannot ask you safely, so \
                 approve them in your own terminal. Restart it.\nChanged {}",
                program.add()?
            ),
            (_, true) if !program.asks() => format!(
                "{title} no longer sees which scripts you approved.\nChanged {}",
                program.remove()?
            ),
            (_, false) => format!(
                "{title} now asks you about scripts above the limit for agents. Restart it.\n\
                 Changed {}",
                program.add()?
            ),
            (_, true) => format!(
                "{title} no longer asks you. Besuch still applies the limit.\nChanged {}",
                program.remove()?
            ),
        });
    }
    for line in lines {
        print(&screen.done(&line));
    }
    Ok(0)
}

/// Serve the tool that lets an agent ask the person.
fn mcp() -> Result<u8, Failure> {
    serve(io::stdin().lock(), io::stdout().lock(), |folder, args| {
        let pending = pending(Path::new(folder), args).map_err(|failure| match failure {
            Failure::Text(text) => text,
            Failure::Refused { .. } => String::from(
                "The script can do more than it lists, so it cannot run. `besuch show` says what \
                 is missing.",
            ),
        })?;
        Ok(pending.map_or_else(
            || Outcome::Tell(String::from("Agents may run this. Use `besuch run`.")),
            |pending| {
                Outcome::Ask(Question {
                    text: pending.text,
                    needs_word: pending.answer.level >= Level::High,
                    approve: Box::new(move || {
                        Approvals::open()?
                            .save(&pending.id, &pending.answer)
                            .map_err(|err| format!("Cannot remember the answer: {err}"))
                    }),
                })
            },
        ))
    })
    .map_err(|err| format!("Cannot talk to the agent program: {err}"))?;
    Ok(0)
}

fn over_limit(agent: Agent) -> String {
    format!(
        "{} is set, so a coding agent started this. The limit for agents is {} danger.",
        agent.marker,
        agent.limit.word()
    )
}

fn show(options: &Options) -> Result<u8, Failure> {
    let path = Path::new(&options.source);
    let screen = out_screen();
    let describe = |facts: &Facts| {
        let _ = io::stdout().write_all(describe(facts).as_bytes());
        Ok(0)
    };
    if path.is_file()
        && let Some((payload, runner_len)) = read_payload(path)?
    {
        let heading = Heading::App {
            file: &options.source,
            origin: &payload.origin,
        };
        let genuine = runner().is_ok_and(|runner| {
            fs::read(path).is_ok_and(|bytes| bytes.starts_with(&runner))
                && u64::try_from(runner.len()) == Ok(runner_len)
        });
        let review = fixed(&payload, &options.rest);
        if options.json {
            return describe(&Facts {
                origin: &payload.origin,
                hash: &payload.hash,
                remote: false,
                verified: genuine,
                review: &review,
                history: &History::default(),
            });
        }
        print(&screen.review(heading, &review, None));
        if !genuine {
            let mut lines = vec![String::new()];
            lines.extend(screen.note(&format!(
                "This version of {NAME} did not build this app. The list above is only what \
                 the file claims, and the app may do anything."
            )));
            print(&lines);
        }
        return Ok(0);
    }
    let (script, plan) = prepare(options)?;
    let mut review = review(options, Agent::here()?, &script, &plan, None)?;
    let history = Runs::open()?.get(&script.id);
    if options.json {
        return describe(&Facts {
            origin: &script.origin,
            hash: &plan.hash,
            remote: script.remote,
            verified: true,
            review: &review,
            history: &history,
        });
    }
    let unknown = || String::from("Not known before the first run.");
    review.time = Some(history.describe().unwrap_or_else(unknown));
    let mut lines = screen.review(Heading::Defaults(&script.origin), &review, None);
    lines.push(String::new());
    lines.push(format!("  Source hash  {}", plan.hash));
    print(&lines);
    Ok(0)
}

/// The switches of a built app, which nobody can change any more.
fn fixed(payload: &Payload, args: &[String]) -> Review {
    let rows = |rules: &Permissions, on: bool| {
        rules
            .rules()
            .iter()
            .map(|rule| Row {
                declaration: Declaration {
                    rule: rule.clone(),
                    optional: false,
                    reason: None,
                },
                on,
                new: false,
                uses: Vec::new(),
            })
            .collect::<Vec<_>>()
    };
    let mut all = rows(&payload.decision.allowed, true);
    all.extend(rows(&payload.decision.blocked, false));
    Review {
        rows: all,
        place: Place::here(args),
        time: None,
    }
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

fn build(options: &Options) -> Result<u8, Failure> {
    if !cfg!(unix) {
        return Err("`build` works only on Linux and macOS so far.".into());
    }
    let agent = Agent::here()?;
    let (script, plan) = prepare(options)?;
    if plan.uses.contains_key(&Kind::Window) {
        return Err("Cannot build an app that opens a window yet.\n\
                    Use `besuch run` for this script."
            .into());
    }
    let review = review(options, agent, &script, &plan, None)?;
    // A built app starts without a question, so building one must not be a way around `run`.
    if let Some(agent) = agent
        && review.danger().level > agent.limit
        && !review.is_answered_by(
            Approvals::open()?.get(&script.id).as_ref(),
            Some(&plan.hash),
        )
    {
        let screen = err_screen();
        let mut lines = screen.review(Heading::Script(&script.origin), &review, None);
        lines.push(String::new());
        lines.extend(screen.note(&format!(
            "Not built. {}\nAsk the person to build it in their own terminal.",
            over_limit(agent)
        )));
        say(&lines);
        return Ok(2);
    }
    let output = options
        .output
        .clone()
        .map_or_else(|| default_output(&script.id), Ok)?;
    let shown = plain(&output.display().to_string());
    // Replace an earlier build, but no other file.
    if fs::symlink_metadata(&output).is_ok()
        && !(output.is_file() && read_payload(&output)?.is_some())
    {
        return Err(format!(
            "Cannot build {shown}. A different file exists there.\nChoose another name with -o."
        )
        .into());
    }
    let payload = Payload {
        bytecode: morrow::encode(&plan.program),
        origin: script.origin.clone(),
        hash: plan.hash,
        decision: review.decision(),
    };
    let mut bytes = runner()?;
    bytes.extend(payload.encode());
    write_app(&output, &bytes).map_err(|err| format!("Cannot write {shown}: {err}"))?;
    let heading = Heading::Built {
        file: &shown,
        size: bytes.len(),
        origin: &script.origin,
    };
    print(&out_screen().review(heading, &review, None));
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
