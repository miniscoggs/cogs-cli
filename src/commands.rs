//! What each command does.

use std::env;
use std::path::PathBuf;

use crate::build::Build;
use crate::cache::{Cache, Entry};
use crate::command_line::{
    BuildOptions, CacheCommand, CleanOptions, Command, CommandLine, FetchOptions, GlobalOptions,
    NewOptions, RunOptions, SelfCommand, UpdateOptions,
};
use crate::compiler;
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
        Command::Build(options) => build(options, global),
        Command::Test(options) => test(options, global),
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
    let output = global.output();
    make_ready(&Cache::of_this_user()?, &project, target, global, &|line| {
        output.note(line);
    })?;
    Ok(())
}

fn build(options: &BuildOptions, global: &GlobalOptions) -> Result<()> {
    prepare_build(options, global)?.build(global.output())
}

fn test(options: &BuildOptions, global: &GlobalOptions) -> Result<()> {
    let build = prepare_build(options, global)?;
    build.build(global.output())?;
    build.test(global.output())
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

/// Fetches what building the current folder's game takes, and gives the build to start.
fn prepare_build(options: &BuildOptions, global: &GlobalOptions) -> Result<Build> {
    let (project, target) = find_game(options.target)?;
    let output = global.output();
    if target != Target::Web {
        // before anything is downloaded, since only the user can install it
        let compiler = compiler::find(Host::current()?, output)?;
        output.detail(&format!("compiler: {compiler}"));
    }
    let cache = Cache::of_this_user()?;
    let engine = make_ready(&cache, &project, target, global, &|line| {
        output.detail(line);
    })?;
    Build::prepare(cache, project, engine, target, options.profile, output)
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

/// Makes sure the game's engine and the tools for `target` are on this computer. Says which it
/// fetched, and gives `say_present` a line about each that was there.
fn make_ready(
    cache: &Cache,
    project: &Project,
    target: Target,
    global: &GlobalOptions,
    say_present: &dyn Fn(&str),
) -> Result<Engine> {
    let say = |installed: Installed, entry: &Entry| match installed {
        Installed::Fetched => global.output().note(&installed.describe(entry)),
        Installed::AlreadyThere => say_present(&installed.describe(entry)),
    };
    let (host, output) = (Host::current()?, global.output());
    let version = project.engine_version;
    let mut fetched_engine = false;
    let engine = if let Some(folder) = global.engine_folder() {
        let engine = engine::open_folder(&folder, version, output)?;
        let (own_version, folder) = (&engine.contract.engine, engine.folder.display());
        say_present(&format!("engine {own_version}: used from {folder}"));
        engine
    } else {
        if !cache.engine(version).is_ready() {
            output.note(&format!(
                "fetching engine {version} and the tools that build games with it, which takes a \
                 few minutes. They are kept, so later builds are quicker"
            ));
        }
        let installed = engine::fetch(cache, version, host, output)?;
        say(installed, &cache.engine(version));
        fetched_engine = installed == Installed::Fetched;
        engine::open_ready(cache, version)?
    };

    let tools = Tools {
        cache,
        contract: &engine.contract,
        host,
    };
    let needed = tools::needed_for(&[target]);
    let missing: Vec<_> = needed
        .iter()
        .map(|name| tools.entry(*name))
        .filter(|entry| !entry.is_ready())
        .collect();
    if !fetched_engine && !missing.is_empty() {
        let labels: Vec<_> = missing.iter().map(Entry::label).collect();
        output.note(&format!(
            "fetching {}, which can take a few minutes. They are kept, so later builds are quicker",
            labels.join(", ")
        ));
    }
    for name in needed {
        let installed = tools.fetch(name, output)?;
        let came_with_engine = fetched_engine && name == ToolName::Node; // and was told of then
        if !came_with_engine {
            say(installed, &tools.entry(name));
        }
    }
    Ok(engine)
}

fn not_built_yet(command: &str) -> Result<()> {
    Err(Error::Failed(format!("`cogs {command}` is not built yet")))
}
