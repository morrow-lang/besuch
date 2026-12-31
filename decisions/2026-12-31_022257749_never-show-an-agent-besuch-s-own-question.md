+++
schema_version = 1
id = "01MB4YGPPNWC0VMP91PZ5DV4F7"
title = "Never show an agent Besuch's own question"
date = "2026-12-31"
status = "accepted"
+++
A coding agent could approve a script itself in Besuch 0.3.0. Some agent programs run every command in a pseudo-terminal. Besuch showed its question there, and the agent could type `run`.

The record about the limit for agents allowed this on purpose: "In a terminal, the question appears as usual, because a person can answer it there." A test with Antigravity CLI 1.6.6 on 2026-12-31 showed that a terminal does not mean a person. The agent saw the question and tried to get past it.

## Decision

When an agent starts Besuch, it never shows its own question. Above the limit it refuses, with or without a terminal. `--review` is refused too.

A person sometimes types in a terminal that an agent program opened. The variables of the agent are set there, so Besuch refuses as well. They need a terminal of their own.

A test runs Besuch in a pseudo-terminal as an agent. It fails with the code of 0.3.0.

## Options we compared

- **Ask only if the terminal belongs to a person.** Besuch cannot tell the two apart.
- **Ask for something only a person knows.** Everything on the screen is visible to the agent, and a password would be a burden for every script.
