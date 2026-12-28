//! Unpacks a `.tar.gz` or a `.zip` into an empty folder. Nothing in an archive is trusted: an entry
//! that would land outside the folder, or a link that leads out of it, stops the unpacking.
//!
//! An error is only the reason. The caller knows what the archive is and where it came from.

use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use flate2::bufread::GzDecoder;
use tar::EntryType;
use zip::ZipArchive;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    TarGz,
    Zip,
}

impl Format {
    /// Tells the format from the end of an address or a file name.
    pub fn of(name: &str) -> Option<Format> {
        if name.ends_with(".tar.gz") {
            Some(Format::TarGz)
        } else if name.ends_with(".zip") {
            Some(Format::Zip)
        } else {
            None
        }
    }
}

/// Unpacks `archive` into `folder`, which must be empty, leaving out the first `strip` parts of
/// every path. After a failure the folder holds what was unpacked so far.
pub fn unpack(archive: &Path, format: Format, strip: usize, folder: &Path) -> Result<()> {
    let file = BufReader::new(File::open(archive).map_err(|cause| cannot("read", archive, cause))?);
    let mut unpacker = Unpacker {
        folder,
        strip,
        links: Vec::new(),
    };
    match format {
        Format::TarGz => unpacker.unpack_tar_gz(file)?,
        Format::Zip => unpacker.unpack_zip(file)?,
    }
    unpacker.make_links()
}

struct Unpacker<'a> {
    folder: &'a Path,
    strip: usize,
    /// Made last, so that no file can be written through one.
    links: Vec<Link>,
}

struct Link {
    place: PathBuf,
    leads_to: PathBuf,
}

struct FileFacts {
    executable: bool,
    modified: Option<SystemTime>,
}

impl Unpacker<'_> {
    fn unpack_tar_gz(&mut self, file: BufReader<File>) -> Result<()> {
        let mut archive = tar::Archive::new(GzDecoder::new(file));
        for entry in archive.entries().map_err(damaged)? {
            let mut entry = entry.map_err(damaged)?;
            let name = entry.path().map_err(damaged)?.into_owned();
            let kind = entry.header().entry_type();
            if kind == EntryType::XGlobalHeader {
                continue; // git's note of the commit
            }
            let Some(place) = self.place(&name)? else {
                continue;
            };
            match kind {
                EntryType::Directory => make_folder(&place)?,
                EntryType::Regular => {
                    let facts = FileFacts {
                        executable: is_executable(entry.header().mode().map_err(damaged)?),
                        modified: entry.header().mtime().ok().map(since_1970),
                    };
                    write_file(&place, &mut entry, &facts)?;
                }
                EntryType::Symlink => {
                    let target = entry.link_name().map_err(damaged)?;
                    let leads_to = target.ok_or("a link leads nowhere")?.into_owned();
                    self.links.push(Link { place, leads_to });
                }
                _ => {
                    return Err(format!(
                        "{} is neither a file, a folder nor a symbolic link",
                        name.display()
                    ));
                }
            }
        }
        // the checksum is after the last entry, and shows an archive that was cut short
        io::copy(&mut archive.into_inner(), &mut io::sink()).map_err(damaged)?;
        Ok(())
    }

    fn unpack_zip(&mut self, file: BufReader<File>) -> Result<()> {
        let mut archive = ZipArchive::new(file).map_err(damaged)?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(damaged)?;
            let name = PathBuf::from(entry.name().map_err(damaged)?.as_ref());
            let Some(place) = self.place(&name)? else {
                continue;
            };
            if entry.is_dir() {
                make_folder(&place)?;
            } else if entry.is_symlink() {
                let mut leads_to = String::new();
                entry.read_to_string(&mut leads_to).map_err(damaged)?;
                self.links.push(Link {
                    place,
                    leads_to: leads_to.into(),
                });
            } else {
                let facts = FileFacts {
                    executable: entry.unix_mode().is_some_and(is_executable),
                    modified: None, // a zip has no time zone to read its times in
                };
                write_file(&place, &mut entry, &facts)?;
            }
        }
        Ok(())
    }

    /// Where the entry called `name` goes, or `None` when leaving out its first parts leaves
    /// nothing.
    fn place(&self, name: &Path) -> Result<Option<PathBuf>> {
        let mut parts = Vec::new();
        for component in name.components() {
            match component {
                Component::Normal(part) => parts.push(part),
                Component::CurDir => {}
                _ => return Err(format!("{} would land outside its folder", name.display())),
            }
        }
        if parts.len() <= self.strip {
            return Ok(None);
        }
        let inside: PathBuf = parts[self.strip..].iter().collect();
        Ok(Some(self.folder.join(inside)))
    }

    fn make_links(&self) -> Result<()> {
        // all of them before the first link, so that no folder is made through one
        for link in &self.links {
            make_parent(&link.place)?;
        }
        for link in &self.links {
            make_link(&link.leads_to, &link.place)
                .map_err(|cause| cannot("make the link", &link.place, cause))?;
        }
        // only now, as a link may lead through another
        let folder =
            fs::canonicalize(self.folder).map_err(|cause| cannot("find", self.folder, cause))?;
        for link in &self.links {
            if !fs::canonicalize(&link.place).is_ok_and(|end| end.starts_with(&folder)) {
                return Err(format!(
                    "the link {} leads to {}, which is not in its folder",
                    link.place.display(),
                    link.leads_to.display()
                ));
            }
        }
        Ok(())
    }
}

fn write_file(place: &Path, contents: &mut dyn Read, facts: &FileFacts) -> Result<()> {
    make_parent(place)?;
    let mut file = File::create(place).map_err(|cause| cannot("write", place, cause))?;
    io::copy(contents, &mut file).map_err(|cause| cannot("unpack", place, cause))?;
    if facts.executable {
        make_executable(&file).map_err(|cause| cannot("make a program of", place, cause))?;
    }
    if let Some(modified) = facts.modified {
        // Python compares it with the time noted in the compiled modules it ships
        file.set_modified(modified)
            .map_err(|cause| cannot("set the time of", place, cause))?;
    }
    Ok(())
}

fn make_parent(place: &Path) -> Result<()> {
    place.parent().map_or(Ok(()), make_folder)
}

fn make_folder(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).map_err(|cause| cannot("make", folder, cause))
}

fn is_executable(mode: u32) -> bool {
    mode & 0o111 != 0
}

fn since_1970(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

#[cfg(unix)]
fn make_executable(file: &File) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o755))
}

#[cfg(windows)]
fn make_executable(_file: &File) -> io::Result<()> {
    Ok(()) // the name's ending says so there
}

#[cfg(unix)]
fn make_link(leads_to: &Path, place: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(leads_to, place)
}

#[cfg(windows)]
fn make_link(_leads_to: &Path, _place: &Path) -> io::Result<()> {
    Err(io::Error::other("links are not unpacked on Windows")) // they need special rights there
}

fn cannot(action: &str, path: &Path, cause: io::Error) -> String {
    format!("cannot {action} {}: {cause}", path.display())
}

fn damaged(cause: impl Display) -> String {
    format!("the archive is damaged: {cause}")
}
