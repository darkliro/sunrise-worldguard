//! Region manager lifecycle.
//!
//! Lands: id map plus index, add/update/remove with child strategies, dirty
//! tracking, load/save through `RegionStore`, parent re-resolution after a load,
//! and limit counting for `max_region_count_per_player`.
//!
//! Owner: lane **W2-C**.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
