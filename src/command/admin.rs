//! `version`, `reload`, `report`, `profile`, `stopprofile`, `flushstates`,
//! `running`, `debug` and the three `migrate*` commands.
//!
//! Owner: lane **W3-E**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.

use crate::command::Command;

/// Every command this lane owns; none have landed yet.
pub fn commands() -> &'static [&'static dyn Command] {
    &[]
}
