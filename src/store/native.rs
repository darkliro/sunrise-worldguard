//! The native region format.
//!
//! Lands: encode/decode of `Region` with a versioned header, so a future field
//! addition is a readable error rather than a silent misparse.
//!
//! Owner: lane **W1-F**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
