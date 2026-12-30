+++
schema_version = 1
id = "01MB2BKT293A3Z3574DG9JKH66"
title = "Give scripts a small kit for good-looking output"
date = "2026-12-30"
status = "accepted"
+++
## Decision

Give scripts a small module, `ui`, for headings, tables, labelled values, bars, notices, a status line and an overview screen. The functions return text with ordinary color codes. Besuch replaces those colors with ones that suit the terminal, and removes them in a pipe.

## Why

A tool made with Besuch should look good without effort. Text that a script can print, join and test is simpler than a new type for styled text, and scripts that print their own color codes get the same treatment.

## Consequences

- Scripts may use text colors and bold. Besuch removes everything else that controls a terminal, such as moving the cursor or setting the clipboard.
- `sys` stays the same as in Morrow's command line. Anything extra belongs in `ui` or `besuch`.
