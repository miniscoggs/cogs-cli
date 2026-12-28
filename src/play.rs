//! Plays a game that was just built: its program, or in a browser for web.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;

use serde::Deserialize;

use crate::build::Build;
use crate::command_line::RunOptions;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::output::{Output, answer};
use crate::process;
use crate::target::{Profile, Target};
use crate::tools::Program;
use crate::web_server::{WebServer, encode};

/// What a native debug build says of itself in `dev/<name>.json`.
#[derive(Deserialize)]
struct Description {
    executable: PathBuf,
}

/// Refuses options that do not go with `target` or each other.
pub fn check(options: &RunOptions, target: Target) -> Result<()> {
    if options.watch && target == Target::Web {
        return Err(Error::Usage(
            "--watch does not work for web. Run the game again to see a change".to_string(),
        ));
    }
    if options.watch && options.build.profile != Profile::Debug {
        return Err(Error::Usage(format!(
            "--watch works only with the debug profile, not {}",
            options.build.profile
        )));
    }
    if target == Target::Web {
        page_query(&options.game_arguments)?;
    } else {
        for (option, is_given) in [
            ("--port", options.port.is_some()),
            ("--no-open", options.no_open),
        ] {
            if is_given {
                return Err(Error::Usage(format!(
                    "{option} is only for web, not {target}"
                )));
            }
        }
    }
    Ok(())
}

/// Plays the game that `build` made and gives the exit code it ends with. For web, serves its page
/// until `cogs` is stopped.
pub fn play(build: &Build, options: &RunOptions, output: Output) -> Result<u8> {
    let (name, folder) = (&build.project.name, build.folder());
    if build.target == Target::Web {
        let page = page_file(&folder, name, build.profile)?;
        return serve(&page, options, output);
    }
    let mut command = if options.watch {
        let mut command = build.command(Program::Python)?;
        let arguments = &options.game_arguments;
        command.args(watch_arguments(&build.engine, name, &folder, arguments));
        command
    } else {
        let mut command = process::command(&program(&folder, name, build.target, build.profile)?);
        command
            .args(&options.game_arguments)
            .current_dir(&build.project.folder);
        command
    };
    let status = process::hand_over_to(&mut command, "play the game", output)?;
    if !status.success() {
        output.note(&format!("the game ended with {status}"));
    }
    Ok(exit_code(status))
}

/// The game's program in the build folder.
fn program(folder: &Path, name: &str, target: Target, profile: Profile) -> Result<PathBuf> {
    let program = if profile == Profile::Debug {
        let file = folder.join("dev").join(format!("{name}.json"));
        let text = fs::read_to_string(&file)
            .map_err(|cause| Error::io(&file, "cannot be read", &cause))?;
        let description: Description = serde_json::from_str(&text)
            .map_err(|cause| Error::in_file(&file, cause.to_string()))?;
        description.executable
    } else {
        let suffix = if target == Target::Windows {
            ".exe"
        } else {
            ""
        };
        staged(folder, name).join(format!("{name}{suffix}"))
    };
    check_was_built(program)
}

/// The game's page in the build folder.
fn page_file(folder: &Path, name: &str, profile: Profile) -> Result<PathBuf> {
    let folder = if profile == Profile::Debug {
        folder.to_path_buf()
    } else {
        staged(folder, name)
    };
    check_was_built(folder.join(format!("{name}.html")))
}

/// Where an optimised build puts all that the game needs to run elsewhere.
fn staged(folder: &Path, name: &str) -> PathBuf {
    folder.join("dist").join(name)
}

fn check_was_built(file: PathBuf) -> Result<PathBuf> {
    if file.is_file() {
        Ok(file)
    } else {
        Err(Error::in_file(
            &file,
            "is not there, though the build went well",
        ))
    }
}

/// What to give Python to play the game with the engine's hot reload.
fn watch_arguments(
    engine: &Engine,
    name: &str,
    folder: &Path,
    game_arguments: &[OsString],
) -> Vec<OsString> {
    let mut arguments = engine.script_arguments(&engine.contract.commands.watch);
    arguments.extend([name.into(), "--build-dir".into(), folder.into()]);
    if !game_arguments.is_empty() {
        arguments.push("--".into());
        arguments.extend_from_slice(game_arguments);
    }
    arguments
}

/// The program's own exit code, as far as `cogs` can pass it on.
fn exit_code(status: ExitStatus) -> u8 {
    match status.code() {
        Some(code) => u8::try_from(code).unwrap_or(1), // Windows has larger ones, eg for a crash
        None => 1,                                     // stopped by a signal
    }
}

/// Serves the folder of `page` until `cogs` is stopped. Returns only when it cannot do so.
fn serve(page: &Path, options: &RunOptions, output: Output) -> Result<u8> {
    let (Some(folder), Some(file)) = (page.parent(), page.file_name()) else {
        return Err(Error::in_file(page, "is not a page"));
    };
    let server = WebServer::open(folder, options.port)?;
    let address = format!(
        "http://127.0.0.1:{}/{}{}",
        server.port,
        encode(&file.to_string_lossy()),
        page_query(&options.game_arguments)?
    );
    output.note("the game is played in a browser, at the address below. Ctrl+C stops it");
    answer(&address);
    if !options.no_open {
        open_browser(address, output);
    }
    server.serve()
}

/// What the page's address ends with to give the game its arguments.
fn page_query(game_arguments: &[OsString]) -> Result<String> {
    let mut words = Vec::new();
    for argument in game_arguments {
        match argument.to_str() {
            Some(word) if !word.is_empty() && !word.contains(' ') => words.push(word),
            _ => {
                return Err(Error::Usage(format!(
                    "'{}' cannot be given to a game built for web, whose page takes arguments \
                     apart at each space",
                    argument.to_string_lossy()
                )));
            }
        }
    }
    if words.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("?args={}", encode(&words.join(" "))))
}

