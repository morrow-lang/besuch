+++
schema_version = 1
id = "01MB4GJ00Q0CS62J2DFXFHAZNN"
title = "Let scripts ask questions and draw screens"
date = "2026-12-30"
status = "accepted"
+++

## Decision

The `ui` module offers questions (`choose`, `choose_many`, `confirm`, `ask`) and live screens (`draw`, `key`) next to its text blocks. Besuch does all drawing and key reading. The script hands over text and gets back an answer or the name of a key.

## Why

Niklas asked on 2026-12-30 for a kit as rich as Ratatui, for people and for coding agents that write scripts. Letting scripts control the cursor would allow them to draw over earlier output, such as a permission question. A frame that Besuch filters, cuts and replaces gives the same results without that risk.

## Consequences

- Reading answers and keys needs the `stdin` permission, which rates harmless.
- Nobody at a terminal means `None`, or the key `nobody`, so scripts work in CI without a special case.
- Built apps now contain the terminal library.
- A script that reads keys gets its work limit back after each wait, so it can stay open for hours.
- There are no mouse events, no full-screen mode and no background colors.
