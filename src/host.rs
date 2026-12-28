//! The computer `cogs` is running on, and which targets it can build for.

use std::env::consts;
use std::fmt;

use crate::error::{Error, Result};
use crate::target::Target;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    WindowsX64,
    MacosArm64,
    MacosX64,
    LinuxX64,
}

impl Host {
    pub const ALL: [Host; 4] = [
        Host::WindowsX64,
        Host::MacosArm64,
        Host::MacosX64,
        Host::LinuxX64,
    ];

    pub fn current() -> Result<Host> {
        Host::from_system(consts::OS, consts::ARCH)
    }

    /// `system` and `processor` are named as Rust names them, eg `macos` and `aarch64`.
    fn from_system(system: &str, processor: &str) -> Result<Host> {
        match (system, processor) {
            ("windows", "x86_64") => Ok(Host::WindowsX64),
            ("macos", "aarch64") => Ok(Host::MacosArm64),
            ("macos", "x86_64") => Ok(Host::MacosX64),
            ("linux", "x86_64") => Ok(Host::LinuxX64),
            _ => Err(Error::Failed(format!(
                "cogs does not work on {system} {processor}, only on {}",
                Host::ALL.map(Host::name).join(", ")
            ))),
        }
    }

    /// The name in `cli.json`.
    pub fn name(self) -> &'static str {
        match self {
            Host::WindowsX64 => "windows-x64",
            Host::MacosArm64 => "macos-arm64",
            Host::MacosX64 => "macos-x64",
            Host::LinuxX64 => "linux-x64",
        }
    }

    /// The name in the archives of this tool's own releases, where one serves every Mac.
    pub fn release_name(self) -> &'static str {
        match self {
            Host::MacosArm64 | Host::MacosX64 => "macos-universal",
            other => other.name(),
        }
    }

    /// What a game is built for when nobody says.
    pub fn default_target(self) -> Target {
        match self {
            Host::WindowsX64 => Target::Windows,
            Host::MacosArm64 | Host::MacosX64 => Target::Macos,
            Host::LinuxX64 => Target::Web, // the engine has no native Linux build
        }
    }

    pub fn can_build(self, target: Target) -> bool {
        target == Target::Web || target == self.default_target()
    }

    pub fn check_can_build(self, target: Target) -> Result<()> {
        if self.can_build(target) {
            return Ok(());
        }
        let own = self.default_target();
        let possible = if own == Target::Web {
            "web".to_string()
        } else {
            format!("{own} and web")
        };
        Err(Error::Failed(format!(
            "a game for {target} cannot be built on {self}, only one for {possible}"
        )))
    }
}

impl fmt::Display for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_systems_have_the_names_cli_json_uses() {
        for (system, processor, name) in [
            ("windows", "x86_64", "windows-x64"),
            ("macos", "aarch64", "macos-arm64"),
            ("macos", "x86_64", "macos-x64"),
            ("linux", "x86_64", "linux-x64"),
        ] {
            assert_eq!(Host::from_system(system, processor).unwrap().name(), name);
        }
    }

    #[test]
    fn another_system_is_refused_by_name() {
        assert_eq!(
            Host::from_system("linux", "aarch64")
                .unwrap_err()
                .to_string(),
            "cogs does not work on linux aarch64, only on windows-x64, macos-arm64, macos-x64, \
             linux-x64"
        );
    }

    #[test]
    fn a_host_builds_for_itself_and_for_web() {
        assert_eq!(Host::MacosX64.default_target(), Target::Macos);
        assert!(Host::MacosX64.can_build(Target::Macos));
        assert!(Host::MacosX64.can_build(Target::Web));
        assert!(!Host::MacosX64.can_build(Target::Windows));
        assert_eq!(Host::LinuxX64.default_target(), Target::Web);
        assert!(!Host::LinuxX64.can_build(Target::Macos));

        let refusal = |host: Host| {
            let error = host.check_can_build(Target::Windows).unwrap_err();
            error.to_string()
        };
        assert_eq!(
            refusal(Host::LinuxX64),
            "a game for windows cannot be built on linux-x64, only one for web"
        );
        assert_eq!(
            refusal(Host::MacosArm64),
            "a game for windows cannot be built on macos-arm64, only one for macos and web"
        );
    }
}
