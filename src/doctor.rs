//! `cogs doctor`: says what this computer has for building games, and what is wrong with it.

use std::path::Path;

use crate::cache::{Cache, Entry, folder_size};
use crate::compiler;
use crate::contract::ToolName;
use crate::download;
use crate::engine::{self, Engine};
use crate::error::{Error, Result};
use crate::host::Host;
use crate::output::{Output, answer, describe_size};
use crate::project::Project;
use crate::target::Target;
use crate::tools::{self, Tools};
use crate::version::Version;

/// Prints the report as it goes. Fails when something would stop a build, after the whole of it.
pub fn examine(
    cache: &Cache,
    start: &Path,
    engine_folder: Option<&Path>,
    output: Output,
) -> Result<()> {
    let host = Host::current()?;
    line("cogs", &format!("{} on {host}", Version::of_this_tool()));
    let mut report = Report {
        cache,
        host,
        output,
        problems: 0,
    };
    report.examine_cache();
    let game = Project::find_if_any(start);
    report.examine_compiler(game.as_ref().ok().and_then(Option::as_ref));
    match game {
        Ok(Some(project)) => report.examine_game(&project, engine_folder),
        Ok(None) => line("game", "none in this folder"),
        Err(error) => report.problem("game", &error.to_string()),
    }

    match report.problems {
        0 => Ok(()),
        1 => Err(Error::Failed("1 problem would stop a build".to_string())),
        count => Err(Error::Failed(format!(
            "{count} problems would stop a build"
        ))),
    }
}

struct Report<'a> {
    cache: &'a Cache,
    host: Host,
    output: Output,
    problems: usize,
}

impl Report<'_> {
    fn examine_cache(&mut self) {
        let root = self.cache.root();
        let size = describe_size(folder_size(root));
        line("cache", &format!("{}, {size}", root.display()));
        match self.cache.ready_engines() {
            Ok(versions) if versions.is_empty() => line("engines", "none fetched yet"),
            Ok(versions) => {
                let names: Vec<_> = versions.iter().map(Version::to_string).collect();
                line("engines", &names.join(", "));
            }
            Err(error) => self.problem("engines", &error.to_string()),
        }
    }

    /// A missing compiler is a problem unless `game` is one that does without it.
    fn examine_compiler(&mut self, game: Option<&Project>) {
        let needed = game.is_none_or(|game| game.targets.contains(&self.host.default_target()));
        match compiler::find(self.host, self.output) {
            Ok(found) => line("compiler", &found),
            Err(error) if needed => self.problem("compiler", &error.to_string()),
            Err(_) => line("compiler", "none, and this game needs none"),
        }
    }

    fn examine_game(&mut self, project: &Project, engine_folder: Option<&Path>) {
        let folder = project.folder.display();
        line("game", &format!("{} in {folder}", project.name));
        self.examine_targets(project);
        if let Some(engine) = self.examine_engine(project.engine_version, engine_folder) {
            self.examine_tools(&engine, &project.targets);
        }
    }

    fn examine_targets(&mut self, project: &Project) {
        let can_build = |target: &&Target| self.host.can_build(**target);
        let targets: Vec<_> = project.targets.iter().filter(can_build).collect();
        if targets.is_empty() {
            let host = self.host;
            let reason = format!("engine.toml has no target that can be built on {host}");
            return self.problem("targets", &reason);
        }
        let names: Vec<_> = targets.iter().map(|target| target.name()).collect();
        line(
            "targets",
            &format!("{} can be built here", names.join(", ")),
        );
    }

    /// Gives the engine if it is here and can be used.
    fn examine_engine(&mut self, pinned: Version, named: Option<&Path>) -> Option<Engine> {
        let entry = self.cache.engine(pinned);
        let opened = match named {
            Some(folder) => engine::open_folder_for(folder, pinned, self.output),
            None if entry.is_ready() => engine::open_ready(self.cache, pinned),
            None => {
                self.examine_missing(&entry, &engine::url(pinned));
                line("tools", "known once the engine is fetched");
                return None;
            }
        };
        match opened {
            Ok(engine) if named.is_some() => {
                let folder = engine.folder.display();
                line(
                    &format!("engine {}", engine.contract.engine),
                    &format!("used from {folder}"),
                );
                Some(engine)
            }
            Ok(engine) => {
                line(entry.label(), "ready");
                Some(engine)
            }
            Err(error) => {
                self.problem("engine", &error.to_string());
                None
            }
        }
    }

    fn examine_tools(&mut self, engine: &Engine, targets: &[Target]) {
        let tools = Tools {
            cache: self.cache,
            contract: &engine.contract,
            host: self.host,
        };
        for name in tools::needed_for(targets) {
            self.examine_tool(&tools, name);
        }
    }

    fn examine_tool(&mut self, tools: &Tools, name: ToolName) {
        let entry = tools.entry(name);
        match tools.contract.archive(name, self.host) {
            Ok(_) if entry.is_ready() => line(entry.label(), "ready"),
            Ok(archive) => self.examine_missing(&entry, &archive.url),
            Err(error) => self.problem(entry.label(), &error.to_string()),
        }
    }

    fn examine_missing(&mut self, entry: &Entry, url: &str) {
        match download::check_address(url) {
            Ok(()) => line(entry.label(), "not here yet, fetched when it is needed"),
            Err(reason) => {
                let reason = format!("not here yet and cannot be fetched. {url}: {reason}");
                self.problem(entry.label(), &reason);
            }
        }
    }

    fn problem(&mut self, subject: &str, reason: &str) {
        self.problems += 1;
        line(subject, &format!("PROBLEM: {reason}"));
    }
}

fn line(subject: &str, state: &str) {
    answer(&format!("{subject:<16}{state}"));
}
