//! Builds a game with CMake and runs its tests, with the cache's tools and none of the computer's
//! own but the platform's compiler.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cache::Cache;
use crate::engine::Engine;
use crate::environment::Environment;
use crate::error::{Error, Result};
use crate::host::Host;
use crate::output::Output;
use crate::process;
use crate::project::Project;
use crate::target::{Profile, Target};
use crate::tools::{Program, Tools};

/// In the build folder: what CMake was last configured with, a line for each thing.
const RECORD_FILE: &str = ".cogs-configured";

/// The variables that say which compiler is used. The rest of the environment follows from them.
const COMPILER_VARIABLES: [&str; 2] = ["EMSDK", "VCTOOLSINSTALLDIR"];

/// A game with all that is needed to build it one way.
#[derive(Debug)]
pub struct Build {
    pub cache: Cache,
    pub project: Project,
    pub engine: Engine,
    pub host: Host,
    pub environment: Environment,
    pub target: Target,
    pub profile: Profile,
    /// The CMake preset, eg `web-debug`.
    pub preset: String,
}

impl Build {
    /// Gets ready to build `project` for `target`. The engine and its tools must be on this
    /// computer already.
    pub fn prepare(
        cache: Cache,
        project: Project,
        engine: Engine,
        target: Target,
        profile: Profile,
        output: Output,
    ) -> Result<Build> {
        let preset = engine.contract.preset(target, profile)?;
        let tools = Tools {
            cache: &cache,
            contract: &engine.contract,
            host: Host::current()?,
        };
        let environment = Environment::prepare(&tools, target, output)?;
        Ok(Build {
            host: tools.host,
            cache,
            project,
            engine,
            environment,
            target,
            profile,
            preset,
        })
    }

    /// Where the preset puts what it builds.
    pub fn folder(&self) -> PathBuf {
        self.project.folder.join("build").join(&self.preset)
    }

    pub fn tools(&self) -> Tools<'_> {
        Tools {
            cache: &self.cache,
            contract: &self.engine.contract,
            host: self.host,
        }
    }

    /// Builds the game. Configures every time, which is quick when nothing has changed and picks
    /// up a new engine version.
    pub fn build(&self, output: Output) -> Result<()> {
        self.configure(output)?;
        process::run_in_view(
            self.command(Program::Cmake)?
                .args(["--build", "--preset", &self.preset]),
            "build the game",
            output,
        )
    }

    /// Runs the tests of the game as it was last built.
    pub fn test(&self, output: Output) -> Result<()> {
        process::run_in_view(
            self.command(Program::Ctest)?
                .args(["--preset", &self.preset])
                .args(["--output-on-failure", "--no-tests=error"]),
            "get through the game's tests",
            output,
        )
    }

    fn configure(&self, output: Output) -> Result<()> {
        let folder = self.folder();
        let definitions = self.definitions()?;
        let record_file = folder.join(RECORD_FILE);
        let record = self.record(&definitions)?;
        let last_record = fs::read_to_string(&record_file).ok();
        let is_same = last_record.as_ref() == Some(&record);

        let mut command = self.command(Program::Cmake)?;
        command.args(["--preset", &self.preset]).args(&definitions);
        if !folder.join("CMakeCache.txt").is_file() {
            output.note(
                "building the engine with the game for the first time, which takes a few \
                 minutes. Later builds are quicker",
            );
        } else if !is_same {
            // the old settings would hide the new engine's own, and CMake refuses a moved folder
            command.arg("--fresh");
            output.note(if last_record.is_some() {
                "the engine, its tools or the game's folder have changed, so the game is built \
                 afresh"
            } else {
                "this build folder was not left fully configured by cogs, so the game is built \
                 afresh"
            });
        }
        if !is_same && last_record.is_some() {
            // a try that fails leaves its settings behind, so the old record is no longer true
            fs::remove_file(&record_file)
                .map_err(|cause| Error::io(&record_file, "cannot be removed", &cause))?;
        }
        process::run_in_view(&mut command, "configure the game", output)?;
        if !is_same {
            // only now, so that a configure that was cut short starts afresh too
            fs::write(&record_file, record)
                .map_err(|cause| Error::io(&record_file, "cannot be written", &cause))?;
        }
        Ok(())
    }

    /// What the engine's docs/TOOLCHAINS.md says to give CMake.
    fn definitions(&self) -> Result<Vec<String>> {
        let tools = self.tools();
        let values = [
            ("COGS_ENGINE_DIR", self.engine.folder.clone()),
            ("COGS_CACHE_DIR", self.cache.deps()),
            ("COGS_NODE", tools.program(Program::Node)?),
            ("COGS_NPM", tools.program(Program::Npm)?),
            ("Python3_EXECUTABLE", tools.program(Program::Python)?),
            ("CMAKE_MAKE_PROGRAM", tools.program(Program::Ninja)?),
        ];
        Ok(values
            .iter()
            .map(|(name, path)| format!("-D{name}={}", for_cmake(path)))
            .collect())
    }

    /// Everything that a build folder cannot outlive a change of.
    fn record(&self, definitions: &[String]) -> Result<String> {
        let mut lines = vec![
            format!("game={}", self.project.folder.display()),
            format!("cmake={}", self.tools().program(Program::Cmake)?.display()),
        ];
        lines.extend_from_slice(definitions);
        for name in COMPILER_VARIABLES {
            if let Some(value) = self.environment.variables.get(name) {
                lines.push(format!("{name}={}", value.display()));
            }
        }
        Ok(lines.join("\n") + "\n")
    }

    /// A command that runs `program` in the game's folder and the build's environment.
    pub fn command(&self, program: Program) -> Result<Command> {
        let mut command = self.environment.command(&self.tools().program(program)?);
        command.current_dir(&self.project.folder); // where the presets are
        Ok(command)
    }
}

/// `path` as CMake writes paths: it takes a backslash for the start of an escape.
fn for_cmake(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}
