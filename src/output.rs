//! What `cogs` tells the person running it. It all goes to standard error, so that standard output
//! holds only what a command was asked to print.

use std::io::{self, Write};

use crate::error::Error;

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

fn print_line(message: &str) {
    let _ = writeln!(io::stderr(), "{message}"); // `eprintln!` panics when nobody can read it
}
