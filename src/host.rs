//! The `sys` functions a script may call, checked against its permissions on every call.
//!
//! Adapted from `morrow run` in the Morrow CLI. A denied call stops the script, so a script
//! cannot probe what it is not allowed to see.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead as _, IsTerminal as _, Read, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use morrow::{
    Host, HostCtx, HostError, HostValue, Limits, Outcome, Program, RenderOptions, Step, Trap,
    TrapKind, Vm,
};

use crate::clock::{Alarm, Clock, spoken, watch};
use crate::input::{self, Answer, Stopped};
use crate::output::{Output, Pressed, Stream, width};
use crate::permissions::{ANY, ARGS, Decision, Kind, Permissions, Rule};
use crate::plan::main_args;
use crate::runs::Cost;
use crate::text::{fit, measure};
use crate::window::{self, Window};

/// Modules that Besuch provides, with their Morrow source.
pub const MODULES: [(&str, &str); 4] = [
    ("sys", include_str!("sys.mr")),
    ("ui", include_str!("ui.mr")),
    ("besuch", include_str!("besuch.mr")),
    ("window", include_str!("window.mr")),
];

/// Stops endless loops. A busy loop took about 3 seconds to reach this on a 2026 laptop.
///
/// A script that reads keys gets this much again after each wait for one, so an interactive
/// tool can stay open.
pub const FUEL: u64 = 200_000_000;
/// How often to check that. Must divide `FUEL`.
const SLICE: u64 = 10_000_000;
/// The exit code of a program that Ctrl+C stopped, as in a shell.
const INTERRUPTED: i64 = 130;
const WIDEST: usize = 1000;
const MEMORY: u64 = 256 * 1024 * 1024;
const DEPTH: u32 = 256;

/// A script that waits less than this between keys is calculating, not resting.
const SHORTEST_REST: Duration = Duration::from_millis(10);
/// Looking for a key without resting takes far longer than an ordinary step.
const FUEL_PER_GLANCE: u64 = 1000;
/// What `ui.key` returns when nobody can press keys, so that a loop can end.
const NOBODY: &str = "nobody";

const BYTES_PER_FUEL: u64 = 64;
const FUEL_PER_ENTRY: u64 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SysFn {
    Args,
    Print,
    Println,
    Eprint,
    Eprintln,
    Exit,
    ReadStdin,
    ReadLine,
    Cwd,
    ReadText,
    ListDir,
    PathKind,
    WriteText,
    AppendText,
    MakeDir,
    Remove,
    Env,
    Exec,
    NowMs,
    Allowed,
    Agent,
    Status,
    Width,
    Measure,
    Fit,
    Live,
    Draw,
    Key,
    Choose,
    ChooseMany,
    Confirm,
    Ask,
    Show,
}

const SYS_FNS: [(&str, SysFn, Option<Kind>); 33] = [
    ("sys.args", SysFn::Args, None),
    ("sys.print", SysFn::Print, None),
    ("sys.println", SysFn::Println, None),
    ("sys.eprint", SysFn::Eprint, None),
    ("sys.eprintln", SysFn::Eprintln, None),
    ("sys.exit", SysFn::Exit, None),
    ("sys.read_stdin", SysFn::ReadStdin, Some(Kind::Stdin)),
    ("sys.read_line", SysFn::ReadLine, Some(Kind::Stdin)),
    ("sys.cwd", SysFn::Cwd, Some(Kind::Read)),
    ("sys.read_text", SysFn::ReadText, Some(Kind::Read)),
    ("sys.list_dir", SysFn::ListDir, Some(Kind::Read)),
    ("sys.path_kind", SysFn::PathKind, Some(Kind::Read)),
    ("sys.write_text", SysFn::WriteText, Some(Kind::Write)),
    ("sys.append_text", SysFn::AppendText, Some(Kind::Write)),
    ("sys.make_dir", SysFn::MakeDir, Some(Kind::Write)),
    ("sys.remove", SysFn::Remove, Some(Kind::Write)),
    ("sys.env", SysFn::Env, Some(Kind::Env)),
    ("sys.exec", SysFn::Exec, Some(Kind::Exec)),
    ("sys.now_ms", SysFn::NowMs, Some(Kind::Clock)),
    ("besuch.allowed", SysFn::Allowed, None),
    ("besuch.agent", SysFn::Agent, None),
    ("ui.status", SysFn::Status, None),
    ("ui.width", SysFn::Width, None),
    ("ui.measure", SysFn::Measure, None),
    ("ui.fit", SysFn::Fit, None),
    ("ui.live", SysFn::Live, None),
    ("ui.draw", SysFn::Draw, None),
    ("ui.key", SysFn::Key, Some(Kind::Stdin)),
    ("ui.choose", SysFn::Choose, Some(Kind::Stdin)),
    ("ui.choose_many", SysFn::ChooseMany, Some(Kind::Stdin)),
    ("ui.confirm", SysFn::Confirm, Some(Kind::Stdin)),
    ("ui.ask", SysFn::Ask, Some(Kind::Stdin)),
    ("window.show", SysFn::Show, Some(Kind::Window)),
];

