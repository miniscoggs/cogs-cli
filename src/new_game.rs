//! Makes a new game. The engine's own script writes it, so the files always suit that engine.

use std::fs;
use std::io;
use std::path::Path;

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::output::Output;
use crate::process;
use crate::tools::{Program, Tools};
use crate::version::Version;

/// Refuses a name no game can have. The engine refuses a few more, which its build uses itself.
pub fn check_name(name: &str) -> Result<()> {
    let is_word = |character: char| matches!(character, 'a'..='z' | '0'..='9' | '_');
    if !name.starts_with(|first: char| first.is_ascii_lowercase()) || !name.chars().all(is_word) {
        // the words the engine's own reader uses
        return Err(Error::Usage(format!(
            "'{name}' must be lower-case letters, digits and underscores, starting with a letter"
        )));
    }
    Ok(())
}

/// Refuses a folder that a new game cannot be written into.
pub fn check_folder(folder: &Path) -> Result<()> {
    match fs::read_dir(folder) {
        Ok(mut items) => match items.next() {
            Some(_) => Err(Error::in_file(folder, "is there already and is not empty")),
            None => Ok(()),
        },
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(cause) => Err(Error::io(folder, "cannot be the game's folder", &cause)),
    }
}

/// Writes the game into `folder` with the engine's own script. Python must have been fetched.
pub fn make(
    engine: &Engine,
    tools: &Tools,
    name: &str,
    title: Option<&str>,
    folder: &Path,
    output: Output,
) -> Result<()> {
    let mut command = process::command(&tools.program(Program::Python)?);
    command
        .args(engine.script_arguments(&engine.contract.commands.new))
        .args(["--name", name]);
    if let Some(title) = title {
        command.args(["--title", title]);
    }
    command.arg("--out").arg(folder);
    process::run_quietly(&mut command, "make the game", output)
}

/// What to tell somebody whose game was just made. `path` is the folder they asked for, if any.
pub fn next_steps(name: &str, path: Option<&Path>, version: Version) -> String {
    let folder = path.unwrap_or(Path::new(name)).display().to_string();
    let folder = if folder.contains(' ') {
        format!("\"{folder}\"")
    } else {
        folder
    };
    format!(
        "made {name}, a game for engine {version}. Next:\n  \
         cd {folder}\n  \
         cogs run    build it and play it\n\
         Its source is in the folder src, and its pictures and sounds go in assets."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_cannot_be_a_games_is_refused() {
        for name in ["my_game", "a", "game2"] {
            check_name(name).unwrap();
        }
        for name in [
            "",
            "My_game",
            "my-game",
            "2games",
            "_game",
            "caf\u{e9}",
            "../game",
        ] {
            let error = check_name(name).unwrap_err();
            assert_eq!(error.exit_code(), 2);
            assert!(error.to_string().starts_with(&format!("'{name}' must be ")));
        }
    }

    #[test]
    fn a_folder_with_a_space_can_be_copied_from_the_next_steps() {
        let version = Version::of_this_tool();
        let steps = next_steps("my_game", None, version);
        assert!(steps.contains("\n  cd my_game\n"), "{steps}");
        let steps = next_steps("my_game", Some(Path::new("My Games/one")), version);
        assert!(steps.contains("\n  cd \"My Games/one\"\n"), "{steps}");
    }
}
