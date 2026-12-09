//! Validated identifiers.
//!
//! Upstream accepts `^[A-Za-z0-9_,'\-+/]{1,}$` and then lowercases through
//! `Normal.normalize`; storage keys and every lookup use the normalised form.
//! Keeping that in one newtype means no lane can accidentally compare a raw
//! input against a stored id.

use std::borrow::Borrow;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// The id of the region that receives every flag query as the lowest-priority
/// entry. Upstream identifies it by this literal id, not by its class.
pub const GLOBAL_REGION_ID: &str = "__global__";

/// A validated, normalised region id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RegionId(String);

impl RegionId {
    /// Validate and normalise an id.
    ///
    /// Normalisation is ASCII lowercasing, matching `Normal.normalize` for the
    /// character set the grammar allows.
    pub fn new(id: impl AsRef<str>) -> Result<Self, Error> {
        let raw = id.as_ref();
        if !is_valid_id(raw) {
            return Err(Error::InvalidRegionId { id: raw.to_owned() });
        }
        let mut normalised = String::with_capacity(raw.len());
        for ch in raw.chars() {
            normalised.extend(ch.to_lowercase());
        }
        Ok(Self(normalised))
    }

    /// The normalised id.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is the region that flag resolution treats as global.
    pub fn is_global(&self) -> bool {
        self.0 == GLOBAL_REGION_ID
    }
}

/// Upstream's `isValidId` grammar: at least one character, and only
/// alphanumerics, `_`, `,`, `'`, `-`, `+`, `/`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '_' | ',' | '\'' | '-' | '+' | '/')
        })
}

impl fmt::Display for RegionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RegionId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for RegionId {
    type Error = Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<RegionId> for String {
    fn from(value: RegionId) -> Self {
        value.0
    }
}

impl Borrow<str> for RegionId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// A dimension id, such as `minecraft:overworld`.
///
/// Stored as-is: upstream uses the world name verbatim in `LocationFlag` values
/// and in `worldguard.region.bypass.<world>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WorldId(String);

impl WorldId {
    /// Wrap a dimension id.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The dimension id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorldId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Borrow<str> for WorldId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_upstream_grammar() {
        for id in ["a", "spawn", "my_region", "Bob's,place-1+2/3", "A1"] {
            assert!(RegionId::new(id).is_ok(), "{id} should be valid");
        }
    }

    #[test]
    fn rejects_everything_outside_it() {
        for id in ["", "has space", "dot.ted", "colon:", "emoji😀", "a\nb"] {
            assert!(RegionId::new(id).is_err(), "{id} should be invalid");
        }
    }

    #[test]
    fn normalises_to_lowercase() {
        assert_eq!(RegionId::new("Spawn_Area").unwrap().as_str(), "spawn_area");
    }

    #[test]
    fn recognises_the_global_id() {
        assert!(RegionId::new("__global__").unwrap().is_global());
        assert!(!RegionId::new("global").unwrap().is_global());
    }

    #[test]
    fn orders_deterministically() {
        let mut ids: Vec<_> = ["b", "a", "c"]
            .into_iter()
            .map(|id| RegionId::new(id).unwrap())
            .collect();
        ids.sort();
        assert_eq!(
            ids.iter().map(RegionId::as_str).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
    }
}
