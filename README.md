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

<p align="center"><img src="assets/prompt.png" alt="Besuch asks before it runs report.mr. Reading files is on, running git is optional and off. The danger is low." width="860"></p>

Press <kbd>Space</kbd> to switch a permission and watch the rating change. If you turn on `git` here, the danger goes from low to high, and Besuch asks you to type `run` instead of pressing <kbd>y</kbd>.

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

You can also [download an archive](https://github.com/morrow-lang/besuch/releases/latest), unpack it and move `besuch` into a folder on your `PATH`.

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
| Low | Reads files you name | <kbd>y</kbd> |
| Medium | Changes files in a project, reads your keys | <kbd>y</kbd> |
| High | Starts another program such as `git` | Type `run` |
| Critical | Could take over your account, for example through shell settings | Type `run` |

### Without questions

In scripts and CI there is nobody to ask. Set the permissions on the command line:

```sh
besuch run --accept low --block "exec git" report.mr README.md
```

`--accept` takes the highest level you want to run without a question. If the script is more dangerous, Besuch prints its permissions and exits with code 2.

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
| `env <NAME>` | One environment variable |
| `exec <program>` | Starting one program |
| `stdin` | Piped or typed input |
| `clock` | The current time |

`*` in place of a path or name means all of them. Besuch works out what the code can reach, including helper functions and imported files, and refuses a script that can do more than it lists.

The `ui` module draws tables, progress and help screens that fit the terminal's width and colors. See [`examples/report.mr`](examples/report.mr) for a complete script and [`src/ui.mr`](src/ui.mr) for everything in the module.

## Turn a script into an app

```sh
besuch build -o report report.mr
./report README.md
```

The app is one file of about 0.8 MB on Linux. It has the permissions listed in the script, and nobody can widen them later. `besuch show ./report` prints them.

## Limits

- Besuch shows what a script could do. A script can still misuse the access you give it.
- A program that a script starts can do anything you can do. That is why it rates high.
- Scripts have no network access yet.
- A script stops after about 5 seconds of pure calculation, or when it uses 256 MB of memory.
- Running a script from GitHub needs a connection each time. GitHub allows 60 lookups an hour without an account.
- The connection to GitHub uses TLS without post-quantum key exchange for now.
- There is no Windows version yet.

## Development

You need Rust, [mise](https://mise.jdx.dev), Node.js 24 and [vrdx](https://github.com/niklas-heer/vrdx).

```sh
mise run check   # formatting, lints, tests, decision records
mise run dist    # the release command in dist/
mise run site    # build and test the website
mise run ci      # the same checks as on GitHub, in containers
```

[AGENTS.md](AGENTS.md) has the rules for changes, [decisions/](decisions) the reasons behind the design, and [docs/releasing.md](docs/releasing.md) the steps for a release. Besuch is available under the [MIT license](LICENSE).
