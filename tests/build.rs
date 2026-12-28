//! `cogs build` and `cogs test`, with stand-ins for the engine, CMake and CTest.

mod common;
#[path = "common/fake_engine.rs"]
#[allow(dead_code)] // each test file needs some of it
mod fake_engine;
#[path = "common/server.rs"]
#[allow(dead_code)] // the server itself is not needed here
mod server;

use std::fs;

use fake_engine::{GAME, Setup, text};

/// The stand-ins are shell scripts, which cannot be a `cmake.exe`.
#[cfg(unix)]
mod with_a_fake_cmake {
    use std::collections::BTreeMap;
    use std::env;
    use std::path::PathBuf;

    use cogs_cli::contract::ToolName;
    use serde_json::json;

    use super::*;

    const BUILD: [&str; 3] = ["build", "--target", "web"];
    const TEST: [&str; 3] = ["test", "--target", "web"];

    /// Gives what CMake and CTest were run with, a line each, since this was last asked.
    fn take_runs(setup: &Setup) -> Vec<String> {
        let file = setup.folder.join("game/ran.txt");
        let runs = fs::read_to_string(&file).unwrap();
        fs::remove_file(file).unwrap();
        runs.lines().map(String::from).collect()
    }

    /// The environment of the last program that was run.
    fn last_environment(setup: &Setup) -> BTreeMap<String, String> {
        fs::read_to_string(setup.folder.join("game/environment.txt"))
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    fn tool(setup: &Setup, name: &str) -> PathBuf {
        setup.cache().tools().join(name)
    }

    /// How CMake is told of the cache's engine `version` and tools.
    fn definitions(setup: &Setup, version: &str) -> String {
        let cache = setup.cache();
        let bin = |name: &str, program: &str| tool(setup, name).join("bin").join(program);
        [
            ("COGS_ENGINE_DIR", cache.engines().join(version)),
            ("COGS_CACHE_DIR", cache.deps()),
            ("COGS_NODE", bin("node-24.24.0", "node")),
            ("COGS_NPM", bin("node-24.24.0", "npm")),
            ("Python3_EXECUTABLE", bin("python-3.13.18", "python3")),
            ("CMAKE_MAKE_PROGRAM", bin("ninja-1.13.0", "ninja")),
        ]
        .map(|(name, path)| format!("-D{name}={}", path.display()))
        .join(" ")
    }

    #[test]
    fn a_game_is_built_with_the_engines_preset_and_the_caches_tools() {
        let setup = Setup::new("build_preset");
        let mut contract = setup.contract();
        contract["presets"]["web"] = json!("browser");
        setup.publish_engine(&contract, &[]);

        let said = setup.succeed(&[&BUILD[..], &["--profile", "release"]].concat());
        assert_eq!(
            take_runs(&setup),
            [
                format!(
                    "cmake --preset browser-release {}",
                    definitions(&setup, "0.0.1")
                ),
                "cmake --build --preset browser-release".to_string(),
            ]
        );
        assert!(
            said.contains("fetching engine 0.0.1 and the tools"),
            "{said}"
        );
        assert!(said.contains("for the first time"), "{said}");

        let environment = last_environment(&setup);
        let bins = [
            "cmake-4.5.2",
            "ninja-1.13.0",
            "node-24.24.0",
            "python-3.13.18",
        ];
        let sdk = tool(&setup, "emsdk-5.0.6");
        let mut expected: Vec<_> = bins.map(|name| tool(&setup, name).join("bin")).to_vec();
        expected.extend([sdk.clone(), sdk.join("upstream/emscripten")]);
        expected.extend(env::split_paths(&env::var_os("PATH").unwrap()));
        let path: Vec<_> = env::split_paths(&environment["PATH"]).collect();
        assert_eq!(path, expected);
        assert_eq!(environment["EMSDK"], sdk.to_string_lossy());
        assert_eq!(environment["PYTHONDONTWRITEBYTECODE"], "1");
    }

    #[test]
    fn a_second_build_is_quiet_about_what_is_there() {
        let setup = Setup::new("build_twice");
        setup.succeed(&BUILD);
        let first = take_runs(&setup);
        assert_eq!(setup.succeed(&BUILD), "");
        assert_eq!(take_runs(&setup), first); // configured again, and not afresh
    }

    #[test]
    fn test_builds_first_and_then_runs_ctest() {
        let setup = Setup::new("build_test");
        setup.succeed(&TEST);
        let runs = take_runs(&setup);
        assert_eq!(runs.len(), 3, "{runs:?}");
        assert_eq!(runs[1], "cmake --build --preset web-debug");
        assert_eq!(
            runs[2],
            "ctest --preset web-debug --output-on-failure --no-tests=error"
        );
    }

    #[test]
    fn another_engine_or_a_moved_game_starts_the_build_folder_afresh() {
        let setup = Setup::new("build_afresh");
        let mut contract = setup.contract();
        contract["engine"] = json!("0.0.2");
        setup.publish_engine(&contract, &[]);
        fs::rename(
            setup.remote("engine-0.0.1.tar.gz"),
            setup.remote("engine-0.0.2.tar.gz"),
        )
        .unwrap();
        setup.publish_engine(&setup.contract(), &[]);
        setup.succeed(&BUILD);
        take_runs(&setup);

        let game = setup.folder.join("game");
        fs::write(game.join("engine.toml"), GAME.replace("0.0.1", "0.0.2")).unwrap();
        // a configure that fails must not count as the change having been made
        fs::write(game.join("broken"), "").unwrap();
        assert_eq!(setup.cogs(&BUILD).status.code(), Some(1));
        fs::remove_file(game.join("broken")).unwrap();
        let said = setup.succeed(&BUILD);
        assert!(said.contains("so the game is built afresh"), "{said}");
        let configure = format!(
            "cmake --preset web-debug {} --fresh",
            definitions(&setup, "0.0.2")
        );
        let build = "cmake --build --preset web-debug";
        assert_eq!(take_runs(&setup), [&configure, &configure, build]);

        let moved = setup.folder.join("moved");
        fs::rename(&game, &moved).unwrap();
        let output = setup.command(&BUILD).current_dir(&moved).output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        let runs = fs::read_to_string(moved.join("ran.txt")).unwrap();
        assert!(runs.lines().next().unwrap().ends_with(" --fresh"), "{runs}");
    }

    #[test]
    fn a_first_configure_that_failed_is_not_taken_for_a_change() {
        let setup = Setup::new("build_first_fails");
        let broken = setup.folder.join("game/broken");
        fs::write(&broken, "").unwrap();
        assert_eq!(setup.cogs(&BUILD).status.code(), Some(1));
        fs::remove_file(broken).unwrap();
        take_runs(&setup);

        let said = setup.succeed(&BUILD);
        assert!(said.contains("was not left fully configured"), "{said}");
        assert!(!said.contains("have changed"), "{said}");
        assert!(take_runs(&setup)[0].ends_with(" --fresh"));
    }

    #[test]
    fn going_back_after_a_failed_change_starts_afresh() {
        let setup = Setup::new("build_goes_back");
        setup.succeed(&BUILD);
        let old_place = setup.folder.join("game");
        let new_place = setup.folder.join("moved");
        fs::write(old_place.join("broken"), "").unwrap();
        fs::rename(&old_place, &new_place).unwrap();
        let output = setup.command(&BUILD).current_dir(&new_place).output();
        assert_eq!(output.unwrap().status.code(), Some(1));

        fs::rename(&new_place, &old_place).unwrap();
        fs::remove_file(old_place.join("broken")).unwrap();
        take_runs(&setup);
        setup.succeed(&BUILD);
        assert!(take_runs(&setup)[0].ends_with(" --fresh"));
    }

    #[test]
    fn a_failure_gives_1_and_names_the_command() {
        let setup = Setup::new("build_fails");
        fs::write(setup.folder.join("game/broken"), "").unwrap();
        let output = setup.cogs(&BUILD);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(text(&output.stdout), "fake cmake\n");
        let said = text(&output.stderr);
        assert!(said.contains("\nit is broken\n"), "{said}");
        assert!(
            said.contains("error: cannot configure the game: "),
            "{said}"
        );
        assert_eq!(take_runs(&setup).len(), 1); // nothing is built after that

        let output = setup.cogs(&[&BUILD[..], &["--quiet"]].concat());
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(text(&output.stdout), "");
        let said = text(&output.stderr);
        assert!(
            said.starts_with("error: cannot configure the game: "),
            "{said}"
        );
        assert!(said.contains("it is broken"), "{said}");
    }

    #[test]
    fn verbose_says_what_is_run_and_with_which_variables() {
        let setup = Setup::new("build_verbose");
        let said = setup.succeed(&[&BUILD[..], &["--verbose"]].concat());
        let sdk = tool(&setup, "emsdk-5.0.6");
        for line in [
            format!("with EMSDK={}", sdk.display()),
            format!(
                "running {} --build --preset web-debug",
                tool(&setup, "cmake-4.5.2").join("bin/cmake").display()
            ),
        ] {
            assert!(said.lines().any(|said| said == line), "{line}\n{said}");
        }
    }

    #[test]
    fn a_missing_tool_is_fetched_and_said_to_be() {
        let setup = Setup::new("build_missing_tool");
        setup.succeed(&BUILD);
        setup.cache().tool("ninja", "1.13.0").remove().unwrap();
        let said = setup.succeed(&BUILD);
        assert!(said.starts_with("fetching ninja 1.13.0, which"), "{said}");
        assert!(said.contains("ninja 1.13.0: fetched"), "{said}");
        assert!(!said.contains(ToolName::Cmake.name()), "{said}");
    }

    #[test]
    fn a_profile_the_engine_lacks_is_refused() {
        let setup = Setup::new("build_no_profile");
        let mut contract = setup.contract();
        contract["profiles"] = json!(["debug"]);
        setup.publish_engine(&contract, &[]);
        let output = setup.cogs(&[&BUILD[..], &["--profile", "release"]].concat());
        assert_eq!(output.status.code(), Some(1));
        let said = text(&output.stderr);
        assert!(
            said.contains("cli.json: profiles: engine 0.0.1 has nothing for release"),
            "{said}"
        );
        assert!(!setup.folder.join("game/ran.txt").exists());
    }
}

/// Runs `command` on its own, which must be refused before anything is fetched.
fn refusal(setup: &Setup, command: &[&str]) -> String {
    let output = setup.cogs(command);
    assert_eq!(output.status.code(), Some(1));
    assert!(!setup.cache().root().exists());
    text(&output.stderr)
}

#[test]
fn a_target_that_cannot_be_built_is_refused_before_anything_is_fetched() {
    let setup = Setup::new("build_refusals");
    let foreign = if cfg!(windows) { "macos" } else { "windows" };
    for command in ["build", "test"] {
        let said = refusal(&setup, &[command, "--target", foreign]);
        let reason = format!("a game for {foreign} cannot be built on ");
        assert!(said.contains(&reason), "{said}");
    }

    let game = GAME.replace("[targets.web]\n", "");
    fs::write(setup.folder.join("game/engine.toml"), game).unwrap();
    for command in ["build", "test"] {
        let said = refusal(&setup, &[command, "--target", "web"]);
        assert!(
            said.contains("[targets.web]: is missing, so the game does not support web"),
            "{said}"
        );
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "builds only for web, with no compiler of the system's"
)]
fn a_missing_compiler_is_reported_before_anything_is_fetched() {
    let setup = Setup::new("build_no_compiler");
    let nothing = setup.folder.join("nothing");
    fs::create_dir(&nothing).unwrap();
    let output = setup
        .command(&["build"])
        .env("PATH", &nothing) // hides xcrun
        .env("ProgramFiles(x86)", &nothing) // hides vswhere
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stderr);
    assert!(said.contains("Install "), "{said}");
    assert!(!setup.cache().root().exists());
}
