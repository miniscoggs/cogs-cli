//! Runs the built program as a person would.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::empty_folder;

const GAME: &str = "[game]\nname = \"my_game\"\ntitle = \"My Game\"\n\
                    [engine]\nversion = \"0.0.1\"\n[targets.web]\n";

fn cogs(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cogs"))
        .args(arguments)
        .current_dir(folder)
        .env("COGS_HOME", folder.join("cogs-home"))
        .env_remove("COGS_ENGINE_DIR")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn help_lists_every_command() {
    let output = cogs(&empty_folder("help"), &["--help"]);
    assert_eq!(output.status.code(), Some(0));
    let help = text(&output.stdout);
    for command in [
        "new", "fetch", "build", "test", "run", "doctor", "cache", "self",
    ] {
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(&format!("{command} "))),
            "{command} is not in:\n{help}"
        );
    }
}

#[test]
fn version_names_the_version_and_the_host() {
    let output = cogs(&empty_folder("version"), &["--version"]);
    assert_eq!(output.status.code(), Some(0));
    let host = cogs_cli::host::Host::current().unwrap();
    assert_eq!(
        text(&output.stdout).trim_end(),
        format!("cogs {} ({host})", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn wrong_usage_exits_with_2() {
    let folder = empty_folder("wrong_usage");
    assert_eq!(cogs(&folder, &["bake"]).status.code(), Some(2));
    assert_eq!(cogs(&folder, &["cache", "clean"]).status.code(), Some(2));
}

#[test]
fn a_folder_with_no_game_is_refused() {
    let folder = empty_folder("no_game");
    for command in ["fetch", "build", "test", "run"] {
        let output = cogs(&folder, &[command]);
        assert_eq!(output.status.code(), Some(1));
        let message = text(&output.stderr);
        assert!(message.starts_with("error: "), "{message}");
        assert!(
            message.contains("is not inside a game: there is no engine.toml"),
            "{message}"
        );
        assert!(message.contains("no_game"), "{message}");
    }
}

#[test]
fn a_bad_engine_version_is_refused_from_anywhere_in_the_game() {
    let folder = empty_folder("bad_version");
    let inside = folder.join("src").join("view");
    fs::create_dir_all(&inside).unwrap();
    fs::write(folder.join("engine.toml"), GAME.replace("0.0.1", ">=0.0.1")).unwrap();

    let output = cogs(&inside, &["build", "--target", "web"]);
    assert_eq!(output.status.code(), Some(1));
    let message = text(&output.stderr);
    assert!(
        message.trim_end().ends_with(
            "engine.toml: [engine] version: '>=0.0.1' must be one version, eg 0.0.1, not a range"
        ),
        "{message}"
    );
}

#[test]
fn the_nearest_game_is_the_one_used() {
    let folder = empty_folder("nearest_game");
    let inner = folder.join("inner");
    fs::create_dir_all(inner.join("src")).unwrap();
    fs::write(folder.join("engine.toml"), GAME).unwrap();
    fs::write(inner.join("engine.toml"), GAME.replace("my_game", "inner")).unwrap();

    let project = cogs_cli::project::Project::find(&inner.join("src")).unwrap();
    assert_eq!(project.name, "inner");
    assert_eq!(project.folder, inner);
}
