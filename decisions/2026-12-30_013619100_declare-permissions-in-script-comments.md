+++
schema_version = 1
id = "01MB29EJMWWMD8QE9BZHN679F7"
title = "Declare permissions in script comments"
date = "2026-12-30"
status = "proposed"
tags = ["permissions"]
+++
## Proposal

Declare permissions as `// allow: <kind> [scope]` comments at the top of the script. Refuse a script whose code can reach a kind of access it does not declare.

## Why

One file stays enough to share a script, and people see the permissions when they open it. The compiler can prove which kinds of access are reachable, but not which paths or names, so the author has to state those. The host then enforces them on every call.

A separate manifest file would need a second download and could be missed. Command line flags alone would leave the person running the script to guess the right scopes.

## Consequences

- Morrow itself treats the lines as ordinary comments, so scripts still work with `morrow test`.
- Scripts written for `morrow run` need the lines added, or `--allow` when run.
