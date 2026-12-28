//! The slow run, with an engine's real tools. `python tools/verify.py --e2e` starts it; a plain
//! `cargo test` leaves it out.

mod common;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use cogs_cli::cache::Cache;
use cogs_cli::contract::Contract;
use cogs_cli::environment::Environment;
use cogs_cli::host::Host;
use cogs_cli::output::Output;
use cogs_cli::process::run_for_answer;
use cogs_cli::target::Target;
use cogs_cli::tools::{Program, Tools};
use common::empty_folder;

/// The checkout of the engine to test with.
fn engine_folder() -> PathBuf {
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cogs-engine");
    let folder = env::var_os("COGS_E2E_ENGINE_DIR").map_or(beside, PathBuf::from);
    fs::canonicalize(&folder).unwrap_or_else(|cause| panic!("{}: {cause}", folder.display()))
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
#[ignore = "downloads Emscripten"]
fn the_fetched_emscripten_compiles() {
    let folder = empty_folder("end_to_end");
    let engine = engine_folder();
    let contract = Contract::load(&engine).unwrap();
    let game = format!(
        "[game]\nname = \"my_game\"\ntitle = \"My Game\"\n[engine]\nversion = \"{}\"\n\
         [targets.web]\n",
        contract.engine
    );
    fs::write(folder.join("engine.toml"), game).unwrap();
    fs::write(
        folder.join("hello.c"),
        "#include <stdio.h>\nint main(void) { puts(\"hello from wasm\"); }\n",
    )
    .unwrap();

    let home = folder.join("cogs-home");
    let mut cogs = Command::new(env!("CARGO_BIN_EXE_cogs"));
    cogs.args(["fetch", "--target", "web", "--engine-dir"]);
    cogs.arg(&engine).env("COGS_HOME", &home);
    println!("{}", run(cogs.current_dir(&folder)));

    let tools = Tools {
        cache: &Cache::new(home.clone()),
        contract: &contract,
        host: Host::current().unwrap(),
    };
    let environment = Environment::prepare(&tools, Target::Web, Output::Verbose).unwrap();
    let compiler = if cfg!(windows) { "emcc.bat" } else { "emcc" };
    let compiler = env::split_paths(&environment.variables["PATH"])
        .map(|folder| folder.join(compiler))
        .find(|file| file.is_file())
        .unwrap();
    assert!(compiler.starts_with(&home), "{}", compiler.display());

    // clang says where it was started from
    let mut command = environment.command(&compiler);
    let printed = run(command
        .args(["-v", "hello.c", "-o", "hello.js"])
        .current_dir(&folder));
    let installed = printed
        .lines()
        .find_map(|line| line.strip_prefix("InstalledDir: "))
        .unwrap();
    assert!(Path::new(installed).starts_with(&home), "{printed}");

    let mut node = environment.command(&tools.program(Program::Node).unwrap());
    node.arg(folder.join("hello.js"));
    let said = run_for_answer(&mut node, "run what was compiled", Output::Verbose).unwrap();
    assert_eq!(String::from_utf8_lossy(&said).trim_end(), "hello from wasm");
}
