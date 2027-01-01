# Besuch in the terminal

Keep the decision in one place. Read down the left edge to see what’s on. Read across to see the scope and the source line. Just above the keys, show what the enabled permissions could cost you.

Compare [medium](mockups/medium.ans) and [high](mockups/high.ans). Space enables Git. The author’s explanation stays put. Besuch replaces the warning and the confirmation in the same frame. A program that can start Git could send private files elsewhere, even if the script has no network API.

This was the proposal for the prompt that `src/view.rs` and `src/prompt.rs` now implement. They differ from it in these points:

- On an unknown background, Besuch uses the terminal's own basic colors instead of no color.
- The `ui` functions return ordinary text with color codes instead of an opaque `Text` type, and there is an extra `overview` function. The status line has no `Script` prefix.
- Seeing the time and reading your input rate harmless.
- An update says that the script changed, without the earlier revision.
- Several uses of one permission show the first location and a count.
- Cells of `table` that are too long continue on the next line, and `grid` draws the same table with a frame. Only a terminal too narrow for that gets labelled values. A cell with colors is cut instead, because a color would spread into the cells beside it.
- The kit has more blocks than proposed, and a script can ask questions and draw live screens. The script hands over text, and Besuch does the drawing: it filters every frame, cuts it to the terminal and replaces the one before. A script still cannot move the cursor, use the alternate screen or draw over earlier output.
- Claude Code, Codex and pi show their own question for an agent. Claude Code cuts long text at the end, so `question` in `src/view.rs` puts the rating and the meaning of a yes first and the worst permission on top. Critical access needs a typed word, so only Codex offers it. In pi, `No` is selected first.
- A `Time` line below the worst case shows how long earlier runs took.
- `It can’t` below the worst case says what stays out of reach. It is missing when Besuch cannot promise that: at high and critical danger.
- Below the rating stand two answers, `Don’t run` and `Run`. Up and Down move from the permissions to the answers, and Enter chooses. The focus starts on `Don’t run`. Only critical danger still needs the word `run`. `y` stays a short cut at low and medium danger.
- The action of a permission has the color of its own danger, and is gray while it is off. Low danger has the action color instead of ink.
- Each kind of permission has an emoji, and so do the worst case, what the script can’t do, and both answers. Levels, flags, the focused answer and the labels of messages are badges: the color fills the background. Words always say the same, so nothing depends on color or emoji.
- Use only emoji that Unicode shows as pictures by default, which are two columns wide everywhere. Signs such as ✏ or 🛡 need an extra character, and terminals disagree about their width.
- Pipes, `NO_COLOR`, `TERM=dumb`, the Linux console and `BESUCH_PLAIN` get words only.
- A prompt taller than the terminal gets one line per permission, then fewer empty lines, and at last shows only some permissions with a line that says so. The plain transcript is for the terminals where even that does not fit. It still asks for `run` at high danger.

- With `ask = "window"` in the settings, the same question appears in a window. `src/dialog.rs` keeps the switches, the rating and the rules, and the window only draws and reports clicks. The rating and both answers stay in view while long lists scroll. Enter is a no until the person moves, no single key is a yes, and the first half second ignores everything, because a window can appear while someone types elsewhere. With `agent-ask = "window"`, it also appears for an agent and says so, with the arguments the agent chose.

The examples use fictional revisions, files and ratings. The host supplies the actual rating and enforces all existing authorization checks. The examples assume any separate prerequisite for running Git has been met. [Help](mockups/help.ans) shows the requested command surface. Generate the complete options list from the shipping parser, including any retained prototype flags.

## What informed the design

