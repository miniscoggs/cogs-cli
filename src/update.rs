//! `cogs self update`: replaces the running program with the newest release of it.

use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cache::{Cache, remove_file, remove_folder};
use crate::download::{Expected, download};
use crate::error::{Error, Result};
use crate::host::Host;
use crate::output::{Output, answer};
use crate::releases::{CogsArchive, newest_cogs};
use crate::unpack::{Format, unpack};
use crate::version::Version;

/// Installs the newest `cogs` over this one, or with `only_check` says whether there is one.
pub fn update(cache: &Cache, only_check: bool, output: Output) -> Result<()> {
    let program = if only_check {
        None
    } else {
        Some(installed_program(cache)?)
    };
    let own = Version::of_this_tool();
    let newest = newest_cogs(Host::current()?, output)?;
    let version = newest.version;
    if version <= own {
        answer(&format!(
            "nothing to update: this is cogs {own}, and the newest release is {version}"
        ));
        return Ok(());
    }
    let Some(program) = program else {
        answer(&format!(
            "cogs {version} is out, and this is {own}. `cogs self update` installs it"
        ));
        return Ok(());
    };

    let _lock = cache.lock("cogs", "cogs itself", output)?;
    let folder = cache.update();
    remove_folder(&folder)?; // what an interrupted cogs left
    let updated = fetch(&newest, &folder, output).and_then(|new| replace(&program, &new));
    let _ = remove_folder(&folder); // is removed next time if this fails
    updated?;
    answer(&format!("cogs is now {version}; it was {own}"));
    Ok(())
}

/// The running program, if it is the one the install scripts put in the cache.
fn installed_program(cache: &Cache) -> Result<PathBuf> {
    let program = env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|cause| Error::Failed(format!("cannot tell where this cogs is: {cause}")))?;
    let bin = cache.bin();
    let is_installed = fs::canonicalize(&bin).is_ok_and(|bin| program.parent() == Some(&bin));
    if is_installed {
        return Ok(program);
    }
    Err(Error::in_file(
        &program,
        format!(
            "{}. `cogs self update` changes only a cogs that its install script put in {}",
            probable_origin(&program),
            bin.display()
        ),
    ))
}

/// How a `program` that the install scripts did not install came to be there.
fn probable_origin(program: &Path) -> &'static str {
    let folders: Vec<_> = program.iter().rev().skip(1).collect();
    if folders.starts_with(&["bin".as_ref(), ".cargo".as_ref()]) {
        "was probably installed with `cargo install`, which can also update it"
    } else if folders.iter().any(|folder| *folder == "target") {
        "was probably built from source, so get the newest source and build it again"
    } else {
        "was probably put there by hand or by a package manager, so update it the same way"
    }
}

/// Unpacks the new program into `folder` and gives its place.
fn fetch(newest: &CogsArchive, folder: &Path, output: Output) -> Result<PathBuf> {
    let label = format!("cogs {}", newest.version);
    let archive = folder.join(&newest.file_name);
    let expected = Expected::Sha256(&newest.sha256);
    download(&label, &newest.url, expected, &archive, output)?;

    let unpacked = folder.join("unpacked");
    let new = unpacked.join(format!("cogs{EXE_SUFFIX}"));
    fs::create_dir_all(&unpacked)
        .map_err(|cause| Error::io(&unpacked, "cannot be made", &cause))?;
    Format::of(&newest.file_name)
        .ok_or_else(|| "is not an archive".to_string())
        .and_then(|format| unpack(&archive, format, 1, &unpacked))
        .and_then(|()| {
            let has_program = new.is_file();
            has_program.then_some(new).ok_or("holds no cogs".into())
        })
        .map_err(|reason| {
            let url = &newest.url;
            Error::Failed(format!("{label} cannot be unpacked. {url}: {reason}"))
        })
}

/// Puts the program `new` where the running `program` is.
fn replace(program: &Path, new: &Path) -> Result<()> {
    let cannot_replace = |cause| Error::io(program, "cannot be replaced", &cause);
    if !cfg!(windows) {
        return fs::rename(new, program).map_err(cannot_replace);
    }
    // Windows lets a running program be renamed, but not replaced or removed
    let old = program.with_extension("old.exe");
    remove_file(&old)?; // from the last update
    fs::rename(program, &old).map_err(cannot_replace)?;
    fs::rename(new, program).map_err(|cause| {
        let _ = fs::rename(&old, program); // back to how it was
        cannot_replace(cause)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_from_elsewhere_is_told_how_to_update() {
        for (program, expected) in [
            ("home/me/.cargo/bin/cogs", "`cargo install`"),
            ("cogs-cli/target/release/cogs", "built from source"),
            ("usr/local/bin/cogs", "by a package manager"),
        ] {
            let origin = probable_origin(Path::new(program));
            assert!(origin.contains(expected), "{program}: {origin}");
        }
    }
}
