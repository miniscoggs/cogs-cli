//! Shows how far a download is: one line that keeps changing on a terminal, and a plain line now
//! and then where the output is kept, eg in a CI log.

use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use crate::output::Output;

const REDRAW_EVERY: Duration = Duration::from_millis(100);
const NEW_LINE_EVERY: Duration = Duration::from_secs(10);
const MEGABYTE: f64 = 1_000_000.0;

/// Ends its line when it is dropped.
pub struct Progress<'a> {
    what: &'a str,
    total: Option<u64>,
    done: u64,
    shown_at: Instant,
    on_terminal: bool,
    quiet: bool,
}

impl<'a> Progress<'a> {
    /// `total` is the size in bytes, if the server gave it.
    pub fn start(what: &'a str, total: Option<u64>, output: Output) -> Progress<'a> {
        let progress = Progress {
            what,
            total,
            done: 0,
            shown_at: Instant::now(),
            on_terminal: io::stderr().is_terminal(),
            quiet: output == Output::Quiet,
        };
        progress.show();
        progress
    }

    pub fn add(&mut self, bytes: usize) {
        self.done += bytes as u64;
        let pause = if self.on_terminal {
            REDRAW_EVERY
        } else {
            NEW_LINE_EVERY
        };
        if self.shown_at.elapsed() >= pause {
            self.shown_at = Instant::now();
            self.show();
        }
    }

    fn show(&self) {
        if self.quiet {
            return;
        }
        let line = describe(self.what, self.done, self.total);
        let mut stderr = io::stderr();
        // showing progress must never stop a download, so a failure to print is let go
        let _ = if self.on_terminal {
            write!(stderr, "\r{line}").and_then(|()| stderr.flush())
        } else {
            writeln!(stderr, "{line}")
        };
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        if self.on_terminal && !self.quiet {
            self.show();
            let _ = writeln!(io::stderr());
        }
    }
}

fn describe(what: &str, done: u64, total: Option<u64>) -> String {
    let done = done as f64 / MEGABYTE;
    match total {
        Some(total) => {
            let total = total as f64 / MEGABYTE;
            format!("downloading {what}: {done:.1} of {total:.1} MB")
        }
        None => format!("downloading {what}: {done:.1} MB"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_how_much_there_is_when_that_is_known() {
        assert_eq!(
            describe("cmake 4.5.2", 1_250_000, Some(57_000_000)),
            "downloading cmake 4.5.2: 1.2 of 57.0 MB"
        );
        assert_eq!(
            describe("engine 0.0.1", 0, None),
            "downloading engine 0.0.1: 0.0 MB"
        );
    }
}
