//! What each command does.

use std::env;
use std::path::{self, PathBuf};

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
use crate::new_game;
use crate::play;
use crate::project::Project;
use crate::releases;
use crate::target::Target;
use crate::tools::{self, Tools};
use crate::version::Version;

/// Does what the command line asks and gives the exit code, which only a game that was played
/// decides.
pub fn run(command_line: &CommandLine) -> Result<u8> {
    let global = &command_line.global;
    match &command_line.command {
        Command::New(options) => new(options, global),
        Command::Fetch(options) => fetch(options, global),
        Command::Build(options) => build(options, global),
        Command::Test(options) => test(options, global),
        Command::Run(options) => return run_game(options, global),
        Command::Doctor => examine(global),
        Command::Cache(CacheCommand::List) => list_cache(),
        Command::Cache(CacheCommand::Clean(options)) => clean_cache(options),
        Command::Itself(SelfCommand::Update(options)) => update_self(options),
    }?;
    Ok(0)
}

fn new(options: &NewOptions, global: &GlobalOptions) -> Result<()> {
    // what is sure to fail is refused before anything is fetched
    new_game::check_name(&options.name)?;
    let folder = options
        .path
        .clone()
        .unwrap_or_else(|| PathBuf::from(&options.name));
    let folder =
        path::absolute(&folder).map_err(|cause| Error::io(&folder, "cannot be used", &cause))?;
    new_game::check_folder(&folder)?;

    let output = global.output();
    let version = choose_engine_version(options.engine, global)?;
    let cache = Cache::of_this_user()?;
    let engine = make_ready(&cache, version, &[ToolName::Python], global, &|line| {
        output.detail(line);
    })?;
    let tools = Tools {
        cache: &cache,
        contract: &engine.contract,
        host: Host::current()?,
    };
    let title = options.title.as_deref();
    new_game::make(&engine, &tools, &options.name, title, &folder, output)?;
    output.note(&new_game::next_steps(
        &options.name,
        options.path.as_deref(),
        version,
    ));
    Ok(())
}

/// The version to make a new game with: that of the engine folder somebody named, the one `asked`
/// for, or the newest there is.
fn choose_engine_version(asked: Option<Version>, global: &GlobalOptions) -> Result<Version> {
    let Some(folder) = global.engine_folder() else {
        return match asked {
            Some(version) => Ok(version),
            None => releases::newest_engine(global.output()),
        };
    };
    let engine = engine::open_folder(&folder)?;
    let own = engine.version()?;
    match asked {
        Some(asked) if asked != own => Err(Error::Failed(format!(
            "--engine asks for {asked}, but the engine to use, in {}, is {own}",
            engine.folder.display()
        ))),
        _ => Ok(own),
    }
}

fn fetch(options: &FetchOptions, global: &GlobalOptions) -> Result<()> {
    let (project, target) = find_game(options.target)?;
    let output = global.output();
    make_ready(
        &Cache::of_this_user()?,
        project.engine_version,
        &tools::needed_for(&[target]),
        global,
        &|line| output.note(line),
    )?;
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

fn run_game(options: &RunOptions, global: &GlobalOptions) -> Result<u8> {
    let (_, target) = find_game(options.build.target)?;
    // before a build, which can take minutes
    play::check(options, target)?;
    let build = prepare_build(&options.build, global)?;
    build.build(global.output())?;
    play::play(&build, options, global.output())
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
    let engine = make_ready(
        &cache,
        project.engine_version,
        &tools::needed_for(&[target]),
        global,
        &|line| output.detail(line),
    )?;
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

/// Makes sure the engine `version` and those of its tools that are `needed` are on this computer. Says which it
/// fetched, and gives `say_present` a line about each that was there.
fn make_ready(
    cache: &Cache,
    version: Version,
    needed: &[ToolName],
    global: &GlobalOptions,
    say_present: &dyn Fn(&str),
) -> Result<Engine> {
    let say = |installed: Installed, entry: &Entry| match installed {
        Installed::Fetched => global.output().note(&installed.describe(entry)),
        Installed::AlreadyThere => say_present(&installed.describe(entry)),
    };
    let (host, output) = (Host::current()?, global.output());
    let mut fetched_engine = false;
    let engine = if let Some(folder) = global.engine_folder() {
        let engine = engine::open_folder_for(&folder, version, output)?;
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
    for &name in needed {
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
