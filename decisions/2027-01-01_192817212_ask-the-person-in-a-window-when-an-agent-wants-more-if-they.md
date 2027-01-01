+++
schema_version = 1
id = "01MB9BJV9WXRPVT5NTA96WF255"
title = "Ask the person in a window when an agent wants more, if they turn it on"
date = "2027-01-01"
status = "accepted"
tags = []
supersedes = []
superseded_by = []
depends_on = []
related_to = ["01MB4YGPPNWC0VMP91PZ5DV4F7", "01MB2DG67STWSGGF2ZBQ854HNF"]
+++
## Decision

`agent-ask = "window"` in the settings lets Besuch ask the person in a window when a coding agent wants to run a script above its limit. Without this line, Besuch refuses as before. Niklas chose this on 2027-01-01.

Besuch still never asks in a terminal that an agent started, because the agent could type there. That part of [the earlier record](2026-12-31_022257749_never-show-an-agent-besuch-s-own-question.md) stays.

## Why

The agent keeps working while the person clicks once. Without the window, the person has to open a terminal and repeat the command. It also helps where the agent's own program cannot ask, such as for critical danger in Claude Code.

## What keeps the answer with the person

- An agent with a shell cannot press a button in a window.
- An agent that controls the mouse or keyboard can. That is why the setting is off by default, and the README says so.
- The window names the agent as the one who asks and shows the arguments it chose.
- Enter is a no until the person moves to the other button. The first half second ignores everything, because the window can appear while someone types elsewhere.
- Without a screen, over SSH or in a sandbox, Besuch refuses.

A yes counts until the code changes, as it does for the other ways an agent can ask.
