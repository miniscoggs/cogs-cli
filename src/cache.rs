//! The per-user cache that every game on this computer shares, and where each thing is in it:
//!
//! ```text
//! bin/                     the installed cogs
//! engines/<version>/       an engine's source, with its node_modules
//! tools/<name>-<version>/  a tool that builds games
//! deps/                    what the engine's own build downloads
//! downloads/               archives in flight, and a new cogs before it replaces the old one
//! locks/                   one file for each entry, see `lock`
//! visual-studio.json       what Visual Studio's compiler needs in the environment
//! ```
//!
//! An entry, an engine or a tool, counts only once it is marked ready. It is unpacked into its
//! `unfinished` folder, renamed into place and then marked, all under its lock, so an entry
//! without the mark is what an interrupted `cogs` left behind.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{self, Path, PathBuf};

use crate::error::{Error, Result};
use crate::lock::Lock;
use crate::output::Output;
use crate::version::Version;

pub const HOME_VARIABLE: &str = "COGS_HOME";
const DEFAULT_FOLDER: &str = ".cogs"; // in the user's home folder
const READY_MARK: &str = ".cogs-ready";
const UNFINISHED: &str = ".unfinished"; // ends the name of a folder that is being unpacked
const ENGINES: &str = "engines";
const TOOLS: &str = "tools";

#[derive(Debug)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn new(root: PathBuf) -> Cache {
        Cache { root }
    }

    /// The cache `COGS_HOME` names, else the one in the user's home folder. Makes no folder.
    pub fn of_this_user() -> Result<Cache> {
        let root = choose_root(env::var_os(HOME_VARIABLE), env::home_dir())?;
        // a program started in another folder must find the same cache
        let absolute = path::absolute(&root)
            .map_err(|cause| Error::io(&root, "is not a usable folder", &cause))?;
        Ok(Cache::new(absolute))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn engines(&self) -> PathBuf {
        self.root.join(ENGINES)
    }

    pub fn tools(&self) -> PathBuf {
        self.root.join(TOOLS)
    }

    /// The engine versions that are ready, oldest first.
    pub fn ready_engines(&self) -> Result<Vec<Version>> {
        let mut versions: Vec<Version> = self
            .names_of(ENGINES)?
            .iter()
            .filter_map(|name| name.parse().ok())
            .filter(|version| self.engine(*version).is_ready())
            .collect();
        versions.sort();
        Ok(versions)
    }

    /// Every engine, and with it anything an interrupted `cogs` left of one.
    pub fn all_engines(&self) -> Result<Vec<Entry>> {
        let mut names = Vec::from_iter(self.names_of(ENGINES)?);
        names.sort_by_key(|name| name.parse::<Version>().ok());
        Ok(names
            .into_iter()
            .map(|name| {
                let label = format!("engine {name}");
                self.entry(ENGINES, name, label)
            })
            .collect())
    }

    /// Every tool, and with it anything an interrupted `cogs` left of one.
    pub fn all_tools(&self) -> Result<Vec<Entry>> {
        Ok(self
            .names_of(TOOLS)?
            .into_iter()
            .map(|name| {
                let label = match name.rsplit_once('-') {
                    Some((tool, version)) => format!("{tool} {version}"),
                    None => name.clone(),
                };
                self.entry(TOOLS, name, label)
            })
            .collect())
    }

    /// The folder names of the entries that there is a folder, an unfinished folder or a download
    /// of.
    fn names_of(&self, kind: &str) -> Result<BTreeSet<String>> {
        let folders = names_in(&self.root.join(kind))?;
        let downloads = names_in(&self.downloads())?;
        let of_folders = folders
            .iter()
            .filter(|(_, is_folder)| *is_folder)
            .map(|(name, _)| name.strip_suffix(UNFINISHED).unwrap_or(name));
        let of_downloads = downloads
            .iter()
            .filter_map(|(name, _)| name.strip_prefix(kind)?.strip_prefix('-'));
        Ok(of_folders.chain(of_downloads).map(String::from).collect())
    }

    /// Given to CMake as `COGS_CACHE_DIR`.
    pub fn deps(&self) -> PathBuf {
        self.root.join("deps")
    }

    pub fn downloads(&self) -> PathBuf {
        self.root.join("downloads")
    }

    /// Where a new version of `cogs` is made ready.
    pub fn update(&self) -> PathBuf {
        self.downloads().join("cogs-update")
    }

    /// Takes the lock called `name`, for what is not an entry. `purpose` is what it guards.
    pub fn lock(&self, name: &str, purpose: &str, output: Output) -> Result<Lock> {
        Lock::take(&self.lock_file(name), purpose, output)
    }

    fn lock_file(&self, name: &str) -> PathBuf {
        self.root.join("locks").join(format!("{name}.lock"))
    }

    pub fn visual_studio(&self) -> PathBuf {
        self.root.join("visual-studio.json")
    }

    pub fn engine(&self, version: Version) -> Entry {
        self.entry(ENGINES, version.to_string(), format!("engine {version}"))
    }

    pub fn tool(&self, name: &str, version: &str) -> Entry {
        self.entry(
            TOOLS,
            format!("{name}-{version}"),
            format!("{name} {version}"),
        )
    }

    fn entry(&self, kind: &str, folder_name: String, label: String) -> Entry {
        let kind_folder = self.root.join(kind);
        Entry {
            label,
            folder: kind_folder.join(&folder_name),
            unfinished: kind_folder.join(format!("{folder_name}{UNFINISHED}")),
            download: self.downloads().join(format!("{kind}-{folder_name}")),
            lock_file: self.lock_file(&format!("{kind}-{folder_name}")),
        }
    }
}

