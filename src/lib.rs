//! Run Morrow scripts with permissions a person can read first.
//!
//! `permissions` holds what a script declares, `plan` compares that with what its code can
//! reach, and `host` enforces it on every call. The command line adds `fetch` and
//! `approvals`; a built app carries only `payload`, `host` and the virtual machine.

pub mod approvals;
pub mod fetch;
pub mod host;
pub mod payload;
pub mod permissions;
pub mod plan;
pub mod text;

/// Command name, also used for data folders. A placeholder until the project has a name.
pub const NAME: &str = "morrow-tool";
