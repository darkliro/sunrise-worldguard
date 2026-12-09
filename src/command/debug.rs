//! `testbreak`, `testplace`, `testinteract` and `testdamage`: dry runs of the
//! protection checks that print which flag decided and where.
//!
//! Owner: lane **W3-F**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.

use crate::command::Command;

/// Every command this lane owns; none have landed yet.
pub fn commands() -> &'static [&'static dyn Command] {
    &[]
}
