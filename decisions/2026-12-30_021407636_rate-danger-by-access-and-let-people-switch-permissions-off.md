+++
schema_version = 1
id = "01MB2BKT0MV3QGSM69X2G1HZYY"
title = "Rate danger by access and let people switch permissions off"
date = "2026-12-30"
status = "accepted"
+++
## Decision

Show a danger rating before a script runs, and let the person switch each permission off. Niklas asked for both on 2026-12-30.

- There are five levels: harmless, low, medium, high and critical. The worst permission that is switched on decides. The rating changes at once when someone flips a switch.
- Only access counts. The author's explanations and the script's code never change the rating, and Besuch makes no claim about what the script intends.
- A harmless script runs without a question. High and critical danger need the word `run` instead of one key. Since 2027-01-01, only critical danger does. See "Choose run from two answers and say what a script cannot do".
- A blocked call returns the function's ordinary failure, such as `Err` or `None`. A call outside everything the script declared stops the script.
- Optional permissions of a GitHub script start switched off. Those of a local script start switched on.

## Why

A list of permissions says what a script can do, but not how much that matters. Research on permission prompts shows that people stop reading when every program asks. Besuch therefore asks only when there is something to decide, and makes the dangerous answers harder to give by habit.

Starting a program rates high because Besuch cannot limit what that program does.

## Consequences

- The rating needs judgement calls about paths, variables and programs. They live in `src/danger.rs` with a table of tests.
- Answers are stored per script, with the level that was accepted. A GitHub script asks again when its code changes. A local script asks again only when it wants more access or the danger rises.
- Commands without a terminal need `--accept <level>`.
