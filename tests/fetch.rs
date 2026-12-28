//! `cogs fetch` and `cogs doctor`, with small archives that stand in for an engine and its tools.

mod common;
#[path = "common/server.rs"]
#[allow(dead_code)] // the server itself is not needed here
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use cogs_cli::cache::Cache;
use cogs_cli::contract::ToolName;
use cogs_cli::host::Host;
use cogs_cli::tools::BUILD_TOOLS;
use common::empty_folder;
use serde_json::{Value, json};
use server::{Item, sha256, tar_gz, zip};

const CONTRACT: &str = include_str!("fixtures/cli.json");
const GAME: &str = "[game]\nname = \"my_game\"\ntitle = \"My Game\"\n\
                    [engine]\nversion = \"0.0.1\"\n\
                    [targets.windows]\n[targets.macos]\n[targets.web]\n";

/// Each writes down how it was run, and fails where there is a file called `broken`.
#[cfg(unix)]
const NPM: &str = "#!/bin/sh\n\
    echo \"$* with $(node), bytecode $PYTHONDONTWRITEBYTECODE\" > npm-ran.txt\n\
    if [ -e broken ]; then echo 'no such package' >&2; exit 3; fi\n";
#[cfg(windows)]
const NPM: &str = "@echo off\r\n\
    >npm-ran.txt echo %* with fake node, bytecode %PYTHONDONTWRITEBYTECODE%\r\n\
    if exist broken (echo no such package 1>&2 & exit /b 3)\r\n";

/// Runs a "Python" file, which is a shell script here.
const PYTHON: &str = "#!/bin/sh\n\
    if [ $# = 0 ]; then echo fake python3; else exec sh \"$@\"; fi\n";

/// Installs a compiler that says it is the version asked for, or fails for one called `broken`.
const EMSDK: &str = "echo \"$* from ${EMSDK-nowhere}\" >> emsdk-ran.txt\n\
    if [ $2 = broken ]; then echo 'no such version' >&2; exit 1; fi\n\
    mkdir -p upstream/emscripten\n\
    echo \"echo 'emcc (fake) $2 (1a2b3c)'\" > upstream/emscripten/emcc.py\n";
const EMSDK_ENV: &str = "folder=$(cd \"$(dirname \"$BASH_SOURCE\")\" && pwd)\n\
    echo asked >> \"$folder/emsdk-ran.txt\"\n\
    echo this is not a variable=1\n\
    export EMSDK=\"$folder\" EMSDK_NODE=\"$folder/node\" SSL_CERT_FILE=theirs.pem\n\
    export PATH=\"$folder:$folder/upstream/emscripten:$PATH\"\n";

/// The stand-in Python is a script, which cannot be a `python.exe`, so nothing for web is fetched
/// on Windows.
const TARGET: &str = if cfg!(windows) { "windows" } else { "web" };

/// A game, an empty cache, and an engine with its tools to fetch from files.
struct Setup {
    folder: PathBuf,
}

