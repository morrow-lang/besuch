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

## Options

- **A skill and the command line only.** Little work. The limit is a convention, because the agent has a shell.
- **MCP server.** One more way in to maintain. The limit holds where the agent has no shell.
- **A proxy for all commands.** Besuch cannot limit ordinary programs, so this would promise safety it does not give.

Recommended: the settings file first, then the MCP server. No proxy.

## Open questions

- Does the settings file apply to people too, or only to agents?
- Which clients can ask the person during a tool call?
- Should a script's output be marked as untrusted text for the agent?
