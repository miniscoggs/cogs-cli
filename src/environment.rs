//! The environment a game is built in: the user's own, with the cache's tools first on `PATH` and
//! what the target's compiler needs.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::captured::Captured;
use crate::compiler;
use crate::emscripten;
use crate::error::Result;
use crate::output::Output;
use crate::process;
use crate::target::Target;
use crate::tools::{Program, Tools};

/// How the environment differs from the user's.
#[derive(Debug)]
pub struct Environment {
    /// Set, `PATH` among them.
    pub variables: BTreeMap<String, OsString>,
    /// Taken away.
    pub removed: Vec<OsString>,
}

impl Environment {
    /// The environment to run CMake in for `target`. Its tools must have been fetched. Fails when
    /// this computer cannot build for `target`, or lacks the compiler for it.
    pub fn prepare(tools: &Tools, target: Target, output: Output) -> Result<Environment> {
        tools.host.check_can_build(target)?;
        let mut variables = BTreeMap::new();
        let mut removed = Vec::new();
        let captured = if target == Target::Web {
            // the SDK has a Python of its own on some systems, but the engine names this one
            let python = tools.program(Program::Python)?;
            variables.insert("EMSDK_PYTHON".to_string(), python.into_os_string());
            removed = emscripten::users_variables();
            emscripten::variables(tools, output)?
        } else {
            compiler::variables(tools.cache, tools.host, output)?
        };

        let Captured {
            folders,
            variables: from_compiler,
        } = captured;
        variables.insert("PATH".to_string(), tools.path_with(&folders)?);
        for (name, value) in from_compiler {
            variables.entry(name).or_insert_with(|| value.into());
        }
        Ok(Environment { variables, removed })
    }

    /// A command that runs `program` in this environment.
    pub fn command(&self, program: &Path) -> Command {
        let mut command = process::command(program);
        for name in &self.removed {
            command.env_remove(name);
        }
        command.envs(&self.variables);
        command
    }
}
