# Working on besuch

Read [README.md](README.md) for what the tool does and its limits.

- A script's code must never run before its permissions are checked and, for GitHub scripts, allowed.
- Treat everything from a script as untrusted: names, paths, compiler messages and output. Pass it through `src/text.rs` before showing it.
- Every new host function needs a permission kind, a test that a script without it is refused, and a rating in `src/danger.rs`. Functions that only write to the screen need no permission.
- The danger rating looks at access only. Never let an author's text or a guess about intent change it.
- Only a person can approve a script. When a coding agent starts Besuch (`src/agent.rs`), no flag may raise the limit and nothing it does may be saved as an answer. Never ask in a terminal that an agent started. A window may ask there only with `agent-ask = "window"` in the person's settings.
- `window/` is the separate program for windows. It only draws and reports what happened. Ratings, switches and what counts as an answer stay in Besuch (`src/dialog.rs`), so the terminal and the window follow the same rules. No single key may be a yes in a window.
- Only `window/` may know about the drawing library, and only it may have unsafe code, in one small file per system.
- `besuch setup` supports an agent program only after a test with the real program: a yes, a no, and every mode in which it runs without questions. If the program may answer by itself, leave it out.
- Follow [design/DESIGN.md](design/DESIGN.md) for anything shown in a terminal. `src/view.rs` holds every screen as plain lines, so a test can look at it.
- A script never controls the terminal. Whatever it draws goes through `src/output.rs`, and it gets the answer to a question, never raw input. Keep `src/ui.mr` readable: people learn from it.
- The app runner (`src/bin/runner.rs`) must not use the compiler or the HTTP client.
- Use the published `morrow-lang` crate. The one exception is `morrow-bytecode`, which finds the source lines that use a permission.
- `src/sys.mr` stays identical to the `sys` module of Morrow's command line. Put extras into `src/besuch.mr`, `src/ui.mr` or `src/window.mr`.
- Run `mise run check` before committing. After changing dependencies, also run `mise run licenses` and `mise run dist` and try the result.
- Record lasting choices in `decisions/` with `vrdx new`.

<!-- vrdx:start -->
## Decisions

Consequential engineering decisions live in `decisions/` as vrdx records. Before a choice with lasting consequences, run `vrdx context "<question>" --json`. After the user agrees, record it with `vrdx new --from-json - --json` as described by `vrdx guide --json`. The full workflow is in `.agents/skills/vrdx/SKILL.md`.
<!-- vrdx:end -->
