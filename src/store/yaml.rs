//! The `regions.yml` importer and exporter.
//!
//! Lands: the upstream schema (`type`, `min`, `max`, `min-y`, `max-y`, `points`,
//! `priority`, `flags`, `owners`, `members`, `parent`), two-pass parent
//! resolution, unknown keys preserved, and an export upstream can read back.
//!
//! Owner: lane **W1-F**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
