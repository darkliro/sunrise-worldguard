//! Flag codecs.
//!
//! Owner: lane **W1-A**.
//!
//! Lands: `parse(flag, input) -> FlagValue` and `marshal(FlagValue) -> String`
//! for every flag class, plus the registry that keys them by name.
//!
//! Syntax per class, from upstream:
//!
//! * `StateFlag`: `allow` / `deny` / `none` (case-insensitive).
//! * `BooleanFlag`: `true|false|yes|no|on|off|1|0`, anything else is an error.
//! * `IntegerFlag` / `DoubleFlag`: a number, with upstream's error text.
//! * `SetFlag`: comma-separated, each element parsed by the sub-flag.
//! * `LocationFlag`: `here`, or `x,y,z[,yaw,pitch]`.
//! * `VectorFlag`: `here`, or `x,y,z`.
//! * `RegistryFlag`: a registry id, validated against the game registry.
//! * `StringFlag`: free text with `\n` escapes and colour macros.
//!
//! Name matching is `fuzzyMatchFlag`: strip `-` from both sides and compare
//! case-insensitively, exact match only. There is no prefix matching.
