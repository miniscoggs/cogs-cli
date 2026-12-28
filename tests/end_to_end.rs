//! The slow run, with an engine's real tools. `python tools/verify.py --e2e` starts it; a plain
//! `cargo test` leaves it out. It builds for this computer's own target: on Linux that is web, and
//! only there do all seven parts run.

mod common;

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::path::{self, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use cogs_cli::cache::Cache;
use cogs_cli::contract::Contract;
use cogs_cli::environment::Environment;
use cogs_cli::host::Host;
use cogs_cli::output::Output;
use cogs_cli::process::run_for_answer;
use cogs_cli::target::{Profile, Target};
use cogs_cli::tools::{Program, Tools, needed_for};
use cogs_cli::unpack::{Format, unpack};
use common::empty_folder;
use flate2::Compression;
use flate2::write::GzEncoder;

/// The version that the engine's checkout is packed as a second time.
const NEXT: &str = "99.0.0";

/// All that `PATH` leads to while the tools are fetched and in the last part: programs that every
/// Linux has. Emscripten's installer needs `tar` and `xz`, and what CMake writes for Ninja `mv`.
const SYSTEM_PROGRAMS: [&str; 7] = ["bash", "dirname", "env", "mv", "sh", "tar", "xz"];

/// The checkout of the engine to test with.
fn engine_folder() -> PathBuf {
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cogs-engine");
    let folder = env::var_os("COGS_E2E_ENGINE_DIR").map_or(beside, PathBuf::from);
    assert!(folder.is_dir(), "{} is not there", folder.display());
    path::absolute(folder).unwrap() // `canonicalize` gives `\\?\` paths on Windows, which not every program takes
}

/// The folder that the run works in. `COGS_E2E_DIR` names one whose downloaded tools and libraries
/// are used again. The engines there are not, as the checkout may have changed since.
fn work_folder() -> PathBuf {
    let Some(folder) = env::var_os("COGS_E2E_DIR") else {
        return empty_folder("end_to_end");
    };
    let folder = path::absolute(folder).unwrap();
    for name in [
        "remote",
        "bin",
        "first_game",
        "second_game",
        "cogs-home/engines",
    ] {
        if folder.join(name).exists() {
            fs::remove_dir_all(folder.join(name)).unwrap();
        }
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Packs what is committed in the engine's checkout as GitHub packs a tag.
fn publish_engine(remote: &Path, version: &str) {
    let mut git = Command::new("git");
    git.arg("-C").arg(engine_folder());
    git.args(["archive", "--format=tar.gz", "HEAD", "-o"]);
    git.arg(archive(remote, version));
    run(git.arg(format!("--prefix=cogs-engine-{version}/")));
}

/// Packs the engine `version` again as the version `NEXT`.
fn publish_next_engine(remote: &Path, version: &str) {
    let changed = remote.join("next");
    unpack(&archive(remote, version), Format::TarGz, 1, &changed).unwrap();
    for name in ["cli.json", "cmake/cogs_version.cmake"] {
        let file = changed.join(name);
        let text = fs::read_to_string(&file).unwrap();
        let text = text.replace(&format!("\"{version}\""), &format!("\"{NEXT}\""));
        fs::write(file, text).unwrap();
    }
    let file = File::create(archive(remote, NEXT)).unwrap();
    let mut packed = tar::Builder::new(GzEncoder::new(file, Compression::default()));
    packed
        .append_dir_all(format!("cogs-engine-{NEXT}"), &changed)
        .unwrap();
    packed.into_inner().unwrap().finish().unwrap();
}

/// The archive of an engine. With `{version}` for the version it is the template of their addresses.
fn archive(remote: &Path, version: &str) -> PathBuf {
    remote.join(format!("engine-{version}.tar.gz"))
}

/// Checks that the build used the cache's engine `version` and tools, and wrote nothing into the
/// engine.
fn check_build_used_only(cache: &Cache, version: &str, build: &Path) {
    let engine = cache.engine(version.parse().unwrap());
    let game = build.ancestors().nth(2).unwrap();
    let link = fs::canonicalize(game.join(".cogs/engine")).unwrap();
    assert_eq!(link, fs::canonicalize(engine.folder()).unwrap());
    assert!(!engine.folder().join(".npm-ci.lock").exists()); // made if the build ran npm

    let text = fs::read_to_string(build.join("CMakeCache.txt")).unwrap();
    let entries: BTreeMap<_, _> = text
        .lines()
        .filter(|line| !line.starts_with("//") && !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, value)| Some((key.split_once(':')?.0, value)))
        .collect();
    assert_eq!(Path::new(entries["COGS_ENGINE_DIR"]), engine.folder());
    let mut from_cache = vec![
        "CMAKE_COMMAND",
        "CMAKE_CTEST_COMMAND",
        "CMAKE_MAKE_PROGRAM",
        "COGS_NODE",
        "Python3_EXECUTABLE",
    ];
    if own_target() == Target::Web {
        from_cache.extend(["CMAKE_TOOLCHAIN_FILE", "CMAKE_CROSSCOMPILING_EMULATOR"]);
    }
    for name in from_cache {
        let value = Path::new(entries[name]);
        assert!(
            value.starts_with(cache.root()),
            "{name}={}",
            value.display()
        );
    }
    let tools = [
        "git", "cmake", "ctest", "ninja", "node", "npm", "python", "emcc", "em++",
    ];
    for (name, value) in entries {
        let path = Path::new(value);
        let program = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_absolute() && tools.iter().any(|tool| program.starts_with(tool)) {
            assert!(path.starts_with(cache.root()), "{name}={value}");
        }
    }
}

/// Runs `command` and gives everything it printed.
fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let printed = [output.stdout, output.stderr].concat();
    let printed = String::from_utf8_lossy(&printed).into_owned();
    assert!(output.status.success(), "{command:?}\n{printed}");
    printed
}

/// The target that `cogs` builds for here when none is named.
fn own_target() -> Target {
    Host::current().unwrap().default_target()
}

/// What `printed` says was fetched, eg "cmake 4.5.2".
fn fetched(printed: &str) -> Vec<&str> {
    printed
        .lines()
        .filter_map(|line| line.strip_suffix(": fetched"))
        .collect()
}

/// Says how long each part of the run took.
struct Parts {
    started: Instant,
    times: Vec<String>,
}

impl Parts {
    fn finish(&mut self, name: &str) {
        let line = format!("{:>6.1} s  {name}", self.started.elapsed().as_secs_f64());
        println!("==== done: {line}");
        self.times.push(line);
        self.started = Instant::now();
    }
}

/// Where the run keeps its games and its cache, and the stand-in for GitHub.
struct Place {
    folder: PathBuf,
    cache: Cache,
    contract: Contract,
}

impl Place {
    /// A `cogs` that knows only this place's cache and engines.
    fn cogs(&self, arguments: &[&str], folder: &Path) -> Command {
        let remote = self.folder.join("remote");
        let mut cogs = Command::new(env!("CARGO_BIN_EXE_cogs"));
        cogs.args(arguments).current_dir(folder);
        cogs.env("COGS_HOME", self.cache.root());
        for (name, file) in [
            ("COGS_ENGINE_URL", archive(&remote, "{version}")),
            ("COGS_ENGINE_RELEASES_URL", remote.join("releases.json")),
        ] {
            cogs.env(name, format!("file://{}", file.display()));
        }
        cogs.env_remove("COGS_ENGINE_DIR");
        cogs
    }

    /// Runs `cogs` to its end in the folder `inside`, shows what it printed and gives it.
    fn run_cogs(&self, arguments: &[&str], inside: &str) -> String {
        show(&mut self.cogs(arguments, &self.folder.join(inside)))
    }

    /// The build folder of `game` for this computer's own target.
    fn build(&self, game: &str, profile: Profile) -> PathBuf {
        let preset = self.contract.preset(own_target(), profile).unwrap();
        self.folder.join(game).join("build").join(preset)
    }

    fn tools(&self) -> Tools<'_> {
        Tools {
            cache: &self.cache,
            contract: &self.contract,
            host: Host::current().unwrap(),
        }
    }

    /// The folder that holds `SYSTEM_PROGRAMS` alone.
    fn system_programs(&self) -> PathBuf {
        self.folder.join("bin")
    }

    fn copy_system_programs(&self) {
        fs::create_dir(self.system_programs()).unwrap();
        for name in SYSTEM_PROGRAMS {
            let program = env::split_paths(&env::var_os("PATH").unwrap())
                .map(|folder| folder.join(name))
                .find(|file| file.is_file())
                .unwrap_or_else(|| panic!("{name} is not on PATH"));
            fs::copy(program, self.system_programs().join(name)).unwrap();
        }
    }

    /// The tools that a build here needs and the cache lacks.
    fn missing_tools(&self) -> Vec<String> {
        needed_for(&[own_target()])
            .into_iter()
            .map(|name| self.tools().entry(name))
            .filter(|entry| !entry.is_ready())
            .map(|entry| entry.label().to_string())
            .collect()
    }
}

