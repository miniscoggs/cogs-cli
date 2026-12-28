//! `cogs new`, with stand-ins for the engine and Python.

mod common;
#[path = "common/fake_engine.rs"]
#[allow(dead_code)] // each test file needs some of it
mod fake_engine;
#[path = "common/server.rs"]
#[allow(dead_code)]
mod server;

use std::fs;
use std::process::Command;

use fake_engine::{Setup, text};

/// `cogs new` in the folder above the setup's game, with a list of releases that is not there.
fn new_command(setup: &Setup, arguments: &[&str]) -> Command {
    let mut command = setup.command(&[&["new"], arguments].concat());
    command
        .current_dir(&setup.folder)
        .env("COGS_ENGINE_RELEASES_URL", setup.url("releases.json"));
    command
}

/// Runs `cogs new`, which must fail before anything is fetched, and gives the exit code and error.
fn refusal(setup: &Setup, arguments: &[&str]) -> (Option<i32>, String) {
    let output = new_command(setup, arguments).output().unwrap();
    assert!(!setup.cache().engines().exists());
    (output.status.code(), text(&output.stderr))
}

#[test]
fn a_bad_name_or_a_folder_in_use_is_refused_before_anything_is_fetched() {
    let setup = Setup::new("new_refusals");
    let (code, said) = refusal(&setup, &["My-Game"]);
    assert_eq!(code, Some(2));
    assert!(said.starts_with("error: 'My-Game' must be "), "{said}");

    // the setup's own game is in the folder `game`
    for arguments in [&["game"][..], &["other", "--path", "game"]] {
        let (code, said) = refusal(&setup, arguments);
        assert_eq!(code, Some(1));
        assert!(
            said.contains("game: is there already and is not empty"),
            "{said}"
        );
    }
    let (code, said) = refusal(&setup, &["other", "--path", "game/engine.toml"]);
    assert_eq!(code, Some(1));
    assert!(
        said.contains("engine.toml: cannot be the game's folder"),
        "{said}"
    );
}

#[test]
fn without_a_released_version_one_must_be_named() {
    let setup = Setup::new("new_no_release");
    fs::write(setup.remote("releases.json"), "[]").unwrap();
    let (code, said) = refusal(&setup, &["my_game"]);
    assert_eq!(code, Some(1));
    assert!(
        said.contains("no version has been released yet. To choose"),
        "{said}"
    );
    assert!(said.contains("--engine"), "{said}");
}

#[test]
fn a_named_engine_folder_must_hold_the_version_asked_for() {
    let setup = Setup::new("new_other_version");
    let engine = setup.folder.join("engine");
    fs::create_dir(&engine).unwrap();
    fs::write(engine.join("cli.json"), setup.contract().to_string()).unwrap();
    let (code, said) = refusal(
        &setup,
        &["my_game", "--engine", "0.0.2", "--engine-dir", "engine"],
    );
    assert_eq!(code, Some(1));
    assert!(
        said.contains("--engine asks for 0.0.2, but the engine"),
        "{said}"
    );
    assert!(said.contains(" is 0.0.1"), "{said}");
}

/// The stand-in Python is a shell script, which cannot be a `python.exe`.
#[cfg(unix)]
mod with_a_fake_python {
    use serde_json::json;

    use super::*;
    use crate::server::Item;

    /// Stands in for the engine's script: writes down how it was run, and refuses one name.
    const SCRIPT: &str = "if [ \"$3\" = reserved ]; then echo 'choose another' >&2; exit 1; fi\n\
        for last in \"$@\"; do :; done\n\
        mkdir -p \"$last\"\n\
        printf '%s\\n' \"$0\" \"$@\" > \"$last/ran.txt\"\n";

    fn setup(test: &str) -> Setup {
        let setup = Setup::new(test);
        let mut contract = setup.contract();
        contract["commands"]["new"] = json!(["scripts/make.py", "--fresh"]);
        setup.publish_engine(
            &contract,
            &[Item::File("cogs-engine-0.0.1/scripts/make.py", SCRIPT)],
        );
        let releases = json!([{ "tag_name": "v0.0.1" }, { "tag_name": "a-library" }]);
        fs::write(setup.remote("releases.json"), releases.to_string()).unwrap();
        setup
    }

    fn arguments_of_script(setup: &Setup, game: &str) -> Vec<String> {
        let ran = fs::read_to_string(setup.folder.join(game).join("ran.txt")).unwrap();
        ran.lines().map(String::from).collect()
    }

    #[test]
    fn the_newest_engine_makes_the_game_with_its_own_script() {
        let setup = setup("new_game");
        let output = new_command(&setup, &["my_game"]).output().unwrap();
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{said}");

        let cache = setup.cache();
        let script = cache.engines().join("0.0.1/scripts/make.py");
        let folder = setup.folder.join("my_game");
        let expected = [
            script.to_str().unwrap(),
            "--fresh",
            "--name",
            "my_game",
            "--out",
            folder.to_str().unwrap(),
        ];
        assert_eq!(arguments_of_script(&setup, "my_game"), expected);
        assert!(said.contains("\n  cd my_game\n  cogs run "), "{said}");
        assert!(said.contains("folder src"), "{said}");
        // what only a build needs is left for the first build
        assert!(cache.tool("python", "3.13.18").is_ready());
        assert!(!cache.tool("cmake", "4.5.2").folder().exists());
    }

    #[test]
    fn the_title_the_version_and_the_folder_can_be_chosen() {
        let setup = setup("new_options");
        fs::remove_file(setup.remote("releases.json")).unwrap(); // not asked for
        fs::create_dir(setup.folder.join("empty")).unwrap();
        let arguments = ["my_game", "--title", "A \"Game\"", "--engine", "0.0.1"];
        let output = new_command(&setup, &[&arguments[..], &["--path", "empty"]].concat())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let ran = arguments_of_script(&setup, "empty");
        assert_eq!(ran[2..6], ["--name", "my_game", "--title", "A \"Game\""]);
    }

    #[test]
    fn what_the_engine_refuses_is_passed_on() {
        let setup = setup("new_engine_refuses");
        let output = new_command(&setup, &["reserved"]).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let said = text(&output.stderr);
        assert!(said.contains("error: cannot make the game: "), "{said}");
        assert!(said.contains("\nchoose another"), "{said}");
    }
}