/// One engine or one tool in the cache. Hold its lock for everything but asking `is_ready`.
#[derive(Clone, Debug)]
pub struct Entry {
    label: String,
    folder: PathBuf,
    unfinished: PathBuf,
    download: PathBuf,
    lock_file: PathBuf,
}

impl Entry {
    /// What to call it to a person, eg "engine 0.0.1".
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder to unpack into, beside `folder` so that renaming it is one step.
    pub fn unfinished(&self) -> &Path {
        &self.unfinished
    }

    /// The file to download its archive to.
    pub fn download(&self) -> &Path {
        &self.download
    }

    /// Takes the entry's lock, waiting for another `cogs` that holds it.
    pub fn lock(&self, output: Output) -> Result<Lock> {
        Lock::take(&self.lock_file, &self.label, output)
    }

    pub fn is_ready(&self) -> bool {
        self.ready_mark().is_file()
    }

    pub fn mark_ready(&self) -> Result<()> {
        let mark = self.ready_mark();
        File::create(&mark).map_err(|cause| Error::io(&mark, "cannot be written", &cause))?;
        Ok(())
    }

    /// Renames the unfinished folder into place, not marked ready whatever was unpacked. Gives
    /// `false` when a ready one turned up there meanwhile; that one stays and the unfinished one
    /// goes.
    pub fn put_in_place(&self) -> Result<bool> {
        remove_file(&self.unfinished.join(READY_MARK))?; // an archive may hold one
        match fs::rename(&self.unfinished, &self.folder) {
            Ok(()) => Ok(true),
            Err(_) if self.is_ready() => {
                remove_folder(&self.unfinished)?;
                Ok(false)
            }
            Err(cause) => Err(Error::io(&self.folder, "cannot be put in place", &cause)),
        }
    }

    /// How many bytes there are of it, with anything unfinished.
    pub fn size(&self) -> u64 {
        let download = fs::metadata(&self.download).map_or(0, |data| data.len());
        folder_size(&self.folder) + folder_size(&self.unfinished) + download
    }

