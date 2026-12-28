//! What each command does.

use std::env;

use crate::command_line::{
    BuildOptions, CacheCommand, CleanOptions, Command, CommandLine, FetchOptions, NewOptions,
    RunOptions, SelfCommand, UpdateOptions,
};
use crate::error::{Error, Result};
use crate::host::Host;
use crate::project::Project;
use crate::target::Target;

pub fn run(command_line: &CommandLine) -> Result<()> {
    match &command_line.command {
        Command::New(options) => new(options),
        Command::Fetch(options) => fetch(options),
        Command::Build(options) => build(options),
        Command::Test(options) => test(options),
        Command::Run(options) => play(options),
        Command::Doctor => doctor(),
        Command::Cache(CacheCommand::List) => list_cache(),
        Command::Cache(CacheCommand::Clean(options)) => clean_cache(options),
        Command::Itself(SelfCommand::Update(options)) => update_self(options),
    }
}

fn new(_options: &NewOptions) -> Result<()> {
    not_built_yet("new")
}

fn fetch(options: &FetchOptions) -> Result<()> {
    find_game(options.target)?;
    not_built_yet("fetch")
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

fn doctor() -> Result<()> {
    not_built_yet("doctor")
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
    let folder = env::current_dir()
        .map_err(|cause| Error::Failed(format!("cannot tell which folder this is: {cause}")))?;
    let project = Project::find(&folder)?;
    let target = project.choose_target(asked, Host::current()?)?;
    Ok((project, target))
}

fn not_built_yet(command: &str) -> Result<()> {
    Err(Error::Failed(format!("`cogs {command}` is not built yet")))
}
