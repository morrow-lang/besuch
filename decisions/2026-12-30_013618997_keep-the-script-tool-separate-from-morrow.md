+++
schema_version = 1
id = "01MB29EJHNW5B16X8VE7TNTNVD"
title = "Keep the script tool separate from Morrow"
date = "2026-12-30"
status = "accepted"
tags = ["scope"]
+++
## Decision

Build the script runner and app builder as its own project in the Morrow organization. Do not add `morrow build` or running from a URL to the Morrow command line. Niklas chose this on 2026-12-30.

## Why

Morrow is a language that other programs embed. A tool for sharing scripts needs HTTPS, saved approvals, app packaging and later network access. Those would make Morrow's command line larger for everyone who only embeds the language.

## Consequences

- The tool uses the published `morrow-lang` crate.
- For now it carries an adapted copy of the `sys` host functions from Morrow's command line. A shared crate would remove that copy.
- The project is called Besuch, German for a visit. Niklas picked the name on 2026-12-30.
