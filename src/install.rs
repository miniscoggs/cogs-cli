//! Turns "this address with this SHA-256" into "this ready folder in the cache". Everything `cogs`
//! keeps in the cache comes through here.

use std::fs;
use std::path::Path;

use crate::cache::Entry;
use crate::download::{Expected, download};
use crate::error::{Error, Result};
use crate::output::Output;
use crate::unpack::{Format, unpack};

/// Where an entry comes from.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// Ends in `.tar.gz` or `.zip`. See `download` for the kinds of address.
    pub url: &'a str,
    pub expected: Expected<'a>,
    /// How many leading path parts to leave out when unpacking.
    pub strip: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    AlreadyThere,
    Fetched,
}

impl Installed {
    /// The line that tells a person how it went, eg "cmake 4.5.2: fetched".
    pub fn describe(self, entry: &Entry) -> String {
        let how = match self {
            Installed::AlreadyThere => "already there",
            Installed::Fetched => "fetched",
        };
        format!("{}: {how}", entry.label())
    }
}

/// Makes sure `entry` is ready, fetching it from `source` if it is not. An entry that is ready
/// never needs the network.
///
/// `finish` gets the unpacked folder in its final place and does what is left to do there, eg
/// installing packages. The entry counts as ready only after that; when anything fails, nothing of
/// it stays.
pub fn install(
    entry: &Entry,
    source: &Source,
    output: Output,
    finish: &dyn Fn(&Path) -> Result<()>,
) -> Result<Installed> {
    if entry.is_ready() {
        return Ok(Installed::AlreadyThere);
    }
    let _lock = entry.lock(output)?;
    if entry.is_ready() {
        return Ok(Installed::AlreadyThere); // by the program that had the lock
    }
    entry.remove()?; // what an interrupted cogs left
    let installed = fetch(entry, source, output, finish);
    let _ = fs::remove_file(entry.download()); // is overwritten next time if this fails
    if installed.is_err() {
        let _ = entry.remove(); // does not count, and the first error is the one to report
    }
    installed
}

fn fetch(
    entry: &Entry,
    source: &Source,
    output: Output,
    finish: &dyn Fn(&Path) -> Result<()>,
) -> Result<Installed> {
    let cannot_unpack = |reason: &str| {
        let label = entry.label();
        Error::Failed(format!(
            "{label} cannot be unpacked. {}: {reason}",
            source.url
        ))
    };
    let format = Format::of(source.url)
        .ok_or_else(|| cannot_unpack("the address must end in .tar.gz or .zip"))?;
    let (archive, unfinished) = (entry.download(), entry.unfinished());

    download(entry.label(), source.url, source.expected, archive, output)?;
    output.detail(&format!("unpacking {}", entry.label()));
    fs::create_dir_all(unfinished)
        .map_err(|cause| Error::io(unfinished, "cannot be made", &cause))?;
    unpack(archive, format, source.strip, unfinished).map_err(|reason| cannot_unpack(&reason))?;

    if !entry.put_in_place()? {
        return Ok(Installed::AlreadyThere);
    }
    finish(entry.folder())?;
    entry.mark_ready()?;
    Ok(Installed::Fetched)
}
