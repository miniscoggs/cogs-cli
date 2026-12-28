//! A game, and small archives that stand in for an engine and its tools. A test file that uses it
//! also has the modules `common` and `server`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use cogs_cli::cache::Cache;
use cogs_cli::contract::ToolName;
use cogs_cli::host::Host;
use serde_json::{Value, json};

use crate::common::empty_folder;
use crate::server::{Item, sha256, tar_gz, zip};

const CONTRACT: &str = include_str!("../fixtures/cli.json");
pub const GAME: &str = "[game]\nname = \"my_game\"\ntitle = \"My Game\"\n\
                    [engine]\nversion = \"0.0.1\"\n\
                    [targets.windows]\n[targets.macos]\n[targets.web]\n";

/// Each writes down how it was run, first the arguments with a line for each, and fails where there
/// is a file called `broken`.
#[cfg(unix)]
const NPM: &str = "#!/bin/sh\n\
    printf '%s\\n' \"$@\" > npm-ran.txt\n\
    echo \"with $(node), bytecode $PYTHONDONTWRITEBYTECODE\" >> npm-ran.txt\n\
    if [ -e broken ]; then echo 'no such package' >&2; exit 3; fi\n";
#[cfg(windows)] // an argument with `=` arrives in quotes, which `%~1` takes off
const NPM: &str = "@echo off\r\n\
    :next\r\n\
    if \"%~1\"==\"\" goto done\r\n\
    >>npm-ran.txt echo %~1\r\n\
    shift\r\n\
    goto next\r\n\
    :done\r\n\
    >>npm-ran.txt echo with fake node, bytecode %PYTHONDONTWRITEBYTECODE%\r\n\
    if exist broken (echo no such package 1>&2 & exit /b 3)\r\n";

/// Stands in for CMake and CTest: writes down how it was run, makes a build folder as CMake does,
/// and then fails where there is a file called `broken`.
const BUILDER: &str = "#!/bin/sh\n\
    name=$(basename \"$0\")\n\
    echo \"fake $name\"\n\
    if [ $# = 0 ]; then exit; fi\n\
    echo \"$name $*\" >> ran.txt\n\
    env > environment.txt\n\
    if [ \"$1\" = --preset ]; then mkdir -p \"build/$2\"; touch \"build/$2/CMakeCache.txt\"; fi\n\
    if [ -e broken ]; then echo 'it is broken' >&2; exit 7; fi\n";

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
pub const TARGET: &str = if cfg!(windows) { "windows" } else { "web" };

/// A game, an empty cache, and an engine with its tools to fetch from files.
pub struct Setup {
    pub folder: PathBuf,
}

impl Setup {
    pub fn new(test: &str) -> Setup {
        let folder = empty_folder(test);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("remote")).unwrap();
        fs::write(folder.join("game/engine.toml"), GAME).unwrap();
        let setup = Setup { folder };
        setup.publish_engine(&setup.contract(), &[]);
        setup
    }

    pub fn cache(&self) -> Cache {
        Cache::new(self.folder.join("cogs-home"))
    }

    pub fn remote(&self, name: &str) -> PathBuf {
        self.folder.join("remote").join(name)
    }

    pub fn url(&self, name: &str) -> String {
        format!("file://{}", self.remote(name).display())
    }

    /// Packs the fake tools and gives a contract that lists them.
    pub fn contract(&self) -> Value {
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
                        "cmake" | "ctest" => BUILDER.to_string(),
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

    pub fn publish_engine(&self, contract: &Value, more: &[Item]) {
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

    pub fn cogs(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cogs"));
        command
            .args(arguments)
            .current_dir(self.folder.join("game"))
            .env("COGS_HOME", self.cache().root())
            .env("COGS_ENGINE_URL", self.url("engine-{version}.tar.gz"))
            .env_remove("COGS_ENGINE_DIR")
            .env("EMSDK", "somebody-elses")
            .env("EMSDK_PYTHON", "somebody-elses");
        command
    }

    /// Runs a command that must work and gives what it said on standard error.
    pub fn succeed(&self, arguments: &[&str]) -> String {
        let output = self.cogs(arguments);
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{said}");
        said
    }

    /// Runs `cogs fetch`, which must fail and leave no engine, and gives its error.
    pub fn refused_engine(&self) -> String {
        let output = self.cogs(&["fetch"]);
        assert_eq!(output.status.code(), Some(1));
        let engine = self.cache().engine("0.0.1".parse().unwrap());
        assert!(!engine.folder().exists());
        assert!(!engine.unfinished().exists());
        text(&output.stderr)
    }

    /// Runs `cogs doctor` and gives its exit code and its report.
    pub fn doctor(&self, arguments: &[&str]) -> (Option<i32>, String) {
        let output = self.cogs(&[&["doctor"], arguments].concat());
        (output.status.code(), text(&output.stdout))
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}
