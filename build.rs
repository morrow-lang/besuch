//! Puts the runner named by `RUNNER` into the command. Without it, the command looks for the
//! runner beside itself, which is enough for development and tests.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-env-changed=RUNNER");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("runner");
    match std::env::var_os("RUNNER") {
        Some(runner) => {
            println!(
                "cargo::rerun-if-changed={}",
                PathBuf::from(&runner).display()
            );
            std::fs::copy(runner, out).map(|_| ())
        }
        None => std::fs::write(out, []),
    }
}
