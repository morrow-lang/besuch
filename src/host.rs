//! The `sys` functions a script may call, checked against its permissions on every call.
//!
//! Adapted from `morrow run` in the Morrow CLI. A denied call stops the script, so a script
//! cannot probe what it is not allowed to see.

use std::fs;
use std::io::{self, BufRead as _, IsTerminal as _, Read, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use morrow::{Host, HostCtx, HostError, HostValue, Limits, Program, RenderOptions, TrapKind, Vm};

use crate::permissions::{ANY, ARGS, Kind, Permissions};
use crate::plan::main_args;
use crate::text::terminal;

/// Module name of the host interface.
pub const SYS_MODULE: &str = "sys";

/// Morrow source that `import sys` resolves to.
pub const SYS_INTERFACE: &str = include_str!("sys.mr");

/// Stops endless loops. A busy loop took about 5 seconds to reach this on a 2026 desktop.
const FUEL: u64 = 200_000_000;
const MEMORY: u64 = 256 * 1024 * 1024;
const DEPTH: u32 = 256;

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
}

const SYS_FNS: [(&str, SysFn, Option<Kind>); 19] = [
    ("args", SysFn::Args, None),
    ("print", SysFn::Print, None),
    ("println", SysFn::Println, None),
    ("eprint", SysFn::Eprint, None),
    ("eprintln", SysFn::Eprintln, None),
    ("exit", SysFn::Exit, None),
    ("read_stdin", SysFn::ReadStdin, Some(Kind::Stdin)),
    ("read_line", SysFn::ReadLine, Some(Kind::Stdin)),
    ("cwd", SysFn::Cwd, Some(Kind::Read)),
    ("read_text", SysFn::ReadText, Some(Kind::Read)),
    ("list_dir", SysFn::ListDir, Some(Kind::Read)),
    ("path_kind", SysFn::PathKind, Some(Kind::Read)),
    ("write_text", SysFn::WriteText, Some(Kind::Write)),
    ("append_text", SysFn::AppendText, Some(Kind::Write)),
    ("make_dir", SysFn::MakeDir, Some(Kind::Write)),
    ("remove", SysFn::Remove, Some(Kind::Write)),
    ("env", SysFn::Env, Some(Kind::Env)),
    ("exec", SysFn::Exec, Some(Kind::Exec)),
    ("now_ms", SysFn::NowMs, Some(Kind::Clock)),
];

/// The function behind a name such as `sys.read_text`, and the permission it needs.
pub fn lookup(qualified: &str) -> Option<(SysFn, Option<Kind>)> {
    let name = qualified.strip_prefix(SYS_MODULE)?.strip_prefix('.')?;
    SYS_FNS
        .iter()
        .find(|(known, _, _)| *known == name)
        .map(|(_, func, kind)| (*func, *kind))
}

/// Run `main` and return the process exit code.
pub fn execute(program: &Program, permissions: &Permissions, args: Vec<String>) -> u8 {
    let Some((entry, _)) = program.find_export("main") else {
        return fail("the program has no `main`");
    };
    let values = main_args(program, &args);
    let mut host = match SysHost::new(program, permissions, args) {
        Ok(host) => host,
        Err(err) => return fail(&err),
    };
    let limits = Limits {
        fuel: FUEL,
        memory_bytes: MEMORY,
        call_depth: DEPTH,
    };
    match Vm::new().call(program, &mut host, entry, &values, limits) {
        Ok(outcome) => print_result(&outcome.value),
        Err(trap) => {
            if let Some(code) = host.exit_code.filter(|_| trap.kind == TrapKind::HostError) {
                return u8::try_from(code).unwrap_or(1);
            }
            let text = morrow::render_trap(&trap, None, RenderOptions::plain());
            write_out(io::stderr().lock(), &text, !text.ends_with('\n'), true);
            1
        }
    }
}

fn fail(message: &str) -> u8 {
    write_out(
        io::stderr().lock(),
        &format!("error: {message}"),
        true,
        true,
    );
    1
}

fn print_result(value: &HostValue) -> u8 {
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
                HostValue::String(message) => fail(message),
                other => fail(&other.format_canonical()),
            };
        }
        return print_result(inner);
    }
    if !matches!(value, HostValue::Unit) {
        print_out(&value.format_canonical(), true);
    }
    0
}

/// Where a permission applies.
#[derive(Debug)]
enum Scope<T> {
    Any,
    Only(Vec<T>),
}

