# Working on morrow-tool

Read [README.md](README.md) for what the tool does and its limits.

- A script's code must never run before its permissions are checked and, for GitHub scripts, allowed.
- Treat everything from a script as untrusted: names, paths, compiler messages and output. Pass it through `src/text.rs` before showing it.
- Every new host function needs a permission kind, a test that a script without it is refused, and a line in the prompt.
- The app runner (`src/bin/runner.rs`) must not use the compiler or the HTTP client.
- Use the published `morrow-lang` crate, not Morrow's internal crates.
- Run `mise run check` before committing. Run `mise run dist` and try the result after changing dependencies.
- Record lasting choices in `decisions/` with `vrdx new`.

<!-- vrdx:start -->
## Decisions

Consequential engineering decisions live in `decisions/` as vrdx records. Before a choice with lasting consequences, run `vrdx context "<question>" --json`. After the user agrees, record it with `vrdx new --from-json - --json` as described by `vrdx guide --json`. The full workflow is in `.agents/skills/vrdx/SKILL.md`.
<!-- vrdx:end -->
