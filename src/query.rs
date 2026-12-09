//! The query surface: what a position means in terms of flags.
//!
//! Owner: **ARCH**, frozen. Lane **W2-A** implements resolution in `resolve.rs`
//! and lane **W2-B** implements the sets in `query_impl.rs`; both implement and
//! consume the traits below.
//!
//! The seam matters for two safety properties:
//!
//! * **Bypass is not here.** Upstream's `RegionQuery` never checks the bypass
//!   permission, and neither do we. `ProtectionCheck` in the adapter is the only
//!   place bypass is read, so a bypassed player cannot accidentally bypass an
//!   engine query made on behalf of WorldEdit.
//! * **A set always exists.** Whether regions are disabled, failed to load or
//!   simply do not cover the position, the caller gets a set that answers every
//!   flag with a defined value.

use crate::flag::state::{Association, FlagValue, State};
use crate::region::Region;

/// The outcome of asking whether a subject is a member of every counted region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Membership {
    /// No region counts, so membership says nothing.
    NoRegions,
    /// The subject is a member (or owner) of every counted region.
    Success,
    /// The subject is not a member of at least one counted region.
    Fail,
}

/// Whatever is asking. A player, a group, or nothing at all.
///
/// `seen` is the walk from the queried region up its parent chain, which is
/// what makes `MEMBERS`-only flags on a parent apply when the subject belongs to
/// the child.
pub trait Subject {
    /// The subject's association with the regions walked so far.
    fn association(&self, seen: &[&Region]) -> Association;
}

/// A subject that belongs to nothing, used for non-player actions.
#[derive(Clone, Copy, Debug, Default)]
pub struct Anonymous;

impl Subject for Anonymous {
    fn association(&self, _seen: &[&Region]) -> Association {
        Association::NonMember
    }
}

/// The regions that apply at a position, in normative order.
pub trait ApplicableRegionSet {
    /// Whether this is one of the virtual sets (regions disabled, load failed)
    /// rather than a real query result.
    fn is_virtual(&self) -> bool;

    /// The regions, highest priority first, children before parents.
    fn regions(&self) -> &[Region];

    /// Every effective value for a flag, in deterministic order.
    fn query_all_values(&self, subject: Option<&dyn Subject>, flag: &str) -> Vec<FlagValue>;

    /// The winning value for a flag, if any.
    fn query_value(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<FlagValue>;

    /// The winning state for a state flag.
    fn query_state(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<State>;

    /// A keyed sub-value of a map flag, with an optional fallback flag.
    fn query_map_value(
        &self,
        subject: Option<&dyn Subject>,
        flag: &str,
        key: &str,
        fallback: Option<&str>,
    ) -> Option<FlagValue>;

    /// Whether the subject is a member of every counted region.
    fn membership(&self, subject: &dyn Subject) -> Membership;
}
