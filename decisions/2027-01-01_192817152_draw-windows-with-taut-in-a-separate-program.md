+++
schema_version = 1
id = "01MB9BJV80SCADMW2SGTX67E84"
title = "Draw windows with taut in a separate program"
date = "2027-01-01"
status = "accepted"
tags = []
supersedes = []
superseded_by = []
depends_on = []
related_to = []
+++
## Decision

Scripts can open a window, and Besuch can ask its own question in one. A separate program, `besuch-window`, draws both with the library taut. Besuch starts only the one beside its own file and talks to it in lines of JSON. Niklas chose this on 2027-01-01 after trying prototypes.

## Why

A window needs unsafe code and the display libraries of the system. Besuch stays one static file with neither. If the window program is missing or finds no screen, Besuch asks in the terminal and everything else works.

## Options we compared

The same board of emails, built three times and measured on 2027-01-01 on an M-series Mac and in a Debian container on ARM64:

| | wry | Rune | taut |
| --- | --- | --- | --- |
| Size on the Mac | 0.95 MB | 12.9 MB | 0.82 MB |
| Window appears, Mac | 350 ms | 155 ms | 170 ms |
| Memory on Linux | 301 MB | 72 MB | 6 MB |
| Extra packages on Debian | 639 MB | 8.5 MB | 7 to 10 MB |

wry needs the system's web engine, which is large on Linux. Rune is not released yet.

## Consequences

- taut is six weeks old and has one author, so its version is exact. Only `window/` knows about it. Besuch and the scripts would not notice a different library.
- A script supplies text and gets events. It cannot draw, load pages or run code in the window. Opening one needs the `window` permission, which rates harmless.
- New kinds of windows are work in Besuch, not in a script. A board is the first.
- `besuch build` refuses a script that opens a window. The app would have to start a program named `besuch-window` from the folder it happens to be in, and that could be anyone's.
- On Linux, the window program needs glibc 2.35 or newer. The command itself still runs everywhere.
