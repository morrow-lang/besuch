+++
schema_version = 1
id = "01MB4GJ01CDXRD3H8W5061FJ9S"
title = "Predict run time from earlier runs"
date = "2026-12-30"
status = "accepted"
+++

## Decision

Besuch records time, fuel and memory of the last ten successful runs of each script on this computer. It shows the usual time and says so once when a run takes three times as long as the slowest earlier one and at least two seconds longer.

## Why

Niklas asked on 2026-12-30 for an expected duration and a warning. Fuel counts Morrow's own steps exactly, but only while a script runs, and it does not count waiting for files or other programs. That waiting is most of the time in real scripts, so measured time predicts better.

## Consequences

- The first run has no estimate, and the note needs three earlier runs.
- Other arguments can take a different time. The history does not store arguments, to keep them private.
- The note only informs. Besuch does not stop a slow program.
- Built apps keep no history.
