//! Region overlap.
//!
//! Owner: lane **W1-B**.
//!
//! Lands: `Region::intersects`, `Region::intersecting_regions` and the
//! `Shape`-level predicate. Upstream rejects on the bounding box first and then
//! intersects exact 2D polygons; non-physical regions (the global region) are
//! excluded from every result.
//!
//! `intersectsEdges` exists upstream as a helper for the polygon case; keep the
//! same answers, not necessarily the same helper.
