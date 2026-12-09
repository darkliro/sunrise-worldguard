//! Region containment.
//!
//! Owner: lane **W1-B**.
//!
//! Lands: `Region::contains` and `Shape::contains` with upstream's exact rules:
//!
//! * cuboid: `min <= p < max + 1` on all three axes, so both corners are inside;
//! * poly2d: the Y slab check first, then the scanline walk with the
//!   vertex-equality shortcut, the on-edge `crossproduct == 0` acceptance and
//!   the `crossproduct < 0 && x1 != target` flip;
//! * global: always false, because the global region is handled separately.
//!
//! The polygon walk is a port, not a rewrite. Its asymmetry on edges is what
//! makes two adjacent polygon regions cover every block exactly once.
