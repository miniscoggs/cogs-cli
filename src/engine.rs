//! The engine a game is built with: the version its `engine.toml` pins, fetched into the cache, or
//! a folder somebody names in its place.

use std::env;
use std::ffi::OsString;
use std::path::{self, Path, PathBuf};

use crate::cache::Cache;
use crate::contract::{CONTRACT_FILE, Contract, ToolName};
use crate::download::Expected;
use crate::error::{Error, Result};
use crate::host::Host;
use crate::install::{Installed, Source, install};
use crate::output::Output;
use crate::process;
use crate::tools::{Program, Tools};
use crate::version::Version;

/// Holds the address of an engine's archive, with `{version}` where the version goes.
const URL_VARIABLE: &str = "COGS_ENGINE_URL";
const DEFAULT_URL: &str =
    "https://github.com/miniscoggs/cogs-engine/archive/refs/tags/v{version}.tar.gz";

#[derive(Debug)]
pub struct Engine {
    pub folder: PathBuf,
    pub contract: Contract,
}

impl Engine {
    /// The engine's own version, which `cli.json` states.
    pub fn version(&self) -> Result<Version> {
        self.contract.engine.parse().map_err(|reason: String| {
            Error::at_key(&self.folder.join(CONTRACT_FILE), "engine", reason)
        })
    }

    /// What to give Python to run `script`, one of the contract's commands: the script's place in
    /// this engine, then its own arguments.
    pub fn script_arguments(&self, script: &[String]) -> Vec<OsString> {
        let mut arguments: Vec<_> = script.iter().map(OsString::from).collect();
        if let Some(file) = arguments.first_mut() {
            *file = self.folder.join(&*file).into_os_string();
        }
        arguments
    }
}

/// Opens the engine in `folder` as it is and writes nothing there.
pub fn open_folder(folder: &Path) -> Result<Engine> {
    // programs are started in other folders than this one
    let folder =
        path::absolute(folder).map_err(|cause| Error::io(folder, "cannot be used", &cause))?;
    let contract = Contract::load(&folder)?;
    Ok(Engine { folder, contract })
}

/// The same for a game. `pinned` is the version the game
/// asks for; another one is only worth a warning, since somebody chose this folder.
pub fn open_folder_for(folder: &Path, pinned: Version, output: Output) -> Result<Engine> {
    let engine = open_folder(folder)?;
    if engine.contract.engine != pinned.to_string() {
        output.note(&format!(
            "warning: the game asks for engine {pinned}, but {} holds {}",
            engine.folder.display(),
            engine.contract.engine
        ));
    }
    Ok(engine)
}

/// Opens the engine `version` that is ready in the cache.
pub fn open_ready(cache: &Cache, version: Version) -> Result<Engine> {
    let folder = cache.engine(version).folder().to_path_buf();
    let contract = load_contract(&folder, version)?;
    Ok(Engine { folder, contract })
}

/// Makes sure the engine `version` is in the cache with its packages. Those are installed with the
/// Node that this engine names, so that is fetched too when the engine is.
pub fn fetch(cache: &Cache, version: Version, host: Host, output: Output) -> Result<Installed> {
    let source = Source {
        url: &url(version),
        expected: Expected::Unknown,
        strip: 1, // GitHub puts everything in cogs-engine-<version>
    };
    install(&cache.engine(version), &source, output, &|folder| {
        let contract = load_contract(folder, version)?;
        let tools = Tools {
            cache,
            contract: &contract,
            host,
        };
        let node = tools.fetch(ToolName::Node, output)?;
        output.note(&node.describe(&tools.entry(ToolName::Node)));
        install_packages(folder, &tools, output)
    })
}

/// Where the archive of engine `version` is.
pub fn url(version: Version) -> String {
    env::var(URL_VARIABLE)
        .ok()
        .filter(|template| !template.is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_string())
        .replace("{version}", &version.to_string())
}

fn load_contract(folder: &Path, version: Version) -> Result<Contract> {
    let contract = Contract::load(folder)?;
    if contract.engine != version.to_string() {
        return Err(Error::at_key(
            &folder.join(CONTRACT_FILE),
            "engine",
            format!(
                "is {}, but this should be engine {version}",
                contract.engine
            ),
        ));
    }
    Ok(contract)
}

fn install_packages(folder: &Path, tools: &Tools, output: Output) -> Result<()> {
    output.note("installing the engine's packages with npm");
    // npm itself starts the first node on PATH
    let path = process::path_starting_with(&[tools.bin_folder(ToolName::Node)?])?;
    process::run_quietly(
        process::command(&tools.program(Program::Npm)?)
            .args(["ci", "--include=dev", "--no-audit", "--no-fund"])
            .current_dir(folder)
            .env("PATH", path),
        "install the engine's packages",
        output,
    )
}
