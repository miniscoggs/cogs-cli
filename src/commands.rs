//! What each command does.

use std::env;
use std::path::PathBuf;

use crate::cache::Cache;
use crate::command_line::{
    BuildOptions, CacheCommand, CleanOptions, Command, CommandLine, FetchOptions, GlobalOptions,
    NewOptions, RunOptions, SelfCommand, UpdateOptions,
};
use crate::contract::ToolName;
use crate::doctor;
use crate::engine::{self, Engine};
use crate::error::{Error, Result};
use crate::host::Host;
use crate::install::Installed;
use crate::project::Project;
use crate::target::Target;
use crate::tools::{self, Tools};

pub fn run(command_line: &CommandLine) -> Result<()> {
    let global = &command_line.global;
    match &command_line.command {
        Command::New(options) => new(options),
        Command::Fetch(options) => fetch(options, global),
        Command::Build(options) => build(options),
        Command::Test(options) => test(options),
        Command::Run(options) => play(options),
        Command::Doctor => examine(global),
        Command::Cache(CacheCommand::List) => list_cache(),
        Command::Cache(CacheCommand::Clean(options)) => clean_cache(options),
        Command::Itself(SelfCommand::Update(options)) => update_self(options),
    }
}

fn new(_options: &NewOptions) -> Result<()> {
    not_built_yet("new")
}

fn fetch(options: &FetchOptions, global: &GlobalOptions) -> Result<()> {
    let (project, target) = find_game(options.target)?;
    make_ready(&Cache::of_this_user()?, &project, target, global)?;
    Ok(())
}

fn build(options: &BuildOptions) -> Result<()> {
    find_game(options.target)?;
    not_built_yet("build")
}

fn test(options: &BuildOptions) -> Result<()> {
    find_game(options.target)?;
    not_built_yet("test")
}

fn play(options: &RunOptions) -> Result<()> {
    find_game(options.build.target)?;
    not_built_yet("run")
}

fn examine(global: &GlobalOptions) -> Result<()> {
    doctor::examine(
        &Cache::of_this_user()?,
        &current_folder()?,
        global.engine_folder().as_deref(),
        global.output(),
    )
}

fn list_cache() -> Result<()> {
    not_built_yet("cache list")
}

fn clean_cache(_options: &CleanOptions) -> Result<()> {
    not_built_yet("cache clean")
}

fn update_self(_options: &UpdateOptions) -> Result<()> {
    not_built_yet("self update")
}

/// The game the current folder is in, and the target to build it for.
fn find_game(asked: Option<Target>) -> Result<(Project, Target)> {
    let project = Project::find(&current_folder()?)?;
    let target = project.choose_target(asked, Host::current()?)?;
    Ok((project, target))
}

fn current_folder() -> Result<PathBuf> {
    env::current_dir()
        .map_err(|cause| Error::Failed(format!("cannot tell which folder this is: {cause}")))
}

/// Makes sure the game's engine and the tools for `target` are on this computer, and says for each
/// whether it was fetched.
fn make_ready(
    cache: &Cache,
    project: &Project,
    target: Target,
    global: &GlobalOptions,
) -> Result<Engine> {
    let (host, output) = (Host::current()?, global.output());
    let version = project.engine_version;
    let mut said_already = None;
    let engine = if let Some(folder) = global.engine_folder() {
        let engine = engine::open_folder(&folder, version, output)?;
        let (own_version, folder) = (&engine.contract.engine, engine.folder.display());
        output.note(&format!("engine {own_version}: used from {folder}"));
        engine
    } else {
        let installed = engine::fetch(cache, version, host, output)?;
        output.note(&installed.describe(&cache.engine(version)));
        if installed == Installed::Fetched {
            said_already = Some(ToolName::Node); // came with the engine
        }
        engine::open_ready(cache, version)?
    };

    let tools = Tools {
        cache,
        contract: &engine.contract,
        host,
    };
    for name in tools::needed_for(&[target]) {
        let installed = tools.fetch(name, output)?;
        if said_already != Some(name) {
            output.note(&installed.describe(&tools.entry(name)));
        }
    }
    Ok(engine)
}

fn not_built_yet(command: &str) -> Result<()> {
    Err(Error::Failed(format!("`cogs {command}` is not built yet")))
}
