//! Flag resolution.
//!
//! Lands: the port of `FlagValueCalculator` -- the minimum-priority cutoff, the
//! ignored-ancestor set, per-step region-group filtering, parent walking,
//! membership-as-default, implicit-with-membership for BUILD, the global-region
//! PASSTHROUGH and prevents-allow-on-global cases, and map-flag lookups.
//!
//! Behaviour oracle: the 93 scenarios in upstream `FlagValueCalculatorTest`,
//! transcribed as data-driven cases in `tests/resolve.rs`.
//!
//! Owner: lane **W2-A**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
