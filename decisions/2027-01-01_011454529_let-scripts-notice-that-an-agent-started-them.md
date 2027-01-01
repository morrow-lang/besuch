+++
schema_version = 1
id = "01MB7D0T61EYMGRTR69H91CM7P"
title = "Let scripts notice that an agent started them"
date = "2027-01-01"
status = "accepted"
tags = ["agents"]
supersedes = []
superseded_by = []
depends_on = []
related_to = []
+++
## Decision

`besuch.agent()` tells a script whether a coding agent started it. It needs no permission. Questions from `ui` still appear for agents.

## Why

Some agent programs run commands in a pseudo-terminal. On 2027-01-01 an agent answered `ui.confirm` there. Besuch never shows its own question to an agent, but a script could not protect a question that only a person should answer, such as which emails to archive.

Most questions in scripts are ordinary choices, and agents need to answer them to test a script. So the author decides where a person is required.

## Options we compared

- **Return `None` from every question when an agent is there.** Safer by default, but agents could no longer try out interactive scripts.

## Consequences

- It uses the same variables as the limit for agents. An agent that clears them is not noticed.
- A script without this check can be answered by an agent.
