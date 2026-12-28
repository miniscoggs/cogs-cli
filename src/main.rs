//! The `cogs` program. Everything it does is in the library beside it, where the tests can reach it.

use std::process::ExitCode;

fn main() -> ExitCode {
    cogs_cli::run()
}
