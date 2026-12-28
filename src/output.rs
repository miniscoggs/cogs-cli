//! What `cogs` tells the person running it. It all goes to standard error, so that standard output
//! holds only what a command was asked to print, its `answer`.

use std::io::{self, Write};

use crate::error::Error;

const MEGABYTE: f64 = 1_000_000.0;
const GIGABYTE: f64 = 1_000_000_000.0;

/// How much to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// Errors alone.
    Quiet,
    Normal,
    /// Also each detail, eg every program that is started.
    Verbose,
}

impl Output {
    pub fn error(self, error: &Error) {
        print_line(&format!("error: {error}"));
    }

    /// Says what is being done.
    pub fn note(self, message: &str) {
        if self != Output::Quiet {
            print_line(message);
        }
    }

    /// Says what only somebody looking for a problem wants to know.
    pub fn detail(self, message: &str) {
        if self == Output::Verbose {
            print_line(message);
        }
    }
}

/// Prints one line of what the command was asked for, however little is to be said besides.
pub fn answer(line: &str) {
    let _ = writeln!(io::stdout(), "{line}"); // the reader may have gone, eg `head`
}

/// A number of bytes as a person would say it, eg "1.2 GB".
pub fn describe_size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes < GIGABYTE {
        format!("{:.1} MB", bytes / MEGABYTE)
    } else {
        format!("{:.1} GB", bytes / GIGABYTE)
    }
}

fn print_line(message: &str) {
    let _ = writeln!(io::stderr(), "{message}"); // `eprintln!` panics when nobody can read it
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_in_the_unit_that_suits_it() {
        assert_eq!(describe_size(0), "0.0 MB");
        assert_eq!(describe_size(57_040_000), "57.0 MB");
        assert_eq!(describe_size(1_250_000_000), "1.2 GB");
    }
}