/// The function behind a name such as `sys.read_text`, and the permission it needs.
pub fn lookup(qualified: &str) -> Option<(SysFn, Option<Kind>)> {
    SYS_FNS
        .iter()
        .find(|(known, _, _)| *known == qualified)
        .map(|(_, func, kind)| (*func, *kind))
}

/// How a run ended.
#[derive(Debug, Default)]
pub struct Finished {
    /// The process exit code.
    pub code: u8,
    /// Blocked permissions that the script tried to use.
    pub blocked: BTreeSet<Rule>,
    pub cost: Cost,
}

/// Run `main`. With an `alarm`, say so when the run takes unusually long.
pub fn execute(
    program: &Program,
    decision: &Decision,
    args: Vec<String>,
    alarm: Option<&Alarm>,
) -> Finished {
    let clock = Clock::start();
    let Some(alarm) = alarm else {
        return run(program, decision, args, &clock);
    };
    let (running, finished) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // Owned here, because the receiver cannot be shared between threads.
            let finished = finished;
            watch(&clock, alarm, &finished, overdue);
        });
        let result = run(program, decision, args, &clock);
        drop(running);
        result
    })
}

fn overdue(worked: Duration, alarm: &Alarm) -> String {
    let stop = if io::stdin().is_terminal() {
        " Press Ctrl+C to stop it."
    } else {
        ""
    };
    format!(
        "  Note  Still running after {}. It usually takes {}.{stop}\n",
        spoken(worked),
        spoken(alarm.usual)
    )
}

fn run(program: &Program, decision: &Decision, args: Vec<String>, clock: &Clock) -> Finished {
    let mut output = Output::new();
    let Some((entry, _)) = program.find_export("main") else {
        return failed(&mut output, "the program has no `main`");
    };
    let values = main_args(program, &args);
    let mut host = match SysHost::new(program, decision, args, clock.clone()) {
        Ok(host) => host,
        Err(err) => return failed(&mut output, &err),
    };
    let (code, stats) = match drive(program, &mut host, entry, &values) {
        Ok(outcome) => (
            print_result(&mut host.output, &outcome.value),
            outcome.stats,
        ),
        Err(End::Trap(trap)) => {
            let exit = host
                .exit_code
                .filter(|_| trap.kind == TrapKind::HostError)
                .map(|code| u8::try_from(code).unwrap_or(1));
            let code = exit.unwrap_or_else(|| {
                let text = morrow::render_trap(&trap, None, RenderOptions::plain());
                host.output.write(Stream::Err, text.trim_end(), true);
                1
            });
            (code, trap.stats)
        }
        Err(End::Restless) => {
            let message = "The script calculated for too long without waiting for a key.";
            (fail(&mut host.output, message), morrow::RunStats::default())
        }
    };
    host.output.finish();
    Finished {
        code,
        blocked: host.blocked_used,
        cost: Cost {
            time: clock.worked(),
            fuel: stats.fuel_used,
            memory: stats.mem_peak,
        },
    }
}

/// Why a run ended early.
enum End {
    Trap(Box<Trap>),
    /// An interactive script used up its fuel between two keys.
    Restless,
}

fn drive(
    program: &Program,
    host: &mut SysHost,
    entry: u32,
    values: &[HostValue],
) -> Result<Outcome, End> {
    let trap = |trap| End::Trap(Box::new(trap));
    let interactive = program
        .externs
        .iter()
        .any(|ext| matches!(ext.qualified_name.as_str(), "ui.key" | "window.show"));
    let limits = Limits {
        fuel: if interactive { u64::MAX } else { FUEL },
        memory_bytes: MEMORY,
        call_depth: DEPTH,
    };
    let mut vm = Vm::new();
    if !interactive {
        return vm.call(program, host, entry, values, limits).map_err(trap);
    }
    vm.start(program, entry, values, limits).map_err(trap)?;
    let mut used = 0_u64;
    loop {
        // This host answers every call at once, so nothing but the slice can end a step.
        if let Step::Done(outcome) = vm.resume(program, host, SLICE).map_err(trap)? {
            return Ok(outcome);
        }
        used = if std::mem::take(&mut host.rested) {
            0
        } else {
            used.saturating_add(SLICE)
        };
        if used >= FUEL {
            vm.cancel();
            return Err(End::Restless);
        }
    }
}

fn failed(output: &mut Output, message: &str) -> Finished {
    Finished {
        code: fail(output, message),
        ..Finished::default()
    }
}

