//! Runs the real commands on real files.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use besuch::agent::MARKERS;
use besuch::approvals::{Approval, Approvals};
use besuch::danger::Level;
use besuch::permissions::{Decision, Permissions};

const TOOL: &str = env!("CARGO_BIN_EXE_besuch");
// Building the test also builds the runner that `build` looks for beside the command.
const RUNNER: &str = env!("CARGO_BIN_EXE_besuch-runner");

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("besuch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> &Self {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        self
    }

    fn command(&self, program: impl AsRef<Path>, args: &[&str]) -> Output {
        self.prepared(program, args).output().unwrap()
    }

    /// A command that a person starts, even when a coding agent runs these tests.
    fn prepared(&self, program: impl AsRef<Path>, args: &[&str]) -> Command {
        let mut command = Command::new(program.as_ref());
        for marker in MARKERS {
            command.env_remove(marker);
        }
        command
            .args(args)
            .current_dir(&self.0)
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("LANG", "C.UTF-8")
            .env_remove("LC_ALL")
            .env_remove("CLICOLOR_FORCE")
            .stdin(Stdio::null());
        command
    }

    fn tool(&self, args: &[&str]) -> (i32, String, String) {
        text(&self.command(TOOL, args))
    }

    /// The same command, started by a coding agent.
    fn agent(&self, args: &[&str]) -> (i32, String, String) {
        let mut command = self.prepared(TOOL, args);
        text(&command.env("AI_AGENT", "test").output().unwrap())
    }

    /// Run a script without a question, whatever its danger.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.tool(&[&["run", "--accept", "critical"], args].concat())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> (i32, String, String) {
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout.clone()).unwrap(),
        String::from_utf8(output.stderr.clone()).unwrap(),
    )
}

const PRINT: &str = "import sys\npub fn main(args: List<String>) -> Result<Unit, String> {\n    \
                     for path in args { sys.println(sys.read_text(path)?) }\n    Ok(())\n}\n";

