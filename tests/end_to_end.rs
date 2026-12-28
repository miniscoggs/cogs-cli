//! The slow run, with an engine's real tools. `python tools/verify.py --e2e` starts it; a plain
//! `cargo test` leaves it out.

mod common;

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::path::{self, Path, PathBuf};
use std::process::Command;

use cogs_cli::cache::Cache;
use cogs_cli::contract::Contract;
use cogs_cli::environment::Environment;
use cogs_cli::host::Host;
use cogs_cli::output::Output;
use cogs_cli::process::run_for_answer;
use cogs_cli::target::Target;
use cogs_cli::tools::{Program, Tools};
use cogs_cli::unpack::{Format, unpack};
use common::empty_folder;
use flate2::Compression;
use flate2::write::GzEncoder;

/// The checkout of the engine to test with.
fn engine_folder() -> PathBuf {
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cogs-engine");
    let folder = env::var_os("COGS_E2E_ENGINE_DIR").map_or(beside, PathBuf::from);
    assert!(folder.is_dir(), "{} is not there", folder.display());
    path::absolute(folder).unwrap() // `canonicalize` gives `\\?\` paths on Windows, which not every program takes
}

/// Packs what is committed in the engine's checkout as GitHub packs a tag, and again as the
/// version `next`. Gives the address template that finds both.
fn publish_engine(remote: &Path, version: &str, next: &str) -> String {
    fs::create_dir_all(remote).unwrap();
    let archive = |version: &str| remote.join(format!("engine-{version}.tar.gz"));
    let mut git = Command::new("git");
    git.arg("-C").arg(engine_folder());
    git.args(["archive", "--format=tar.gz", "HEAD", "-o"]);
    git.arg(archive(version));
    run(git.arg(format!("--prefix=cogs-engine-{version}/")));

    let changed = remote.join("next");
    unpack(&archive(version), Format::TarGz, 1, &changed).unwrap();
    for name in ["cli.json", "cmake/cogs_version.cmake"] {
        let file = changed.join(name);
        let text = fs::read_to_string(&file).unwrap();
        let text = text.replace(&format!("\"{version}\""), &format!("\"{next}\""));
        fs::write(file, text).unwrap();
    }
    let file = File::create(archive(next)).unwrap();
    let mut packed = tar::Builder::new(GzEncoder::new(file, Compression::default()));
    packed
        .append_dir_all(format!("cogs-engine-{next}"), &changed)
        .unwrap();
    packed.into_inner().unwrap().finish().unwrap();
    format!("file://{}/engine-{{version}}.tar.gz", remote.display())
}

/// Checks that the build used the cache's engine `version` and tools, and wrote nothing into the
/// engine.
fn check_build_used_only(cache: &Cache, version: &str, game: &Path) {
    let engine = cache.engine(version.parse().unwrap());
    let link = fs::canonicalize(game.join(".cogs/engine")).unwrap();
    assert_eq!(link, fs::canonicalize(engine.folder()).unwrap());
    assert!(!engine.folder().join(".npm-ci.lock").exists()); // made if the build ran npm

    let text = fs::read_to_string(game.join("build/web-debug/CMakeCache.txt")).unwrap();
    let entries: BTreeMap<_, _> = text
        .lines()
        .filter(|line| !line.starts_with("//") && !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, value)| Some((key.split_once(':')?.0, value)))
        .collect();
    assert_eq!(Path::new(entries["COGS_ENGINE_DIR"]), engine.folder());
    for name in [
        "CMAKE_COMMAND",
        "CMAKE_CTEST_COMMAND",
        "CMAKE_MAKE_PROGRAM",
        "CMAKE_TOOLCHAIN_FILE",
        "CMAKE_CROSSCOMPILING_EMULATOR",
        "COGS_NODE",
        "Python3_EXECUTABLE",
    ] {
        let value = Path::new(entries[name]);
        assert!(
            value.starts_with(cache.root()),
            "{name}={}",
            value.display()
        );
    }
    let tools = [
        "cmake", "ctest", "ninja", "node", "npm", "python", "emcc", "em++",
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

#[test]
#[ignore = "downloads the tools and builds the engine"]
fn a_new_game_is_built_and_tested_from_an_empty_cache() {
    let folder = empty_folder("end_to_end");
    let (home, game) = (folder.join("cogs-home"), folder.join("game"));
    let engine = engine_folder();
    let contract = Contract::load(&engine).unwrap();
    let (version, next) = (contract.engine.as_str(), "99.0.0");
    let url = publish_engine(&folder.join("remote"), version, next);

    let mut python = Command::new(if cfg!(windows) { "python" } else { "python3" });
    python.arg(engine.join("tools/make_game_repo.py"));
    python.args(["--new", "--name", "my_game", "--out"]);
    run(python.arg(&game).env("PYTHONDONTWRITEBYTECODE", "1"));

    let cogs = |command: &str| {
        let mut cogs = Command::new(env!("CARGO_BIN_EXE_cogs"));
        cogs.args([command, "--target", "web"]).current_dir(&game);
        cogs.env("COGS_HOME", &home).env("COGS_ENGINE_URL", &url);
        let printed = run(cogs.env_remove("COGS_ENGINE_DIR"));
        println!("{printed}");
        printed
    };
    let cache = Cache::new(home.clone());
    cogs("build");
    assert!(game.join("build/web-debug/my_game.html").is_file());
    check_build_used_only(&cache, version, &game);
    let printed = cogs("test");
    assert!(printed.contains("100% tests passed"), "{printed}");
    the_fetched_emscripten_compiles(&cache, &contract, &folder);

    let project_file = game.join("engine.toml");
    let text = fs::read_to_string(&project_file).unwrap();
    fs::write(&project_file, text.replace(version, next)).unwrap();
    cogs("build");
    check_build_used_only(&cache, next, &game);
}

/// Compiles and runs a small program in the environment that games are built in.
fn the_fetched_emscripten_compiles(cache: &Cache, contract: &Contract, folder: &Path) {
    fs::write(
        folder.join("hello.c"),
        "#include <stdio.h>\nint main(void) { puts(\"hello from wasm\"); }\n",
    )
    .unwrap();
    let tools = Tools {
        cache,
        contract,
        host: Host::current().unwrap(),
    };
    let environment = Environment::prepare(&tools, Target::Web, Output::Verbose).unwrap();
    let compiler = if cfg!(windows) { "emcc.bat" } else { "emcc" };
    let compiler = env::split_paths(&environment.variables["PATH"])
        .map(|folder| folder.join(compiler))
        .find(|file| file.is_file())
        .unwrap();
    assert!(compiler.starts_with(cache.root()), "{}", compiler.display());

    // clang says where it was started from
    let mut command = environment.command(&compiler);
    let printed = run(command
        .args(["-v", "hello.c", "-o", "hello.js"])
        .current_dir(folder));
    let installed = printed
        .lines()
        .find_map(|line| line.strip_prefix("InstalledDir: "))
        .unwrap();
    assert!(Path::new(installed).starts_with(cache.root()), "{printed}");

    let mut node = environment.command(&tools.program(Program::Node).unwrap());
    node.arg(folder.join("hello.js"));
    let said = run_for_answer(&mut node, "run what was compiled", Output::Verbose).unwrap();
    assert_eq!(String::from_utf8_lossy(&said).trim_end(), "hello from wasm");
}
