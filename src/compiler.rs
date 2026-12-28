//! The system's own compiler, for games that run on this computer without a browser: Visual Studio's
//! on Windows, Xcode's on macOS. It is the one thing `cogs` finds but cannot fetch.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cache::Cache;
use crate::captured::Captured;
use crate::error::{Error, Result};
use crate::host::Host;
use crate::output::Output;
use crate::process;

const GET_VISUAL_STUDIO: &str = "Install Visual Studio 2022 Build Tools with the \"Desktop \
                                 development with C++\" workload, from \
                                 https://visualstudio.microsoft.com/downloads";
const GET_XCODE_TOOLS: &str = "Install the Xcode command line tools with `xcode-select --install`";

/// The architecture a Visual Studio prompt compiles for, set only in one.
const PROMPT_VARIABLE: &str = "VSCMD_ARG_TGT_ARCH";

/// An installed Visual Studio, or only its Build Tools.
#[derive(Debug, PartialEq, Eq)]
struct VisualStudio {
    folder: PathBuf,
    version: String,
}

/// Looks for the compiler and says what it found. When there is none, the error says how to get it.
pub fn find(host: Host, output: Output) -> Result<String> {
    match host {
        Host::WindowsX64 => {
            let VisualStudio { folder, version } = find_visual_studio(output)?;
            Ok(format!("Visual Studio {version} in {}", folder.display()))
        }
        Host::MacosArm64 | Host::MacosX64 => find_clang(output),
        Host::LinuxX64 => Ok(format!(
            "none needed, games are built only for web on {host}"
        )),
    }
}

/// What the compiler needs in the environment.
pub fn variables(cache: &Cache, host: Host, output: Output) -> Result<Captured> {
    match host {
        Host::WindowsX64 => visual_studio_variables(cache, output),
        _ => find(host, output).map(|_| Captured::default()),
    }
}

fn find_clang(output: Output) -> Result<String> {
    let mut command = process::command(Path::new("xcrun"));
    command.args(["--find", "clang"]);
    process::run_for_answer(&mut command, "find a compiler", output)
        .map(|printed| String::from_utf8_lossy(&printed).trim().to_string())
        .map_err(|error| Error::Failed(format!("{error}\n{GET_XCODE_TOOLS}")))
}

fn find_visual_studio(output: Output) -> Result<VisualStudio> {
    let program_files = env::var_os("ProgramFiles(x86)")
        .map_or_else(|| PathBuf::from("C:\\Program Files (x86)"), PathBuf::from);
    let vswhere = program_files.join("Microsoft Visual Studio/Installer/vswhere.exe");
    let none = || {
        Error::Failed(format!(
            "there is no C++ compiler here. {GET_VISUAL_STUDIO}"
        ))
    };
    if !vswhere.is_file() {
        return Err(none()); // every Visual Studio since 2017 brings it
    }
    let mut command = process::command(&vswhere);
    command.args(["-latest", "-products", "*"]); // Build Tools are not listed without -products
    command.args([
        "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
    ]);
    command.args(["-format", "json", "-utf8"]);
    let printed = process::run_for_answer(&mut command, "look for Visual Studio", output)?;
    read_vswhere(&printed).ok_or_else(none)
}

/// Gives the first Visual Studio in what `vswhere` printed, a JSON list.
fn read_vswhere(printed: &[u8]) -> Option<VisualStudio> {
    let list: Value = serde_json::from_slice(printed).ok()?;
    let first = list.get(0)?;
    Some(VisualStudio {
        folder: PathBuf::from(first["installationPath"].as_str()?),
        version: first["installationVersion"].as_str()?.to_string(),
    })
}

fn visual_studio_variables(cache: &Cache, output: Output) -> Result<Captured> {
    let prompt = env::var(PROMPT_VARIABLE).ok();
    if prompt.as_deref() == Some("x64") {
        return Ok(Captured::default()); // the user chose this one, and its script has run
    }
    let VisualStudio { folder, version } = find_visual_studio(output)?;
    let made_for = format!("{version} in {}", folder.display());
    let file = cache.visual_studio();
    if let Some(captured) = Captured::kept(&file, &made_for) {
        return Ok(captured);
    }

    let script = folder.join("VC\\Auxiliary\\Build\\vcvars64.bat");
    let captured = Captured::from_script(&script, output, &|shell| {
        for name in ["INCLUDE", "LIB", "LIBPATH"] {
            shell.env_remove(name); // the script would add the user's to its own
        }
    })?;
    check_complete(&captured)?;
    if prompt.is_some() {
        return Ok(captured); // lacks what this prompt had set already
    }
    fs::create_dir_all(cache.root())
        .map_err(|cause| Error::io(cache.root(), "cannot be made", &cause))?;
    captured.keep(&file, &made_for)
}

/// The script succeeds without a Windows SDK too, but nothing can be built then.
fn check_complete(captured: &Captured) -> Result<()> {
    for (name, what) in [
        ("INCLUDE", "C++ compiler"),
        ("WINDOWSSDKDIR", "Windows SDK"),
    ] {
        if !captured.variables.contains_key(name) {
            return Err(Error::Failed(format!(
                "Visual Studio has no {what}. {GET_VISUAL_STUDIO}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut from what `vswhere -format json` prints.
    const VSWHERE: &str = r#"[
  {
    "instanceId": "2f3a1b4c",
    "installDate": "2026-11-14T10:15:04Z",
    "installationName": "VisualStudio/17.14.45+37906.3",
    "installationPath": "C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools",
    "installationVersion": "17.14.37906.3",
    "productId": "Microsoft.VisualStudio.Product.BuildTools",
    "isComplete": true,
    "displayName": "Visual Studio Build Tools 2022"
  }
]"#;

    #[test]
    fn visual_studio_is_read_from_what_vswhere_prints() {
        assert_eq!(
            read_vswhere(VSWHERE.as_bytes()),
            Some(VisualStudio {
                folder: PathBuf::from(
                    "C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools"
                ),
                version: "17.14.37906.3".to_string(),
            })
        );
        assert_eq!(read_vswhere(b"[]\r\n"), None); // none with the C++ tools
        assert_eq!(read_vswhere(b""), None);
    }

    #[test]
    fn a_visual_studio_without_a_windows_sdk_is_refused() {
        let mut captured = Captured::default();
        captured
            .variables
            .insert("INCLUDE".to_string(), "C:\\VC\\include".to_string());
        let error = check_complete(&captured).unwrap_err().to_string();
        assert!(
            error.starts_with("Visual Studio has no Windows SDK. Install "),
            "{error}"
        );

        captured
            .variables
            .insert("WINDOWSSDKDIR".to_string(), "C:\\Kits\\".to_string());
        check_complete(&captured).unwrap();
    }

    #[test]
    fn no_compiler_is_needed_where_only_web_is_built() {
        let found = find(Host::LinuxX64, Output::Quiet).unwrap();
        assert!(found.starts_with("none needed"), "{found}");
    }
}
