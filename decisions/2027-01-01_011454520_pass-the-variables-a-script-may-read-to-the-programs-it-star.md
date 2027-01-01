+++
schema_version = 1
id = "01MB7D0T5RWPDAEVCJ04YJR4R5"
title = "Pass the variables a script may read to the programs it starts"
date = "2027-01-01"
status = "accepted"
tags = ["permissions"]
supersedes = []
superseded_by = []
depends_on = []
related_to = []
+++
## Decision

A program that a script starts gets `PATH` and the variables the script may read. It gets nothing else.

- `// allow: env HOME` is enough for programs that look for a login in the home folder.
- `env *` passes on all variables. A variable that the person switched off is not passed on.
- If a script starts programs, its `env` permissions count as used and are shown, even when its own code never reads them.
- The danger rating stays the same.

Niklas agreed on 2027-01-01.

## Why

Started programs only got `PATH`. In a test on 2027-01-01, `gh`, `gwscli`, `repot` and `wacli` did not find their login or refused to start, so no script could use them.

A script could already read an allowed variable and pass its value to a program as an argument. Passing on the same variables gives it no new power. Starting a program already rates high, because that program can find the home folder without `HOME` too.

## Options we compared

- **Always pass `HOME`.** Simpler for authors, but the person would not see it in the list.
- **A new permission for passing variables on.** One more thing to understand, without more safety.

## Consequences

- A script that declared an `env` permission it never used, and starts programs, now shows that permission and may ask once more.
- `src/sys.mr` still says that the environment is empty, because it stays identical to Morrow's. `src/besuch.mr` and the README describe what Besuch does.
