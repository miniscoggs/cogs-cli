//! The game that a command works on: the folder that holds `engine.toml`, and the little that
//! `cogs` needs to know from that file. The engine checks the rest of it when the game is built.

use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::error::{Error, Result};
use crate::host::Host;
use crate::target::Target;
use crate::version::Version;

pub const PROJECT_FILE: &str = "engine.toml";

#[derive(Debug)]
pub struct Project {
    pub folder: PathBuf,
    /// `[game] name`, which the build's files are named after.
    pub name: String,
    /// `[game] title`, for people to read.
    pub title: String,
    pub engine_version: Version,
    /// The targets that have a table.
    pub targets: Vec<Target>,
}

impl Project {
    /// The game that `start` is in: the nearest folder with an `engine.toml`, from `start` upwards.
    pub fn find(start: &Path) -> Result<Project> {
        Project::find_if_any(start)?.ok_or_else(|| {
            Error::Failed(format!(
                "{} is not inside a game: there is no {PROJECT_FILE} in it or in any folder above \
                 it. Go to a game's folder first, or make a game with `cogs new`",
                start.display()
            ))
        })
    }

    /// The same, or `None` when `start` is not in a game.
    pub fn find_if_any(start: &Path) -> Result<Option<Project>> {
        for folder in start.ancestors() {
            let file = folder.join(PROJECT_FILE);
            if file.is_file() {
                let text = fs::read_to_string(&file)
                    .map_err(|cause| Error::io(&file, "cannot be read", &cause))?;
                return Project::parse(folder, &text).map(Some);
            }
        }
        Ok(None)
    }

    /// Reads `text`, the `engine.toml` in `folder`.
    pub fn parse(folder: &Path, text: &str) -> Result<Project> {
        let file = folder.join(PROJECT_FILE);
        let document: Table = text
            .parse()
            .map_err(|cause| Error::in_file(&file, describe_toml_error(text, &cause)))?;
        let engine_version = read_text(&file, &document, "engine", "version")?
            .parse()
            .map_err(|reason: String| Error::at_key(&file, "[engine] version", reason))?;
        Ok(Project {
            folder: folder.to_path_buf(),
            name: read_text(&file, &document, "game", "name")?,
            title: read_text(&file, &document, "game", "title")?,
            engine_version,
            targets: read_targets(&file, &document)?,
        })
    }

    /// The target to build for on `host`: the one asked for, or the host's own.
    pub fn choose_target(&self, asked: Option<Target>, host: Host) -> Result<Target> {
        let target = asked.unwrap_or(host.default_target());
        if !host.can_build(target) {
            return Err(Error::Failed(format!(
                "a game for {target} cannot be built on {host}"
            )));
        }
        if !self.targets.contains(&target) {
            return Err(Error::at_key(
                &self.folder.join(PROJECT_FILE),
                format!("[targets.{target}]"),
                format!("is missing, so the game does not support {target}"),
            ));
        }
        Ok(target)
    }
}

/// The parser's own message is several lines with a drawing; this is one.
fn describe_toml_error(text: &str, cause: &toml::de::Error) -> String {
    let before = cause.span().and_then(|span| text.get(..span.start));
    match before {
        Some(before) => {
            let line = before.matches('\n').count() + 1;
            format!("is not TOML: line {line}: {}", cause.message())
        }
        None => format!("is not TOML: {}", cause.message()),
    }
}

fn read_table<'a>(file: &Path, document: &'a Table, name: &str) -> Result<Option<&'a Table>> {
    match document.get(name) {
        None => Ok(None),
        Some(Value::Table(table)) => Ok(Some(table)),
        Some(_) => Err(Error::at_key(file, format!("[{name}]"), "must be a table")),
    }
}

fn read_text(file: &Path, document: &Table, table_name: &str, key: &str) -> Result<String> {
    let value = read_table(file, document, table_name)?.and_then(|table| table.get(key));
    let reason = match value {
        Some(Value::String(text)) if !text.is_empty() => return Ok(text.clone()),
        Some(_) => "must be text in quotes",
        None => "is missing",
    };
    Err(Error::at_key(file, format!("[{table_name}] {key}"), reason))
}