#[test]
fn undeclared_access_is_refused_before_any_code_runs() {
    let folder = Folder::new("undeclared");
    folder.write(
        "a.mr",
        "import sys\nfn hidden(p: String) -> Result<String, String> { sys.read_text(p) }\n\
         pub fn main() -> Result<Unit, String> {\n    sys.println(\"started\")\n    \
         sys.println(hidden(\"a.mr\")?)\n    Ok(())\n}\n",
    );
    let (code, out, err) = folder.run(&["a.mr"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(
        err.contains("a.mr:2    Read files") && err.contains("// allow: read args"),
        "{err}"
    );

    let (code, out, _) = folder.run(&["--allow", "read ./", "a.mr"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("started\nimport sys"), "{out}");
}

#[test]
fn reads_stay_inside_the_declared_folder() {
    let folder = Folder::new("scope");
    folder
        .write("p.mr", &format!("// allow: read ./in\n{PRINT}"))
        .write("in/ok.txt", "fine")
        .write("inside.txt", "secret")
        .write("out/no.txt", "secret");
    std::os::unix::fs::symlink("../out/no.txt", folder.0.join("in/link")).unwrap();
    let (code, out, _) = folder.run(&["p.mr", "in/../in/ok.txt"]);
    assert_eq!((code, out.as_str()), (0, "fine\n"));
    let absolute = folder.0.join("out/no.txt").display().to_string();
    for path in [
        "in/../out/no.txt",
        "in/link",
        "inside.txt",
        "in/no/../../out/no.txt",
        &absolute,
    ] {
        let (code, out, err) = folder.run(&["p.mr", path]);
        assert_eq!((code, out.as_str()), (1, ""), "{path}");
        assert!(
            err.contains("outside this program's permissions"),
            "{path}: {err}"
        );
    }
}

#[test]
fn args_scope_covers_only_named_files() {
    let folder = Folder::new("args");
    folder
        .write("a.txt", "A")
        .write("b.txt", "B")
        .write("p.mr", &format!("// allow: read args\n{PRINT}"))
        .write(
            "sneaky.mr",
            "// allow: read args\nimport sys\npub fn main(args: List<String>) \
             -> Result<String, String> { sys.read_text(\"b.txt\") }\n",
        );
    assert_eq!(folder.run(&["p.mr", "a.txt"]).1, "A\n");
    let (code, out, _) = folder.run(&["sneaky.mr", "a.txt"]);
    assert_eq!((code, out.as_str()), (1, ""));
}

#[test]
fn writes_cannot_leave_through_a_dangling_link() {
    let folder = Folder::new("dangling");
    fs::create_dir_all(folder.0.join("in")).unwrap();
    fs::create_dir_all(folder.0.join("out")).unwrap();
    std::os::unix::fs::symlink("../out/new", folder.0.join("in/link")).unwrap();
    for call in [
        "append_text(\"in/link\", \"x\")",
        "write_text(\"in/link\", \"x\")",
        "make_dir(\"in/link\")",
    ] {
        folder.write(
            "w.mr",
            &format!("// allow: write ./in\nimport sys\npub fn main() -> Result<Unit, String> {{ sys.{call} }}\n"),
        );
        assert_eq!(folder.run(&["w.mr"]).0, 1, "{call}");
        assert!(!folder.0.join("out/new").exists(), "{call}");
    }
    folder.write(
        "w.mr",
        "// allow: write ./in\nimport sys\npub fn main() -> Result<Unit, String> {\n    \
         sys.write_text(\"in/new.txt\", \"one\")?\n    sys.append_text(\"in/new.txt\", \"two\")\n}\n",
    );
    assert_eq!(folder.run(&["w.mr"]).0, 0);
    assert_eq!(
        fs::read_to_string(folder.0.join("in/new.txt")).unwrap(),
        "onetwo"
    );
}

#[test]
fn env_and_exec_allow_only_the_named_ones() {
    let folder = Folder::new("names");
    folder.write(
        "p.mr",
        "// allow: env PATH\n// allow: exec echo\nimport sys\n\
         pub fn main(args: List<String>) -> Result<Unit, String> {\n    \
         if args.contains(\"home\") { sys.println(sys.env(\"HOME\").unwrap_or(\"-\")) }\n    \
         if args.contains(\"ls\") { let _ = sys.exec(\"ls\", [], \"\")? }\n    \
         let done = sys.exec(\"echo\", [\"hi\"], \"\")?\n    sys.print(done.stdout)\n    Ok(())\n}\n",
    );
    assert_eq!(folder.run(&["p.mr"]).1, "hi\n");
    for arg in ["home", "ls"] {
        let (code, out, err) = folder.run(&["p.mr", arg]);
        assert_eq!((code, out.as_str()), (1, ""), "{arg}: {err}");
    }
}

#[test]
fn programs_get_only_the_variables_the_script_may_read() {
    let folder = Folder::new("variables");
    let script = |header: &str| {
        format!(
            "{header}// allow: exec printenv\nimport sys\n\
             pub fn main(names: List<String>) -> Result<Unit, String> {{\n    \
             for name in names {{\n        \
             sys.println(name + \"=\" + sys.exec(\"printenv\", [name], \"\")?.stdout.trim())\n    }}\n    \
             Ok(())\n}}\n"
        )
    };
    folder
        .write("none.mr", &script(""))
        .write("one.mr", &script("// allow: env FIRST\n"))
        .write("all.mr", &script("// allow: env *\n"));
    let run = |options: &[&str]| {
        let args = [
            &["run", "--accept", "critical"],
            options,
            &["FIRST", "SECOND"],
        ]
        .concat();
        let mut command = folder.prepared(TOOL, &args);
        let output = command.env("FIRST", "1").env("SECOND", "2").output();
        text(&output.unwrap())
    };
    assert_eq!(run(&["none.mr"]).1, "FIRST=\nSECOND=\n");
    assert_eq!(run(&["one.mr"]).1, "FIRST=1\nSECOND=\n");
    assert_eq!(run(&["all.mr"]).1, "FIRST=1\nSECOND=2\n");
    let blocked = run(&["--block", "env FIRST", "one.mr"]);
    assert_eq!(blocked.1, "FIRST=\nSECOND=\n", "{}", blocked.2);

    // The script never reads the variable itself, but people still have to see it.
    let (_, out, _) = folder.tool(&["show", "one.mr"]);
    assert!(
        out.contains("\"FIRST\"") && out.contains("one.mr:6"),
        "{out}"
    );

    folder.tool(&["build", "-o", "app", "one.mr"]);
    let mut app = folder.prepared(folder.0.join("app"), &["FIRST", "SECOND"]);
    let output = app.env("FIRST", "1").env("SECOND", "2").output().unwrap();
    assert_eq!(text(&output).1, "FIRST=1\nSECOND=\n");
}

#[test]
fn scripts_can_tell_that_an_agent_started_them() {
    let folder = Folder::new("agent-started");
    folder.write(
        "a.mr",
        "import besuch\npub fn main() -> Bool { besuch.agent() }\n",
    );
    assert_eq!(folder.run(&["a.mr"]).1, "false\n");
    assert_eq!(folder.agent(&["run", "a.mr"]).1, "true\n");
}

#[test]
fn built_apps_run_alone_with_fixed_permissions() {
    assert!(Path::new(RUNNER).is_file());
    let folder = Folder::new("build");
    folder
        .write(
            "src/p.mr",
            &format!(
                "// allow: read ./in\nimport words\n{PRINT}pub fn hi() -> String {{ words.hi() }}\n"
            ),
        )
        .write("src/words.mr", "pub fn hi() -> String { \"hi\" }\n")
        .write("in/a.txt", "A")
        .write("b.txt", "B");
    let (code, out, err) = folder.tool(&["build", "-o", "app", "src/p.mr"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("on    Read files     \"./in\""), "{out}");
    fs::remove_dir_all(folder.0.join("src")).unwrap();

    let app = folder.0.join("app");
    assert_eq!(text(&folder.command(&app, &["in/a.txt"])).1, "A\n");
    let (code, out, _) = text(&folder.command(&app, &["b.txt", "--allow", "read *"]));
    assert_eq!((code, out.as_str()), (1, ""));

    let (code, out, _) = folder.tool(&["show", "app"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("on    Read files     \"./in\"") && !out.contains("did not build"),
        "{out}"
    );
    let mut changed = fs::read(&app).unwrap();
    changed[100] ^= 1;
    fs::write(folder.0.join("fake"), changed).unwrap();
    assert!(folder.tool(&["show", "fake"]).1.contains("did not build"));

    folder
        .write("p.mr", "pub fn main() {}\n")
        .write("keep", "mine");
    assert_eq!(folder.tool(&["build", "-o", "keep", "p.mr"]).0, 2);
    assert_eq!(fs::read_to_string(folder.0.join("keep")).unwrap(), "mine");
}

#[test]
fn an_app_cannot_open_a_window_yet() {
    let folder = Folder::new("window-app");
    folder.write(
        "w.mr",
        "// allow: window\nimport window\npub fn main() {\n    \
         let _ = window.show(window.Board(title: \"\", columns: []))\n}\n",
    );
    let (code, _, err) = folder.tool(&["build", "w.mr"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("opens a window yet"), "{err}");
}

#[test]
fn exit_codes_and_results_reach_the_shell() {
    let folder = Folder::new("exit");
    for (body, code, out, err) in [
        ("() { sys.exit(7) }", 7, "", ""),
        ("() -> Int { 42 }", 0, "42\n", ""),
        (
            "() -> Result<Unit, String> { Err(\"no\") }",
            1,
            "",
            "  Error  no\n",
        ),
    ] {
        folder.write("e.mr", &format!("import sys\npub fn main{body}\n"));
        assert_eq!(
            folder.run(&["e.mr"]),
            (code, out.into(), err.into()),
            "{body}"
        );
    }
}

const REPORT: &str = "\
// allow: read args because it counts lines
// optional: exec echo because it adds a greeting
import besuch
import sys

pub fn main(args: List<String>) -> Result<Unit, String> {
    let hello = match sys.exec(\"echo\", [\"hello\"], \"\") {
        Ok(done) => done.stdout.trim(),
        Err(why) => why,
    }
    let on = besuch.allowed(\"exec echo\")
    sys.println(f\"{hello}, asked: {on}\")
    for path in args { sys.println(sys.read_text(path)?) }
    Ok(())
}
";

#[test]
fn a_blocked_part_fails_softly_and_the_rest_runs() {
    let folder = Folder::new("blocked");
    folder.write("r.mr", REPORT).write("a.txt", "A");
    assert_eq!(folder.run(&["r.mr", "a.txt"]).1, "hello, asked: true\nA\n");
    let (code, out, err) = folder.run(&["--block", "exec echo", "r.mr", "a.txt"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "`exec echo` is blocked, asked: false\nA\n");
    let (code, _, err) = folder.run(&["--block", "exec git", "r.mr"]);
    assert_eq!(code, 2);
    assert!(err.contains("does not ask for it"), "{err}");

    let (code, out, _) = folder.tool(&["build", "--block", "exec echo", "-o", "app", "r.mr"]);
    assert_eq!(code, 0);
    assert!(out.contains("off   Run program    \"echo\""), "{out}");
    let out = text(&folder.command(folder.0.join("app"), &["a.txt"])).1;
    assert_eq!(out, "`exec echo` is blocked, asked: false\nA\n");
}

#[test]
fn dangerous_scripts_wait_for_a_person() {
    let folder = Folder::new("levels");
    folder.write("r.mr", REPORT).write(
        "hello.mr",
        "import sys\npub fn main() { sys.println(\"hi\") }\n",
    );
    // Print-only scripts need no answer, and a pipe sees nothing but their output.
    assert_eq!(
        folder.tool(&["run", "hello.mr"]),
        (0, "hi\n".into(), String::new())
    );
    for options in [&["run"][..], &["run", "-y"], &["run", "--accept", "low"]] {
        let (code, out, err) = folder.tool(&[options, &["r.mr"]].concat());
        assert_eq!((code, out.as_str()), (2, ""), "{options:?}");
        assert!(
            err.contains("■■■■□  High")
                && err.contains("Not run.")
                && err.contains("--accept high"),
            "{err}"
        );
    }
    // Without the program it rates low, which --yes covers.
    let (code, _, err) = folder.tool(&["run", "-y", "--block", "exec echo", "r.mr"]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn writing_a_project_does_not_include_its_git_folder() {
    let folder = Folder::new("git");
    folder.write(".git/config", "old").write(
        "w.mr",
        "// allow: write ./\nimport sys\npub fn main(args: List<String>) -> Result<Unit, String> \
         { sys.write_text(args[0], \"new\") }\n",
    );
    assert_eq!(folder.run(&["w.mr", "a.txt"]).0, 0);
    assert_eq!(folder.run(&["w.mr", ".git/config"]).0, 1);
    assert_eq!(
        fs::read_to_string(folder.0.join(".git/config")).unwrap(),
        "old"
    );
}

#[test]
fn pipes_get_plain_text_from_the_kit() {
    let folder = Folder::new("kit");
    folder.write(
        "k.mr",
        "import sys\nimport ui\npub fn main() {\n    ui.status(\"working\")\n    \
         sys.println(ui.heading(\"Report\", \"2 files\"))\n    \
         sys.println(ui.bar(50, 4, \"done\"))\n    sys.println(f\"{ui.width()}\")\n}\n",
    );
    let expected = "  Report  2 files\n  ━━──  50% done\n80\n";
    assert_eq!(
        folder.tool(&["run", "k.mr"]),
        (0, expected.into(), String::new())
    );
    let colored = folder
        .prepared(TOOL, &["run", "k.mr"])
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR")
        .output()
        .unwrap();
    assert!(text(&colored).1.contains("\u{1b}[1mReport"));
}

#[test]
fn blocks_fit_together_and_wide_letters_keep_columns() {
    let folder = Folder::new("blocks");
    folder.write(
        "k.mr",
        "import sys\nimport ui\npub fn main() {\n    \
         let tree = ui.tree([ui.Node(label: \"src\", children: [ui.Node(label: \"日本.rs\"), \
         ui.Node(label: \"b\")])])\n    \
         sys.println(ui.beside([ui.panel(\"Files\", tree), ui.panel(\"\", ui.bullets([\"one\"]))]))\n    \
         sys.println(ui.changes(\"a\\nb\", \"a\\nc\", 1))\n}\n",
    );
    let expected = "  \
  ╭─ Files ────╮  ╭───────╮
  │ src        │  │ • one │
  │ ├─ 日本.rs │  ╰───────╯
  │ └─ b       │
  ╰────────────╯
  @@ -1,2 +1,2 @@
   a
  -b
  +c
";
    let (code, out, err) = folder.tool(&["run", "k.mr"]);
    assert_eq!((code, out.as_str()), (0, expected), "{err}");
}

#[test]
fn questions_need_permission_and_a_person() {
    let folder = Folder::new("questions");
    let body = "import sys\nimport ui\npub fn main() {\n    \
                let sure = ui.confirm(\"Go?\")\n    let one = ui.choose(\"Which?\", [\"a\"])\n    \
                sys.println(f\"{ui.live()} {sure:?} {one:?} {ui.key(-1):?}\")\n    ui.draw(\"frame\")\n}\n";
    folder.write("q.mr", body);
    let (code, _, err) = folder.run(&["q.mr"]);
    assert_eq!(code, 2);
    assert!(err.contains("// allow: stdin"), "{err}");
    folder.write("q.mr", &format!("// allow: stdin\n{body}"));
    let nobody = "false None None Some(\"nobody\")\n";
    assert_eq!(folder.run(&["q.mr"]), (0, nobody.into(), String::new()));
    // Someone who does not allow input is asked nothing either.
    let (code, out, _) = folder.run(&["--block", "stdin", "q.mr"]);
    assert_eq!((code, out.as_str()), (0, nobody));
}

#[test]
fn a_run_far_above_the_usual_time_says_so() {
    let folder = Folder::new("time");
    folder.write(
        "s.mr",
        "// allow: exec sleep\nimport sys\npub fn main(args: List<String>) -> Result<Unit, String> {\n    \
         let done = sys.exec(\"sleep\", args, \"\")?\n    sys.exit(done.code)\n    Ok(())\n}\n",
    );
    let (_, out, _) = folder.tool(&["show", "s.mr"]);
    assert!(out.contains("Not known before the first run."), "{out}");
    // `sys.exit(0)` is a success too. A failed run does not count.
    for time in ["0", "0", "wrong", "0"] {
        assert_eq!(folder.run(&["s.mr", time]).2, "", "{time}");
    }
    let (_, out, _) = folder.tool(&["show", "--json", "s.mr", "1"]);
    assert!(
        out.contains("\"earlier_runs\": 3") && out.contains("\"danger\": \"high\""),
        "{out}"
    );
    let (code, _, err) = folder.run(&["--stats", "s.mr", "2.4"]);
    assert_eq!(code, 0);
    assert!(
        err.contains("Still running after 2.")
            && err.contains("It usually takes under 0.1 s.")
            && err.contains("Took 2."),
        "{err}"
    );
}

#[test]
fn an_agent_cannot_raise_its_limit() {
    let folder = Folder::new("agent");
    folder.write("a.txt", "A").write("r.mr", REPORT);
    // Low danger is fine, with or without a flag. The optional program would make it high, so
    // it starts switched off.
    for options in [&["run"][..], &["run", "--accept", "critical"]] {
        let (code, out, err) = folder.agent(&[options, &["r.mr", "a.txt"]].concat());
        assert_eq!(code, 0, "{err}");
        assert!(out.ends_with("A\n"), "{out}");
    }
    for options in [
        &["run"][..],
        &["run", "-y"],
        &["run", "--accept", "critical"],
        &["run", "--review"],
        &["build"],
    ] {
        let args = [options, &["--allow", "exec echo", "r.mr"]].concat();
        let (code, out, err) = folder.agent(&args);
        assert_eq!((code, out.as_str()), (2, ""), "{options:?}");
        assert!(
            err.contains("AI_AGENT is set") && err.contains("echo"),
            "{err}"
        );
    }
    assert!(!folder.0.join("r").exists());
    // Nothing an agent did counts as the person's answer.
    assert!(!folder.0.join("data/besuch/approvals").exists());
}

#[test]
fn an_agent_with_a_terminal_cannot_answer_for_the_person() {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use std::io::IsTerminal as _;

    let folder = Folder::new("agent-terminal");
    folder.write("r.mr", &REPORT.replace("optional: exec", "allow: exec"));
    for args in [&["run", "r.mr"][..], &["run", "--review", "r.mr"]] {
        // Some agent programs run every command in a terminal of its own.
        let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&ours).unwrap();
        unlockpt(&ours).unwrap();
        let name = ptsname(&ours, Vec::new()).unwrap();
        let theirs = fs::File::options()
            .read(true)
            .write(true)
            .open(name.to_str().unwrap())
            .unwrap();
        assert!(theirs.is_terminal());
        let mut child = folder
            .prepared(TOOL, args)
            .env("AI_AGENT", "test")
            .stdin(theirs.try_clone().unwrap())
            .stdout(theirs.try_clone().unwrap())
            .stderr(theirs)
            .spawn()
            .unwrap();
        // A question would wait for this for ever.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if std::time::Instant::now() > end {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("Besuch asked the agent");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(code, Some(2), "{args:?}");
        drop(ours);
    }
    assert!(!folder.0.join("data/besuch/approvals").exists());
}

#[test]
fn the_person_sets_the_limit_for_agents() {
    let folder = Folder::new("agent-limit");
    folder.write("r.mr", REPORT);
    let settings = "config/besuch/settings.toml";
    folder.write(settings, "agent-limit = \"high\"\n");
    let high = ["--allow", "exec echo", "r.mr"];
    assert_eq!(folder.agent(&[&["run"][..], &high].concat()).0, 0);
    // A flag can still lower it.
    let lower = [&["run", "--accept", "low"][..], &high].concat();
    assert_eq!(folder.agent(&lower).0, 2);
    folder.write(settings, "agent-limit = \"harmless\"\n");
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
    // A typing mistake must not fall back to a limit the person did not choose.
    folder.write(settings, "agent-limit = harmless\n");
    let (code, _, err) = folder.agent(&["run", "r.mr"]);
    assert_eq!(code, 2);
    assert!(err.contains("settings.toml: line 1"), "{err}");
    // The setting is about agents only.
    assert_eq!(folder.run(&["r.mr"]).0, 0);
}

/// A stand-in for the window program beside a copy of Besuch. It keeps the question it got.
#[cfg(unix)]
fn with_window(folder: &Folder, answers: &str, settings: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let besuch = folder.0.join("bin/besuch");
    folder.write(
        "bin/besuch-window",
        &format!(
            "#!/bin/sh\nread -r question\nprintf '%s\\n' \"$1 $question\" > asked\n{answers}\n"
        ),
    );
    let window = folder.0.join("bin/besuch-window");
    fs::set_permissions(&window, fs::Permissions::from_mode(0o755)).unwrap();
    fs::copy(TOOL, &besuch).unwrap();
    // A program that another test starts right now can hold these new files open for a moment,
    // and Linux does not run a file that is open for writing.
    for program in [&besuch, &window] {
        while let Err(err) = folder.prepared(program, &["--version"]).output() {
            assert_eq!(err.kind(), std::io::ErrorKind::ExecutableFileBusy, "{err}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let _ = fs::remove_file(folder.0.join("asked"));
    folder.write("config/besuch/settings.toml", settings);
    folder.write("r.mr", &REPORT.replace("optional: exec", "allow: exec"));
    besuch
}

#[cfg(unix)]
const SHOWN: &str = "echo '{\"event\":\"shown\"}'; ";
#[cfg(unix)]
const RUN: &str = "echo '{\"event\":\"run\",\"seen\":0}'; read -r next";

/// The code of `run r.mr`, its messages and the question in the window, if there was one.
#[cfg(unix)]
fn windowed(folder: &Folder, besuch: &Path, agent: bool) -> (i32, String, Option<String>) {
    let mut command = folder.prepared(besuch, &["run", "r.mr", "r.mr"]);
    command.env_remove("SSH_CONNECTION");
    if agent {
        command.env("AI_AGENT", "test");
    }
    let (code, _, err) = text(&command.output().unwrap());
    let asked = folder.0.join("asked");
    let question = fs::read_to_string(&asked).ok();
    let _ = fs::remove_file(asked);
    (code, err, question)
}

#[test]
#[cfg(unix)]
fn a_window_asks_the_person_and_no_agent() {
    for (name, answers, expected) in [
        ("run", format!("{SHOWN}{RUN}"), 0),
        ("closed", String::from(SHOWN), 1),
        // Nobody saw a question, and there is no terminal to ask in.
        ("no-screen", String::new(), 2),
        ("unseen", String::from(RUN), 2),
    ] {
        let folder = Folder::new(&format!("window-{name}"));
        let besuch = with_window(&folder, &answers, "ask = \"window\"\n");
        let (code, err, question) = windowed(&folder, &besuch, true);
        assert_eq!((code, question), (2, None), "{name}: {err}");
        let (code, err, question) = windowed(&folder, &besuch, false);
        assert_eq!(code, expected, "{name}: {err}");
        let question = question.unwrap();
        assert!(question.starts_with("ask {"), "{question}");
        assert!(question.contains("\"agent\":null"), "{question}");
    }
}

#[test]
#[cfg(unix)]
fn an_agent_gets_a_window_only_if_the_person_wants_that() {
    let setting = "agent-ask = \"window\"\n";
    let folder = Folder::new("agent-window-yes");
    let besuch = with_window(&folder, &format!("{SHOWN}{RUN}"), setting);
    let (code, err, question) = windowed(&folder, &besuch, true);
    assert_eq!(code, 0, "{err}");
    let question = question.unwrap();
    assert!(question.contains("\"agent\":\"r.mr\""), "{question}");
    // The answer counts until the code changes, as it does for every way to ask for an agent.
    assert_eq!(windowed(&folder, &besuch, true).2, None);
    folder.write(
        "r.mr",
        &(REPORT.replace("optional: exec", "allow: exec") + "\n// more\n"),
    );
    assert!(windowed(&folder, &besuch, true).2.is_some());

    for (name, answers, expected) in [("no", SHOWN, 1), ("no-screen", RUN, 2)] {
        let folder = Folder::new(&format!("agent-window-{name}"));
        let besuch = with_window(&folder, answers, setting);
        let (code, err, question) = windowed(&folder, &besuch, true);
        assert_eq!(code, expected, "{name}: {err}");
        assert!(question.is_some() && err.contains("Not run."), "{err}");
        assert!(windowed(&folder, &besuch, true).2.is_some(), "{name}");
    }
}

#[test]
fn an_agent_may_run_what_the_person_approved_until_it_changes() {
    let folder = Folder::new("agent-approved");
    folder.write("r.mr", REPORT);
    let facts = folder.tool(&["show", "--json", "r.mr"]).1;
    let hash = facts
        .split_once("\"hash\": \"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .unwrap()
        .0;
    let id = folder.0.join("r.mr").canonicalize().unwrap();
    let approval = Approval {
        hash: hash.to_owned(),
        level: Level::High,
        decision: Decision {
            allowed: Permissions::from_lines("read args\nexec echo").unwrap(),
            blocked: Permissions::from_lines("").unwrap(),
        },
    };
    Approvals::at(folder.0.join("data/besuch/approvals"))
        .save(&id.display().to_string(), &approval)
        .unwrap();
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 0);
    assert_eq!(
        folder.agent(&["build", "--allow", "exec echo", "r.mr"]).0,
        0
    );
    // The person may edit their own script without a new question. An agent may not.
    folder.write("r.mr", &format!("{REPORT}\n// edited\n"));
    assert_eq!(folder.tool(&["run", "r.mr"]).0, 0);
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
}

/// What the command prints when an agent program starts it and sends `input`.
fn sent(folder: &Folder, args: &[&str], input: &str) -> String {
    let mut child = folder
        .prepared(TOOL, args)
        .env("AI_AGENT", "test")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(input.as_bytes()).unwrap();
    drop(pipe);
    let (code, out, _) = text(&child.wait_with_output().unwrap());
    assert_eq!(code, 0);
    out
}

/// What Claude Code would run after a yes, with the text it shows, or `None` without a question.
fn claude_asks(folder: &Folder, mode: &str, command: &str) -> Option<(String, String)> {
    let request = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "permission_mode": mode,
        "cwd": folder.0,
        "tool_input": {"command": command, "timeout": 5000},
    });
    let out = sent(folder, &["hook", "claude-code"], &request.to_string());
    // Cursor runs these hooks too, and may answer the question without showing it.
    let mut cursor = request;
    cursor["cursor_version"] = "2026.12.29".into();
    let silent = sent(folder, &["hook", "claude-code"], &cursor.to_string());
    assert_eq!(silent, "");
    if out.is_empty() {
        return None;
    }
    let answer: serde_json::Value = serde_json::from_str(&out).unwrap();
    let answer = &answer["hookSpecificOutput"];
    assert_eq!(answer["permissionDecision"], "ask");
    assert_eq!(answer["updatedInput"]["timeout"], 5000);
    let field = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    Some((
        field(&answer["updatedInput"]["command"]),
        field(&answer["permissionDecisionReason"]),
    ))
}

/// Run a changed command as Claude Code does after a yes.
fn yes(folder: &Folder, command: &str) -> i32 {
    let words: Vec<_> = command.split(' ').skip(1).collect();
    folder.agent(&words).0
}

#[test]
fn a_yes_in_claude_code_counts_for_the_code_that_was_shown() {
    let folder = Folder::new("hook");
    let greedy = REPORT.replace("optional: exec", "allow: exec");
    folder.write("r.mr", &greedy);
    let (command, shown) = claude_asks(&folder, "default", "besuch run r.mr").unwrap();
    assert!(command.starts_with("besuch run --ticket ") && command.ends_with(" r.mr"));
    for part in ["Run program", "Danger: high", "Worst case", "limit is low"] {
        assert!(shown.contains(part), "{shown}");
    }
    // Asking changes nothing. Neither does a ticket the agent made up, or read from the disk.
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
    let ticket = command.split(' ').nth(3).unwrap();
    for file in fs::read_dir(folder.0.join("data/besuch/tickets")).unwrap() {
        let file = file.unwrap();
        let text = fs::read_to_string(file.path()).unwrap();
        assert!(!text.contains(ticket), "{text}");
        let guess = text.split(' ').next().unwrap();
        assert_eq!(folder.agent(&["run", "--ticket", guess, "r.mr"]).0, 2);
    }
    // A yes covers later runs too, until the code changes.
    assert_eq!(yes(&folder, &command), 0);
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 0);
    assert_eq!(claude_asks(&folder, "default", "besuch run r.mr"), None);
    folder.write("r.mr", &format!("{greedy}// edited\n"));
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
    assert_eq!(yes(&folder, &command), 2, "a ticket works once");

    // The code may also change between the question and the run, or the agent may ask for more.
    let (command, _) = claude_asks(&folder, "default", "besuch run r.mr").unwrap();
    folder.write("r.mr", &greedy.replace("hello", "bye"));
    assert_eq!(yes(&folder, &command), 2);
    let (command, _) = claude_asks(&folder, "default", "besuch run r.mr").unwrap();
    let ticket = command.split(' ').nth(3).unwrap();
    let wider = ["run", "--ticket", ticket, "--allow", "exec sh", "r.mr"];
    assert_eq!(folder.agent(&wider).0, 2);
    folder.write("other.mr", &greedy);
    let (command, _) = claude_asks(&folder, "default", "besuch run r.mr").unwrap();
    assert_eq!(yes(&folder, &command.replace(" r.mr", " other.mr")), 2);
}

#[test]
fn claude_code_asks_only_when_a_yes_helps() {
    let folder = Folder::new("hook-silent");
    let greedy = REPORT.replace("optional: exec", "allow: exec");
    folder
        .write("in/r.mr", &greedy)
        .write("low.mr", REPORT)
        .write("critical.mr", &greedy.replace("exec echo", "exec sh"));
    let ask = |mode: &str, command: &str| claude_asks(&folder, mode, command).is_some();
    assert!(ask("default", "cd in && besuch run r.mr 2>&1 | head -5"));
    assert!(ask("acceptEdits", "besuch run in/r.mr"));
    // Nobody may be there to answer.
    assert!(!ask("bypassPermissions", "besuch run in/r.mr"));
    for command in [
        "ls",
        "besuch run low.mr",
        "besuch run missing.mr",
        "besuch run $SCRIPT",
        // Too dangerous for a single key press.
        "besuch run critical.mr",
    ] {
        assert!(!ask("default", command), "{command}");
    }
    // A mistake in the settings must not block every command, which code 2 would do.
    assert_eq!(folder.tool(&["hook", "other"]).0, 1);
}

#[test]
fn a_yes_in_pi_counts_once() {
    let folder = Folder::new("pi");
    folder.write("r.mr", &REPORT.replace("optional: exec", "allow: exec"));
    let request = serde_json::json!({"command": "besuch run r.mr", "folder": folder.0});
    let answer = sent(&folder, &["hook", "pi"], &request.to_string());
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert!(answer["text"].as_str().unwrap().contains("Danger: high"));
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
    assert_eq!(yes(&folder, answer["command"].as_str().unwrap()), 0);
    assert_eq!(sent(&folder, &["hook", "pi"], &request.to_string()), "");
    assert_eq!(sent(&folder, &["hook", "pi"], "{}"), "");
}

#[test]
fn an_answer_through_the_tool_server_counts_for_later_runs() {
    let folder = Folder::new("mcp");
    let greedy = REPORT.replace("optional: exec", "allow: exec");
    folder
        .write("r.mr", &greedy)
        .write("critical.mr", &greedy.replace("exec echo", "exec sh"));
    let ask = |script: &str, answer: &str| {
        let messages = [
            serde_json::json!({"id": 0, "method": "initialize",
                "params": {"capabilities": {"elicitation": {}}}}),
            serde_json::json!({"id": 1, "method": "tools/call", "params": {"name": "ask_person",
                "arguments": {"folder": folder.0, "args": [script]}}}),
            serde_json::json!({"id": "besuch-1",
                "result": {"action": "accept", "content": {"answer": answer}}}),
        ];
        let lines = messages.map(|message| format!("{message}\n")).concat();
        sent(&folder, &["mcp"], &lines)
    };
    assert!(ask("r.mr", "yes").contains("did not say yes"));
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);
    assert!(ask("r.mr", "run").contains("The person said yes"));
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 0);
    assert!(ask("r.mr", "run").contains("Agents may run this"));
    folder.write("r.mr", &format!("{greedy}// edited\n"));
    assert_eq!(folder.agent(&["run", "r.mr"]).0, 2);

    // Here the person types a word, so critical danger can be asked about too.
    assert!(ask("critical.mr", "run").contains("Danger: critical"));
    assert!(ask("missing.mr", "run").contains(r#""isError":true"#));
}

#[test]
fn setup_changes_only_its_own_part() {
    let folder = Folder::new("setup");
    // The shell writes the programs, so that no other test holds them open when they start.
    let programs = r#"mkdir bin && cd bin && touch claude pi agy && cat > codex <<'END' && chmod +x codex
#!/bin/sh
echo "$@" >> "$HOME/codex.log"
case "$2" in
    add) touch "$HOME/added" ;;
    get) test -e "$HOME/added" ;;
    remove) rm "$HOME/added" ;;
esac
END"#;
    assert_eq!(text(&folder.command("/bin/sh", &["-c", programs])).0, 0);
    let bin = folder.0.join("bin");
    let tool = Path::new(TOOL).parent().unwrap();
    let path = |parts: &[&Path]| std::env::join_paths(parts).unwrap();
    let full = path(&[&bin, tool, Path::new("/usr/bin"), Path::new("/bin")]);
    let setup = |path: &std::ffi::OsStr, args: &[&str]| {
        let mut command = folder.prepared(TOOL, &[&["setup"], args].concat());
        for variable in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "PI_CODING_AGENT_DIR"] {
            command.env_remove(variable);
        }
        text(
            &command
                .env("HOME", &folder.0)
                .env("PATH", path)
                .output()
                .unwrap(),
        )
    };
    let read = |name: &str| fs::read_to_string(folder.0.join(name)).unwrap();

    // The settings are a link into another folder, as dotfile managers make them.
    let before = "{\n  \"theme\": \"dark\",\n  \"model\": \"opus\"\n}\n";
    folder.write("dotfiles/claude.json", before);
    fs::create_dir(folder.0.join(".claude")).unwrap();
    let link = folder.0.join(".claude/settings.json");
    std::os::unix::fs::symlink("../dotfiles/claude.json", &link).unwrap();

    let (code, out, _) = setup(&full, &[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("besuch setup claude-code codex pi antigravity"),
        "{out}"
    );
    let all = ["claude-code", "codex", "pi", "antigravity"];
    assert_eq!(setup(&full, &all).0, 0);
    assert!(link.is_symlink());
    let after = read("dotfiles/claude.json");
    assert!(after.starts_with("{\n  \"theme\": \"dark\",\n  \"model\": \"opus\",\n"));
    assert!(after.contains("besuch hook claude-code"));
    let antigravity = ".gemini/antigravity-cli/settings.json";
    let rule = format!("read_file({})", folder.0.join("data/besuch").display());
    assert!(read(antigravity).contains(&rule));
    assert!(read("codex.log").contains("mcp add besuch -- besuch mcp"));
    assert!(read(".pi/agent/extensions/besuch.ts").contains("ctx.ui.select"));

    let (_, out, _) = setup(&full, &all);
    assert_eq!(out.matches("already set up").count(), 4, "{out}");
    assert_eq!(read("dotfiles/claude.json"), after);
    assert!(!setup(&full, &[]).1.contains("Set up with"));

    assert_eq!(setup(&full, &[&["--remove"], &all[..]].concat()).0, 0);
    assert_eq!(read("dotfiles/claude.json"), before);
    assert!(!folder.0.join(".pi/agent/extensions/besuch.ts").exists());
    assert_eq!(read(antigravity), "{}\n");
    assert!(!folder.0.join("added").exists());

    // Files that Besuch does not understand or did not write stay as they are.
    folder.write("dotfiles/claude.json", "{ // mine\n}");
    assert_eq!(setup(&full, &["claude-code"]).0, 2);
    assert_eq!(read("dotfiles/claude.json"), "{ // mine\n}");
    folder.write(".pi/agent/extensions/besuch.ts", "// mine");
    assert_eq!(setup(&full, &["pi"]).0, 2);
    assert_eq!(setup(&full, &["--remove", "pi"]).0, 0);
    assert_eq!(read(".pi/agent/extensions/besuch.ts"), "// mine");

    assert_eq!(setup(&full, &["cursor"]).0, 2);
    assert_eq!(setup(&full, &["--remove"]).0, 2);
    assert_eq!(setup(&path(&[tool]), &["codex"]).0, 2, "not installed");
    assert_eq!(setup(&path(&[&bin]), &["pi"]).0, 2, "besuch is not on PATH");
}
