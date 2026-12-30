+++
schema_version = 1
id = "01MB2DG67STWSGGF2ZBQ854HNF"
title = "Let coding agents run scripts within a limit the person sets"
date = "2026-12-30"
status = "accepted"
+++
Coding agents follow skills, and a skill often says "run this script". The agent then runs it with everything the user can do. A skill could point to a Morrow script on GitHub instead and let Besuch run it.

`besuch run` already works for an agent. Without a terminal it prints the permissions and exits with code 2 when the script needs more than `--accept` allows. Before this decision, the agent chose `--accept` itself, so it could approve anything.

## Decision

1. The person sets a limit in `settings.toml`, the default is `low`. It applies only when an agent starts Besuch. Flags can lower it but not raise it.
2. Above the limit, Besuch refuses and tells the agent to ask the person. The person runs the script in their own terminal and answers there. That answer also counts for agents, as long as the code stays the same. There is no second list of approved scripts.
3. Nothing an agent does is stored as an answer.
4. For an agent, a changed local script needs a new answer, and optional access starts switched off. The person who owns the script is not the one running it.
5. `build` follows the same limit. A built app starts without a question, so building one would be a way around `run`.
6. In a terminal, the question appears as usual, because a person can answer it there.

Besuch recognizes an agent by the variables that agent programs set, listed in `src/agent.rs`. `CLAUDECODE` alone does not count, because editors also set it in the terminals people type in.

A settings file that Besuch does not understand stops an agent's run. Falling back to the default could allow more than the person chose.

The limit is no sandbox. An agent with a shell can clear the variables, edit the settings or start programs without Besuch.

## Later

- A hook for Claude Code that shows the permissions and the rating in Claude Code's own question. Saying yes there must also count for Besuch, or the run is refused afterwards.
- `besuch mcp` with the tools `show` and `run`. It asks the person through the client and refuses if nobody can answer. An agent that has these tools and no shell cannot get around the limit.
- A skill should name a script with its commit, so the code cannot change after the person approved it.

## What agent programs offer

Checked in the documentation of Claude Code and Codex on 2026-12-30.

- **Finding the script.** A hook can look at every shell command before it runs, so it can spot `besuch run` whether a skill or the agent wrote it. It sees the command as text. `sh -c`, a full path or a wrapper script hides it.
- **Asking the person.** A Claude Code hook can answer "ask" and give a reason, which is where the permissions and the rating could appear. Codex ignores "ask" from such a hook and runs the command, so there the hook can only refuse.
- **Without permission prompts.** Claude Code's bypass mode skips most prompts. A rule such as `"ask": ["Bash(besuch run *)"]` in its settings still prompts in that mode. The documentation does not list a hook's "ask" among the exceptions, so test it before relying on it.
- **MCP.** Claude Code lets a server ask the person during a tool call. In a run without a person, nobody answers, and Besuch must refuse.

`besuch show --json` already gives a hook or a server everything it needs to show. The author's reasons are in a field called `author_says`, because they are a stranger's text that an agent may otherwise take as an instruction.

A hook makes the question visible. Besuch itself must enforce the limit, because a hook can be missing or fooled.

## Options we compared

- **A skill and the command line only.** Little work. The limit is a convention, because the agent has a shell.
- **MCP server.** One more way in to maintain. The limit holds where the agent has no shell.
- **A hook for the agent program.** Shows the facts in the program's own question. Each program needs its own version.
- **A proxy for all commands.** Besuch cannot limit ordinary programs, so this would promise safety it does not give.

## Open question

- Should a script's output be marked as untrusted text for the agent?
