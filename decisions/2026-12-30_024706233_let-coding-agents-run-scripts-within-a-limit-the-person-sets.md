+++
schema_version = 1
id = "01MB2DG67STWSGGF2ZBQ854HNF"
title = "Let coding agents run scripts within a limit the person sets"
date = "2026-12-30"
status = "proposed"
+++
Coding agents follow skills, and a skill often says "run this script". The agent then runs it with everything the user can do. A skill could point to a Morrow script on GitHub instead and let Besuch run it.

`besuch run` already works for an agent. Without a terminal it prints the permissions and exits with code 2 when the script needs more than `--accept` allows. What is missing is a limit the agent cannot raise. Today the agent chooses `--accept` itself, so it could approve anything.

## Proposal

1. The person sets the limit once in a settings file, for example `low`, plus a list of approved scripts pinned to a commit. When Besuch runs for an agent, flags can only lower the limit.
2. `besuch mcp` offers two tools over MCP: `show` returns the permissions and the rating, `run` executes the script. If a script needs more than the limit, the server asks the person through the client. If the client cannot ask, the run is refused.
3. A skill names a script with its commit, so the code cannot change after the person approved it.

MCP is the stronger boundary. An agent with a normal shell can always skip Besuch, or edit its settings file. An agent that has the Besuch tools and no shell cannot.

## What agent programs offer

Checked in the documentation of Claude Code and Codex on 2026-12-30.

- **Finding the script.** A hook can look at every shell command before it runs, so it can spot `besuch run` whether a skill or the agent wrote it. It sees the command as text. `sh -c`, a full path or a wrapper script hides it.
- **Asking the person.** A Claude Code hook can answer "ask" and give a reason, which is where the permissions and the rating could appear. Codex ignores "ask" from such a hook and runs the command, so there the hook can only refuse.
- **Without permission prompts.** Claude Code's bypass mode skips most prompts. A rule such as `"ask": ["Bash(besuch run *)"]` in its settings still prompts in that mode. The documentation does not list a hook's "ask" among the exceptions, so test it before relying on it.
- **MCP.** Claude Code lets a server ask the person during a tool call. In a run without a person, nobody answers, and Besuch must refuse.

`besuch show --json` already gives a hook or a server everything it needs to show. The author's reasons are in a field called `author_says`, because they are a stranger's text that an agent may otherwise take as an instruction.

A hook makes the question visible. Besuch itself must enforce the limit, because a hook can be missing or fooled.

## Options

- **A skill and the command line only.** Little work. The limit is a convention, because the agent has a shell.
- **MCP server.** One more way in to maintain. The limit holds where the agent has no shell.
- **A proxy for all commands.** Besuch cannot limit ordinary programs, so this would promise safety it does not give.

- **A hook for the agent program.** Shows the facts in the program's own question. Each program needs its own version.

Recommended: the settings file first, then a hook for Claude Code, then the MCP server. No proxy.

## Open questions

- Does the settings file apply to people too, or only to agents?
- Should a script's output be marked as untrusted text for the agent?
