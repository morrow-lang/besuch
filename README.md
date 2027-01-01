<p align="center"><img src="assets/header.png" alt="Besuch. A sheet of paper with a suitcase waves at three doors. One is open." width="860"></p>

<p align="center">Run a script from GitHub and choose what it may do on your computer.</p>

<p align="center">
  <a href="https://github.com/morrow-lang/besuch/releases/latest"><img src="https://img.shields.io/github/v/release/morrow-lang/besuch" alt="Latest release"></a>
  <a href="https://github.com/morrow-lang/besuch/actions/workflows/ci.yml"><img src="https://github.com/morrow-lang/besuch/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/morrow-lang/besuch" alt="MIT license"></a>
</p>

<p align="center"><a href="https://besuch.nheer.io/#demo">Try the demo</a> · <a href="#install">Install</a> · <a href="#write-your-own-script">Write a script</a> · <a href="#limits">Limits</a> · <a href="https://besuch.nheer.io/changelog">Changelog</a></p>

Before a script starts, Besuch shows which files, variables and programs it wants, and rates how dangerous that is. You can switch off any part. If you like the script, turn it into a single file that runs without anything else installed.

```sh
besuch run github.com/morrow-lang/besuch/examples/report.mr README.md
```

<p align="center"><img src="assets/prompt.png" alt="Besuch asks before it runs report.mr. Reading files is on, running git is optional and off. The danger is low. It can’t go online, run programs, change files or read others. Don’t run is selected, with Run below it." width="860"></p>

Move with the arrow keys and choose **Run** or **Don’t run**. Press <kbd>Space</kbd> on a permission to switch it and watch the rating change. If you turn on `git` here, the danger goes from low to high. The line with what the script can’t do disappears, because Besuch cannot limit `git`.

*Besuch* is German for a visit. The script comes in as your guest, and you decide which doors stay open.

## Install

For Linux and macOS, on x86-64 and ARM64.

**Homebrew**

```sh
brew install niklas-heer/tap/besuch
```

