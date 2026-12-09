//! Typed errors. Every failure that upstream logs and skips must be one of
//! these instead: no silent permissive default, no panicking path in a query.

use std::fmt;

use crate::ids::RegionId;

/// The crate result type.
pub type Result<T> = std::result::Result<T, Error>;

/// A failure that the caller must decide about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A region id violates the upstream `isValidId` grammar.
    InvalidRegionId {
        /// The rejected id, before normalisation.
        id: String,
    },
    /// Another region already uses this id.
    DuplicateRegion(RegionId),
    /// The requested region does not exist.
    UnknownRegion(RegionId),
    /// Setting this parent would close an inheritance cycle.
    CircularInheritance {
        /// The child whose parent was being set.
        child: RegionId,
        /// The parent that would have closed the cycle.
        parent: RegionId,
    },
    /// A flag name is not in the registry.
    UnknownFlag(String),
    /// A flag value could not be parsed for its type.
    InvalidFlagValue {
        /// The flag being set.
        flag: String,
        /// The input, as the user typed it.
        input: String,
        /// What the parser expected.
        expected: &'static str,
    },
    /// A flag has no companion group flag, so `-g` is meaningless for it.
    NoRegionGroup(String),
    /// A region of an unknown storage type appeared in a file.
    UnknownRegionType(String),
    /// Persistence failed.
    Storage(String),
    /// A command was refused because the sender lacks the node.
    PermissionDenied {
        /// The permission node that was required.
        node: String,
    },
    /// A command's arguments did not parse.
    Usage(String),
    /// A configured limit was exceeded.
    Limit(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegionId { id } => write!(f, "Invalid region ID: {id}"),
            Self::DuplicateRegion(id) => write!(f, "A region named '{id}' already exists"),
            Self::UnknownRegion(id) => write!(f, "There is no region named '{id}'"),
            Self::CircularInheritance { child, parent } => {
                write!(
                    f,
                    "Setting '{parent}' as the parent of '{child}' would create a cycle"
                )
            }
            Self::UnknownFlag(name) => write!(f, "There is no flag named '{name}'"),
            Self::InvalidFlagValue {
                flag,
                input,
                expected,
            } => write!(
                f,
                "Invalid value '{input}' for flag '{flag}': expected {expected}"
            ),
            Self::NoRegionGroup(name) => {
                write!(f, "Region flag '{name}' does not have a group flag")
            }
            Self::UnknownRegionType(name) => {
                write!(f, "Unknown region type '{name}' in region storage")
            }
            Self::Storage(message) => write!(f, "Region storage error: {message}"),
            Self::PermissionDenied { node } => write!(f, "Missing permission '{node}'"),
            Self::Usage(message) => write!(f, "{message}"),
            Self::Limit(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<Error> for String {
    fn from(value: Error) -> Self {
        value.to_string()
    }
}