    /// Removes the entry and anything unfinished; fine when there is nothing.
    pub fn remove(&self) -> Result<()> {
        let mark = self.ready_mark();
        // first, so that a removal cut short does not leave an entry that counts
        remove_file(&mark)?;
        remove_folder(&self.folder)?;
        remove_folder(&self.unfinished)?;
        remove_file(&self.download)
    }

    fn ready_mark(&self) -> PathBuf {
        self.folder.join(READY_MARK)
    }
}

/// How many bytes the files in `folder` hold. What cannot be read, or goes meanwhile, counts as
/// nothing.
pub fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(data) if data.is_dir() => folder_size(&entry.path()), // never a link
            Ok(data) => data.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Removes a folder and all that is in it; fine when there is none.
pub fn remove_folder(folder: &Path) -> Result<()> {
    unless_missing(folder, fs::remove_dir_all(folder))
}

/// Removes a file; fine when there is none.
pub fn remove_file(file: &Path) -> Result<()> {
    unless_missing(file, fs::remove_file(file))
}

/// The names in `folder`, each with whether it is a folder too. None when there is no `folder`.
fn names_in(folder: &Path) -> Result<Vec<(String, bool)>> {
    let cannot_read = |cause| Error::io(folder, "cannot be read", &cause);
    let entries = match fs::read_dir(folder) {
        Err(cause) if cause.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(cannot_read)?,
    };
    entries
        .map(|entry| {
            let entry = entry.map_err(cannot_read)?;
            let is_folder = entry.file_type().map_err(cannot_read)?.is_dir();
            Ok((entry.file_name().to_string_lossy().into_owned(), is_folder))
        })
        .collect()
}

fn unless_missing(path: &Path, removal: io::Result<()>) -> Result<()> {
    match removal {
        Err(cause) if cause.kind() != ErrorKind::NotFound => {
            Err(Error::io(path, "cannot be removed", &cause))
        }
        _ => Ok(()),
    }
}

fn choose_root(cogs_home: Option<OsString>, user_home: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(folder) = cogs_home.filter(|folder| !folder.is_empty()) {
        return Ok(PathBuf::from(folder));
    }
    user_home
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.join(DEFAULT_FOLDER))
        .ok_or_else(|| {
            Error::Failed(format!(
                "cannot find your home folder, where cogs keeps the engine and its tools. Set \
                 {HOME_VARIABLE} to a folder for them"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_place_under_the_root() {
        let root = Path::new("cache");
        let cache = Cache::new(root.to_path_buf());
        assert_eq!(cache.bin(), root.join("bin"));
        assert_eq!(cache.deps(), root.join("deps"));
        assert_eq!(cache.downloads(), root.join("downloads"));

        let engine = cache.engine("0.0.1".parse().unwrap());
        assert_eq!(engine.label(), "engine 0.0.1");
        assert_eq!(engine.folder(), cache.engines().join("0.0.1"));
        assert_eq!(
            engine.unfinished(),
            cache.engines().join("0.0.1.unfinished")
        );
        assert_eq!(engine.download(), cache.downloads().join("engines-0.0.1"));
        assert_eq!(
            engine.lock_file,
            root.join("locks").join("engines-0.0.1.lock")
        );

        let tool = cache.tool("cmake", "4.5.2");
        assert_eq!(tool.folder(), cache.tools().join("cmake-4.5.2"));
    }

    #[test]
    fn cogs_home_comes_before_the_users_home() {
        let user_home = Some(PathBuf::from("me"));
        assert_eq!(
            choose_root(Some("elsewhere".into()), user_home.clone()).unwrap(),
            Path::new("elsewhere")
        );
        let default = Path::new("me").join(".cogs");
        assert_eq!(choose_root(None, user_home.clone()).unwrap(), default);
        assert_eq!(choose_root(Some("".into()), user_home).unwrap(), default);
        choose_root(None, None).unwrap_err();
    }
}