**Omarchy**, after [adding the `[nheer]` repository](https://packages.nheer.io/#arch)

```sh
omarchy pkg add besuch
```

**Arch Linux**, with the same repository

```sh
sudo pacman -Syu nheer/besuch
```

**Nix**

```sh
nix run github:morrow-lang/besuch
```

You can also [download an archive](https://github.com/morrow-lang/besuch/releases/latest), unpack it and move `besuch` and `besuch-window` into the same folder on your `PATH`.

## Run a script

A script is a file, a folder with a `main.mr`, or a GitHub address such as `github.com/owner/repo/tool.mr@v1.0`. Everything after the script's name goes to the script.

```sh
besuch show github.com/owner/repo/tool.mr   # look without running it
besuch run github.com/owner/repo/tool.mr    # choose, then run
besuch run --review ./tool.mr               # change earlier choices
```

Besuch remembers your choices. It asks again when a script from GitHub changes, or when a local script wants more than before. Optional access starts switched off for scripts from GitHub.

### Danger levels

The rating looks only at what the script could reach. It ignores what the author says.

| Level | Example | To run it |
| --- | --- | --- |
| Harmless | Prints text | Nothing, it just runs |
| Low | Reads files you name | Choose **Run**, or press <kbd>y</kbd> |
| Medium | Changes files in a project, reads your keys | Choose **Run**, or press <kbd>y</kbd> |
| High | Starts another program such as `git` | Choose **Run** |
| Critical | Could take over your account, for example through shell settings | Type `run` |

The question fits into a low terminal too: each permission then takes one line. Set `BESUCH_PLAIN=1` for a version in plain sentences that works with a screen reader.

### Ask in a window

Besuch can ask in a window instead of the terminal. Write this line into `~/.config/besuch/settings.toml`:

```toml
ask = "window"
```

<p align="center"><img src="assets/window.png" alt="A window asks: Run report.mr? Reading files and running git are both on. The danger is high, because git can start and Besuch cannot limit it. Below are the buttons Don’t run and Run." width="600"></p>

The window follows the same rules. Critical danger still needs the word `run`. If no window can open, for example over SSH, Besuch asks in the terminal. `ask = "terminal"` is the default.

### How long it takes

Besuch measures every successful run on your computer. `besuch show` and the question before a run tell you the usual time once there is one. If a run takes three times as long as the slowest one before, and at least two seconds longer, you get a note:

```text
  Note  Still running after 12 s. It usually takes 1.1 s. Press Ctrl+C to stop it.
```

This starts after three runs. Time spent waiting for your answer does not count. `besuch run --stats` prints the time, the memory and how much of the work limit a run used, which helps when you write a script.

### Without questions

In scripts and CI there is nobody to ask. Set the permissions on the command line:

```sh
besuch run --accept low --block "exec git" report.mr README.md
```

`--accept` takes the highest level you want to run without a question. If the script is more dangerous, Besuch prints its permissions and exits with code 2.

`besuch show --json report.mr README.md` prints the permissions, the danger and the usual time for another program or a coding agent.

### Coding agents

Agents such as Claude Code and Codex can run scripts with Besuch, but they cannot approve them. An agent may run a script up to low danger. Above that, Besuch refuses, tells the agent why, and asks for you. `--accept` cannot raise the limit.

To let an agent run a more dangerous script, run it once in your own terminal and answer the question. After that, the agent can run it with the same access until the code changes. This also holds for scripts on your computer, because an agent could edit them.

Claude Code, Codex and pi can also ask you right in the session, whether a skill or the agent itself wants to run the script. Antigravity can use what you approved in your own terminal. Connect them once:

```sh
besuch setup                        # what is installed, and what is connected
besuch setup claude-code codex pi   # name the ones you use
```

Restart the agent program afterwards. `besuch setup --remove codex` disconnects it again. The question looks like this:

```text
Besuch: report.mr wants more than agents may do.
Danger: high. It can start git, which Besuch cannot limit.
Worst case: It could delete your files or send them to someone.
Yes lets agents run it with this access until its code changes. Their limit is low.
- Run program "git" (report.mr:15). Author: “it shows who changed each file last”
- Read files: files named on the command line (report.mr:49). Author: “it counts lines in these files”
```

| Program | How it asks | What `setup` changes |
| --- | --- | --- |
| Claude Code | Before the command runs | One hook in `~/.claude/settings.json` |
| Codex | After Besuch refused, through a tool. You type `run` for high or critical danger. | One MCP server, added with `codex mcp add` |
| pi | Before the command runs | The extension `~/.pi/agent/extensions/besuch.ts` |
| Antigravity | It cannot ask safely. Approve the script in your own terminal. | Two rules in `~/.gemini/antigravity-cli/settings.json`, so its sandbox can read what you approved |

If you also allow `Bash(besuch run *)` in the permissions of Claude Code, scripts below your limit run without any question from it.

Besuch refuses instead of asking when nobody may be there to answer, such as in Claude Code's bypass mode. Claude Code and pi also cannot ask about critical danger, or about a command with variables or other parts that the shell fills in. Then use your own terminal.

In Cursor, always use your own terminal too. Cursor and Antigravity have a mode that answers such questions for you, and Besuch cannot see that it is switched on. The limit applies there and in every other program that Besuch recognizes.

To change the limit, write one line into `~/.config/besuch/settings.toml`:

```toml
agent-limit = "medium"
```

It takes the levels from the table above. `harmless` is the strictest. The limit does not affect you.

To let Besuch ask you in a window while the agent works, add this line:

```toml
agent-ask = "window"
```

When an agent wants to run a script above the limit, a window shows what it wants and which arguments it chose. Your yes counts until the code changes. The window closes when the agent gives up waiting. Leave this off if your agent can control the mouse or keyboard, because it could then answer for you.

Your own terminal means one that you opened, not one inside the agent program. Besuch never asks in a terminal where an agent could answer.

Besuch recognizes an agent by variables that the agent's program sets, such as `AI_AGENT`. The limit is no cage: an agent that can run any command can clear those variables, change the settings file or skip Besuch altogether.

## Write your own script

Scripts are written in [Morrow](https://morrow-lang.org), a small typed language. List what the script needs in its first lines:

```morrow
// allow: read args because it counts lines in these files
// optional: exec git because it shows who changed each file last

import besuch
import sys
import ui

pub fn main(args: List<String>) -> Result<Unit, String> {
    let names = besuch.allowed("exec git")
    ...
}
```

Use `optional` for parts the script can work without. If someone switches a part off, the call returns an ordinary error. `besuch.allowed` tells you in advance.

| Rule | Gives access to |
| --- | --- |
| `read <path>`, `write <path>` | A file, or everything in a folder. `args` means the files named on the command line. |
| `env <NAME>` | One environment variable, also for the programs the script starts |
| `exec <program>` | Starting one program |
| `stdin` | Piped or typed input |
| `clock` | The current time |
| `window` | Opening a window |

A program that the script starts gets `PATH` and the variables the script may read, and nothing else. Many programs look for your login in the home folder, so they also need `env HOME`:

```morrow
// allow: env HOME because gh looks for your login there
// allow: exec gh because it lists your pull requests
```

`*` in place of a path or name means all of them. Besuch works out what the code can reach, including helper functions and imported files, and refuses a script that can do more than it lists.

### Make it look good

The `ui` module has the parts of a good command line tool. They fit the terminal's width and colors, and turn into plain text in a pipe.

<p align="center"><img src="assets/kit.png" alt="Blocks of the ui module: a framed table with colored labels, a table with sparklines, a bar chart, a list of steps, two panels side by side with a file tree and a list, and a colored diff." width="860"></p>

| Kind | Functions |
| --- | --- |
| Text blocks | `heading` `paragraph` `bullets` `facts` `table` `grid` `tree` `steps` `chart` `sparkline` `bar` `changes` `notice` `overview` |
| Layout | `panel` `beside` `measure` `fit` |
| Text styles | `strong` `quiet` `accent` `paint` `badge` |
| Questions | `choose` `choose_many` `confirm` `ask` |
| Live screens | `draw` `key` `menu` `tabs` `keys` `status` |

```morrow
let branches = ["main", "feature/kit", "fix/license"]
if let Some(at) = ui.choose("Which branch?", branches) {
    sys.println(branches[at])
}
```

Some coding agents run commands in a terminal of their own and could answer a question there. If only a person should decide, stop when `besuch.agent()` is true.

Questions and keys need `// allow: stdin`. Besuch draws the questions itself and gives the script only the answer. They go to standard error, so the script's output can still go into a pipe. When nobody is there to answer, a question returns `None`.

A live screen draws a frame, waits for a key and draws the next frame:

```morrow
while true {
    ui.draw(ui.panel("Files", ui.menu(names, active, 10)))
    match ui.key(-1).unwrap_or("nobody") {
        "up" => { active = (active - 1).max(0) }
        "down" => { active = (active + 1).min(names.len() - 1) }
        "q" | "nobody" => { break }
        _ => {}
    }
}
```

Run [`examples/gallery.mr`](examples/gallery.mr) to see every block and [`examples/browse.mr`](examples/browse.mr) for a file browser. [`examples/report.mr`](examples/report.mr) is a complete small tool. [`src/ui.mr`](src/ui.mr) explains every function.

### Open a window

The `window` module shows a board with cards. People sort them with the mouse, or with the arrow keys and numbers. Your script gets every move and decides what it means.

<p align="center"><img src="assets/board.png" alt="A window with four columns: Inbox, Reply, Waiting and Done. Cards with invented emails lie in them, and one is open at the side." width="860"></p>

```morrow
// allow: window because it shows the board

let mut board = window.Board(title: "Email triage", columns: columns)
while let Some(event) = window.show(board) {
    board = match event {
        window.Event::Moved(card, column, position) => window.place(board, card, column, position),
        ...
    }
}
```

`show` returns `None` once the window is closed. Run [`examples/board.mr`](examples/board.mr) to try it. [`src/window.mr`](src/window.mr) explains every part. A board is the only kind of window so far.

## Turn a script into an app

```sh
besuch build -o report report.mr
./report README.md
```

The app is one file of about 1 MB on Linux. It has the permissions listed in the script, and nobody can widen them later. `besuch show ./report` prints them.

## Limits

- Besuch shows what a script could do. A script can still misuse the access you give it.
- A program that a script starts can do anything you can do. That is why it rates high.
- Scripts have no network access yet.
- A script stops after about 3 seconds of pure calculation on a fast laptop, or when it uses 256 MB of memory. A live screen gets a new allowance after each wait for a key.
- Besuch cannot tell how long a script takes before its first run, because that depends on your files and on the programs it starts.
- Running a script from GitHub needs a connection each time. GitHub allows 60 lookups an hour without an account.
- The connection to GitHub uses TLS without post-quantum key exchange for now.
- Windows on the screen need `besuch-window` beside `besuch`. On Linux, that program needs glibc 2.35 or newer and X11 or Wayland.
- `besuch build` cannot make an app from a script that opens a window yet.
- There is no version for Microsoft Windows yet.

## Development

You need Rust, [mise](https://mise.jdx.dev), Node.js 24 and [vrdx](https://github.com/niklas-heer/vrdx).

```sh
mise run check   # formatting, lints, tests, decision records
mise run dist    # the release command in dist/
mise run site    # build and test the website
mise run ci      # the same checks as on GitHub, in containers
```

[AGENTS.md](AGENTS.md) has the rules for changes, [decisions/](decisions) the reasons behind the design, and [docs/releasing.md](docs/releasing.md) the steps for a release. Besuch is available under the [MIT license](LICENSE).
