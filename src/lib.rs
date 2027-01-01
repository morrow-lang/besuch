//! Run Morrow scripts with permissions a person can read first.
//!
//! `permissions` holds what a script declares, `plan` compares that with what its code can
//! reach, and `host` enforces it on every call. The command line adds `fetch` and
//! `approvals`; a built app carries only `payload`, `host` and the virtual machine.

pub mod agent;
pub mod approvals;
pub mod clock;
pub mod danger;
pub mod dialog;
pub mod fetch;
pub mod hook;
pub mod host;
pub mod input;
pub mod json;
pub mod live;
pub mod mcp;
pub mod output;
pub mod payload;
pub mod permissions;
pub mod plan;
pub mod prompt;
pub mod review;
pub mod runs;
pub mod settings;
pub mod setup;
pub mod shell;
pub mod text;
pub mod theme;
pub mod tickets;
pub mod view;
pub mod window;

/// Command name, also used for data folders.
pub const NAME: &str = "besuch";
