//! The spatial index.
//!
//! Lands: a priority-ordered bounding-box tree with `touching` and
//! `intersecting`, invalidated on change, plus both removal strategies.
//!
//! Parity is defined by result sets, not by structure: a test compares every
//! query against a brute-force scan over the same regions.
//!
//! Owner: lane **W1-D**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