/// Runs `command`, shows what it printed and gives it.
fn show(command: &mut Command) -> String {
    let printed = run(command);
    println!("{printed}");
    printed
}

#[test]
#[ignore = "downloads the tools and builds the engine"]
fn the_whole_flow_from_nothing() {
    let folder = work_folder();
    let contract = Contract::load(&engine_folder()).unwrap();
    let version = contract.engine.clone();
    let remote = folder.join("remote");
    fs::create_dir_all(&remote).unwrap();
    publish_engine(&remote, &version);
    let releases = format!("[{{\"tag_name\": \"v{version}\"}}]");
    fs::write(remote.join("releases.json"), releases).unwrap();
    let place = Place {
        cache: Cache::new(folder.join("cogs-home")),
        folder,
        contract,
    };

    let mut parts = Parts {
        started: Instant::now(),
        times: Vec::new(),
    };
    let missing = place.missing_tools();
    let printed = a_new_game_is_made(&place, &version);
    parts.finish("1. doctor and a new game");
    the_game_is_built_tested_and_played(&place, &version, &missing, &printed);
    parts.finish("2. fetch, build, test and play it");
    if own_target() == Target::Web {
        the_release_is_played(&place, &version);
        parts.finish("3. build and play its release");
        a_second_game_downloads_nothing(&place, &version);
        parts.finish("4. a second game, with no network");
        another_engine_needs_no_clean_up(&place, &version);
        parts.finish("5. another engine version");
        a_removed_engine_is_fetched_again(&place, &version);
        parts.finish("6. list the cache, remove that engine and build again");
        nothing_of_the_computers_own_is_needed(&place);
        parts.finish("7. build with no tools on PATH");
    }
    println!("the time each part took:\n{}", parts.times.join("\n"));
}

