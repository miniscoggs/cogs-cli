//! Emscripten, which compiles games for the web. The archive that `cli.json` names holds only its
//! SDK's installer, which then downloads the compiler itself.

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::captured::Captured;
use crate::contract::ToolName;
use crate::error::{Error, Result};
use crate::output::Output;
use crate::process;
use crate::tools::{Program, Tools};

/// In the SDK's folder, so that it goes when the SDK does.
const VARIABLES_FILE: &str = ".cogs-environment.json";

/// These change only where the installer downloads from and how.
const INSTALLER_VARIABLES: [&str; 2] = ["EMSDK_MIRROR_URL", "EMSDK_USE_CURL"];

/// Installs Emscripten into `folder`, which holds the unpacked SDK.
pub fn set_up(tools: &Tools, folder: &Path, output: Output) -> Result<()> {
    tools.fetch(ToolName::Python, output)?; // runs the installer
    let version = tools.contract.emscripten_version();
    output.note(&format!(
        "installing Emscripten {version}, a download of several hundred MB"
    ));
    for action in ["install", "activate"] {
        let mut installer = process::command(&tools.program(Program::Python)?);
        installer.arg(folder.join("emsdk.py"));
        installer.args([action, version]).current_dir(folder);
        use_only_ours(&mut installer, tools)?;
        let purpose = format!("{action} Emscripten {version}");
        process::run_quietly(&mut installer, &purpose, output)?;
    }
    ask_sdk(tools, folder, output)?;
    check_version(tools, folder, output)
}

/// What the SDK says a build needs, once the SDK is in the cache.
pub fn variables(tools: &Tools, output: Output) -> Result<Captured> {
    let entry = tools.entry(ToolName::Emsdk);
    let folder = entry.folder();
    // the paths in it are wrong when the cache has moved
    match Captured::kept(&folder.join(VARIABLES_FILE), &folder.to_string_lossy()) {
        Some(captured) => Ok(captured),
        None => ask_sdk(tools, folder, output),
    }
}

/// The user's variables that would lead a build to another Emscripten.
pub fn users_variables() -> Vec<OsString> {
    env::vars_os()
        .map(|(name, _)| name)
        .filter(|name| is_emscriptens(&name.to_string_lossy()))
        .collect()
}

fn is_emscriptens(name: &str) -> bool {
    let is_its_own = name == "EMSDK" || name.starts_with("EMSDK_") || name.starts_with("EM_");
    is_its_own && !INSTALLER_VARIABLES.contains(&name)
}

fn ask_sdk(tools: &Tools, folder: &Path, output: Output) -> Result<Captured> {
    let script = folder.join(if cfg!(windows) {
        "emsdk_env.bat"
    } else {
        "emsdk_env.sh"
    });
    let path = tools.path_with(&[])?;
    let mut captured = Captured::from_script(&script, output, &|shell| {
        shell.env("PATH", &path);
        remove_users_variables(shell);
    })?;
    // on macOS it also sets SSL_CERT_FILE, which would hide the user's own certificates
    captured.variables.retain(|name, _| is_emscriptens(name));
    if !captured.variables.contains_key("EMSDK") {
        return Err(Error::in_file(&script, "does not say where the SDK is"));
    }
    captured.keep(&folder.join(VARIABLES_FILE), &folder.to_string_lossy())
}

fn check_version(tools: &Tools, folder: &Path, output: Output) -> Result<()> {
    let compiler = folder.join("upstream/emscripten/emcc.py");
    let mut command = process::command(&tools.program(Program::Python)?);
    command.arg(&compiler).arg("--version");
    use_only_ours(&mut command, tools)?;
    let printed = process::run_for_answer(&mut command, "ask emcc for its version", output)?;
    let printed = String::from_utf8_lossy(&printed);
    let (found, wanted) = (
        printed.lines().next().unwrap_or_default(),
        tools.contract.emscripten_version(),
    );
    if !names_version(found, wanted) {
        let reason = format!("should be Emscripten {wanted}, but says it is '{found}'");
        return Err(Error::in_file(&compiler, reason));
    }
    Ok(())
}

/// `line` is eg "emcc (Emscripten gcc/clang-like replacement + ...) 5.0.6 (1a2b3c)".
fn names_version(line: &str, version: &str) -> bool {
    line.split_whitespace().any(|word| word == version)
}

/// Makes `command` find the cache's tools and no other Emscripten.
fn use_only_ours(command: &mut Command, tools: &Tools) -> Result<()> {
    command.env("PATH", tools.path_with(&[])?);
    remove_users_variables(command);
    Ok(())
}

fn remove_users_variables(command: &mut Command) {
    for name in users_variables() {
        command.env_remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_a_whole_word_of_what_emcc_prints() {
        let line = "emcc (Emscripten gcc/clang-like replacement + linker emulating GNU ld) 5.0.6 \
                    (1724b50443d92e23ef2a56abf0dc501206839cef)";
        assert!(names_version(line, "5.0.6"));
        assert!(!names_version(line, "5.0"));
        assert!(!names_version(&line.replace("5.0.6", "5.0.60"), "5.0.6"));
        assert!(!names_version("", "5.0.6"));
    }

    #[test]
    fn another_emscriptens_variables_are_known_by_name() {
        for name in ["EMSDK", "EMSDK_PYTHON", "EM_CONFIG", "EM_LLVM_ROOT"] {
            assert!(is_emscriptens(name), "{name}");
        }
        for name in ["EMSDK_MIRROR_URL", "EMAIL", "SSL_CERT_FILE"] {
            assert!(!is_emscriptens(name), "{name}");
        }
    }
}
