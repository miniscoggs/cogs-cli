//! The tools that build a game, eg CMake. Each engine version names its own in `cli.json`, and they
//! are always the cache's copies, never ones that were already on the computer.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::cache::{Cache, Entry};
use crate::contract::{Contract, ToolName};
use crate::download::Expected;
use crate::emscripten;
use crate::error::Result;
use crate::host::Host;
use crate::install::{Installed, Source, install};
use crate::output::Output;
use crate::process;
use crate::target::Target;

/// What every target needs.
pub const BUILD_TOOLS: [ToolName; 4] = [
    ToolName::Cmake,
    ToolName::Ninja,
    ToolName::Node,
    ToolName::Python,
];

/// The tools that building for `targets` takes, in the order to fetch them.
pub fn needed_for(targets: &[Target]) -> Vec<ToolName> {
    let mut names = BUILD_TOOLS.to_vec();
    if targets.contains(&Target::Web) {
        names.push(ToolName::Emsdk);
    }
    names
}

/// A program that is in one of the tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Cmake,
    Ctest,
    Ninja,
    Node,
    Npm,
    Python,
}

impl Program {
    fn tool(self) -> ToolName {
        match self {
            Program::Cmake | Program::Ctest => ToolName::Cmake,
            Program::Ninja => ToolName::Ninja,
            Program::Node | Program::Npm => ToolName::Node,
            Program::Python => ToolName::Python,
        }
    }

    fn file_name(self, host: Host) -> &'static str {
        let on_windows = host == Host::WindowsX64;
        match self {
            Program::Cmake if on_windows => "cmake.exe",
            Program::Cmake => "cmake",
            Program::Ctest if on_windows => "ctest.exe",
            Program::Ctest => "ctest",
            Program::Ninja if on_windows => "ninja.exe",
            Program::Ninja => "ninja",
            Program::Node if on_windows => "node.exe",
            Program::Node => "node",
            Program::Npm if on_windows => "npm.cmd", // plain npm is a shell script there
            Program::Npm => "npm",
            Program::Python if on_windows => "python.exe",
            Program::Python => "python3",
        }
    }
}

/// The tools of one engine version on this computer.
#[derive(Debug)]
pub struct Tools<'a> {
    pub cache: &'a Cache,
    pub contract: &'a Contract,
    pub host: Host,
}

impl Tools<'_> {
    pub fn entry(&self, name: ToolName) -> Entry {
        let version = match name {
            // what is installed in it is what matters
            ToolName::Emsdk => self.contract.emscripten_version(),
            _ => &self.contract.tool(name).version,
        };
        self.cache.tool(name.name(), version)
    }

    /// Makes sure the tool is in the cache.
    pub fn fetch(&self, name: ToolName, output: Output) -> Result<Installed> {
        let archive = self.contract.archive(name, self.host)?;
        let source = Source {
            url: &archive.url,
            expected: Expected::Sha256(&archive.sha256),
            strip: archive.strip,
        };
        install(&self.entry(name), &source, output, &|folder| match name {
            ToolName::Emsdk => emscripten::set_up(self, folder, output),
            _ => Ok(()),
        })
    }

    /// The folder to put on `PATH` for the tool. It is there once the tool is fetched.
    pub fn bin_folder(&self, name: ToolName) -> Result<PathBuf> {
        let archive = self.contract.archive(name, self.host)?;
        let folder = self.entry(name).folder().join(&archive.bin);
        Ok(folder.components().collect()) // drops the `.` that stands for the top folder
    }

    /// The user's `PATH` with the tools that every target needs before it, then `more`.
    pub fn path_with(&self, more: &[PathBuf]) -> Result<OsString> {
        let mut folders = Vec::new();
        for name in BUILD_TOOLS {
            folders.push(self.bin_folder(name)?);
        }
        folders.extend_from_slice(more);
        process::path_starting_with(&folders)
    }

    /// Where `program` is, once its tool is fetched.
    pub fn program(&self, program: Program) -> Result<PathBuf> {
        let folder = self.bin_folder(program.tool())?;
        Ok(folder.join(program.file_name(self.host)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::version::Version;

    fn place(host: Host, program: Program) -> PathBuf {
        let text = include_str!("../tests/fixtures/cli.json");
        let contract =
            Contract::parse(Path::new("cli.json"), text, Version::of_this_tool()).unwrap();
        let tools = Tools {
            cache: &Cache::new(PathBuf::from("cache")),
            contract: &contract,
            host,
        };
        tools.program(program).unwrap()
    }

    #[test]
    fn a_program_is_where_the_engine_says() {
        let tools = Path::new("cache").join("tools");
        for (host, program, path) in [
            (Host::LinuxX64, Program::Ctest, "cmake-4.5.2/bin/ctest"),
            (
                Host::MacosX64,
                Program::Cmake,
                "cmake-4.5.2/CMake.app/Contents/bin/cmake",
            ),
            (
                Host::LinuxX64,
                Program::Python,
                "python-3.13.18/bin/python3",
            ),
            (
                Host::WindowsX64,
                Program::Python,
                "python-3.13.18/python.exe",
            ),
            (Host::WindowsX64, Program::Npm, "node-24.24.0/npm.cmd"),
            (Host::WindowsX64, Program::Ninja, "ninja-1.13.0/ninja.exe"),
        ] {
            assert_eq!(place(host, program), tools.join(path));
        }
        // comparing paths does not see a `.` in the middle
        let ninja = place(Host::LinuxX64, Program::Ninja);
        assert!(!ninja.to_string_lossy().contains("/./"), "{ninja:?}");
    }
}
