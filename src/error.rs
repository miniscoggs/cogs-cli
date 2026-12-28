//! The one error type: what went wrong, and in which file and at which key where there is one.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// The command was given something it cannot take.
    Usage(String),
    /// A file is wrong or cannot be used, at `key` if one part of it is to blame.
    File {
        file: PathBuf,
        key: Option<String>,
        reason: String,
    },
    /// Anything else that went wrong.
    Failed(String),
}

impl Error {
    pub fn in_file(file: &Path, reason: impl Into<String>) -> Error {
        Error::File {
            file: file.to_path_buf(),
            key: None,
            reason: reason.into(),
        }
    }

    pub fn at_key(file: &Path, key: impl Into<String>, reason: impl Into<String>) -> Error {
        Error::File {
            file: file.to_path_buf(),
            key: Some(key.into()),
            reason: reason.into(),
        }
    }

    /// A file or folder the system would not let us use; `action` is eg "cannot be read".
    pub fn io(file: &Path, action: &str, cause: &io::Error) -> Error {
        Error::in_file(file, format!("{action}: {cause}"))
    }

    /// What `cogs` exits with: 2 for wrong usage, as the argument parser does, else 1.
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Usage(_) => 2,
            Error::File { .. } | Error::Failed(_) => 1,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Usage(reason) | Error::Failed(reason) => write!(formatter, "{reason}"),
            Error::File { file, key, reason } => {
                write!(formatter, "{}: ", file.display())?;
                if let Some(key) = key {
                    write!(formatter, "{key}: ")?;
                }
                write!(formatter, "{reason}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_names_the_file_the_key_and_the_reason() {
        let error = Error::at_key(Path::new("engine.toml"), "[game] name", "is missing");
        assert_eq!(error.to_string(), "engine.toml: [game] name: is missing");
        assert_eq!(error.exit_code(), 1);
    }

    #[test]
    fn a_message_without_a_key_names_the_file_and_the_reason() {
        let error = Error::in_file(Path::new("cli.json"), "is not JSON");
        assert_eq!(error.to_string(), "cli.json: is not JSON");
    }

    #[test]
    fn only_wrong_usage_exits_with_2() {
        assert_eq!(Error::Usage("no".to_string()).exit_code(), 2);
        assert_eq!(Error::Failed("no".to_string()).exit_code(), 1);
    }
}