struct SysHost {
    fns: Vec<Option<(SysFn, Option<Kind>)>>,
    names: Vec<String>,
    permissions: Permissions,
    read: Scope<PathBuf>,
    write: Scope<PathBuf>,
    env: Scope<String>,
    exec: Scope<String>,
    args: Vec<String>,
    exit_code: Option<i64>,
}

impl SysHost {
    fn new(
        program: &Program,
        permissions: &Permissions,
        args: Vec<String>,
    ) -> Result<Self, String> {
        let names: Vec<String> = program
            .externs
            .iter()
            .map(|ext| ext.qualified_name.clone())
            .collect();
        Ok(Self {
            fns: names.iter().map(|name| lookup(name)).collect(),
            names,
            read: path_scope(permissions, Kind::Read, &args)?,
            write: path_scope(permissions, Kind::Write, &args)?,
            env: name_scope(permissions, Kind::Env),
            exec: name_scope(permissions, Kind::Exec),
            permissions: permissions.clone(),
            args,
            exit_code: None,
        })
    }

    fn dispatch(
        &mut self,
        func: SysFn,
        name: &str,
        args: &[HostValue],
        ctx: &mut HostCtx<'_>,
    ) -> Result<HostValue, HostError> {
        match func {
            SysFn::Args => Ok(HostValue::List(
                self.args.iter().cloned().map(HostValue::String).collect(),
            )),
            SysFn::Print | SysFn::Println => {
                let text = str_arg(args, 0, name)?;
                charge(ctx, text.len())?;
                print_out(text, func == SysFn::Println);
                Ok(HostValue::Unit)
            }
            SysFn::Eprint | SysFn::Eprintln => {
                let text = str_arg(args, 0, name)?;
                charge(ctx, text.len())?;
                let stream = io::stderr().lock();
                let filter = stream.is_terminal();
                write_out(stream, text, func == SysFn::Eprintln, filter);
                Ok(HostValue::Unit)
            }
            SysFn::Exit => {
                self.exit_code = Some(int_arg(args, 0, name)?);
                Err(HostError::new("exit"))
            }
            SysFn::ReadStdin => {
                let mut bytes = Vec::new();
                let read = io::stdin()
                    .lock()
                    .take(MEMORY.saturating_add(1))
                    .read_to_end(&mut bytes);
                charge(ctx, bytes.len())?;
                Ok(text_result("stdin", read.map(|_| bytes)))
            }
            SysFn::ReadLine => read_line(ctx),
            SysFn::Cwd => Ok(std::env::current_dir().map_or_else(
                |err| err_value(format!("cannot read the current folder: {err}")),
                |dir| ok_value(HostValue::String(dir.to_string_lossy().into_owned())),
            )),
            SysFn::ReadText => {
                let path = str_arg(args, 0, name)?;
                let target = allowed_path(&self.read, name, path)?;
                read_text(path, &target, ctx)
            }
            SysFn::ListDir => {
                let path = str_arg(args, 0, name)?;
                let target = allowed_path(&self.read, name, path)?;
                list_dir(path, &target, ctx)
            }
            SysFn::PathKind => {
                let target = allowed_path(&self.read, name, str_arg(args, 0, name)?)?;
                Ok(path_kind(&target))
            }
            SysFn::WriteText | SysFn::AppendText => {
                let path = str_arg(args, 0, name)?;
                let text = str_arg(args, 1, name)?;
                charge(ctx, text.len())?;
                let target = self.write_target(path, name)?;
                let done = if func == SysFn::WriteText {
                    write_atomic(&target, text)
                } else {
                    append(&target, text)
                };
                Ok(unit_result(path, done))
            }
            SysFn::MakeDir => {
                let path = str_arg(args, 0, name)?;
                let target = allowed_path(&self.write, name, path)?;
                Ok(unit_result(path, fs::create_dir_all(target)))
            }
            SysFn::Remove => {
                let path = str_arg(args, 0, name)?;
                let target = self.write_target(path, name)?;
                Ok(unit_result(path, remove(&target)))
            }
            SysFn::Env => {
                let var = str_arg(args, 0, name)?;
                allowed_name(&self.env, name, var)?;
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
                allowed_name(&self.exec, name, cmd)?;
                charge(ctx, input.len())?;
                exec(cmd, &child_args, input, ctx)
            }
            SysFn::NowMs => Ok(HostValue::Int(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
                    .unwrap_or_default(),
            )),
        }
    }