impl Setup {
    fn new(test: &str) -> Setup {
        let folder = empty_folder(test);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("remote")).unwrap();
        fs::write(folder.join("game/engine.toml"), GAME).unwrap();
        let setup = Setup { folder };
        setup.publish_engine(&setup.contract(), &[]);
        setup
    }

    fn cache(&self) -> Cache {
        Cache::new(self.folder.join("cogs-home"))
    }

    fn remote(&self, name: &str) -> PathBuf {
        self.folder.join("remote").join(name)
    }

    fn url(&self, name: &str) -> String {
        format!("file://{}", self.remote(name).display())
    }

    /// Packs the fake tools and gives a contract that lists them.
    fn contract(&self) -> Value {
        let mut contract: Value = serde_json::from_str(CONTRACT).unwrap();
        for name in ToolName::ALL {
            let programs: &[&str] = match name {
                ToolName::Cmake => &["cmake", "ctest"],
                ToolName::Python => &["python3"],
                ToolName::Emsdk => &[],
                _ => &[name.name()],
            };
            let scripts: Vec<_> = programs
                .iter()
                .map(|program| {
                    let script = match *program {
                        "python3" => PYTHON.to_string(),
                        _ => format!("#!/bin/sh\necho fake {program}\n"),
                    };
                    (format!("top/bin/{program}"), script)
                })
                .collect();
            let mut items: Vec<_> = scripts
                .iter()
                .map(|(path, script)| Item::Program(path, script))
                .collect();
            if name == ToolName::Node {
                let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
                items.push(Item::Program(["top/bin/", npm].concat().leak(), NPM));
            }
            if name == ToolName::Emsdk {
                items.push(Item::File("top/emsdk.py", EMSDK));
                items.push(Item::File("top/emsdk_env.sh", EMSDK_ENV));
            }
            let (file_name, archive) = match name {
                ToolName::Ninja => ("ninja.zip".to_string(), zip(&items)),
                _ => (format!("{name}.tar.gz"), tar_gz(&items)),
            };
            fs::write(self.remote(&file_name), &archive).unwrap();
            for host in Host::ALL {
                contract["tools"][name.name()]["hosts"][host.name()] = json!({
                    "url": self.url(&file_name),
                    "sha256": sha256(&archive),
                    "strip": 1,
                    "bin": "bin",
                });
            }
        }
        contract
    }

    fn publish_engine(&self, contract: &Value, more: &[Item]) {
        let contract = contract.to_string();
        let mut items = vec![
            Item::File("cogs-engine-0.0.1/cli.json", &contract),
            Item::File("cogs-engine-0.0.1/package.json", "{}"),
        ];
        items.extend(more.iter().map(|item| match item {
            Item::File(name, contents) => Item::File(name, contents),
            _ => panic!("only files are added to the engine"),
        }));
        fs::write(self.remote("engine-0.0.1.tar.gz"), tar_gz(&items)).unwrap();
    }

    fn cogs(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cogs"))
            .args(arguments)
            .current_dir(self.folder.join("game"))
            .env("COGS_HOME", self.cache().root())
            .env("COGS_ENGINE_URL", self.url("engine-{version}.tar.gz"))
            .env_remove("COGS_ENGINE_DIR")
            .env("EMSDK", "somebody-elses")
            .env("EMSDK_PYTHON", "somebody-elses")
            .output()
            .unwrap()
    }

    /// Runs a command that must work and gives what it said on standard error.
    fn succeed(&self, arguments: &[&str]) -> String {
        let output = self.cogs(arguments);
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{said}");
        said
    }

    /// Runs `cogs fetch`, which must fail and leave no engine, and gives its error.
    fn refused_engine(&self) -> String {
        let output = self.cogs(&["fetch"]);
        assert_eq!(output.status.code(), Some(1));
        let engine = self.cache().engine("0.0.1".parse().unwrap());
        assert!(!engine.folder().exists());
        assert!(!engine.unfinished().exists());
        text(&output.stderr)
    }

    /// Runs `cogs doctor` and gives its exit code and its report.
    fn doctor(&self, arguments: &[&str]) -> (Option<i32>, String) {
        let output = self.cogs(&[&["doctor"], arguments].concat());
        (output.status.code(), text(&output.stdout))
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The lines about entries, without those about progress.
fn entry_lines(said: &str) -> Vec<&str> {
    said.lines()
        .filter(|line| line.ends_with(": fetched") || line.ends_with(": already there"))
        .collect()
}

/// Every file and folder in `folder` with when it was changed.
fn listing(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(listing(&path));
        }
        let changed = fs::metadata(&path).unwrap().modified().unwrap();
        found.push((path, changed));
    }
    found.sort();
    found
}

#[test]
fn fetch_gets_the_engine_and_its_tools_once() {
    let setup = Setup::new("fetch_once");
    let expected = if TARGET == "web" { 6 } else { 5 }; // the emsdk comes last
    let said = setup.succeed(&["fetch", "--target", TARGET]);
    assert_eq!(
        entry_lines(&said),
        [
            "node 24.24.0: fetched",
            "engine 0.0.1: fetched",
            "cmake 4.5.2: fetched",
            "ninja 1.13.0: fetched",
            "python 3.13.18: fetched",
            "emsdk 5.0.6: fetched",
        ][..expected]
    );
    let cache = setup.cache();
    let engine = cache.engine("0.0.1".parse().unwrap());
    assert!(engine.is_ready());
    let npm_ran = fs::read_to_string(engine.folder().join("npm-ran.txt")).unwrap();
    assert_eq!(
        npm_ran.trim_end(),
        "ci --include=dev --no-audit --no-fund with fake node, bytecode 1"
    );

    fs::remove_dir_all(setup.folder.join("remote")).unwrap(); // nothing is left to fetch from
    let said = setup.succeed(&["fetch", "--target", TARGET]);
    assert_eq!(
        entry_lines(&said),
        [
            "engine 0.0.1: already there",
            "cmake 4.5.2: already there",
            "ninja 1.13.0: already there",
            "node 24.24.0: already there",
            "python 3.13.18: already there",
            "emsdk 5.0.6: already there",
        ][..expected]
    );
    assert_eq!(setup.succeed(&["fetch", "--target", TARGET, "--quiet"]), "");
}