fn fail(output: &mut Output, message: &str) -> u8 {
    let message = message.replace('\n', "\n         ");
    let text = format!("  \u{1b}[1;31mError\u{1b}[0m  {message}");
    output.write(Stream::Err, &text, true);
    1
}

fn print_result(output: &mut Output, value: &HostValue) -> u8 {
    if let HostValue::Variant {
        type_name,
        variant_name,
        fields,
    } = value
        && type_name == "Result"
        && let [inner] = fields.as_slice()
    {
        if variant_name == "Err" {
            return match inner {
                HostValue::String(message) => fail(output, message),
                other => fail(output, &other.format_canonical()),
            };
        }
        return print_result(output, inner);
    }
    if !matches!(value, HostValue::Unit) {
        output.write(Stream::Out, &value.format_canonical(), true);
    }
    0
}

/// A permission ready to be checked.
#[derive(Debug)]
struct Grant {
    rule: Rule,
    reach: Reach,
}

#[derive(Debug)]
enum Reach {
    Any,
    /// Files and folders, by their real location.
    Paths(Vec<PathBuf>),
    Name,
}

impl Grant {
    fn new(rule: &Rule, args: &[String]) -> Result<Self, String> {
        let reach = match (rule.kind, rule.scope.as_str()) {
            (_, ANY) => Reach::Any,
            (Kind::Read | Kind::Write, scope) => Reach::Paths(real_paths(scope, args)?),
            _ => Reach::Name,
        };
        Ok(Self {
            rule: rule.clone(),
            reach,
        })
    }

    fn covers_name(&self, kind: Kind, name: &str) -> bool {
        self.rule.kind == kind && (matches!(self.reach, Reach::Any) || self.rule.scope == name)
    }

    fn covers_path(&self, kind: Kind, path: &Path) -> bool {
        self.rule.kind == kind
            && match &self.reach {
                Reach::Any => true,
                Reach::Paths(roots) => roots.iter().any(|root| {
                    path.strip_prefix(root)
                        .is_ok_and(|below| kind != Kind::Write || !enters_git(below))
                }),
                Reach::Name => false,
            }
    }
}

/// Whether a path leads into a `.git` folder. Git runs programs it finds there, so changing
/// a project's files does not include them.
fn enters_git(below: &Path) -> bool {
    below
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
}

/// Why a call cannot go ahead.
enum Denied {
    /// The person switched this permission off. The script gets an ordinary error.
    Blocked(Rule),
    /// The script never asked for this. The run stops, so it cannot probe further.
    Outside(HostError),
}

struct SysHost {
    clock: Clock,
    /// The script waited for a key since the last check.
    rested: bool,
    fns: Vec<Option<(SysFn, Option<Kind>)>>,
    names: Vec<String>,
    allowed: Vec<Grant>,
    blocked: Vec<Grant>,
    blocked_used: BTreeSet<Rule>,
    args: Vec<String>,
    exit_code: Option<i64>,
    output: Output,
    window: Window,
}

impl SysHost {
    fn new(
        program: &Program,
        decision: &Decision,
        args: Vec<String>,
        clock: Clock,
    ) -> Result<Self, String> {
        let names: Vec<String> = program
            .externs
            .iter()
            .map(|ext| ext.qualified_name.clone())
            .collect();
        let grants = |rules: &Permissions| {
            rules
                .rules()
                .iter()
                .map(|rule| Grant::new(rule, &args))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Self {
            clock,
            rested: false,
            fns: names.iter().map(|name| lookup(name)).collect(),
            names,
            allowed: grants(&decision.allowed)?,
            blocked: grants(&decision.blocked)?,
            blocked_used: BTreeSet::new(),
            args,
            exit_code: None,
            output: Output::new(),
            window: Window::default(),
        })
    }

    fn decide(
        &self,
        name: &str,
        what: &str,
        covers: impl Fn(&Grant) -> bool,
    ) -> Result<(), Denied> {
        if self.allowed.iter().any(&covers) {
            return Ok(());
        }
        Err(self.blocked.iter().find(|grant| covers(grant)).map_or_else(
            || Denied::Outside(denied(name, what)),
            |grant| Denied::Blocked(grant.rule.clone()),
        ))
    }

    fn check_kind(&self, name: &str, kind: Kind) -> Result<(), Denied> {
        self.decide(name, kind.word(), |grant| grant.rule.kind == kind)
    }

    fn check_name(&self, name: &str, kind: Kind, wanted: &str) -> Result<(), Denied> {
        self.decide(name, wanted, |grant| grant.covers_name(kind, wanted))
    }

