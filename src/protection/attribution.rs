//! Cause attribution.
//!
//! Lands: the root-cause table (player, entity, block, explosion, redstone,
//! command), the whitelist that skips region checks entirely, and the mapping
//! from a game hook to a `Cause`. Every other protection lane reads this and
//! adds nothing to it.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
