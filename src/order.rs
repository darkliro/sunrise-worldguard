//! Normative ordering.
//!
//! Lands: the stable sort by descending `effective_priority` with children
//! before parents, and the documented id tiebreak. Every resolver test depends
//! on this being exact.
//!
//! Owner: lane **W1-C**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
