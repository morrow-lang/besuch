+++
schema_version = 1
id = "01MB4PR7887N3CA9TGFBF7EGSR"
title = "Carry a yes from Claude Code to Besuch in a one-time ticket"
date = "2026-12-31"
status = "accepted"
+++
An agent above its limit is refused, and the person has to approve the script in another terminal. Claude Code can ask during the session. Its hook runs before the command and can answer "ask" with a text. But the hook ends before the person answers, so Besuch does not learn the answer.

## Decision

`besuch hook claude-code` reads the command, rates the script and asks if it goes over the limit. It puts a one-time ticket into the command that runs after a yes. `besuch run --ticket` uses the ticket up and stores the answer as if it had been given in a terminal.

- A ticket holds the script, the hash of its code and the access that was shown. If anything differs at the run, it does not count.
- The agent does not see the ticket after a no. Besuch stores only its hash, and drops unused tickets after a day.
- The hook only carries the question. If it cannot read the command, it says nothing, and `besuch run` applies the limit.
- No question in bypass mode. The program around Claude Code may answer there by itself, so a yes would prove nothing.
- No question for critical danger. A terminal asks for a typed word there, and Claude Code offers only a yes that is already selected.

An agent with a shell can call the hook itself and read the ticket from its answer. This is no worse than clearing the variables that mark an agent. The limit is no sandbox.

## Tested with Claude Code 2.1.358 on 2026-12-31

- The question appears when a skill starts the script, in auto mode, and with an allow rule for `besuch run`.
- Without a person (`claude -p`), "ask" refuses the command, also in bypass mode.
- After a no, the agent could not repeat the changed command.
- Claude Code cuts the text after about ten lines.

An interactive session in bypass mode was not tested.

## Options we compared

- **Store the approval when asking.** It would stay after a no.
- **Store it after the run.** The run is refused before that, because the limit applies first.
- **Let the hook allow the command.** This skips the question for everything else in the same command.
