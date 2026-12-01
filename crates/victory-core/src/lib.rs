//! Shared plumbing for every VIctory crate and tool.
//!
//! * [`config`]: where the user's files live (never inside the repository).
//! * [`policy`]: the runtime half of rule #1, refusing to write
//!   game-derived data into the source tree.
//! * [`logging`]: one tracing setup for all binaries.
//! * [`capture`]: the folder a long run's failures and stage times go to
//!   (`VICTORY_CAPTURE_DIR`).
//! * [`crash`]: the text report a crash leaves beside the log, which the
//!   launcher offers to send.

pub mod capture;
pub mod config;
pub mod crash;
pub mod logging;
pub mod policy;

pub use config::Config;
pub use policy::{PolicyError, ensure_outside_repo};