    /// What a program the script starts gets to see: the search path and the variables the
    /// script may read itself. It could pass those on as arguments anyway.
    fn variables(&self) -> Vec<(OsString, OsString)> {
        let shared = |name: &OsString| {
            name == "PATH"
                || name.to_str().is_some_and(|name| {
                    self.allowed
                        .iter()
                        .any(|grant| grant.covers_name(Kind::Env, name))
                })
        };
        std::env::vars_os()
            .filter(|(name, _)| shared(name))
            .collect()
    }

    /// The real location of `path`, if the script may use it.
    fn check_path(&self, name: &str, kind: Kind, path: &str) -> Result<PathBuf, Denied> {
        if path.is_empty() || path.contains('\0') {
            return Err(Denied::Outside(HostError::new(format!(
                "{name}: invalid path `{path}`"
            ))));
        }
        let any = |grant: &Grant| grant.rule.kind == kind && matches!(grant.reach, Reach::Any);
        if self.allowed.iter().any(any) {
            return Ok(PathBuf::from(path));
        }
        let real = resolve(Path::new(path)).ok_or_else(|| Denied::Outside(denied(name, path)))?;
        self.decide(name, path, |grant| grant.covers_path(kind, &real))?;
        Ok(real)
    }

    fn check_file(&self, name: &str, path: &str) -> Result<PathBuf, Denied> {
        let last = Path::new(path).components().next_back();
        if !matches!(last, Some(Component::Normal(_))) {
            return Err(Denied::Outside(HostError::new(format!(
                "{name}: `{path}` does not name a file"
            ))));
        }
        self.check_path(name, Kind::Write, path)
    }

