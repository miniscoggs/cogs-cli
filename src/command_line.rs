//! The command line: every command and option, and the help that explains them.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand};

use crate::host::Host;
use crate::output::Output;
use crate::target::{Profile, Target};
use crate::version::Version;

const GETTING_STARTED: &str = "\
Getting started:
  cogs new my_game    make a game in the folder my_game
  cd my_game
  cogs run            build it and play it

The engine and the tools that build a game are downloaded the first time they are needed and
kept in the folder .cogs in your home folder. Set COGS_HOME to keep them somewhere else.

`cogs help <command>` explains one command.

Questions and problems: cogs-engine@lewis-scoging.dev";

/// Make, build, test and run games made with the Cogs engine
#[derive(Debug, Parser)]
#[command(name = "cogs", version = version_and_host(), after_help = GETTING_STARTED)]
pub struct CommandLine {
    #[command(flatten)]
    pub global: GlobalOptions,
    #[command(subcommand)]
    pub command: Command,
}

/// Options that every command takes.
#[derive(Args, Debug)]
pub struct GlobalOptions {
    /// Use the engine in this folder, not a downloaded one; COGS_ENGINE_DIR does the same
    #[arg(long, global = true, value_name = "DIR")]
    engine_dir: Option<PathBuf>,
    /// Say more, eg which programs are started
    #[arg(long, global = true, conflicts_with = "quiet")]
    verbose: bool,
    /// Say nothing but errors
    #[arg(long, global = true)]
    quiet: bool,
}

impl GlobalOptions {
    pub fn output(&self) -> Output {
        match (self.quiet, self.verbose) {
            (true, _) => Output::Quiet,
            (false, true) => Output::Verbose,
            (false, false) => Output::Normal,
        }
    }

