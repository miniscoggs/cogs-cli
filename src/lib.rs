//! What the `cogs` program is made of, one module for each idea.

pub mod build;
pub mod cache;
pub mod captured;
pub mod command_line;
pub mod commands;
pub mod compiler;
pub mod contract;
pub mod doctor;
pub mod download;
pub mod emscripten;
pub mod engine;
pub mod environment;
pub mod error;
pub mod host;
pub mod housekeeping;
pub mod install;
pub mod lock;
pub mod new_game;
pub mod output;
pub mod play;
pub mod process;
pub mod progress;
pub mod project;
pub mod releases;
pub mod target;
pub mod tools;
pub mod unpack;
pub mod update;
pub mod version;
pub mod web_server;

use std::process::ExitCode;

use clap::Parser;

use command_line::CommandLine;

/// Reads the command line, does what it asks and says how that went.
pub fn run() -> ExitCode {
    let command_line = CommandLine::parse(); // prints help and wrong usage itself, then exits
    let output = command_line.global.output();
    match commands::run(&command_line) {
        Ok(exit_code) => ExitCode::from(exit_code),
        Err(error) => {
            output.error(&error);
            ExitCode::from(error.exit_code())
        }
    }
}
