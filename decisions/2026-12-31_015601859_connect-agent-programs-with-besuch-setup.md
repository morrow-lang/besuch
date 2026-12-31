+++
schema_version = 1
id = "01MB4WZCP38R3PP3ZF017NQ3EQ"
title = "Connect agent programs with besuch setup"
date = "2026-12-31"
status = "accepted"
+++
Only Claude Code could ask the person about a script above the limit for agents, and only after they had pasted JSON into its settings. Other agent programs refused, and the person had to open a terminal.

## Decision

`besuch setup` connects Claude Code, Codex, pi and Antigravity. Each one uses the way in that it offers:

- **Claude Code** gets the hook from the record about the one-time ticket.
- **Codex** gets a tool server, `besuch mcp`. Its hooks cannot ask, but it shows questions from an MCP server. The only tool, `ask_person`, stores a yes and runs nothing. High and critical danger need the typed word `run`.
- **pi** gets an extension that shows the same question as the hook and uses the same ticket. "No" is selected first. It asks only in pi's own terminal interface, because a program around pi could answer by itself.
- **Antigravity** cannot ask. Its sandbox also hides the home folder, so an agent could not use what the person approved in their own terminal. It gets two rules that let it read Besuch's data and settings folders.

`besuch run` still applies the limit. If a question cannot be shown, nothing is stored.

**A program may ask only if it never answers for the person.** Cursor and Antigravity do not qualify. With `--dangerously-skip-permissions`, Antigravity approves even a hook's `force_ask`, and the hook gets the same input as in other modes. Cursor is similar. Its hooks can ask, but "Run Everything" approves the question without showing it. Cursor also runs the hooks of Claude Code, so `besuch hook claude-code` stays silent there.

`setup` changes only its own part. It lets Codex edit its own settings, keeps the order of Claude Code's settings, and leaves an extension alone that it did not write.

An agent with a shell can also start `besuch mcp` and answer itself. This is no worse than clearing the variables that mark an agent.

## Tested on 2026-12-31

| Program | Result |
| --- | --- |
| Codex 0.180.0 | The form appears, and `run` lets the script run. With `-a never` and in `codex exec`, the answer is a no. |
| pi 1.12.0 | Yes, no and a later run work. In print mode, Besuch refuses. A fake model stood in for a real one. |
| Antigravity CLI 1.6.6 | It says that it supports MCP questions, but cancels each one at once in every mode. Its hooks ask, except with `--dangerously-skip-permissions`. With the rules, Besuch's folder is visible in the sandbox. |
| Cursor CLI 2026.12.29 | It does not show MCP questions. Its hooks ask, except with "Run Everything". |

Not tested: the desktop apps of Cursor and Antigravity, Copilot CLI, Gemini CLI and OpenCode. According to its documentation, Copilot CLI has a hook that can ask.

## Options we compared

- **JSON to paste.** Nothing to maintain, but every program needs other steps.
- **MCP for all programs.** One way for everything. pi, the Cursor CLI and Antigravity do not show the questions, and the agent has to be refused first.
- **An MCP tool that also runs the script.** This would help agents without a shell. It needs its own handling of output and time limits.
