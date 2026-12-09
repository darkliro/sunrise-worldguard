//! The permission model.
//!
//! Lands: the may_* predicates, the `.own.<id>` / `.member.<id>` / bare `<id>`
//! node patterns, the non-player bypass, and the per-flag value nodes
//! (`region.flag.flags.<flag>.<value>`).
//!
//! Gated on `sunrise-permissions`: its `api` module is a placeholder today, so
//! this file stays unimplemented until that lane lands.
//!
//! Owner: lane **W2-E**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
