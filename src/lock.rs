//! Locks that make two `cogs` programs take turns. Each is a file the system locks for one program
//! at a time and frees when that program ends, however it ends.

use std::fs::{self, File, TryLockError};
use std::path::Path;

use crate::error::{Error, Result};
use crate::output::Output;

/// Held until it is dropped.
#[derive(Debug)]
pub struct Lock {
    _file: File, // closing it frees the lock
}

impl Lock {
    /// Takes the lock at `path`, waiting for as long as another program holds it. `purpose` is what
    /// it guards, eg "engine 0.0.1".
    pub fn take(path: &Path, purpose: &str, output: Output) -> Result<Lock> {
        let file = open(path)?;
        if !try_lock(path, &file)? {
            output.note(&format!("waiting for another cogs that is using {purpose}"));
            file.lock()
                .map_err(|cause| Error::io(path, "cannot be locked", &cause))?;
        }
        Ok(Lock { _file: file })
    }

    /// Takes the lock at `path`, or gives `None` when another program holds it.
    pub fn try_take(path: &Path) -> Result<Option<Lock>> {
        let file = open(path)?;
        Ok(try_lock(path, &file)?.then_some(Lock { _file: file }))
    }
}

/// The file stays when the lock is freed: another program may already be waiting on it.
fn open(path: &Path) -> Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|cause| Error::io(folder, "cannot be made", &cause))?;
    }
    File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|cause| Error::io(path, "cannot be opened", &cause))
}

fn try_lock(path: &Path, file: &File) -> Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(cause)) => Err(Error::io(path, "cannot be locked", &cause)),
    }
}