fn read_targets(file: &Path, document: &Table) -> Result<Vec<Target>> {
    let Some(tables) = read_table(file, document, "targets")? else {
        return Ok(Vec::new());
    };
    Ok(Target::ALL
        .into_iter()
        .filter(|target| tables.contains_key(target.name()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = r#"
[game]
name = "cog_catcher"
title = "Cog Catcher"

[engine]
version = "0.0.1"
modules = ["ui"]

[targets.windows]
debug = "flag"

[targets.web]
"#;

    fn parse(text: &str) -> Result<Project> {
        Project::parse(Path::new("game"), text)
    }

    /// The message for `text`, without the file's name in front.
    fn reason(text: &str) -> String {
        let message = parse(text).unwrap_err().to_string();
        let file = Path::new("game").join(PROJECT_FILE).display().to_string();
        message
            .strip_prefix(&format!("{file}: "))
            .expect("the message names the file")
            .to_string()
    }

    #[test]
    fn reads_what_a_command_needs() {
        let project = parse(GAME).unwrap();
        assert_eq!(project.name, "cog_catcher");
        assert_eq!(project.title, "Cog Catcher");
        assert_eq!(project.engine_version.to_string(), "0.0.1");
        assert_eq!(project.targets, [Target::Windows, Target::Web]);
    }

    #[test]
    fn leaves_what_it_does_not_know_to_the_engine() {
        let text = GAME.replace("modules", "wheels") + "[targets.toaster]\n[music]\n";
        assert_eq!(
            parse(&text).unwrap().targets,
            [Target::Windows, Target::Web]
        );
    }

    #[test]
    fn a_problem_names_the_key_and_the_reason() {
        assert_eq!(reason(""), "[engine] version: is missing");
        assert_eq!(
            reason(&GAME.replace("\"0.0.1\"", "1")),
            "[engine] version: must be text in quotes"
        );
        assert_eq!(
            reason(&GAME.replace("0.0.1", "^0.0.1")),
            "[engine] version: '^0.0.1' must be one version, eg 0.0.1, not a range"
        );
        assert_eq!(
            reason(&GAME.replace("cog_catcher", "")),
            "[game] name: must be text in quotes"
        );
        assert_eq!(reason("engine = 1"), "[engine]: must be a table");
    }

    #[test]
    fn a_file_that_is_not_toml_is_refused_with_the_line() {
        let message = reason("[game]\nname = \n");
        assert!(message.starts_with("is not TOML: line 2: "), "{message}");
        assert_eq!(message.lines().count(), 1);
    }

    #[test]
    fn the_target_is_the_hosts_own_unless_one_is_asked_for() {
        let project = parse(GAME).unwrap();
        let choose = |asked, host| project.choose_target(asked, host);
        assert_eq!(choose(None, Host::WindowsX64).unwrap(), Target::Windows);
        assert_eq!(choose(None, Host::LinuxX64).unwrap(), Target::Web);
        assert_eq!(
            choose(Some(Target::Web), Host::WindowsX64).unwrap(),
            Target::Web
        );
    }

    #[test]
    fn a_target_the_game_or_the_host_lacks_is_refused() {
        let project = parse(GAME).unwrap();
        let no_table = project.choose_target(None, Host::MacosArm64).unwrap_err();
        assert!(
            no_table
                .to_string()
                .ends_with("[targets.macos]: is missing, so the game does not support macos")
        );
        let wrong_host = project
            .choose_target(Some(Target::Windows), Host::LinuxX64)
            .unwrap_err();
        assert_eq!(
            wrong_host.to_string(),
            "a game for windows cannot be built on linux-x64"
        );
        assert_eq!(wrong_host.exit_code(), 1);
        assert_eq!(no_table.exit_code(), 1);
    }
}
