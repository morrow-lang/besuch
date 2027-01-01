+++
schema_version = 1
id = "01MB7FHQT6BBASKQNXADZK1QRH"
title = "Choose run from two answers and say what a script cannot do"
date = "2027-01-01"
status = "accepted"
tags = ["prompt"]
supersedes = []
superseded_by = []
depends_on = []
related_to = []
+++
## Decision

The prompt ends with two answers, "Don’t run" and "Run". People choose with the arrow keys and Enter, and the focus starts on "Don’t run". Only critical danger still needs the word `run`. The key `y` works at low and medium danger.

The prompt also says what a script can’t do, such as going online, running programs or changing files. It only says so when Besuch can keep that promise.

Emoji, colored labels and a color per permission make it quick to scan. Words say the same, and plain output has neither emoji nor colors.

A prompt that is too tall for the terminal becomes more compact instead of turning into plain text.

## Why

Niklas saw the plain transcript on 2027-01-01, because the terminal was lower than the prompt. It was hard to scan, and they asked for a selection instead of a typed word. People will mostly use Besuch for scripts that an agent wrote, so the screen has to be clear at a glance.

Other script runners ask for trust. Besuch can name what stays out of reach, and that is the best reason to use it.

High danger is common, because every started program rates high. A typed word there would become a habit as well. Running now takes two keys, and a single Enter never runs anything.

## Options we compared

- **Start on "Run" at low and medium danger.** One key less, but a second Enter typed by habit would approve the script.
- **Promise limits for scripts that start programs.** Besuch cannot keep that. `git` can change files and go online.
- **Keep the typed word at high danger.** More friction, but Niklas found typing in the way.

## Consequences

- The plain transcript for screen readers and the question in Codex still need `run` at high danger.
- If scripts get network access, the promise about going online must depend on that permission.
- The rules for the promise are in `out_of_reach` in `src/danger.rs`, with a table of tests.
