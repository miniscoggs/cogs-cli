//! `cogs cache`: shows what is in the cache, and removes what somebody no longer wants there.

use std::fs;
use std::path::PathBuf;

use crate::cache::{Cache, Entry, folder_size, remove_file, remove_folder};
use crate::command_line::CleanOptions;
use crate::error::{Error, Result};
use crate::output::{Output, answer, describe_size};

const LIBRARIES: &str = "the engine's libraries";

/// Prints a line for each thing in the cache with its size, and the total.
pub fn list(cache: &Cache) -> Result<()> {
    let mut lines = Vec::new();
    let mut unfinished = 0;
    for entry in [cache.all_engines()?, cache.all_tools()?].concat() {
        let mut rest = entry.size();
        if entry.is_ready() {
            let size = folder_size(entry.folder());
            lines.push((entry.label().to_string(), size));
            rest = rest.saturating_sub(size);
        }
        unfinished += rest;
    }
    lines.push((LIBRARIES.to_string(), folder_size(&cache.deps())));
    unfinished += folder_size(&removed_libraries(cache)) + folder_size(&cache.update());
    if unfinished > 0 {
        lines.push(("unfinished downloads".to_string(), unfinished));
    }
    lines.push((
        "total".to_string(),
        lines.iter().map(|(_, size)| size).sum(),
    ));

    let width = lines.iter().map(|(label, _)| label.len()).max();
    let width = width.unwrap_or_default();
    answer(&format!("in {}:", cache.root().display()));
    for (label, size) in lines {
        answer(&format!("{label:width$}  {:>9}", describe_size(size)));
    }
    Ok(())
}

/// Removes what `options` name and says how much that freed.
pub fn clean(cache: &Cache, options: &CleanOptions, output: Output) -> Result<()> {
    let mut freed = 0;
    if let Some(version) = options.engine {
        freed += remove_entry(&cache.engine(version), output)?;
    }
    if options.all {
        for engine in cache.all_engines()? {
            freed += remove_entry(&engine, output)?;
        }
    }
    if options.all || options.tools {
        for tool in cache.all_tools()? {
            freed += remove_entry(&tool, output)?;
        }
    }
    if options.all || options.deps {
        freed += remove_libraries(cache, output)?;
    }
    if options.all {
        let _lock = cache.lock("cogs", "cogs itself", output)?;
        freed += folder_size(&cache.update());
        remove_folder(&cache.update())?;
        remove_file(&cache.visual_studio())?;
    }
    if freed == 0 {
        output.note("there was nothing to remove");
    } else {
        output.note(&format!("freed {}", describe_size(freed)));
    }
    Ok(())
}

fn remove_entry(entry: &Entry, output: Output) -> Result<u64> {
    let _lock = entry.lock(output)?;
    let size = entry.size();
    entry.remove()?;
    say_removed(entry.label(), size, output);
    Ok(size)
}

fn remove_libraries(cache: &Cache, output: Output) -> Result<u64> {
    let _lock = cache.lock("deps", LIBRARIES, output)?;
    let (folder, removed) = (cache.deps(), removed_libraries(cache));
    let mut size = folder_size(&removed);
    remove_folder(&removed)?; // what an interrupted cogs left
    if folder.exists() {
        size += folder_size(&folder);
        // in one step first, or a removal cut short would leave half a library that looks whole
        fs::rename(&folder, &removed)
            .map_err(|cause| Error::io(&folder, "cannot be removed", &cause))?;
        remove_folder(&removed)?;
    }
    say_removed(LIBRARIES, size, output);
    Ok(size)
}

fn say_removed(label: &str, size: u64, output: Output) {
    if size > 0 {
        output.note(&format!("removed {label}, {}", describe_size(size)));
    }
}

fn removed_libraries(cache: &Cache) -> PathBuf {
    cache.root().join("deps.removed")
}