#[cfg(unix)]
#[test]
fn every_program_is_found_and_runs() {
    use cogs_cli::contract::Contract;
    use cogs_cli::process;
    use cogs_cli::tools::{Program, Tools};

    let setup = Setup::new("fetch_programs");
    setup.succeed(&["fetch", "--target", TARGET]);
    let cache = setup.cache();
    let engine = cache.engine("0.0.1".parse().unwrap());
    let tools = Tools {
        cache: &cache,
        contract: &Contract::load(engine.folder()).unwrap(),
        host: Host::current().unwrap(),
    };
    for (program, name) in [
        (Program::Cmake, "cmake"),
        (Program::Ctest, "ctest"),
        (Program::Ninja, "ninja"),
        (Program::Node, "node"),
        (Program::Python, "python3"),
    ] {
        let place = tools.program(program).unwrap();
        let output = process::command(&place).output().unwrap();
        assert_eq!(text(&output.stdout), format!("fake {name}\n"));
    }
}

#[cfg(unix)]
#[test]
fn a_web_build_gets_its_own_emscripten() {
    use cogs_cli::contract::Contract;
    use cogs_cli::environment::Environment;
    use cogs_cli::output::Output;
    use cogs_cli::target::Target;
    use cogs_cli::tools::{Program, Tools};
    use std::env;

    let setup = Setup::new("web_environment");
    setup.succeed(&["fetch", "--target", "web"]);
    let look = |cache: &Cache| {
        let engine = cache.engine("0.0.1".parse().unwrap());
        let tools = Tools {
            cache,
            contract: &Contract::load(engine.folder()).unwrap(),
            host: Host::current().unwrap(),
        };
        let sdk = tools.entry(ToolName::Emsdk).folder().to_path_buf();
        let environment = Environment::prepare(&tools, Target::Web, Output::Quiet).unwrap();
        let variables = &environment.variables;
        assert_eq!(variables["EMSDK"], sdk.as_os_str());
        assert_eq!(variables["EMSDK_NODE"], sdk.join("node").as_os_str());
        assert_eq!(
            variables["EMSDK_PYTHON"],
            tools.program(Program::Python).unwrap().as_os_str()
        );
        assert_eq!(variables.len(), 4, "{variables:?}"); // so not SSL_CERT_FILE

        let mut expected: Vec<_> = BUILD_TOOLS
            .iter()
            .map(|name| tools.bin_folder(*name).unwrap())
            .collect();
        expected.extend([sdk.clone(), sdk.join("upstream/emscripten")]);
        expected.extend(env::split_paths(&env::var_os("PATH").unwrap()));
        let path: Vec<_> = env::split_paths(&variables["PATH"]).collect();
        assert_eq!(path, expected);
        fs::read_to_string(sdk.join("emsdk-ran.txt")).unwrap()
    };

    let installed = "install 5.0.6 from nowhere\nactivate 5.0.6 from nowhere\nasked\n";
    assert_eq!(look(&setup.cache()), installed); // not asked again

    let moved = setup.folder.join("moved");
    fs::rename(setup.cache().root(), &moved).unwrap();
    let moved = Cache::new(moved);
    let asked_again = format!("{installed}asked\n");
    assert_eq!(look(&moved), asked_again);
    assert_eq!(look(&moved), asked_again);
}

#[cfg(unix)]
#[test]
fn an_emscripten_that_cannot_be_installed_does_not_stay() {
    let setup = Setup::new("fetch_emsdk_fails");
    let mut contract = setup.contract();
    contract["tools"]["emsdk"]["emscripten"] = json!("broken");
    setup.publish_engine(&contract, &[]);
    let output = setup.cogs(&["fetch", "--target", "web"]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stderr);
    assert!(
        said.contains("cannot install Emscripten broken: "),
        "{said}"
    );
    assert!(said.contains("no such version"), "{said}");
    let sdk = setup.cache().tool("emsdk", "broken");
    assert!(!sdk.folder().exists());
}

#[test]
fn an_engine_this_cogs_cannot_use_is_refused() {
    let setup = Setup::new("fetch_refusals");
    let good = setup.contract();
    for (key, value, reason) in [
        ("schema", json!(2), "schema: this cogs reads 1, not 2."),
        (
            "cli",
            json!({ "minimum": "99.0.0" }),
            "cli.minimum: this engine needs cogs 99.0.0 or newer, and this is ",
        ),
        (
            "engine",
            json!("0.0.2"),
            "engine: is 0.0.2, but this should be engine 0.0.1",
        ),
    ] {
        let mut contract = good.clone();
        contract[key] = value;
        setup.publish_engine(&contract, &[]);
        let said = setup.refused_engine();
        assert!(said.contains(reason), "{said}");
        assert_eq!(said.contains("`cogs self update`"), key != "engine");
    }
}

