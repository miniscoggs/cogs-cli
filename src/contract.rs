//! The engine's contract, `cli.json`: all that `cogs` knows about one engine version. The engine's
//! docs/TOOLCHAINS.md explains the keys. Keys this tool does not know are ignored, since a later
//! engine may add some.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::host::Host;
use crate::target::{Profile, Target};
use crate::version::Version;

pub const CONTRACT_FILE: &str = "cli.json";
const KNOWN_SCHEMA: u64 = 1;

#[derive(Debug, Deserialize)]
pub struct Contract {
    #[serde(skip)]
    file: PathBuf,
    /// The engine's own statement of its version.
    pub engine: String,
    presets: BTreeMap<String, String>,
    profiles: Vec<String>,
    pub commands: Commands,
    tools: Tools,
}

/// The engine's own scripts, each a list of arguments for Python. The first is a path from the
/// engine's folder.
#[derive(Debug, Deserialize)]
pub struct Commands {
    /// Makes a game: takes `--name N [--title T] --out DIR` after these.
    pub new: Vec<String>,
    /// Runs a game with hot reload: takes `<name> --build-dir DIR [-- game arguments]` after these.
    pub watch: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Tools {
    cmake: Tool,
    ninja: Tool,
    node: Tool,
    python: Tool,
    emsdk: Emsdk,
}

#[derive(Debug, Deserialize)]
pub struct Tool {
    pub version: String,
    hosts: BTreeMap<String, Archive>,
}

#[derive(Debug, Deserialize)]
struct Emsdk {
    emscripten: String,
    #[serde(flatten)]
    tool: Tool,
}

/// Where a tool comes from on one host.
#[derive(Debug, Deserialize)]
pub struct Archive {
    /// A `.tar.gz` or a `.zip`.
    pub url: String,
    pub sha256: String,
    /// How many leading path parts to leave out when unpacking.
    pub strip: usize,
    /// The folder that then holds the programs, `.` for the top one.
    pub bin: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolName {
    Cmake,
    Ninja,
    Node,
    Python,
    Emsdk,
}

impl ToolName {
    pub const ALL: [ToolName; 5] = [
        ToolName::Cmake,
        ToolName::Ninja,
        ToolName::Node,
        ToolName::Python,
        ToolName::Emsdk,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ToolName::Cmake => "cmake",
            ToolName::Ninja => "ninja",
            ToolName::Node => "node",
            ToolName::Python => "python",
            ToolName::Emsdk => "emsdk",
        }
    }
}

impl fmt::Display for ToolName {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl Contract {
    /// Reads the contract of the engine in `engine_folder`.
    pub fn load(engine_folder: &Path) -> Result<Contract> {
        let file = engine_folder.join(CONTRACT_FILE);
        let text = fs::read_to_string(&file)
            .map_err(|cause| Error::io(&file, "cannot be read", &cause))?;
        Contract::parse(&file, &text, Version::of_this_tool())
    }

    /// Reads `text`, the contents of `file`, for a `cogs` of version `own_version`.
    pub fn parse(file: &Path, text: &str, own_version: Version) -> Result<Contract> {
        let document: Value = serde_json::from_str(text)
            .map_err(|cause| Error::in_file(file, format!("is not JSON: {cause}")))?;
        // before the rest, which a later schema may have changed
        check_schema(file, &document)?;
        check_minimum(file, &document, own_version)?;
        let mut contract: Contract = serde_json::from_value(document)
            .map_err(|cause| Error::in_file(file, cause.to_string()))?;
        contract.file = file.to_path_buf();
        Ok(contract)
    }

    /// The name of the CMake preset that builds a game for `target` with `profile`.
    pub fn preset(&self, target: Target, profile: Profile) -> Result<String> {
        let prefix = self
            .presets
            .get(target.name())
            .ok_or_else(|| self.lacks(format!("presets.{target}"), target.name()))?;
        if !self.profiles.iter().any(|known| known == profile.name()) {
            return Err(self.lacks("profiles".to_string(), profile.name()));
        }
        Ok(format!("{prefix}-{profile}"))
    }

    pub fn tool(&self, name: ToolName) -> &Tool {
        match name {
            ToolName::Cmake => &self.tools.cmake,
            ToolName::Ninja => &self.tools.ninja,
            ToolName::Node => &self.tools.node,
            ToolName::Python => &self.tools.python,
            ToolName::Emsdk => &self.tools.emsdk.tool,
        }
    }

    /// Where `name` comes from on `host`.
    pub fn archive(&self, name: ToolName, host: Host) -> Result<&Archive> {
        self.tool(name)
            .hosts
            .get(host.name())
            .ok_or_else(|| self.lacks(format!("tools.{name}.hosts.{host}"), host.name()))
    }

    /// The version to give `emsdk install` and `emsdk activate`.
    pub fn emscripten_version(&self) -> &str {
        &self.tools.emsdk.emscripten
    }

