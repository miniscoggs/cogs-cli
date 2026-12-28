//! What a script that sets environment variables adds to them. The Emscripten SDK and Visual Studio
//! each come with such a script. Running one takes seconds, so what it added is kept in a file.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::output::Output;
use crate::process;

/// Printed between the variables from before the script and those from after it.
const DIVIDER: &str = "---- cogs: the script has run ----";

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Captured {
    /// What it put in front of `PATH`, in order.
    pub folders: Vec<PathBuf>,
    /// What it set or changed, without `PATH`.
    pub variables: BTreeMap<String, String>,
}

/// The file that `Captured` is kept in.
#[derive(Deserialize, Serialize)]
struct Kept {
    made_for: String,
    captured: Captured,
}

impl Captured {
    /// Runs `script` in a shell. `prepare` may change the variables that it starts with.
    pub fn from_script(
        script: &Path,
        output: Output,
        prepare: &dyn Fn(&mut Command),
    ) -> Result<Captured> {
        let mut shell = shell_for(script);
        prepare(&mut shell);
        let purpose = format!("read the variables that {} sets", script.display());
        let printed = process::run_for_answer(&mut shell, &purpose, output)?;
        let printed = if cfg!(windows) {
            decode_utf16(&printed)
        } else {
            String::from_utf8_lossy(&printed).into_owned()
        };
        Captured::parse(&printed)
            .ok_or_else(|| Error::Failed(format!("cannot {purpose}: it printed something else")))
    }

    /// Compares the two lists of variables in what the shell printed.
    fn parse(printed: &str) -> Option<Captured> {
        let (before, after) = printed.split_once(DIVIDER)?;
        let before = read_variables(before);
        let after = read_variables(after);
        let folders = |variables: &BTreeMap<String, String>| -> Vec<PathBuf> {
            env::split_paths(variables.get("PATH").map_or("", String::as_str)).collect()
        };
        let old_folders = folders(&before);
        Some(Captured {
            // not what comes after the old ones: Visual Studio adds its own CMake and Ninja there
            folders: folders(&after)
                .into_iter()
                .take_while(|folder| !old_folders.contains(folder))
                .collect(),
            variables: after
                .into_iter()
                .filter(|(name, value)| name != "PATH" && before.get(name) != Some(value))
                .collect(),
        })
    }

    /// Reads what `keep` wrote. `None` when there is nothing, or it was made for something else.
    pub fn kept(file: &Path, made_for: &str) -> Option<Captured> {
        let kept: Kept = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        (kept.made_for == made_for).then_some(kept.captured)
    }

    /// Writes this to `file`. `made_for` says what it holds for, eg one version in one folder.
    pub fn keep(self, file: &Path, made_for: &str) -> Result<Captured> {
        let kept = Kept {
            made_for: made_for.to_string(),
            captured: self,
        };
        let text = serde_json::to_string_pretty(&kept).expect("text can always be JSON");
        fs::write(file, text).map_err(|cause| Error::io(file, "cannot be written", &cause))?;
        Ok(kept.captured)
    }
}

/// Reads lines of `NAME=value`. Names are in capitals on Windows, which ignores their case.
fn read_variables(printed: &str) -> BTreeMap<String, String> {
    printed
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, value)| {
            let name = if cfg!(windows) {
                name.to_uppercase()
            } else {
                name.to_string()
            };
            (name, value.to_string())
        })
        .collect()
}

#[cfg(not(windows))]
fn shell_for(script: &Path) -> Command {
    let mut shell = process::command(Path::new("bash"));
    // what the script prints goes with the errors, out of the way of the variables
    let line = format!("env && echo '{DIVIDER}' && . \"$1\" >&2 && env");
    shell.args(["-c", &line, "bash"]).arg(script);
    shell
}

#[cfg(windows)]
fn shell_for(script: &Path) -> Command {
    use std::os::windows::process::CommandExt;

    let mut shell = process::command(Path::new("cmd"));
    let script = script.display();
    // cmd has its own rules for quotes, so the line is given as it is. /u prints UTF-16, or letters
    // that are not in the console's code page would be lost
    shell.raw_arg(format!(
        "/d /u /s /c \"set && echo {DIVIDER}&& call \"{script}\" >nul 2>&1 && set\""
    ));
    shell.env_remove("MSYSTEM"); // Git Bash's, which makes emsdk write a script cmd cannot run
    shell
}

fn decode_utf16(bytes: &[u8]) -> String {
    let units: Vec<_> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn only_what_the_script_added_is_read() {
        // the second line of a value can look like a variable
        let before = "HOME=/home/me\nPATH=/usr/bin:/bin\nNOTE=one\nTWO=2\nEMPTY=\n";
        let after = "HOME=/home/me\nPATH=/sdk:/sdk/bin:/usr/bin:/extra\nNOTE=one\nTWO=2\nEMPTY=\n\
                     EMSDK=/sdk\nFLAGS=-a=b\n";
        let captured = Captured::parse(&format!("{before}{DIVIDER}\n{after}")).unwrap();
        assert_eq!(
            captured.folders,
            [Path::new("/sdk"), Path::new("/sdk/bin")] // not /extra
        );
        let variables: Vec<_> = captured.variables.into_iter().collect();
        assert_eq!(
            variables,
            [("EMSDK", "/sdk"), ("FLAGS", "-a=b")].map(|(name, value)| (name.into(), value.into()))
        );
        assert_eq!(Captured::parse(before), None);
    }

    /// Cut from what Visual Studio 2022's script does, with its lines ended as `cmd` does.
    #[cfg(windows)]
    #[test]
    fn visual_studios_variables_are_read() {
        let before = "Path=C:\\Windows\\system32;C:\\Windows\r\nProgramFiles=C:\\Program Files\r\n";
        let after = "INCLUDE=C:\\VC\\include;C:\\Kits\\ucrt\r\n\
                     Path=C:\\VC\\bin\\Hostx64\\x64;C:\\Windows\\system32;C:\\Windows;C:\\VS\\Ninja\r\n\
                     ProgramFiles=C:\\Program Files\r\nWindowsSdkDir=C:\\Kits\\\r\n";
        let captured = Captured::parse(&format!("{before}{DIVIDER}\r\n{after}")).unwrap();
        assert_eq!(captured.folders, [Path::new("C:\\VC\\bin\\Hostx64\\x64")]);
        let names: Vec<_> = captured.variables.keys().collect();
        assert_eq!(names, ["INCLUDE", "WINDOWSSDKDIR"]);
        assert_eq!(
            captured.variables["INCLUDE"],
            "C:\\VC\\include;C:\\Kits\\ucrt"
        );
    }

    #[test]
    fn what_cmd_prints_keeps_every_letter() {
        let printed: Vec<_> = "EMSDK=C:/José\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode_utf16(&printed), "EMSDK=C:/José\r\n");
    }
}