- Keep results usable in a pipe. [CLI Guidelines](https://clig.dev/#output) separates diagnostics from data. [uv](https://docs.astral.sh/uv/guides/scripts/) leaves room for the script’s own output. Give a print-only script one quiet host line on stderr.
- Give each decision a concrete object. [Deno](https://docs.deno.com/runtime/fundamentals/security/) asks about specific resources. Pair the permission with its scope, then spell out the consequences of starting another program.
- Use alignment to show relationships. [Cargo](https://doc.rust-lang.org/stable/cargo/getting-started/first-steps.html) aligns action words. [gh](https://cli.github.com/manual/gh_pr_list#in-use) makes lists easy to scan. [Rich](https://rich.readthedocs.io/en/stable/tables.html) can lay out columns without borders. Put the [rustc](https://rustc-dev-guide.rust-lang.org/diagnostics.html) source location on the row it explains.
- Separate moving, choosing and committing. [Atuin](https://docs.atuin.sh/18.24/configuration/advanced-key-binding/) and [lazygit](https://github.com/jesseduffield/lazygit#usage) make focus useful before acting. Show active keys in context as [Textual](https://textual.textualize.io/widgets/footer/) and [Claude Code](https://code.claude.com/docs/en/interactive-mode) do. Keep a separate plain path for automation as in [Codex](https://developers.openai.com/codex/cli/features/).
- Compose small views. Borrow [Gum’s](https://github.com/charmbracelet/gum) independent commands, [Huh’s](https://github.com/charmbracelet/huh) separate selection and confirmation, [Lip Gloss’s](https://github.com/charmbracelet/lipgloss) color fallbacks and [Bubble Tea’s](https://github.com/charmbracelet/bubbletea) single view of state. Pair a compact meter with a readable value as in [btop](https://github.com/aristocratos/btop).

## Reading order and voice

1. Print `besuch`, the resolved origin and its short revision. Keep the full source hash in [show](mockups/show.ans) when available. On an [update](mockups/update.ans), give the previous revision and number of additions. Compare normalized kind and scope against the previous declarations. Mark added or widened scopes and optional-to-required changes with `NEW`. A changed explanation alone gets no mark.
2. List new rows first, then the rest. Preserve declaration order within each group. Start on the first new row, else first optional, else first row. Required starts `on`. Optional starts `off` and keeps the word `optional` in both states. Each row represents one rule. Show every use site in source order, one per line. Omit unknown locations.
3. Use `Read files`, `Change files`, `Read variable`, `Run program`, `Read your input` and `See current time`. Quote literal scopes, including paths. Use `files named on the command line` for args, adding `and folder contents` when directories qualify. Name wildcards explicitly as `any file`, `all variables including secrets` or `any program`. Make these bold. Printing is implicit.
4. Put the reason below each rule. Only the host writes the label `Author` and the surrounding quotes. Omit the line if absent. Never use a reason in the verdict, as an instruction or as a heading.
5. The host rates the enabled set. Show the five-cell scale, level name, one sentence about access and a concrete `Worst case` sentence. Use “can” for capability and “could” for damage. Avoid claims about intent or likelihood. Reserve red for high, critical and failure. A [blocked call](mockups/blocked.ans) returns an error to the script. Say so once per rule on stderr. The script may continue. A [refusal](mockups/refused.ans) happens before execution. Give the offending location and a fix. For other [errors](mockups/error.ans), lead with the failed action and offer one next step.

Use the same rows without focus or keys for show and [build](mockups/build.ans). Distinguish script defaults from a built app’s fixed access. Show only the permissions actually embedded under “Fixed permissions”. Print [version](mockups/version.ans) as one unstyled line.

## Layout

Measure terminal cells after escaping, before styling. Use grapheme clusters, wide characters at two cells and ambiguous characters at one. Switch the whole glyph set to ASCII when the locale lacks UTF-8 or any chosen glyph has a different width. Use spaces, LF and no trailing padding. Reserve the final column against auto-wrap. Cap the layout at 120 columns, anchored left.

| Terminal | Placement, counting from 1 |
| --- | --- |
| 40 (also 32–63) | Start at 2. Focus at 2, state at 4, action at 8. Put flags after action, scope, locations and author on separate lines at 4. Stack the meter, reason and worst case at 2. Wrap the footer between bindings. |
| 80 (64–99) | Start at 3. Focus at 3, state at 5, action at 11, scope at 26. End locations at width minus 4. Author starts at 11. Meter at 3, name and Worst case at 10, both sentences at 23. |
| 120 (100–120) | Keep the 80-column starts. End locations at width minus 4. Limit prose to 72 cells per line. Use spare space for paths and locations. |

Allow at least two spaces between fields. If fields collide, move the location below the rule, then the scope below the action as needed. Place both at the action indent. Keep flags with their scope. Wrap words at spaces, hard-wrap long tokens at cluster boundaries and preserve every character. Never abbreviate scopes or identities. Separate identity, rows, verdict and keys with one empty line. Keep each reason with its row. Use a single logical line for [harmless](mockups/harmless.ans), allowing natural wraps.

Use `›` / `>` for focus and input, `↑↓` / `Up Down` for movement, `■□` / `#-` for filled and empty, `·` / `|` for separation, `“”` / `""` for quotes, `’` / `'` for apostrophes and `━─` / `#-` for bars. Fill one through five cells from harmless through critical. Omit the scale on the quiet line.

## Keys and state

A script with no switchable access runs immediately after checks. If the script declares only optional access, offer the switches with a harmless starting verdict. This resolves the ambiguity between automatic execution and making optional access reachable. Once editing starts, never execute as a side effect of a toggle.

| Input | Effect |
| --- | --- |
| Up / Down | Move one rule. Stop at ends. |
| Space | Flip the focused rule, including required rules. Recompute severity, explanation, worst case and keys together. |
| y | Run with the displayed set at low or medium, or after editing down to harmless. Lowercase only. |
| r, u, n | At high or critical, echo lowercase letters into a visible field. Accept printable ASCII up to 16 characters, except Space. A stray y here cannot approve. |
| Backspace / Delete | Remove the last character in the field. |
| Enter | At high or critical, accept exactly `run`. Otherwise clear the field and show `Type run to confirm.` At lower levels, Enter does nothing. |
| Esc / Ctrl+C / EOF | Cancel immediately. Print `Not run.` and restore the terminal. |

Ignore other keys and discard bracketed paste. Clear typed input on movement, resize or any permission change. Discard pending input on a risk transition before accepting a new decision. Redraw only the prompt block, erase obsolete suffixes and restore echo, input mode and cursor on every exit. Leave the final decision visible. No timers, default yes, mouse or alternate screen.

## Plain output and trust

Use stdout for script output, help, version, show and build results. Use stderr for the prompt, status and diagnostics. Decide styling per stream. With nonempty `NO_COLOR`, suppress all styling including script colors. Keep text and focus. A redirected stream receives plain text without cursor controls. If stderr or the confirmation input is not a terminal, never read an answer from a pipe. When a decision is needed, print the plan and `Not run. Review these permissions in a terminal.` Existing noninteractive authorization policy still applies. Preserve stdin for script data.

Use a scrolling transcript for screen readers with the proposed `BESUCH_PLAIN=1` setting. Also use it for `TERM=dumb`, widths below 32 or prompts taller than the viewport. Number rules from 1. Speak each as action, scope, required or optional, on or off, new if applicable, location, author. Omit meters, color and redraws. Read one line at a time. A rule number toggles it. Repeat that row and the complete revised verdict. `list` repeats everything. Accept `y` or `run` according to the same level, then Enter for line submission. Empty line, `cancel`, interrupt or EOF cancels. Repeat valid inputs after anything else.

Pass untrusted fields through `src/text.rs` before layout. Its current plain function preserves LF. Additionally escape LF, literal backslashes and quote delimiters in fields before interpolation. Use visible Unicode escapes for controls, direction changes and invisible separators. Quote each wrapped reason fragment separately and repeat `Author` on every line. Render hostile filenames as quoted literals whenever they include spaces, delimiters or controls. Keep source line numbers outside the quotes. Never parse markup from a script. The fixture generator’s markup is for trusted examples only.

Finish the decision before releasing any script output. For script text allow LF, expand tabs to eight-cell stops and strip CR. Restrict SGR to reset, bold, normal intensity and foreground colors. Drop other terminal operations, including cursor motion and clipboard sequences, across write boundaries. Reset styles before host output. These restrictions require tightening the prototype’s terminal filter. A script can still print misleading words. Never ask for another permission among its output.

## Palette

Use the terminal background. Each cell gives the RGB hex, xterm 256 index and ANSI foreground code in that order. Ratios follow the same order against dark `#10151C` and light `#FFFFFF`. The generator checks relative luminance with the sRGB transfer function and a minimum ratio of 4.5:1.

| Role | Dark | Contrast | Light | Contrast |
| --- | --- | --- | --- | --- |
| Ink | E8EDF4 / 255 / 97 | 15.58 / 15.79 / 18.32 | 172133 / 234 / 30 | 16.13 / 17.04 / 21.00 |
| Detail | A1AFC2 / 146 / 37 | 8.23 / 8.67 / 14.55 | 505D71 / 240 / 30 | 6.68 / 7.11 / 21.00 |
| Action | 61DACA / 80 / 96 | 10.81 / 10.63 / 14.61 | 006960 / 23 / 34 | 6.58 / 7.49 / 9.40 |
| Caution | F5BF63 / 222 / 93 | 10.92 / 13.37 / 17.06 | 875000 / 94 / 30 | 6.61 / 5.73 / 21.00 |
| Danger | FF897F / 210 / 91 | 7.97 / 7.91 / 4.58 | AF2726 / 124 / 31 | 6.69 / 7.44 / 5.84 |

Use default foreground for body copy. Bold ink marks headings, enabled states and low risk. Detail covers locations, off states and quotations. Action marks keys, focus and commands. Caution marks medium, NEW, blocked and notes. Danger marks high, critical and failures. Bold all accents except detail. Never use dim. In 16 colors omit bold where it changes the color index. The checked ANSI values are in [render.py](mockups/render.py). Custom palettes and inherited body text depend on the terminal.

Prefer a known background and the highest advertised color depth. For a known RGB background, use the theme with the higher minimum contrast across roles at that depth. If neither clears 4.5, or background is unknown, use default foreground and weight alone. Avoid querying a terminal through script stdin.

## Script kit

Proposed Morrow interface. `Text` is an opaque sequence of literal strings and semantic styles. The host resolves styles at print time. The first five functions return values without reading the terminal. Only status changes the display.

```morrow
pub enum Align { Left, Right }
pub enum Tone { Info, Note, Error }
pub record Column { title: String, align: Align }
pub record Pair { key: String, value: String }

pub fn heading(title: String, detail: String) -> Text
pub fn table(columns: List<Column>, rows: List<List<String>>) -> Text
pub fn facts(items: List<Pair>) -> Text
pub fn bar(percent: Int, cells: Int, label: String) -> Text
pub fn notice(tone: Tone, message: String) -> Text
pub extern fn status(message: String)
```

- Print a Text block with two leading spaces per line and one final LF. Separate blocks with an explicit blank line. Treat arguments as literal fields using the same escaping as above.
- Heading uses bold ink and two spaces before optional detail. Facts use bold keys padded to the widest key plus two spaces, with a minimum value offset of 17 cells.
- Table headers use detail. Size each column to its widest cell including the header. Give the first column at least 13 cells. Align as requested, with two spaces between columns. Pad missing cells with empty strings. Give excess cells numbered headers starting at their one-based column number. If too wide, print each row as facts with a blank line between records.
- Clamp percent to 0–100 and cells to 1–60. Fill the nearest whole cell, rounding halves up. Use ink for filled cells and detail for the rest. Follow with two spaces, the numeric percent and the label. Drop the bar if the line would wrap.
- Notices use Info in ink, Note in caution or Error in danger, then two spaces and the message. Wrap under the message. In plain mode retain every label and numeric value.
- Status replaces one host-owned stderr line prefixed `Script  `. Clip to fit, update at most ten times per second and clear on empty string, ordinary output or exit. Suppress it in transcripts and pipes. No script-supplied escapes, animation or cursor access. Treat it as output in the permission model and include it in the print-only checks.

[Line report](mockups/kit.ans) shows the five returned blocks after status clears. Its table aligns left, right, left. The bar uses 72 percent and 20 cells.

## Reproduce

From the repository root, run `python3 design/mockups/render.py` to regenerate the dark fixtures. Use `cat design/mockups/medium.ans` on dark or `python3 design/mockups/render.py --light medium` on light. Substitute any fixture stem. Run `python3 design/mockups/render.py --contrast` to check all six palettes. Fixtures are static 80-column frames. They contain only text, line endings and SGR styles.