    fn lacks(&self, key: String, what: &str) -> Error {
        let reason = format!("engine {} has nothing for {what}", self.engine);
        Error::at_key(&self.file, key, reason)
    }
}

fn check_schema(file: &Path, document: &Value) -> Result<()> {
    match document["schema"].as_u64() {
        Some(KNOWN_SCHEMA) => Ok(()),
        Some(schema) => Err(Error::at_key(
            file,
            "schema",
            format!(
                "this cogs reads {KNOWN_SCHEMA}, not {schema}. Get a newer cogs with \
                 `cogs self update`"
            ),
        )),
        None => Err(Error::at_key(file, "schema", "must be a whole number")),
    }
}

fn check_minimum(file: &Path, document: &Value, own_version: Version) -> Result<()> {
    let key = "cli.minimum";
    let minimum: Version = document["cli"]["minimum"]
        .as_str()
        .ok_or_else(|| Error::at_key(file, key, "must be a version in quotes"))?
        .parse()
        .map_err(|reason: String| Error::at_key(file, key, reason))?;
    if minimum > own_version {
        return Err(Error::at_key(
            file,
            key,
            format!(
                "this engine needs cogs {minimum} or newer, and this is {own_version}. Get a \
                 newer cogs with `cogs self update`"
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ENGINE_CONTRACT: &str = include_str!("../tests/fixtures/cli.json");

    fn parse(document: &Value) -> Result<Contract> {
        let own_version = "0.1.0".parse().unwrap();
        Contract::parse(Path::new(CONTRACT_FILE), &document.to_string(), own_version)
    }

    fn engine_document() -> Value {
        serde_json::from_str(ENGINE_CONTRACT).unwrap()
    }

    #[test]
    fn the_engines_contract_has_every_preset_and_tool() {
        let contract = parse(&engine_document()).unwrap();
        assert_eq!(contract.engine, "0.0.1");
        assert_eq!(
            contract.preset(Target::Windows, Profile::Debug).unwrap(),
            "windows-msvc-debug"
        );
        assert_eq!(
            contract.preset(Target::Web, Profile::Release).unwrap(),
            "web-release"
        );
        for name in ToolName::ALL {
            for host in Host::ALL {
                assert_eq!(contract.archive(name, host).unwrap().sha256.len(), 64);
            }
        }
        let cmake = contract.archive(ToolName::Cmake, Host::MacosArm64).unwrap();
        assert_eq!(cmake.strip, 1);
        assert_eq!(cmake.bin, "CMake.app/Contents/bin");
        assert_eq!(contract.tool(ToolName::Ninja).version, "1.13.0");
        assert_eq!(contract.emscripten_version(), "5.0.6");
        assert_eq!(contract.commands.new, ["tools/make_game_repo.py", "--new"]);
        assert_eq!(contract.commands.watch, ["tools/dev.py"]);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let mut document = engine_document();
        document["later"] = json!(true);
        document["commands"]["later"] = json!(["tools/later.py"]);
        document["tools"]["later"] = json!({});
        document["tools"]["emsdk"]["later"] = json!(1);
        document["tools"]["node"]["hosts"]["linux-x64"]["later"] = json!(1);
        parse(&document).unwrap();
    }

    #[test]
    fn another_schema_is_refused_before_anything_else_is_read() {
        assert_eq!(
            parse(&json!({ "schema": 2 })).unwrap_err().to_string(),
            "cli.json: schema: this cogs reads 1, not 2. Get a newer cogs with `cogs self update`"
        );
    }

    #[test]
    fn an_engine_that_needs_a_newer_cogs_is_refused() {
        let document = json!({ "schema": 1, "cli": { "minimum": "0.2.0" } });
        assert_eq!(
            parse(&document).unwrap_err().to_string(),
            "cli.json: cli.minimum: this engine needs cogs 0.2.0 or newer, and this is 0.1.0. \
             Get a newer cogs with `cogs self update`"
        );
    }

    #[test]
    fn what_the_engine_lacks_is_an_error_that_names_the_key() {
        let mut document = engine_document();
        document["presets"] = json!({ "web": "web" });
        document["profiles"] = json!(["debug"]);
        document["tools"]["node"]["hosts"] = json!({});
        let contract = parse(&document).unwrap();
        let messages = [
            contract
                .preset(Target::Macos, Profile::Debug)
                .unwrap_err()
                .to_string(),
            contract
                .preset(Target::Web, Profile::Release)
                .unwrap_err()
                .to_string(),
            contract
                .archive(ToolName::Node, Host::LinuxX64)
                .unwrap_err()
                .to_string(),
        ];
        assert_eq!(
            messages,
            [
                "cli.json: presets.macos: engine 0.0.1 has nothing for macos",
                "cli.json: profiles: engine 0.0.1 has nothing for release",
                "cli.json: tools.node.hosts.linux-x64: engine 0.0.1 has nothing for linux-x64",
            ]
        );
    }

    #[test]
    fn a_missing_key_is_an_error_and_not_a_panic() {
        for text in ["", "[]", "{}", r#"{"schema": 1}"#] {
            Contract::parse(Path::new(CONTRACT_FILE), text, Version::of_this_tool()).unwrap_err();
        }
        let mut document = engine_document();
        document.as_object_mut().unwrap().remove("commands");
        assert_eq!(
            parse(&document).unwrap_err().to_string(),
            "cli.json: missing field `commands`"
        );
    }
}
