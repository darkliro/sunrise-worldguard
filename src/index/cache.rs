//! The query cache.
//!
//! Lands: a per-(world, x, y, z) memo of the applicable sets with NONE, SORT and
//! COMPUTE_PARENTS variants, cleared wholesale on any region mutation.
//!
//! Owner: lane **W2-B**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