/// Opens `address` in the user's own browser. When that fails they can still do it by hand.
fn open_browser(address: String, output: Output) {
    // on its own thread, as on Linux the command may last as long as the browser
    thread::spawn(move || {
        let status = browser_command(&address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !status.is_ok_and(|status| status.success()) {
            output.note("no browser could be opened. Open the address yourself");
        }
    });
}

#[cfg(windows)]
fn browser_command(address: &str) -> Command {
    let mut command = Command::new("rundll32"); // `start` would read `%` and `&` as its own
    command.args(["url.dll,FileProtocolHandler", address]);
    command
}

#[cfg(unix)]
fn browser_command(address: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    command.arg(address).process_group(0); // so that Ctrl+C does not stop the browser too
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_line::BuildOptions;
    use crate::contract::Contract;
    use crate::version::Version;

    /// A build folder that holds the files `names`.
    fn build_folder(test: &str, names: &[&str]) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tmp")
            .join(format!("unit_play_{test}"));
        for name in names {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        folder
    }

    #[test]
    fn what_is_about_the_page_is_refused_for_a_native_game() {
        let options = |port, no_open| RunOptions {
            build: BuildOptions {
                target: None,
                profile: Profile::Debug,
            },
            watch: false,
            port,
            no_open,
            game_arguments: Vec::new(),
        };
        for target in [Target::Windows, Target::Macos] {
            check(&options(None, false), target).unwrap();
            for (options, name) in [
                (options(Some(8080), false), "--port"),
                (options(None, true), "--no-open"),
            ] {
                let error = check(&options, target).unwrap_err();
                assert_eq!(error.exit_code(), 2);
                let message = format!("{name} is only for web, not {target}");
                assert_eq!(error.to_string(), message);
            }
        }
        check(&options(Some(8080), true), Target::Web).unwrap();
    }

    #[test]
    fn a_debug_build_says_which_program_is_the_game() {
        let folder = build_folder("debug", &["dev/my_game.json", "somewhere/game"]);
        let game = folder.join("somewhere/game");
        let description = serde_json::json!({ "bundle": "my_game.lua", "executable": game });
        fs::write(folder.join("dev/my_game.json"), description.to_string()).unwrap();
        let find = || program(&folder, "my_game", Target::Windows, Profile::Debug);
        assert_eq!(find().unwrap(), game);

        fs::remove_file(&game).unwrap();
        let error = find().unwrap_err().to_string();
        assert!(error.ends_with("game: is not there, though the build went well"));
        fs::write(folder.join("dev/my_game.json"), "{}").unwrap();
        let error = find().unwrap_err().to_string();
        assert!(
            error.contains("my_game.json: missing field `executable`"),
            "{error}"
        );
    }

    #[test]
    fn an_optimised_build_is_played_from_its_staged_folder() {
        let names = ["dist/my_game/my_game", "dist/my_game/my_game.exe"];
        let folder = build_folder("staged", &names);
        for (target, name) in [(Target::Macos, names[0]), (Target::Windows, names[1])] {
            for profile in [Profile::Diagnostic, Profile::Release] {
                let found = program(&folder, "my_game", target, profile).unwrap();
                assert_eq!(found, folder.join(name));
            }
        }
    }

    #[test]
    fn a_page_is_in_the_build_folder_or_staged() {
        let names = ["my_game.html", "dist/my_game/my_game.html"];
        let folder = build_folder("page", &names);
        let find = |profile| page_file(&folder, "my_game", profile).unwrap();
        assert_eq!(find(Profile::Debug), folder.join(names[0]));
        assert_eq!(find(Profile::Release), folder.join(names[1]));
    }

    #[test]
    fn hot_reload_is_the_engines_own_script() {
        let text = include_str!("../tests/fixtures/cli.json");
        let file = Path::new("cli.json");
        let engine = Engine {
            folder: PathBuf::from("engine"),
            contract: Contract::parse(file, text, Version::of_this_tool()).unwrap(),
        };
        let arguments = |game: &[&str]| {
            let game: Vec<_> = game.iter().map(OsString::from).collect();
            watch_arguments(&engine, "my_game", Path::new("build"), &game)
        };
        let script = Path::new("engine").join("tools/dev.py").into_os_string();
        let mut expected = vec![script];
        expected.extend(["my_game", "--build-dir", "build"].map(OsString::from));
        assert_eq!(arguments(&[]), expected);
        expected.extend(["--", "--frames", "9"].map(OsString::from));
        assert_eq!(arguments(&["--frames", "9"]), expected);
    }

    #[test]
    fn a_page_gets_the_games_arguments_in_its_address() {
        let query =
            |words: &[&str]| page_query(&words.iter().map(OsString::from).collect::<Vec<_>>());
        assert_eq!(query(&[]).unwrap(), "");
        assert_eq!(
            query(&["--frames", "9", "+show"]).unwrap(),
            "?args=--frames%209%20%2Bshow"
        );
        let error = query(&["two words"]).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().starts_with("'two words' cannot be given"));
    }

    #[cfg(unix)]
    #[test]
    fn the_games_exit_code_is_passed_on() {
        let end = |script: &str| {
            let mut command = process::command(Path::new("sh"));
            command.args(["-c", script]);
            exit_code(process::hand_over_to(&mut command, "play", Output::Quiet).unwrap())
        };
        assert_eq!(end("exit 0"), 0);
        assert_eq!(end("exit 7"), 7);
        assert_eq!(end("kill -9 $$"), 1);
    }
}