    fn write_target(&self, path: &str, name: &str) -> Result<PathBuf, HostError> {
        if !matches!(
            Path::new(path).components().next_back(),
            Some(Component::Normal(_))
        ) {
            return Err(HostError::new(format!(
                "{name}: `{path}` does not name a file"
            )));
        }
        allowed_path(&self.write, name, path)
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
        let Some((func, kind)) = self.fns.get(idx).copied().flatten() else {
            return Err(HostError::new(format!("`{name}` is not available")));
        };
        if let Some(kind) = kind
            && !self.permissions.has(kind)
        {
            return Err(HostError::new(format!(
                "{name}: this program has no `{}` permission",
                kind.word()
            )));
        }
        self.dispatch(func, &name, args, ctx)
    }
}

fn path_scope(
    permissions: &Permissions,
    kind: Kind,
    args: &[String],
) -> Result<Scope<PathBuf>, String> {
    let mut roots = Vec::new();
    for scope in permissions.scopes(kind) {
        match scope {
            ANY => return Ok(Scope::Any),
            // An argument that is no usable path is simply not granted.
            ARGS => roots.extend(
                args.iter()
                    .filter(|arg| !arg.is_empty() && !arg.contains('\0'))
                    .filter_map(|arg| resolve(Path::new(arg))),
            ),
            path => {
                let path = expand_home(path)?;
                roots.push(resolve(&path).ok_or_else(|| {
                    format!(
                        "cannot resolve the `{}` folder `{}`",
                        kind.word(),
                        path.display()
                    )
                })?);
            }
        }
    }
    Ok(Scope::Only(roots))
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

fn name_scope(permissions: &Permissions, kind: Kind) -> Scope<String> {
    let names: Vec<String> = permissions.scopes(kind).map(String::from).collect();
    if names.iter().any(|name| name == ANY) {
        Scope::Any
    } else {
        Scope::Only(names)
    }
}

fn allowed_name(scope: &Scope<String>, name: &str, wanted: &str) -> Result<(), HostError> {
    match scope {
        Scope::Only(names) if !names.iter().any(|known| known == wanted) => {
            Err(denied(name, wanted))
        }
        _ => Ok(()),
    }
}

fn allowed_path(scope: &Scope<PathBuf>, name: &str, path: &str) -> Result<PathBuf, HostError> {
    if path.is_empty() || path.contains('\0') {
        return Err(HostError::new(format!("{name}: invalid path `{path}`")));
    }
    let Scope::Only(roots) = scope else {
        return Ok(PathBuf::from(path));
    };
    resolve(Path::new(path))
        .filter(|resolved| roots.iter().any(|root| resolved.starts_with(root)))
        .ok_or_else(|| denied(name, path))
}

fn denied(name: &str, what: &str) -> HostError {
    HostError::new(format!(
        "{name}: `{what}` is outside this program's permissions"
    ))
}

/// The real location of `path`, which may not exist yet.
///
/// Returns `None` when that location is unclear: `..` below a missing folder, or a symlink
/// whose target is missing. Creating a file through such a link would write to its target.
fn resolve(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut resolved = PathBuf::new();
    let mut exists = true;
    // `absolute` keeps `..`, which is only safe to apply to a resolved folder.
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
                if !exists {
                    continue;
                }
                match fs::canonicalize(&resolved) {
                    Ok(real) => resolved = real,
                    Err(_) => match fs::symlink_metadata(&resolved) {
                        Err(err) if err.kind() == io::ErrorKind::NotFound => exists = false,
                        _ => return None,
                    },
                }
            }
        }
    }
    Some(resolved)
}

fn read_line(ctx: &mut HostCtx<'_>) -> Result<HostValue, HostError> {
    let mut bytes = Vec::new();
    let read = io::stdin()
        .lock()
        .take(MEMORY)
        .read_until(b'\n', &mut bytes);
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
            type_name: format!("{SYS_MODULE}.DirEntry"),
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

/// Run `cmd` without a shell and with an empty environment.
fn exec(
    cmd: &str,
    argv: &[String],
    input: &str,
    ctx: &mut HostCtx<'_>,
) -> Result<HostValue, HostError> {
    let child = Command::new(cmd)
        .args(argv)
        .env_clear()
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
        type_name: format!("{SYS_MODULE}.ExecResult"),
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

fn print_out(text: &str, newline: bool) {
    let stream = io::stdout().lock();
    let filter = stream.is_terminal();
    write_out(stream, text, newline, filter);
}

fn write_out(mut stream: impl io::Write, text: &str, newline: bool, filter: bool) {
    let filtered = filter.then(|| terminal(text));
    // A closed pipe is not the script's fault, and there is nowhere to report it.
    let _ = stream.write_all(filtered.as_deref().unwrap_or(text).as_bytes());
    if newline {
        let _ = stream.write_all(b"\n");
    }
    let _ = stream.flush();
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