    fn dispatch(
        &mut self,
        func: SysFn,
        name: &str,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, Denied> {
        match func {
            SysFn::Args => Ok(HostValue::List(
                self.args.iter().cloned().map(HostValue::String).collect(),
            )),
            SysFn::Print | SysFn::Println | SysFn::Eprint | SysFn::Eprintln => {
                let text = str_arg(args, 0, name)?;
                charge(ctx, text.len())?;
                let stream = if matches!(func, SysFn::Print | SysFn::Println) {
                    Stream::Out
                } else {
                    Stream::Err
                };
                let newline = matches!(func, SysFn::Println | SysFn::Eprintln);
                self.output.write(stream, text, newline);
                Ok(HostValue::Unit)
            }
            SysFn::Status => {
                let text = str_arg(args, 0, name)?;
                charge(ctx, text.len())?;
                self.output.status(text);
                Ok(HostValue::Unit)
            }
            SysFn::Width => Ok(HostValue::Int(width().into())),
            SysFn::Measure => {
                let text = str_arg(args, 0, name)?;
                charge(ctx, text.len())?;
                Ok(int_value(measure(text)))
            }
            SysFn::Fit => {
                let text = str_arg(args, 0, name)?.replace('\n', " ");
                let room = usize::try_from(int_arg(args, 1, name)?).unwrap_or(0);
                let room = room.min(WIDEST);
                charge(ctx, text.len().saturating_add(room))?;
                Ok(HostValue::String(fit(&text, room)))
            }
            SysFn::Live => Ok(HostValue::Bool(Output::is_live())),
            SysFn::Draw => {
                let frame = str_arg(args, 0, name)?;
                charge(ctx, frame.len())?;
                self.clock.set_drawing();
                self.output.draw(frame);
                Ok(HostValue::Unit)
            }
            SysFn::Exit => {
                self.exit_code = Some(int_arg(args, 0, name)?);
                Err(HostError::new("exit").into())
            }
            SysFn::Agent => Ok(HostValue::Bool(crate::agent::marker().is_some())),
            SysFn::Allowed => {
                let text = str_arg(args, 0, name)?;
                let rule = Rule::parse(text)
                    .map_err(|err| Denied::Outside(HostError::new(format!("{name}: {err}"))))?;
                let on = self
                    .allowed
                    .iter()
                    .any(|grant| grant.rule == rule || grant.covers_name(rule.kind, &rule.scope));
                Ok(HostValue::Bool(on))
            }
            _ => self.access(func, name, args, ctx),
        }
    }

    /// The functions that need permission.
    fn access(
        &mut self,
        func: SysFn,
        name: &str,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, Denied> {
        match func {
            SysFn::ReadStdin => {
                self.check_kind(name, Kind::Stdin)?;
                let mut bytes = Vec::new();
                let mut read = io::stdin().lock().take(MEMORY.saturating_add(1));
                let read = self.clock.off(|| read.read_to_end(&mut bytes));
                charge(ctx, bytes.len())?;
                Ok(text_result("stdin", read.map(|_| bytes)))
            }
            SysFn::ReadLine => {
                self.check_kind(name, Kind::Stdin)?;
                self.output.settle();
                let clock = self.clock.clone();
                Ok(read_line(ctx, &clock)?)
            }
            SysFn::Cwd => {
                self.check_kind(name, Kind::Read)?;
                Ok(std::env::current_dir().map_or_else(
                    |err| err_value(format!("cannot read the current folder: {err}")),
                    |dir| ok_value(HostValue::String(dir.to_string_lossy().into_owned())),
                ))
            }
            SysFn::ReadText => {
                let path = str_arg(args, 0, name)?;
                let target = self.check_path(name, Kind::Read, path)?;
                Ok(read_text(path, &target, ctx)?)
            }
            SysFn::ListDir => {
                let path = str_arg(args, 0, name)?;
                let target = self.check_path(name, Kind::Read, path)?;
                Ok(list_dir(path, &target, ctx)?)
            }
            SysFn::PathKind => {
                let target = self.check_path(name, Kind::Read, str_arg(args, 0, name)?)?;
                Ok(path_kind(&target))
            }
            SysFn::WriteText | SysFn::AppendText => {
                let path = str_arg(args, 0, name)?;
                let text = str_arg(args, 1, name)?;
                charge(ctx, text.len())?;
                let target = self.check_file(name, path)?;
                let done = if func == SysFn::WriteText {
                    write_atomic(&target, text)
                } else {
                    append(&target, text)
                };
                Ok(unit_result(path, done))
            }
            SysFn::MakeDir => {
                let path = str_arg(args, 0, name)?;
                let target = self.check_path(name, Kind::Write, path)?;
                Ok(unit_result(path, fs::create_dir_all(target)))
            }
            SysFn::Remove => {
                let path = str_arg(args, 0, name)?;
                let target = self.check_file(name, path)?;
                Ok(unit_result(path, remove(&target)))
            }
            SysFn::Env => {
                let var = str_arg(args, 0, name)?;
                self.check_name(name, Kind::Env, var)?;
                if var.is_empty() || var.contains(['=', '\0']) {
                    return Ok(none_value());
                }
                Ok(std::env::var(var).map_or_else(
                    |_| none_value(),
                    |value| some_value(HostValue::String(value)),
                ))
            }
            SysFn::Exec => {
                let cmd = str_arg(args, 0, name)?;
                let child_args = str_list_arg(args, 1, name)?;
                let input = str_arg(args, 2, name)?;
                self.check_name(name, Kind::Exec, cmd)?;
                charge(ctx, input.len())?;
                self.output.release();
                Ok(exec(cmd, &child_args, input, self.variables(), ctx)?)
            }
            SysFn::NowMs => {
                self.check_kind(name, Kind::Clock)?;
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok());
                Ok(HostValue::Int(now.unwrap_or_default()))
            }
            SysFn::Show => self.show(name, args, ctx),
            _ => self.input(func, name, args, ctx),
        }
    }

    /// Show a view in the script's window and wait for the person.
    fn show(
        &mut self,
        name: &str,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, Denied> {
        self.check_kind(name, Kind::Window)?;
        let view = args.first().and_then(window::board);
        let view = view.ok_or_else(|| bad_args(name))?;
        charge(ctx, view.len())?;
        self.output.settle();
        self.rested = true;
        let event = self.clock.off(|| self.window.show(&view));
        Ok(event
            .map_err(HostError::new)?
            .map_or_else(none_value, some_value))
    }

    /// The functions that wait for a person at the terminal.
    fn input(
        &mut self,
        func: SysFn,
        name: &str,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, Denied> {
        self.check_kind(name, Kind::Stdin)?;
        let clock = self.clock.clone();
        if func == SysFn::Key {
            let wait = int_arg(args, 0, name)?;
            let wait = u64::try_from(wait).ok().map(Duration::from_millis);
            if wait.is_none_or(|wait| wait >= SHORTEST_REST) {
                self.rested = true;
            } else {
                ctx.charge_fuel(FUEL_PER_GLANCE).map_err(fuel_error)?;
            }
            return match clock.off(|| self.output.key(wait)) {
                Pressed::Key(key) => {
                    self.rested = true;
                    Ok(some_value(HostValue::String(key)))
                }
                Pressed::Nothing => Ok(none_value()),
                Pressed::Nobody => Ok(some_value(HostValue::String(String::from(NOBODY)))),
                Pressed::Stop => Err(self.interrupted()),
            };
        }
        self.output.settle();
        self.rested = true;
        let question = str_arg(args, 0, name)?;
        charge(ctx, question.len())?;
        match func {
            SysFn::Choose => {
                let options = str_list_arg(args, 1, name)?;
                let answer = clock.off(|| input::choose(question, &options));
                self.answered(answer, int_value)
            }
            SysFn::ChooseMany => {
                let options = str_list_arg(args, 1, name)?;
                let picked = int_list_arg(args, 2, name)?;
                let picked = picked
                    .into_iter()
                    .filter_map(|index| usize::try_from(index).ok())
                    .filter(|index| *index < options.len())
                    .collect();
                let answer = clock.off(|| input::choose_many(question, &options, picked));
                self.answered(answer, |picked| {
                    HostValue::List(picked.into_iter().map(int_value).collect())
                })
            }
            SysFn::Confirm => {
                let answer = clock.off(|| input::confirm(question));
                self.answered(answer, HostValue::Bool)
            }
            SysFn::Ask => {
                let preset = str_arg(args, 1, name)?;
                let answer = clock.off(|| input::text(question, preset));
                self.answered(answer, HostValue::String)
            }
            _ => Err(HostError::new(format!("`{name}` is not available")).into()),
        }
    }

    fn answered<T>(
        &mut self,
        answer: Answer<T>,
        value: impl FnOnce(T) -> HostValue,
    ) -> Result<HostValue, Denied> {
        match answer {
            Ok(Some(answer)) => Ok(some_value(value(answer))),
            Ok(None) => Ok(none_value()),
            Err(Stopped) => Err(self.interrupted()),
        }
    }

    fn interrupted(&mut self) -> Denied {
        self.exit_code = Some(INTERRUPTED);
        HostError::new("interrupted").into()
    }
}

impl From<HostError> for Denied {
    fn from(err: HostError) -> Self {
        Self::Outside(err)
    }
}

/// What a function returns when its permission is switched off: its normal way to fail.
fn blocked_value(func: SysFn, rule: &Rule) -> HostValue {
    match func {
        SysFn::ReadLine
        | SysFn::Env
        | SysFn::Choose
        | SysFn::ChooseMany
        | SysFn::Confirm
        | SysFn::Ask
        | SysFn::Show => none_value(),
        SysFn::Key => some_value(HostValue::String(String::from(NOBODY))),
        SysFn::PathKind => variant("sys.PathKind", "Missing", Vec::new()),
        SysFn::NowMs => HostValue::Int(0),
        _ => err_value(format!("`{rule}` is blocked")),
    }
}

impl Host for SysHost {
    fn call(
        &mut self,
        extern_idx: u32,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, HostError> {
        let idx = usize::try_from(extern_idx).unwrap_or(usize::MAX);
        let name = self.names.get(idx).cloned().unwrap_or_default();
        let Some((func, _)) = self.fns.get(idx).copied().flatten() else {
            return Err(HostError::new(format!("`{name}` is not available")));
        };
        match self.dispatch(func, &name, args, ctx) {
            Ok(value) => Ok(value),
            Err(Denied::Outside(err)) => Err(err),
            Err(Denied::Blocked(rule)) => {
                let value = blocked_value(func, &rule);
                self.blocked_used.insert(rule);
                Ok(value)
            }
        }
    }
}

/// The real locations a file rule covers.
pub fn real_paths(scope: &str, args: &[String]) -> Result<Vec<PathBuf>, String> {
    if scope == ARGS {
        // An argument that is no usable path is simply not covered.
        return Ok(args
            .iter()
            .filter(|arg| !arg.is_empty() && !arg.contains('\0'))
            .filter_map(|arg| resolve(Path::new(arg)))
            .collect());
    }
    let path = expand_home(scope)?;
    resolve(&path)
        .map(|real| vec![real])
        .ok_or_else(|| format!("cannot tell where `{}` leads", path.display()))
}

fn expand_home(path: &str) -> Result<PathBuf, String> {
    let rest = match path.strip_prefix('~') {
        Some("") => "",
        Some(rest) if rest.starts_with('/') => rest.trim_start_matches('/'),
        _ => return Ok(PathBuf::from(path)),
    };
    std::env::home_dir()
        .filter(|home| home.is_absolute())
        .map(|home| home.join(rest))
        .ok_or_else(|| format!("cannot find your home folder for `{path}`"))
}

fn denied(name: &str, what: &str) -> HostError {
    HostError::new(format!(
        "{name}: `{what}` is outside this program's permissions"
    ))
}

/// The real location of `path`, which may not exist yet.
///
/// Returns `None` when that location is unclear, such as `..` below a missing folder.
pub fn resolve(path: &Path) -> Option<PathBuf> {
    /// As many links as Linux follows in one path.
    const MAX_LINKS: u32 = 40;
    resolve_links(path, MAX_LINKS)
}

fn resolve_links(path: &Path, links: u32) -> Option<PathBuf> {
    // `absolute` keeps `..`, which is only safe to apply to a resolved folder.
    let absolute = std::path::absolute(path).ok()?;
    let mut resolved = PathBuf::new();
    let mut exists = true;
    for part in absolute.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => resolved.push(part),
            Component::CurDir => {}
            Component::ParentDir if exists => {
                let _ = resolved.pop();
            }
            Component::ParentDir => return None,
            Component::Normal(name) => {
                resolved.push(name);
                if exists {
                    exists = follow(&mut resolved, links)?;
                }
            }
        }
    }
    Some(resolved)
}

/// Replace `path` with its real location. Returns whether something exists there, or `None`
/// when the location cannot be determined.
///
/// A symlink to a missing file counts as that missing file, because writing through the link
/// would create it.
fn follow(path: &mut PathBuf, links: u32) -> Option<bool> {
    if let Ok(real) = fs::canonicalize(&*path) {
        *path = real;
        return Some(true);
    }
    let Ok(meta) = fs::symlink_metadata(&*path) else {
        return Some(false);
    };
    if !meta.is_symlink() {
        return None;
    }
    let target = path.parent()?.join(fs::read_link(&*path).ok()?);
    *path = resolve_links(&target, links.checked_sub(1)?)?;
    Some(false)
}

fn read_line(ctx: &mut HostCtx<'_>, clock: &Clock) -> Result<HostValue, HostError> {
    let mut bytes = Vec::new();
    let mut read = io::stdin().lock().take(MEMORY);
    let read = clock.off(|| read.read_until(b'\n', &mut bytes));
    charge(ctx, bytes.len())?;
    if !matches!(read, Ok(count) if count > 0) {
        return Ok(none_value());
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    Ok(some_value(HostValue::String(text.to_owned())))
}

fn read_text(path: &str, target: &Path, ctx: &mut HostCtx<'_>) -> Result<HostValue, HostError> {
    match fs::metadata(target) {
        Err(err) => return Ok(err_value(format!("`{path}`: {err}"))),
        Ok(meta) if !meta.is_file() => {
            return Ok(err_value(format!("`{path}` is not a regular file")));
        }
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(target)
        .and_then(|file| file.take(MEMORY.saturating_add(1)).read_to_end(&mut bytes));
    charge(ctx, bytes.len())?;
    Ok(text_result(&format!("`{path}`"), read.map(|_| bytes)))
}

fn text_result(what: &str, read: io::Result<Vec<u8>>) -> HostValue {
    match read {
        Err(err) => err_value(format!("{what}: {err}")),
        Ok(bytes) if len_u64(bytes.len()) > MEMORY => {
            err_value(format!("{what} is larger than {MEMORY} bytes"))
        }
        Ok(bytes) => String::from_utf8(bytes).map_or_else(
            |_| err_value(format!("{what} is not valid UTF-8")),
            |text| ok_value(HostValue::String(text)),
        ),
    }
}

fn list_dir(path: &str, target: &Path, ctx: &mut HostCtx<'_>) -> Result<HostValue, HostError> {
    let mut entries = Vec::new();
    let reader = match fs::read_dir(target) {
        Ok(reader) => reader,
        Err(err) => return Ok(err_value(format!("`{path}`: {err}"))),
    };
    for entry in reader {
        ctx.charge_fuel(FUEL_PER_ENTRY).map_err(fuel_error)?;
        match entry {
            Ok(entry) => entries.push((
                entry.file_name().to_string_lossy().into_owned(),
                path_kind(&entry.path()),
            )),
            Err(err) => return Ok(err_value(format!("`{path}`: {err}"))),
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let entries = entries
        .into_iter()
        .map(|(name, kind)| HostValue::Record {
            type_name: String::from("sys.DirEntry"),
            fields: vec![HostValue::String(name), kind],
        })
        .collect();
    Ok(ok_value(HostValue::List(entries)))
}

fn path_kind(path: &Path) -> HostValue {
    let kind = match fs::metadata(path) {
        Ok(meta) if meta.is_file() => "File",
        Ok(meta) if meta.is_dir() => "Dir",
        Err(err) if err.kind() == io::ErrorKind::NotFound => "Missing",
        Ok(_) | Err(_) => "Other",
    };
    variant("sys.PathKind", kind, Vec::new())
}

/// Write a new file beside `target`, then rename it, so readers never see half a file.
fn write_atomic(target: &Path, text: &str) -> io::Result<()> {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = target.with_file_name(name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = file.write_all(text.as_bytes()).and_then(|()| {
        if let Ok(meta) = fs::metadata(target) {
            fs::set_permissions(&temporary, meta.permissions())?;
        }
        fs::rename(&temporary, target)
    });
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn append(target: &Path, text: &str) -> io::Result<()> {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(target)?
        .write_all(text.as_bytes())
}

fn remove(target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(target)?.is_dir() {
        fs::remove_dir(target)
    } else {
        fs::remove_file(target)
    }
}

/// Run `cmd` without a shell. `variables` is its whole environment.
fn exec(
    cmd: &str,
    argv: &[String],
    input: &str,
    variables: Vec<(OsString, OsString)>,
    ctx: &mut HostCtx<'_>,
) -> Result<HostValue, HostError> {
    let child = Command::new(cmd)
        .args(argv)
        .env_clear()
        .envs(variables)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(err) => return Ok(err_value(format!("cannot run `{cmd}`: {err}"))),
    };
    // Threads feed and drain the pipes, so the child cannot block on a full one.
    let stdin = child.stdin.take();
    let input = input.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        // A child that exits without reading its input is not an error.
        stdin.map(|mut stdin| stdin.write_all(&input))
    });
    let stderr = child.stderr.take();
    let stderr = std::thread::spawn(move || stderr.map(read_capped));
    let (stdout, stdout_over) = child.stdout.take().map(read_capped).unwrap_or_default();
    let (stderr, stderr_over) = stderr.join().ok().flatten().unwrap_or_default();
    let _ = writer.join();
    let status = match child.wait() {
        Ok(status) => status,
        Err(err) => return Ok(err_value(format!("cannot wait for `{cmd}`: {err}"))),
    };
    charge(ctx, stdout.len().saturating_add(stderr.len()))?;
    if stdout_over || stderr_over {
        return Ok(err_value(format!(
            "output of `{cmd}` is larger than {MEMORY} bytes"
        )));
    }
    Ok(ok_value(HostValue::Record {
        type_name: String::from("sys.ExecResult"),
        fields: vec![
            HostValue::Int(status.code().map_or(-1, i64::from)),
            HostValue::String(String::from_utf8_lossy(&stdout).into_owned()),
            HostValue::String(String::from_utf8_lossy(&stderr).into_owned()),
        ],
    }))
}

fn read_capped(reader: impl Read) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut limited = reader.take(MEMORY.saturating_add(1));
    let _ = limited.read_to_end(&mut bytes);
    let over = len_u64(bytes.len()) > MEMORY;
    if over {
        let _ = io::copy(&mut limited.into_inner(), &mut io::sink());
    }
    (bytes, over)
}

fn len_u64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

fn charge(ctx: &mut HostCtx<'_>, bytes: usize) -> Result<(), HostError> {
    ctx.charge_fuel(len_u64(bytes) / BYTES_PER_FUEL)
        .map_err(fuel_error)
}

fn fuel_error(_: TrapKind) -> HostError {
    HostError::new("the program used up its work limit")
}

fn str_arg<'a>(args: &'a [HostValue], idx: usize, name: &str) -> Result<&'a str, HostError> {
    match args.get(idx) {
        Some(HostValue::String(text)) => Ok(text),
        _ => Err(bad_args(name)),
    }
}

fn int_arg(args: &[HostValue], idx: usize, name: &str) -> Result<i64, HostError> {
    match args.get(idx) {
        Some(HostValue::Int(number)) => Ok(*number),
        _ => Err(bad_args(name)),
    }
}

fn str_list_arg(args: &[HostValue], idx: usize, name: &str) -> Result<Vec<String>, HostError> {
    let Some(HostValue::List(items)) = args.get(idx) else {
        return Err(bad_args(name));
    };
    items
        .iter()
        .map(|item| match item {
            HostValue::String(text) => Ok(text.clone()),
            _ => Err(bad_args(name)),
        })
        .collect()
}

fn int_list_arg(args: &[HostValue], idx: usize, name: &str) -> Result<Vec<i64>, HostError> {
    let Some(HostValue::List(items)) = args.get(idx) else {
        return Err(bad_args(name));
    };
    items
        .iter()
        .map(|item| match item {
            HostValue::Int(number) => Ok(*number),
            _ => Err(bad_args(name)),
        })
        .collect()
}

fn int_value(number: usize) -> HostValue {
    HostValue::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

fn bad_args(name: &str) -> HostError {
    HostError::new(format!("{name}: unexpected argument types"))
}

fn variant(type_name: &str, variant_name: &str, fields: Vec<HostValue>) -> HostValue {
    HostValue::Variant {
        type_name: String::from(type_name),
        variant_name: String::from(variant_name),
        fields,
    }
}

fn ok_value(value: HostValue) -> HostValue {
    variant("Result", "Ok", vec![value])
}

fn err_value(message: String) -> HostValue {
    variant("Result", "Err", vec![HostValue::String(message)])
}

fn unit_result(path: &str, result: io::Result<()>) -> HostValue {
    match result {
        Ok(()) => ok_value(HostValue::Unit),
        Err(err) => err_value(format!("`{path}`: {err}")),
    }
}

fn some_value(value: HostValue) -> HostValue {
    variant("Option", "Some", vec![value])
}

fn none_value() -> HostValue {
    variant("Option", "None", Vec::new())
}
