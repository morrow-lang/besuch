# morrow-tool

Run a small script from GitHub after reading what it can do on your computer. If you want to keep it, turn it into one file that runs without anything else installed.

Scripts are written in [Morrow](https://morrow-lang.org), a small typed language. This is a local prototype, and `morrow-tool` is a placeholder name.

```text
$ morrow-tool run --allow 'read args' github.com/morrow-lang/morrow/examples/sys_tool.mr Cargo.toml
github.com/morrow-lang/morrow/examples/sys_tool.mr@a819dada78 can:
  print text
  read files: files and folders you name
It cannot use the network, change files, read environment variables, run other programs, read what you pipe or type in.

Run it? [y/N]
```

## Commands

- `run <script> [args...]` runs a script. It asks before it runs a GitHub script for the first time, and again when the code or its permissions change.
- `show <script or app>` prints the permissions without running anything.
- `build -o <file> <script>` makes one executable with the same permissions. Whoever runs it cannot widen them.

A script is a local file, a folder with a `main.mr`, or a GitHub address such as `github.com/owner/repo/tool.mr@v1.0`.

## Permissions

The author lists what the script needs at the top of the file:

```morrow
// allow: read args
// allow: write ./report
// allow: env EDITOR
```

| Rule | Gives access to |
| --- | --- |
| `read <path>` / `write <path>` | A file or everything in a folder. `args` means the files named on the command line. |
| `env <NAME>` | One environment variable |
| `exec <program>` | Starting one program |
| `stdin` | Piped or typed input |
| `clock` | The current time |

`*` in place of a path or name means all of them. The person running the script can add a rule with `--allow`.

Before anything runs, the tool works out which kinds of access the code can reach, even through helper functions and imported files. It refuses a script that can do something it doesn't list. While the script runs, every call is checked against the listed paths and names.

## Limits

- The tool shows what a script can do. A script can still misuse access you give it.
- A program started with `exec` can do anything you can. A GitHub script that needs `exec` runs only if you name the program with `--allow`.
- A script stops after a fixed amount of work (about 5 seconds of pure calculation) or 256 MB of memory.
- There is no network access for scripts yet.
- `build` works on Linux only, and `run` has only been tried on Linux x86_64.
- Every run of a GitHub script needs a connection. GitHub allows 60 lookups an hour without an account.

## Open points

- The HTTPS code uses the `ring` library, which has no post-quantum key exchange. The usual alternative, `aws-lc-rs`, needs a musl C compiler for the static build.
- `src/host.rs` is adapted from the Morrow command line. Both should share one crate.

## Development

You need Rust, [mise](https://mise.jdx.dev) and [vrdx](https://github.com/niklas-heer/vrdx).

```sh
mise run check   # formatting, lints, tests, decision records
mise run dist    # static Linux command in dist/
```