#[test]
fn an_engine_whose_packages_cannot_be_installed_does_not_stay() {
    let setup = Setup::new("fetch_npm_fails");
    let contract = setup.contract();
    setup.publish_engine(&contract, &[Item::File("cogs-engine-0.0.1/broken", "")]);
    let said = setup.refused_engine();
    assert!(
        said.contains("cannot install the engine's packages: "),
        "{said}"
    );
    assert!(said.contains("no such package"), "{said}");

    setup.publish_engine(&contract, &[]);
    let said = setup.succeed(&["fetch", "--target", TARGET]);
    assert!(said.contains("engine 0.0.1: fetched"), "{said}");
}

#[test]
fn a_tool_with_nothing_for_this_computer_is_an_error() {
    let setup = Setup::new("fetch_no_host");
    let mut contract = setup.contract();
    contract["tools"]["ninja"]["hosts"] = json!({});
    setup.publish_engine(&contract, &[]);
    let output = setup.cogs(&["fetch"]);
    assert_eq!(output.status.code(), Some(1));
    let host = Host::current().unwrap();
    let reason = format!("tools.ninja.hosts.{host}: engine 0.0.1 has nothing for {host}");
    let said = text(&output.stderr);
    assert!(said.contains(&reason), "{said}");

    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(1));
    assert!(report.contains(&reason), "{report}");
}

#[test]
fn a_named_engine_folder_is_used_and_left_alone() {
    let setup = Setup::new("fetch_local_engine");
    let engine = setup.folder.join("my-engine");
    fs::create_dir_all(&engine).unwrap();
    let mut contract = setup.contract();
    contract["engine"] = json!("0.0.2");
    fs::write(engine.join("cli.json"), contract.to_string()).unwrap();
    fs::write(engine.join("package.json"), "{}").unwrap();
    let before = listing(&engine);

    let arguments = ["--engine-dir", "../my-engine"];
    let said = setup.succeed(&[&["fetch", "--target", TARGET], &arguments[..]].concat());
    assert!(
        said.contains("warning: the game asks for engine 0.0.1, but "),
        "{said}"
    );
    assert!(said.contains("engine 0.0.2: used from "), "{said}");
    assert!(entry_lines(&said).len() >= BUILD_TOOLS.len(), "{said}");
    let (exit_code, report) = setup.doctor(&arguments);
    assert_eq!(exit_code, Some(0), "{report}");
    assert!(report.contains("used from "), "{report}");

    assert_eq!(listing(&engine), before);
    assert!(!setup.cache().engines().exists());
}

#[test]
fn doctor_says_what_is_here_and_what_can_be_fetched() {
    let setup = Setup::new("doctor");
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(0), "{report}");
    for state in [
        &format!(
            "{} on {}",
            env!("CARGO_PKG_VERSION"),
            Host::current().unwrap()
        ),
        "cogs-home, 0.0 MB",
        "none fetched yet",
        "\ncompiler ",
        "my_game in ",
        "not here yet, fetched when it is needed",
    ] {
        assert!(report.contains(state), "{state} is not in:\n{report}");
    }
    assert!(!setup.cache().root().exists()); // looking makes nothing

    setup.succeed(&["fetch", "--target", TARGET]);
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(0), "{report}");
    let ready = report.lines().filter(|line| line.ends_with(" ready"));
    let tools = if TARGET == "web" { 5 } else { 4 };
    assert_eq!(ready.count(), 1 + tools, "{report}");
}

#[test]
fn doctor_fails_when_a_build_would() {
    let setup = Setup::new("doctor_fails");
    setup.succeed(&["fetch", "--target", TARGET]);
    let python = setup.cache().tool("python", "3.13.18");
    python.remove().unwrap();
    fs::remove_file(setup.remote("python.tar.gz")).unwrap();
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(1), "{report}");
    assert!(
        report.contains("PROBLEM: not here yet and cannot be fetched. file://"),
        "{report}"
    );

    let project_file = setup.folder.join("game/engine.toml");
    fs::write(&project_file, GAME.replace("0.0.1", "0.0.9")).unwrap();
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(1), "{report}");
    assert!(report.contains("engine 0.0.9"), "{report}");

    fs::write(&project_file, GAME.replace("0.0.1", "newest")).unwrap();
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(1), "{report}");
    assert!(report.contains("[engine] version: 'newest'"), "{report}");

    fs::remove_file(project_file).unwrap();
    let (exit_code, report) = setup.doctor(&[]);
    assert_eq!(exit_code, Some(0), "{report}");
    assert!(report.contains("none in this folder"), "{report}");
}
