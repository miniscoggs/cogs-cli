//! What a game is built for: the target it runs on and the profile it is built with.

use std::fmt;

use clap::ValueEnum;

/// A system that a game can be made to run on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Target {
    Windows,
    Macos,
    Web,
}

impl Target {
    pub const ALL: [Target; 3] = [Target::Windows, Target::Macos, Target::Web];

    /// The name in `engine.toml`, `cli.json` and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Target::Windows => "windows",
            Target::Macos => "macos",
            Target::Web => "web",
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// How a game is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Profile {
    /// For working on the game: every check and the developer tools
    Debug,
    /// As fast as a release, with the engine's displays for finding problems
    Diagnostic,
    /// What players get
    Release,
}

impl Profile {
    /// The name in `cli.json` and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Debug => "debug",
            Profile::Diagnostic => "diagnostic",
            Profile::Release => "release",
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
