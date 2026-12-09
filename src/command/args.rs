//! Argument parsing shared by every command.
//!
//! Owner: **ARCH**, frozen. WorldGuard's grammar is a positional list plus
//! single-letter flags declared per command (`flags = "g:w:eh:"` in the Java
//! annotation, where `:` means the letter takes a value). Letters are combined
//! freely (`-fuw world`), and a value attached to its letter (`-gmembers`) is
//! the same as a separate token (`-g members`).
//!
//! Two rules keep this honest:
//!
//! * a token that starts with `-` and whose first character is **not** a
//!   declared letter is positional, so negative numbers and `-` survive;
//! * a letter that takes a value must get one, or the whole parse fails: a
//!   silently ignored `-w` would apply a command to the wrong world.

use std::collections::BTreeMap;

use crate::error::{Error, Result};

/// A parsed command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    positional: Vec<String>,
    letters: BTreeMap<char, Option<String>>,
}

impl Args {
    /// Tokenise `input` against a letter-flag specification.
    ///
    /// `spec` uses the upstream notation: a letter followed by `:` takes a
    /// value. `"g:w:eh:"` declares `g` and `w` with values, `e` and `h` without.
    pub fn parse(input: &str, spec: &str) -> Result<Self> {
        let requires_value = value_letters(spec);
        let mut positional = Vec::new();
        let mut letters = BTreeMap::new();
        let mut tokens = input.split_whitespace().peekable();

        while let Some(token) = tokens.next() {
            // A flag group starts with `-` and an ASCII letter. Anything else
            // that starts with `-` (a negative number, a lone dash) is a
            // positional argument.
            let is_flag_group = token
                .strip_prefix('-')
                .and_then(|rest| rest.chars().next())
                .is_some_and(|first| first.is_ascii_alphabetic());

            if !is_flag_group {
                positional.push(token.to_owned());
                continue;
            }

            let mut rest = &token[1..];
            while let Some(letter) = rest.chars().next() {
                rest = &rest[letter.len_utf8()..];
                match requires_value.get(&letter) {
                    Some(true) => {
                        let value = if rest.is_empty() {
                            tokens.next().map(str::to_owned)
                        } else {
                            Some(rest.to_owned())
                        };
                        let value = value.ok_or_else(|| {
                            Error::Usage(format!("The -{letter} flag needs a value"))
                        })?;
                        if letters.insert(letter, Some(value)).is_some() {
                            return Err(Error::Usage(format!(
                                "The -{letter} flag was given more than once"
                            )));
                        }
                        rest = "";
                    }
                    Some(false) => {
                        if letters.insert(letter, None).is_some() {
                            return Err(Error::Usage(format!(
                                "The -{letter} flag was given more than once"
                            )));
                        }
                    }
                    None => {
                        return Err(Error::Usage(format!(
                            "Unknown flag -{letter}; this command accepts {}",
                            display_letters(spec)
                        )));
                    }
                }
            }
        }

        Ok(Self {
            positional,
            letters,
        })
    }

    /// The number of positional arguments.
    pub fn len(&self) -> usize {
        self.positional.len()
    }

    /// Whether there are no positional arguments.
    pub fn is_empty(&self) -> bool {
        self.positional.is_empty()
    }

    /// A positional argument by index.
    pub fn get(&self, index: usize) -> Option<&str> {
        self.positional.get(index).map(String::as_str)
    }

    /// A positional argument by index, or a usage error.
    pub fn require(&self, index: usize, what: &str) -> Result<&str> {
        self.get(index)
            .ok_or_else(|| Error::Usage(format!("Missing {what}")))
    }

    /// Every positional argument from `start`, joined by single spaces.
    ///
    /// `/rg flag <id> <flag> <value…>` relies on this: the value may contain
    /// spaces and is not re-tokenised.
    pub fn joined_from(&self, start: usize) -> Option<String> {
        let slice = self.positional.get(start..)?;
        (!slice.is_empty()).then(|| slice.join(" "))
    }

    /// All positional arguments.
    pub fn positional(&self) -> &[String] {
        &self.positional
    }

    /// Whether a letter flag was given.
    pub fn has(&self, letter: char) -> bool {
        self.letters.contains_key(&letter)
    }

    /// The value of a letter flag, if it was given one.
    pub fn value(&self, letter: char) -> Option<&str> {
        self.letters.get(&letter).and_then(Option::as_deref)
    }

