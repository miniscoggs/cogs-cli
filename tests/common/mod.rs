//! What the tests that need real files share.

use std::fs;
use std::path::{Path, PathBuf};

/// An empty folder for one test, under `target`. No game is above it.
pub fn empty_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}
