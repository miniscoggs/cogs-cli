//! A version of the engine or of this tool: three numbers, eg 0.0.1.

use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)] // ordered by the first field that differs
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// This tool's own version.
    pub fn of_this_tool() -> Version {
        env!("CARGO_PKG_VERSION")
            .parse()
            .expect("Cargo.toml holds a version of three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for Version {
    type Err = String;

    /// Fails with the words the engine's own reader of `engine.toml` uses.
    fn from_str(text: &str) -> std::result::Result<Version, String> {
        read_numbers(text)
            .filter(|version| version.to_string() == text) // no sign or leading zero
            .ok_or_else(|| format!("'{text}' must be one version, eg 0.0.1, not a range"))
    }
}

fn read_numbers(text: &str) -> Option<Version> {
    let mut parts = text.split('.');
    let version = Version {
        major: parts.next()?.parse().ok()?,
        minor: parts.next()?.parse().ok()?,
        patch: parts.next()?.parse().ok()?,
    };
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        text.parse().unwrap()
    }

    #[test]
    fn three_numbers_are_a_version() {
        assert_eq!(
            version("1.20.3"),
            Version {
                major: 1,
                minor: 20,
                patch: 3
            }
        );
        assert_eq!(version("1.20.3").to_string(), "1.20.3");
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
    }

    #[test]
    fn anything_else_is_refused_in_the_engine_readers_words() {
        for text in [
            "", "1", "0.1", "0.0.1.2", "^0.0.1", "0.0.x", "+0.0.1", "0.0.01", " 0.0.1", "v0.0.1",
        ] {
            assert_eq!(
                text.parse::<Version>().unwrap_err(),
                format!("'{text}' must be one version, eg 0.0.1, not a range")
            );
        }
    }
}
