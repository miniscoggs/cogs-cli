//! The cache's entries and locks, with real folders and a second process.

mod common;

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use cogs_cli::cache::Cache;
use cogs_cli::lock::Lock;
use cogs_cli::output::Output;
use common::empty_folder;

const LOCK_VARIABLE: &str = "COGS_TEST_LOCK";
const HOLDING: &str = "holding the lock";
const LONG_ENOUGH_TO_SEE_IT_WAIT: Duration = Duration::from_millis(300);
const TOO_LONG: Duration = Duration::from_secs(30);

#[test]
fn an_entry_counts_only_once_it_is_marked_ready() {
    let cache = Cache::new(empty_folder("ready_mark"));
    let entry = cache.engine("0.0.1".parse().unwrap());
    assert!(!entry.is_ready());

    fs::create_dir_all(entry.unfinished()).unwrap();
    fs::write(entry.unfinished().join("cli.json"), "{}").unwrap();
    fs::rename(entry.unfinished(), entry.folder()).unwrap();
    assert!(!entry.is_ready());

    entry.mark_ready().unwrap();
    assert!(entry.is_ready());
}

#[test]
fn removing_an_entry_leaves_nothing_of_it() {
    let cache = Cache::new(empty_folder("remove"));
    let entry = cache.tool("ninja", "1.13.0");
    entry.remove().unwrap(); // nothing there yet

    fs::create_dir_all(entry.folder().join("bin")).unwrap();
    fs::create_dir_all(entry.unfinished()).unwrap();
    entry.mark_ready().unwrap();
    entry.remove().unwrap();
    assert!(!entry.is_ready());
    assert_eq!(fs::read_dir(cache.tools()).unwrap().count(), 0);
}

#[test]
fn a_second_process_waits_for_the_lock() {
    let path = empty_folder("lock_waits").join("locks").join("entry.lock");
    let mut holder = start_holder(&path);
    assert!(Lock::try_take(&path).unwrap().is_none());

    let (sender, taken) = mpsc::channel();
    let waiting_path = path.clone();
    let waiter = thread::spawn(move || {
        let _lock = Lock::take(&waiting_path, "a test", Output::Quiet).unwrap();
        sender.send(()).unwrap();
    });
    assert_eq!(
        taken.recv_timeout(LONG_ENOUGH_TO_SEE_IT_WAIT),
        Err(RecvTimeoutError::Timeout)
    );

    drop(holder.stdin.take()); // tells it to finish
    taken.recv_timeout(TOO_LONG).unwrap();
    waiter.join().unwrap();
    assert!(holder.wait().unwrap().success());
    assert!(Lock::try_take(&path).unwrap().is_some());
}

#[test]
fn a_process_that_is_killed_frees_its_lock() {
    let path = empty_folder("lock_killed").join("entry.lock");
    let mut holder = start_holder(&path);
    assert!(Lock::try_take(&path).unwrap().is_none());
    holder.kill().unwrap();
    holder.wait().unwrap();
    assert!(Lock::try_take(&path).unwrap().is_some());
}

/// Not a test of its own: the second process of the two above.
#[test]
#[ignore = "started by the lock tests"]
fn hold_the_lock() {
    let Some(path) = env::var_os(LOCK_VARIABLE) else {
        return;
    };
    let _lock = Lock::take(Path::new(&path), "a test", Output::Quiet).unwrap();
    println!("{HOLDING}");
    io::stdout().flush().unwrap();
    io::stdin().read_to_end(&mut Vec::new()).unwrap(); // until the parent closes it, or ends
}

/// Starts this test program again to run `hold_the_lock`, and returns once it holds the lock.
fn start_holder(path: &Path) -> Child {
    let mut holder = Command::new(env::current_exe().unwrap())
        .args(["--exact", "hold_the_lock", "--ignored", "--nocapture"])
        .env(LOCK_VARIABLE, path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(holder.stdout.as_mut().unwrap()).lines();
    assert!(
        lines.any(|line| line.unwrap().contains(HOLDING)),
        "the second process ended without the lock"
    );
    holder
}