/// Gives what was printed while the game was made.
fn a_new_game_is_made(place: &Place, version: &str) -> String {
    let printed = place.run_cogs(&["doctor"], "");
    assert!(printed.contains("none in this folder"), "{printed}");
    assert!(printed.contains("none fetched yet"), "{printed}");
    let printed = place.run_cogs(&["new", "first_game"], "");
    let engine = format!("engine {version}");
    assert!(fetched(&printed).contains(&engine.as_str()), "{printed}");
    printed
}

/// `missing` are the tools that were not there before the game was made, and `made` is what that
/// printed.
fn the_game_is_built_tested_and_played(
    place: &Place,
    version: &str,
    missing: &[String],
    made: &str,
) {
    let mut fetch = place.cogs(&["fetch"], &place.folder.join("first_game"));
    if own_target() == Target::Web {
        place.copy_system_programs();
        fetch.env("PATH", place.system_programs());
    }
    let printed = show(&mut fetch);
    let both = [fetched(made), fetched(&printed)].concat();
    for tool in missing {
        assert!(both.contains(&tool.as_str()), "{tool} in {both:?}");
    }
    assert_eq!(both.len(), missing.len() + 1, "{both:?}"); // and the engine

    let printed = place.run_cogs(&["build"], "first_game");
    assert!(fetched(&printed).is_empty(), "{printed}");
    check_build_used_only(
        &place.cache,
        version,
        &place.build("first_game", Profile::Debug),
    );
    let printed = place.run_cogs(&["test"], "first_game");
    assert!(printed.contains("100% tests passed"), "{printed}");
    if own_target() == Target::Web {
        the_page_draws_the_game(place, Profile::Debug);
        the_fetched_emscripten_compiles(place);
    }
}

fn the_release_is_played(place: &Place, version: &str) {
    place.run_cogs(&["build", "--profile", "release"], "first_game");
    let build = place.build("first_game", Profile::Release);
    check_build_used_only(&place.cache, version, &build);
    the_page_draws_the_game(place, Profile::Release);
}

fn a_second_game_downloads_nothing(place: &Place, version: &str) {
    for (command, inside) in [
        (&["new", "second_game"][..], ""),
        (&["build"][..], "second_game"),
    ] {
        let mut cogs = place.cogs(command, &place.folder.join(inside));
        // a proxy that nobody is behind, so that a download by any program fails
        for name in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"] {
            cogs.env(name, "http://127.0.0.1:9");
            cogs.env(name.to_lowercase(), "http://127.0.0.1:9");
        }
        cogs.env_remove("NO_PROXY").env_remove("no_proxy");
        let printed = show(&mut cogs);
        assert!(fetched(&printed).is_empty(), "{printed}");
    }
    let build = place.build("second_game", Profile::Debug);
    check_build_used_only(&place.cache, version, &build);
}

fn another_engine_needs_no_clean_up(place: &Place, version: &str) {
    publish_next_engine(&place.folder.join("remote"), version);
    let project_file = place.folder.join("first_game/engine.toml");
    let text = fs::read_to_string(&project_file).unwrap();
    fs::write(&project_file, text.replace(version, NEXT)).unwrap();
    the_next_engine_is_fetched_and_builds(place);
}

