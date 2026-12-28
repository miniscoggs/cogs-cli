//! Starts other programs. Everything `cogs` runs is started with a `command` from here.

use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitStatus, Stdio};

use crate::error::{Error, Result};
use crate::output::Output;

/// A command that runs `program`. Give it arguments, a folder and more, then run it.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    // or Python would write into the engine's folder, which must stay as it was fetched
    command.env("PYTHONDONTWRITEBYTECODE", "1");
    // meant for the user's own Python; the cache's would look for its library there
    command.env_remove("PYTHONHOME").env_remove("PYTHONPATH");
    command
}

/// The user's `PATH` with `folders` before everything else in it.
pub fn path_starting_with(folders: &[PathBuf]) -> Result<OsString> {
    let users = env::var_os("PATH").unwrap_or_default();
    let all = folders.iter().cloned().chain(env::split_paths(&users));
    env::join_paths(all).map_err(|cause| {
        let names: Vec<_> = folders
            .iter()
            .map(|folder| folder.to_string_lossy())
            .collect();
        Error::Failed(format!(
            "{} cannot be put on PATH: {cause}",
            names.join(", ")
        ))
    })
}

/// Runs `command` to its end and keeps what it prints for the error message, or for `--verbose`.
/// `purpose` is what the error says could not be done, eg "install the engine's packages".
pub fn run_quietly(command: &mut Command, purpose: &str, output: Output) -> Result<()> {
    let finished = run(command, purpose, output)?;
    let printed = [&finished.stdout, &finished.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes))
        .concat();
    let printed = printed.trim_end();
    check_ended_well(command, purpose, finished.status, printed)?;
    if !printed.is_empty() {
        output.detail(printed);
    }
    Ok(())
}

/// Runs `command` to its end and gives what it printed on standard output.
pub fn run_for_answer(command: &mut Command, purpose: &str, output: Output) -> Result<Vec<u8>> {
    let finished = run(command, purpose, output)?;
    let errors = String::from_utf8_lossy(&finished.stderr);
    check_ended_well(command, purpose, finished.status, errors.trim_end())?;
    Ok(finished.stdout)
}

/// Runs `command` to its end and lets the user see what it prints as it prints it, unless they want
/// to see only errors.
pub fn run_in_view(command: &mut Command, purpose: &str, output: Output) -> Result<()> {
    if output == Output::Quiet {
        return run_quietly(command, purpose, output);
    }
    for (name, value) in command.get_envs() {
        let name = name.display();
        output.detail(&match value {
            Some(value) => format!("with {name}={}", value.display()),
            None => format!("without {name}"),
        });
    }
    output.detail(&format!("running {}", describe(command)));
    let status = command
        .stdin(Stdio::null())
        .status()
        .map_err(|cause| cannot_start(command, purpose, &cause))?;
    check_ended_well(command, purpose, status, "")
}

/// Runs `command` to its end as if the user had started it: it has the keyboard, and how it ends is
/// for the caller to judge.
pub fn hand_over_to(command: &mut Command, purpose: &str, output: Output) -> Result<ExitStatus> {
    output.detail(&format!("running {}", describe(command)));
    command
        .status()
        .map_err(|cause| cannot_start(command, purpose, &cause))
}

fn run(command: &mut Command, purpose: &str, output: Output) -> Result<process::Output> {
    output.detail(&format!("running {}", describe(command)));
    command
        .stdin(Stdio::null())
        .output()
        .map_err(|cause| cannot_start(command, purpose, &cause))
}

fn cannot_start(command: &Command, purpose: &str, cause: &io::Error) -> Error {
    let line = describe(command);
    Error::Failed(format!(
        "cannot {purpose}: {line} cannot be started: {cause}"
    ))
}

fn check_ended_well(
    command: &Command,
    purpose: &str,
    status: ExitStatus,
    printed: &str,
) -> Result<()> {
    if status.success() {
        return Ok(());
    }
    let message = format!(
        "cannot {purpose}: {} ended with {status}\n{printed}",
        describe(command)
    );
    Err(Error::Failed(message.trim_end().to_string()))
}

fn describe(command: &Command) -> String {
    let words: Vec<_> = [command.get_program()]
        .into_iter()
        .chain(command.get_args())
        .map(|word| word.to_string_lossy())
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_given_folders_come_first_on_path() {
        let folders = [PathBuf::from("node"), PathBuf::from("python")];
        let path = path_starting_with(&folders).unwrap();
        let users = env::var_os("PATH").unwrap();
        let expected: Vec<_> = folders
            .into_iter()
            .chain(env::split_paths(&users))
            .collect();
        assert_eq!(env::split_paths(&path).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let error = run_quietly(
            command(Path::new("no-such-program")).arg("--now"),
            "do it",
            Output::Quiet,
        )
        .unwrap_err()
        .to_string();
        let start = "cannot do it: no-such-program --now cannot be started: ";
        assert!(error.starts_with(start), "{error}");
    }
}
