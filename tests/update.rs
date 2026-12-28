//! `cogs self update` and the install scripts, with a release that a server in the test serves.

mod common;
#[path = "common/server.rs"]
#[allow(dead_code)] // each test file needs some of it
mod server;

use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cogs_cli::host::Host;
use common::empty_folder;
use server::{Item, Server, sha256, tar_gz, zip};

const NEW: &str = "99.0.0";
const NEW_PROGRAM: &str = "stands in for the new cogs";

/// A server with the releases of `cogs`, and an empty cache.
struct Setup {
    folder: PathBuf,
    server: Server,
}

impl Setup {
    fn new(test: &str) -> Setup {
        let folder = empty_folder(test);
        let releases = folder.join("releases");
        fs::create_dir_all(releases.join("latest/download")).unwrap();
        let server = Server::serving(releases);
        Setup { folder, server }
    }

    /// Releases `version` for this host as the newest one, with `hash` or the right one in its
    /// SHA256SUMS.
    fn publish(&self, version: &str, hash: Option<&str>) {
        let top = format!("cogs-{version}-{}", Host::current().unwrap().release_name());
        let program = format!("{top}/cogs{EXE_SUFFIX}");
        let licence = format!("{top}/LICENSE");
        let items = [
            Item::File(&licence, "MIT"),
            Item::Program(&program, NEW_PROGRAM),
        ];
        let (name, archive) = if cfg!(windows) {
            (format!("{top}.zip"), zip(&items))
        } else {
            (format!("{top}.tar.gz"), tar_gz(&items))
        };
        let hash = hash.map_or_else(|| sha256(&archive), String::from);
        let sums = format!(
            "{}  cogs-{version}-other.zip\n{hash}  {name}\n",
            "0".repeat(64)
        );
        let releases = self.folder.join("releases");
        let folder = releases.join(format!("download/v{version}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), archive).unwrap();
        fs::write(folder.join("SHA256SUMS"), &sums).unwrap();
        fs::write(releases.join("latest/download/SHA256SUMS"), sums).unwrap();
    }

    fn bin(&self) -> PathBuf {
        self.folder.join("cogs home/bin")
    }

    fn installed(&self) -> PathBuf {
        self.bin().join(format!("cogs{EXE_SUFFIX}"))
    }

    /// Puts the built program where the install scripts put it.
    fn install_this_one(&self) {
        fs::create_dir_all(self.bin()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_cogs"), self.installed()).unwrap();
    }

    fn run(&self, program: &Path, arguments: &[&str], variables: &[(&str, &str)]) -> Output {
        Command::new(program)
            .args(arguments)
            .env("COGS_HOME", self.folder.join("cogs home"))
            .env("COGS_CLI_RELEASES_URL", self.server.url(""))
            .env("COGS_NO_PATH_CHANGE", "1")
            .env("no_proxy", "127.0.0.1")
            .env_remove("COGS_CLI_VERSION")
            .envs(variables.iter().copied())
            .output()
            .unwrap()
    }

    fn update(&self, more: &[&str]) -> Output {
        self.run(
            &self.installed(),
            &[&["self", "update"], more].concat(),
            &[],
        )
    }

    /// Runs the install script for this host.
    fn install(&self, variables: &[(&str, &str)]) -> Output {
        let script = |name| Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        if cfg!(windows) {
            let options = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"];
            let script = script("install.ps1");
            let arguments = [&options[..], &[script.to_str().unwrap()]].concat();
            self.run(Path::new("powershell"), &arguments, variables)
        } else {
            let script = script("install.sh");
            self.run(Path::new("sh"), &[script.to_str().unwrap()], variables)
        }
    }

    fn assert_new_is_installed(&self) {
        let program = fs::read_to_string(self.installed()).unwrap();
        assert_eq!(program, NEW_PROGRAM);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(self.installed()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    fn assert_this_one_is_untouched(&self) {
        let same =
            fs::read(self.installed()).unwrap() == fs::read(env!("CARGO_BIN_EXE_cogs")).unwrap();
        assert!(same);
        assert_eq!(fs::read_dir(self.bin()).unwrap().count(), 1);
    }
}

/// What was printed to standard output, then what was to standard error.
fn printed(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes))
        .concat()
}

/// Asserts that a wrong hash is what stopped it. PowerShell breaks the lines of an error.
fn assert_hash_is_refused(output: &Output) {
    let said = printed(output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    let words = said.split_whitespace().collect::<Vec<_>>().concat();
    assert!(words.contains(&"5".repeat(64)), "{said}");
    assert!(words.contains("SHA-256"), "{said}");
}

#[test]
fn the_newest_version_replaces_the_running_one() {
    let setup = Setup::new("update");
    setup.install_this_one();
    setup.publish(NEW, None);

    let output = setup.update(&["--check"]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.starts_with("cogs 99.0.0 is out"), "{said}");
    setup.assert_this_one_is_untouched();

    let output = setup.update(&[]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("cogs is now 99.0.0"), "{said}");
    setup.assert_new_is_installed();
    let downloads = setup.folder.join("cogs home/downloads");
    assert_eq!(fs::read_dir(downloads).unwrap().count(), 0);
}

#[test]
fn the_newest_version_updates_to_nothing() {
    let setup = Setup::new("update_newest");
    setup.install_this_one();
    setup.publish(env!("CARGO_PKG_VERSION"), None);
    let output = setup.update(&[]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.starts_with("nothing to update"), "{said}");
    setup.assert_this_one_is_untouched();
}

#[test]
fn an_update_with_a_wrong_hash_changes_nothing() {
    let setup = Setup::new("update_wrong_hash");
    setup.install_this_one();
    setup.publish(NEW, Some(&"5".repeat(64)));
    assert_hash_is_refused(&setup.update(&[]));
    setup.assert_this_one_is_untouched();
}

#[test]
fn no_release_is_said_to_be_missing() {
    let setup = Setup::new("update_no_release");
    setup.install_this_one();
    let output = setup.update(&["--check"]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("SHA256SUMS: there is nothing at"), "{said}");
}

#[test]
fn a_cogs_that_was_not_installed_only_checks() {
    let setup = Setup::new("update_not_installed");
    setup.publish(NEW, None);
    let built = Path::new(env!("CARGO_BIN_EXE_cogs"));
    let output = setup.run(built, &["self", "update"], &[]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("was probably "), "{said}");
    assert_eq!(setup.server.requests(), 0);

    let output = setup.run(built, &["self", "update", "--check"], &[]);
    assert!(printed(&output).starts_with("cogs 99.0.0 is out"));
}

#[test]
fn the_install_script_installs_the_newest_version_over_another() {
    let setup = Setup::new("install_script");
    setup.publish(NEW, None);
    for _ in 0..2 {
        let output = setup.install(&[]);
        let said = printed(&output);
        assert_eq!(output.status.code(), Some(0), "{said}");
        assert!(said.contains("installed cogs 99.0.0 in "), "{said}");
        assert!(said.contains("PATH"), "{said}");
        setup.assert_new_is_installed();
        assert_eq!(fs::read_dir(setup.bin()).unwrap().count(), 1);
    }
}

#[test]
fn the_install_script_installs_the_version_asked_for() {
    let setup = Setup::new("install_script_version");
    setup.publish("98.0.0", None);
    setup.publish(NEW, None);
    let output = setup.install(&[("COGS_CLI_VERSION", "98.0.0")]);
    let said = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("installed cogs 98.0.0 in "), "{said}");
    setup.assert_new_is_installed();
}

#[test]
fn the_install_script_refuses_a_wrong_hash() {
    let setup = Setup::new("install_script_wrong_hash");
    setup.publish(NEW, Some(&"5".repeat(64)));
    assert_hash_is_refused(&setup.install(&[]));
    assert!(!setup.bin().exists());
}