fn a_removed_engine_is_fetched_again(place: &Place, version: &str) {
    let engines = [version, NEXT].map(|version| format!("engine {version} "));
    let printed = place.run_cogs(&["cache", "list"], "");
    for engine in &engines {
        assert!(printed.contains(engine), "{printed}");
    }
    place.run_cogs(&["cache", "clean", "--engine", NEXT], "");
    let printed = place.run_cogs(&["cache", "list"], "");
    assert!(printed.contains(&engines[0]), "{printed}");
    assert!(!printed.contains(&engines[1]), "{printed}");
    the_next_engine_is_fetched_and_builds(place);
}

/// Builds the first game, whose `engine.toml` names the version `NEXT`.
fn the_next_engine_is_fetched_and_builds(place: &Place) {
    let printed = place.run_cogs(&["build"], "first_game");
    assert_eq!(fetched(&printed), [format!("engine {NEXT}")], "{printed}");
    let build = place.build("first_game", Profile::Debug);
    check_build_used_only(&place.cache, NEXT, &build);
}

/// Fetches the engine and builds the game from an empty build folder, with almost nothing on `PATH`.
fn nothing_of_the_computers_own_is_needed(place: &Place) {
    let build = place.build("first_game", Profile::Debug);
    fs::remove_dir_all(&build).unwrap();
    place.run_cogs(&["cache", "clean", "--engine", NEXT], "");

    let mut cogs = place.cogs(&["test"], &place.folder.join("first_game"));
    let printed = show(cogs.env("PATH", place.system_programs()));
    assert_eq!(fetched(&printed), [format!("engine {NEXT}")], "{printed}");
    assert!(printed.contains("100% tests passed"), "{printed}");
    check_build_used_only(&place.cache, NEXT, &build);
}

/// A `cogs run` that is stopped at the end of the test, also when that fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Plays the page that `cogs run` serves for the first game in a headless browser, which leaves a
/// picture in `target/end_to_end_<profile>.png`, and stops `cogs` as a person would.
fn the_page_draws_the_game(place: &Place, profile: Profile) {
    let profile = profile.to_string();
    let command = ["run", "--profile", &profile, "--no-open"];
    let game_arguments = ["--", "--frames", "120", "--exit"];
    let mut cogs_run = place.cogs(
        &[&command[..], &game_arguments].concat(),
        &place.folder.join("first_game"),
    );
    let mut running = Running(cogs_run.stdout(Stdio::piped()).spawn().unwrap());
    let address = BufReader::new(running.0.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find(|line| line.starts_with("http://127.0.0.1:"))
        .expect("the address of the page is printed");

    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let picture = repository.join(format!("target/end_to_end_{profile}.png"));
    let _ = fs::remove_file(&picture); // of an earlier run
    let mut browser = Command::new("node");
    browser.arg(repository.join("tests/browser/play_page.js"));
    println!("{}", run(browser.arg(&address).arg(&picture)));
    println!("a picture of the game is in {}", picture.display());

    if cfg!(unix) {
        let process = running.0.id().to_string();
        run(Command::new("kill").args(["-INT", &process])); // what Ctrl+C sends
        running.0.wait().unwrap();
        let host = address["http://".len()..].split('/').next().unwrap();
        assert!(TcpStream::connect(host).is_err(), "{host} still answers");
    }
}

/// Compiles and runs a small program in the environment that games are built in.
fn the_fetched_emscripten_compiles(place: &Place) {
    let (folder, root, tools) = (&place.folder, place.cache.root(), place.tools());
    fs::write(
        folder.join("hello.c"),
        "#include <stdio.h>\nint main(void) { puts(\"hello from wasm\"); }\n",
    )
    .unwrap();
    let environment = Environment::prepare(&tools, Target::Web, Output::Verbose).unwrap();
    let compiler = if cfg!(windows) { "emcc.bat" } else { "emcc" };
    let compiler = env::split_paths(&environment.variables["PATH"])
        .map(|folder| folder.join(compiler))
        .find(|file| file.is_file())
        .unwrap();
    assert!(compiler.starts_with(root), "{}", compiler.display());

    // clang says where it was started from
    let mut command = environment.command(&compiler);
    let printed = run(command
        .args(["-v", "hello.c", "-o", "hello.js"])
        .current_dir(folder));
    let installed = printed
        .lines()
        .find_map(|line| line.strip_prefix("InstalledDir: "))
        .unwrap();
    assert!(Path::new(installed).starts_with(root), "{printed}");

    let mut node = environment.command(&tools.program(Program::Node).unwrap());
    node.arg(folder.join("hello.js"));
    let said = run_for_answer(&mut node, "run what was compiled", Output::Verbose).unwrap();
    assert_eq!(String::from_utf8_lossy(&said).trim_end(), "hello from wasm");
}