    /// A letter flag parsed as an integer, such as `-h <page>`.
    pub fn value_as<T: std::str::FromStr>(&self, letter: char) -> Result<Option<T>> {
        match self.value(letter) {
            None => Ok(None),
            Some(raw) => raw.parse().map(Some).map_err(|_| {
                Error::Usage(format!("The -{letter} flag needs a number, got '{raw}'"))
            }),
        }
    }
}

/// The declared letters and whether each takes a value.
fn value_letters(spec: &str) -> BTreeMap<char, bool> {
    let mut map = BTreeMap::new();
    let mut chars = spec.chars().peekable();
    while let Some(letter) = chars.next() {
        if letter == ':' {
            continue;
        }
        let takes_value = chars.peek() == Some(&':');
        if takes_value {
            chars.next();
        }
        map.insert(letter, takes_value);
    }
    map
}

fn display_letters(spec: &str) -> String {
    let letters: Vec<String> = value_letters(spec)
        .into_iter()
        .map(|(letter, takes_value)| {
            if takes_value {
                format!("-{letter} <value>")
            } else {
                format!("-{letter}")
            }
        })
        .collect();
    if letters.is_empty() {
        "no flags".to_owned()
    } else {
        letters.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_only() {
        let args = Args::parse("spawn alice bob", "").unwrap();
        assert_eq!(args.len(), 3);
        assert_eq!(args.get(0), Some("spawn"));
        assert_eq!(args.joined_from(1).as_deref(), Some("alice bob"));
        assert!(args.joined_from(3).is_none());
    }

    #[test]
    fn value_flag_separate_token() {
        let args = Args::parse("-w minecraft:nether a", "w:").unwrap();
        assert_eq!(args.value('w'), Some("minecraft:nether"));
        assert_eq!(args.get(0), Some("a"));
    }

    #[test]
    fn value_flag_attached() {
        let args = Args::parse("-gmembers a", "g:").unwrap();
        assert_eq!(args.value('g'), Some("members"));
        assert_eq!(args.get(0), Some("a"));
    }

    #[test]
    fn boolean_flags_combine() {
        let args = Args::parse("-fuw world id", "fuw:").unwrap();
        assert!(args.has('f'));
        assert!(args.has('u'));
        assert_eq!(args.value('w'), Some("world"));
        assert_eq!(args.get(0), Some("id"));
    }

    #[test]
    fn boolean_flag_does_not_swallow_the_next_token() {
        let args = Args::parse("-e build", "e").unwrap();
        assert!(args.has('e'));
        assert_eq!(args.get(0), Some("build"));
        assert_eq!(args.value('e'), None);
    }

    #[test]
    fn negative_numbers_stay_positional() {
        let args = Args::parse("-5 -12 3", "").unwrap();
        assert_eq!(
            args.positional(),
            ["-5".to_owned(), "-12".to_owned(), "3".to_owned()]
        );
    }

    #[test]
    fn unknown_letter_is_an_error() {
        let error = Args::parse("-z", "ab").unwrap_err();
        assert!(error.to_string().contains("Unknown flag -z"), "{error}");
    }

    #[test]
    fn missing_value_is_an_error() {
        let error = Args::parse("-w", "w:").unwrap_err();
        assert!(error.to_string().contains("needs a value"), "{error}");
    }

    #[test]
    fn repeated_letter_is_an_error() {
        let error = Args::parse("-a -a", "a").unwrap_err();
        assert!(error.to_string().contains("more than once"), "{error}");
    }

    #[test]
    fn value_flag_can_take_a_negative_number() {
        let args = Args::parse("-p -4 x", "p:").unwrap();
        assert_eq!(args.value('p'), Some("-4"));
        assert_eq!(args.get(0), Some("x"));
    }

    #[test]
    fn integer_flags_parse_or_fail() {
        let args = Args::parse("-h 2", "h:").unwrap();
        assert_eq!(args.value_as::<u32>('h').unwrap(), Some(2));
        let bad = Args::parse("-h two", "h:").unwrap();
        assert!(bad.value_as::<u32>('h').is_err());
        let absent = Args::parse("x", "h:").unwrap();
        assert_eq!(absent.value_as::<u32>('h').unwrap(), None);
    }

    #[test]
    fn a_lone_dash_is_positional() {
        let args = Args::parse("- x", "").unwrap();
        assert_eq!(args.get(0), Some("-"));
        assert_eq!(args.get(1), Some("x"));
    }
}