    /// The engine folder to use in place of a downloaded engine, if somebody named one.
    pub fn engine_folder(&self) -> Option<PathBuf> {
        let from_environment = || env::var_os("COGS_ENGINE_DIR").filter(|dir| !dir.is_empty());
        self.engine_dir
            .clone()
            .or_else(|| from_environment().map(PathBuf::from))
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a new game
    New(NewOptions),
    /// Download the engine and the tools this game needs, without building it
    ///
    /// The other commands do this themselves. Use it to have everything ready, eg before you
    /// go offline.
    Fetch(FetchOptions),
    /// Build this game
    Build(BuildOptions),
    /// Build this game and run its tests
    Test(BuildOptions),
    /// Build this game and play it
    Run(RunOptions),
    /// Check that this computer has what building a game needs
    Doctor,
    /// See or remove what cogs has downloaded
    #[command(subcommand, arg_required_else_help = true)]
    Cache(CacheCommand),
    /// Look after cogs itself
    #[command(name = "self", subcommand, arg_required_else_help = true)]
    Itself(SelfCommand),
}

#[derive(Args, Debug)]
pub struct NewOptions {
    /// The game's name, in lower-case letters, digits and underscores, eg my_game
    pub name: String,
    /// The title players see, eg "My Game"; made from the name if left out
    #[arg(long)]
    pub title: Option<String>,
    /// The engine version to use, by default the newest
    #[arg(long, value_name = "X.Y.Z")]
    pub engine: Option<Version>,
    /// The folder to make for the game, by default one with the game's name, here
    #[arg(long, value_name = "DIR")]
    pub path: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct FetchOptions {
    /// What the game will run on, by default this computer (web on Linux)
    #[arg(long, value_enum)]
    pub target: Option<Target>,
}

#[derive(Args, Debug)]
pub struct BuildOptions {
    /// What the game will run on, by default this computer (web on Linux)
    #[arg(long, value_enum)]
    pub target: Option<Target>,
    /// How to build it
    #[arg(long, value_enum, default_value_t = Profile::Debug)]
    pub profile: Profile,
}

#[derive(Args, Debug)]
pub struct RunOptions {
    #[command(flatten)]
    pub build: BuildOptions,
    /// Update the running game whenever you save a change to it; not for web, and only for debug
    #[arg(long)]
    pub watch: bool,
    /// The port of 127.0.0.1 that a game built for web is played on; only for web
    #[arg(long, value_name = "N")]
    pub port: Option<u16>,
    /// Print the address of a game built for web, without opening a browser; only for web
    #[arg(long)]
    pub no_open: bool,
    /// Arguments for the game itself, after --
    #[arg(last = true, value_name = "GAME ARGUMENTS")]
    pub game_arguments: Vec<OsString>,
}

#[derive(Debug, Subcommand)]
pub enum CacheCommand {
    /// List the downloaded engines and tools
    List,
    /// Remove downloads; whatever a game still needs is downloaded again
    ///
    /// Say what to remove with one of the options. Do not use it while a game is being built.
    #[command(arg_required_else_help = true)]
    Clean(CleanOptions),
}

#[derive(Args, Debug)]
#[command(group = ArgGroup::new("what").required(true))]
pub struct CleanOptions {
    /// One engine version
    #[arg(long, value_name = "X.Y.Z", group = "what")]
    pub engine: Option<Version>,
    /// Every tool, eg CMake and Node
    #[arg(long, group = "what")]
    pub tools: bool,
    /// The libraries that the engine is built with
    #[arg(long, group = "what")]
    pub deps: bool,
    /// Everything but cogs itself
    #[arg(long, group = "what")]
    pub all: bool,
}

#[derive(Debug, Subcommand)]
pub enum SelfCommand {
    /// Replace cogs with its newest version, if its install script put it here
    Update(UpdateOptions),
}

#[derive(Args, Debug)]
pub struct UpdateOptions {
    /// Only say whether there is a newer version
    #[arg(long)]
    pub check: bool,
}

fn version_and_host() -> String {
    let host = match Host::current() {
        Ok(host) => host.name(),
        Err(_) => "a system cogs does not work on",
    };
    format!("{} ({host})", Version::of_this_tool())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use clap::error::ErrorKind;

    use super::*;

    fn parse(arguments: &str) -> clap::error::Result<CommandLine> {
        CommandLine::try_parse_from(["cogs"].into_iter().chain(arguments.split(' ')))
    }

    #[test]
    fn the_definition_is_sound() {
        CommandLine::command().debug_assert();
    }

    #[test]
    fn every_command_is_understood() {
        for arguments in [
            "new my_game",
            "new my_game --title Mine --engine 0.0.1 --path games/mine",
            "fetch --target web",
            "build --target windows --profile release",
            "test --target macos --profile diagnostic",
            "run --watch --port 8080 --no-open -- --debug",
            "doctor",
            "cache list",
            "cache clean --engine 0.0.1",
            "cache clean --all",
            "self update --check",
            "build --engine-dir ../cogs-engine --verbose",
            "--quiet build",
        ] {
            parse(arguments).unwrap_or_else(|error| panic!("cogs {arguments}: {error}"));
        }
    }

    #[test]
    fn wrong_usage_is_refused() {
        for (arguments, kind) in [
            ("bake", ErrorKind::InvalidSubcommand),
            ("new", ErrorKind::MissingRequiredArgument),
            ("new my_game --engine ^0.0.1", ErrorKind::ValueValidation),
            ("build --target toaster", ErrorKind::InvalidValue),
            ("build --quiet --verbose", ErrorKind::ArgumentConflict),
            ("run --debug", ErrorKind::UnknownArgument),
            (
                "cache clean", // explains its options
                ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
            ),
            (
                "--quiet cache clean",
                ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
            ),
            ("cache clean --all --tools", ErrorKind::ArgumentConflict),
        ] {
            assert_eq!(
                parse(arguments).unwrap_err().kind(),
                kind,
                "cogs {arguments}"
            );
        }
    }

    #[test]
    fn a_build_is_debug_unless_told_otherwise() {
        let Command::Build(options) = parse("build").unwrap().command else {
            panic!("not a build");
        };
        assert_eq!(options.profile, Profile::Debug);
        assert_eq!(options.target, None);
    }

    #[test]
    fn what_follows_the_dashes_is_the_games() {
        let Command::Run(options) = parse("run -- --debug --frames 9").unwrap().command else {
            panic!("not a run");
        };
        assert_eq!(options.game_arguments, ["--debug", "--frames", "9"]);
    }
}
