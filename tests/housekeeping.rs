//! `cogs cache list` and `cogs cache clean`, on a cache made by hand.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use cogs_cli::cache::{Cache, Entry};
use common::empty_folder;

const MEGABYTE: usize = 1_000_000;

fn write(file: &Path, megabytes: usize) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, vec![0; megabytes * MEGABYTE]).unwrap();
}

fn engine(cache: &Cache, version: &str) -> Entry {
    cache.engine(version.parse().unwrap())
}

/// Two engines, two tools, the libraries, what interrupted fetches left, and `cogs` itself.
fn full_cache(test: &str) -> Cache {
    let cache = Cache::new(empty_folder(test));
    for (entry, megabytes) in [
        (engine(&cache, "0.9.0"), 3),
        (engine(&cache, "0.10.0"), 4),
        (cache.tool("cmake", "4.5.2"), 5),
        (cache.tool("emsdk", "5.0.6"), 6),
    ] {
        write(&entry.folder().join("inside/file"), megabytes);
        entry.mark_ready().unwrap();
    }
    write(&cache.deps().join("cpm/sdl/file"), 7);
    write(&cache.tool("node", "24.0.0").unfinished().join("file"), 1);
    write(engine(&cache, "0.11.0").download(), 1);
    write(&cache.update().join("file"), 1);
    write(&cache.visual_studio(), 0);
    write(&cache.bin().join("cogs"), 9);
    cache
}

/// Runs `cogs cache` and gives its exit code, its answer and what it said besides.
fn cogs_cache(cache: &Cache, arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_cogs"))
        .arg("cache")
        .args(arguments)
        .env("COGS_HOME", cache.root())
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

/// Runs `cogs cache clean`, which must work, and gives what it said.
fn clean(cache: &Cache, arguments: &[&str]) -> String {
    let (code, _, said) = cogs_cache(cache, &[&["clean"], arguments].concat());
    assert_eq!(code, Some(0), "{said}");
    said
}

#[test]
fn the_list_has_each_entry_with_its_size_and_the_total() {
    let cache = full_cache("cache_list");
    let (code, list, _) = cogs_cache(&cache, &["list"]);
    assert_eq!(code, Some(0));
    let lines: Vec<_> = list.lines().collect();
    assert_eq!(lines[0], format!("in {}:", cache.root().display()));
    assert_eq!(
        lines[1..],
        [
            "engine 0.9.0               3.0 MB",
            "engine 0.10.0              4.0 MB",
            "cmake 4.5.2                5.0 MB",
            "emsdk 5.0.6                6.0 MB",
            "the engine's libraries     7.0 MB",
            "unfinished downloads       3.0 MB",
            "total                     28.0 MB",
        ]
    );
}

#[test]
fn an_empty_cache_can_be_listed_and_cleaned() {
    let cache = Cache::new(empty_folder("cache_empty").join("not-made-yet"));
    let (code, list, _) = cogs_cache(&cache, &["list"]);
    assert_eq!(code, Some(0));
    assert!(list.trim_end().ends_with(" 0.0 MB"), "{list}");
    assert!(!cache.root().exists());
    for option in ["--all", "--deps", "--tools", "--engine=0.0.1"] {
        assert_eq!(clean(&cache, &[option]), "there was nothing to remove\n");
    }
}

#[test]
fn only_the_named_engine_is_removed() {
    let cache = full_cache("clean_engine");
    let said = clean(&cache, &["--engine", "0.9.0"]);
    assert_eq!(said, "removed engine 0.9.0, 3.0 MB\nfreed 3.0 MB\n");
    assert!(!engine(&cache, "0.9.0").folder().exists());
    assert!(engine(&cache, "0.10.0").is_ready());
    assert!(cache.tool("cmake", "4.5.2").is_ready());
    assert!(cache.deps().exists());
}

#[test]
fn the_tools_are_removed_with_what_is_unfinished_of_them() {
    let cache = full_cache("clean_tools");
    let said = clean(&cache, &["--tools"]);
    assert!(said.ends_with("\nfreed 12.0 MB\n"), "{said}");
    assert_eq!(fs::read_dir(cache.tools()).unwrap().count(), 0);
    assert!(engine(&cache, "0.9.0").is_ready());
    assert!(cache.deps().exists());
}

#[test]
fn the_libraries_are_removed_with_what_an_earlier_removal_left() {
    let cache = full_cache("clean_deps");
    write(&cache.root().join("deps.removed/file"), 2);
    let said = clean(&cache, &["--deps"]);
    assert!(said.ends_with("\nfreed 9.0 MB\n"), "{said}");
    assert!(!cache.deps().exists());
    assert!(!cache.root().join("deps.removed").exists());
    assert!(engine(&cache, "0.9.0").is_ready());
}

#[test]
fn everything_goes_but_cogs_itself_and_the_locks() {
    let cache = full_cache("clean_all");
    let said = clean(&cache, &["--all"]);
    assert!(said.ends_with("\nfreed 28.0 MB\n"), "{said}");
    assert!(cache.bin().join("cogs").exists());
    assert!(cache.root().join("locks").exists()); // another cogs may be waiting on one
    for folder in [cache.engines(), cache.tools(), cache.downloads()] {
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    }
    assert!(!cache.deps().exists());
    assert!(!cache.visual_studio().exists());
}

#[test]
fn clean_waits_for_the_entrys_lock() {
    let cache = full_cache("clean_waits");
    let entry = engine(&cache, "0.9.0");
    let lock = entry.lock(cogs_cli::output::Output::Quiet).unwrap();
    let mut cleaner = Command::new(env!("CARGO_BIN_EXE_cogs"))
        .args(["cache", "clean", "--engine", "0.9.0", "--quiet"])
        .env("COGS_HOME", cache.root())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300)); // long enough to see it wait
    assert!(entry.is_ready());
    drop(lock);
    assert!(cleaner.wait().unwrap().success());
    assert!(!entry.folder().exists());
}

#[test]
fn clean_with_no_option_explains_them_and_removes_nothing() {
    let cache = full_cache("clean_nothing");
    let (code, _, said) = cogs_cache(&cache, &["clean"]);
    assert_eq!(code, Some(2));
    for option in ["--engine", "--tools", "--deps", "--all"] {
        assert!(said.contains(option), "{said}");
    }
    let (_, list, _) = cogs_cache(&cache, &["list"]);
    assert!(list.contains(" 28.0 MB"), "{list}");
}
