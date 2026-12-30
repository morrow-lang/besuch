//! The program inside every built app. It runs the script attached to its own file.

use std::process::ExitCode;

use morrow_tool::host::execute;
use morrow_tool::payload::Payload;

fn main() -> ExitCode {
    match start() {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(2)
        }
    }
}

fn start() -> Result<u8, String> {
    let mut file = std::env::current_exe()
        .and_then(std::fs::File::open)
        .map_err(|err| format!("cannot open this program: {err}"))?;
    let (payload, _) = Payload::read(&mut file)
        .map_err(|err| err.to_string())?
        .ok_or("this program has no script attached")?;
    let program = morrow::load_program(&payload.bytecode)
        .map_err(|err| format!("damaged program: {err:?}"))?;
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    Ok(execute(&program, &payload.permissions, args))
}
