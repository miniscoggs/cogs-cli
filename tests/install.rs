//! Fetching into the cache, from a server inside the test.

mod common;
#[path = "common/server.rs"]
mod server;

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, SystemTime};

use cogs_cli::cache::{Cache, Entry};
use cogs_cli::contract::{Contract, ToolName};
use cogs_cli::download::Expected;
use cogs_cli::error::{Error, Result};
use cogs_cli::host::Host;
use cogs_cli::install::{Installed, Source, install};
use cogs_cli::output::Output;
use cogs_cli::version::Version;
use common::empty_folder;
use server::{Item, Server, answer_of_length, ok, sha256, status, tar_gz, zip};

const CACHE_VARIABLE: &str = "COGS_TEST_CACHE";
const URL_VARIABLE: &str = "COGS_TEST_URL";
const LONG_ENOUGH_TO_MEET: Duration = Duration::from_millis(500);

fn good_items() -> Vec<Item<'static>> {
    vec![
        Item::Folder("tool-1.0/"),
        Item::Program("tool-1.0/bin/tool", "run me"),
        Item::File("tool-1.0/share/notes.txt", "read me"),
    ]
}

fn tool(cache: &Cache) -> Entry {
    cache.tool("tool", "1.0")
}

fn install_from(cache: &Cache, url: &str, expected: Expected) -> Result<Installed> {
    let source = Source {
        url,
        expected,
        strip: 1,
    };
    install(&tool(cache), &source, Output::Quiet, &|_| Ok(()))
}

fn assert_good(entry: &Entry) {
    assert!(entry.is_ready());
    let read = |name| fs::read_to_string(entry.folder().join(name)).unwrap();
    assert_eq!(read("bin/tool"), "run me");
    assert_eq!(read("share/notes.txt"), "read me");
    assert!(!entry.unfinished().exists());
    assert!(!entry.download().exists());
}

fn assert_nothing_left(cache: &Cache) {
    let entry = tool(cache);
    assert!(!entry.folder().exists());
    assert!(!entry.unfinished().exists());
    assert!(!entry.download().exists());
}

/// Installs `archive` under `name` with no hash given, expects a refusal and gives its message.
fn refusal_of(test: &str, name: &str, archive: Vec<u8>) -> String {
    let cache = Cache::new(empty_folder(test));
    let server = Server::start(move |_| ok(&archive));
    let error = install_from(&cache, &server.url(name), Expected::Unknown).unwrap_err();
    assert_nothing_left(&cache);
    assert_eq!(server.requests(), 1);
    error.to_string()
}

#[test]
fn an_archive_of_each_kind_is_installed_once() {
    for (name, archive) in [
        ("tool.tar.gz", tar_gz(&good_items())),
        ("tool.zip", zip(&good_items())),
    ] {
        let cache = Cache::new(empty_folder(&format!("install_{name}")));
        let hash = sha256(&archive);
        let server = Server::start(move |_| ok(&archive));
        let url = server.url(name);

        let first = install_from(&cache, &url, Expected::Sha256(&hash)).unwrap();
        assert_eq!(first, Installed::Fetched);
        assert_good(&tool(&cache));
        let second = install_from(&cache, &url, Expected::Sha256(&hash)).unwrap();
        assert_eq!(second, Installed::AlreadyThere);
        assert_eq!(server.requests(), 1);
    }
}

#[test]
fn a_file_on_this_computer_can_be_the_source() {
    let folder = empty_folder("install_file");
    let archive = folder.join("tool.tar.gz");
    fs::write(&archive, tar_gz(&good_items())).unwrap();
    let cache = Cache::new(folder.join("cache"));
    let url = format!("file://{}", archive.display());
    install_from(&cache, &url, Expected::Unknown).unwrap();
    assert_good(&tool(&cache));
    assert!(archive.exists());
}

#[test]
fn files_keep_the_time_they_were_changed() {
    let cache = Cache::new(empty_folder("install_times"));
    let server = Server::start(|_| ok(&tar_gz(&good_items())));
    install_from(&cache, &server.url("tool.tar.gz"), Expected::Unknown).unwrap();
    let notes = tool(&cache).folder().join("share/notes.txt");
    assert_eq!(
        fs::metadata(notes).unwrap().modified().unwrap(),
        SystemTime::UNIX_EPOCH + Duration::from_secs(server::MODIFIED)
    );
}

#[cfg(unix)]
#[test]
fn programs_and_links_still_work() {
    use std::os::unix::fs::PermissionsExt;
    let mut items = good_items();
    items.push(Item::Link("tool-1.0/bin/again", "../current/tool")); // through the next one
    items.push(Item::Link("tool-1.0/current", "bin"));
    for (name, archive) in [("tool.tar.gz", tar_gz(&items)), ("tool.zip", zip(&items))] {
        let cache = Cache::new(empty_folder(&format!("install_links_{name}")));
        let server = Server::start(move |_| ok(&archive));
        install_from(&cache, &server.url(name), Expected::Unknown).unwrap();

        let folder = tool(&cache).folder().to_path_buf();
        let is_program = |name| {
            let mode = fs::metadata(folder.join(name))
                .unwrap()
                .permissions()
                .mode();
            mode & 0o100 != 0
        };
        assert!(is_program("bin/tool"));
        assert!(!is_program("share/notes.txt"));
        assert_eq!(
            fs::read_link(folder.join("bin/again")).unwrap(),
            Path::new("../current/tool")
        );
        assert_eq!(
            fs::read_to_string(folder.join("bin/again")).unwrap(),
            "run me"
        );
    }
}

#[cfg(windows)]
#[test]
fn a_link_is_refused_on_windows() {
    let archive = tar_gz(&[Item::File("tool-1.0/a", ""), Item::Link("tool-1.0/b", "a")]);
    let message = refusal_of("windows_link", "tool.tar.gz", archive);
    assert!(
        message.contains("links are not unpacked on Windows"),
        "{message}"
    );
}

#[test]
fn a_wrong_hash_is_refused_and_names_both() {
    let cache = Cache::new(empty_folder("wrong_hash"));
    let archive = tar_gz(&good_items());
    let actual = sha256(&archive);
    let server = Server::start(move |_| ok(&archive));
    let url = server.url("tool.tar.gz");
    let expected = "0".repeat(64);
    let error = install_from(&cache, &url, Expected::Sha256(&expected)).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "tool 1.0 cannot be downloaded. {url}: its SHA-256 is {actual}, but it should be \
             {expected}"
        )
    );
    assert_nothing_left(&cache);
    assert_eq!(server.requests(), 1);
}

#[test]
fn a_download_that_is_cut_off_is_tried_again_then_refused() {
    let cache = Cache::new(empty_folder("cut_off"));
    let archive = tar_gz(&good_items());
    let server = Server::start(move |_| {
        answer_of_length("200 OK", archive.len(), &archive[..archive.len() / 2])
    });
    // no hash, so nothing but the length shows that the end is missing
    let error = install_from(&cache, &server.url("tool.tar.gz"), Expected::Unknown).unwrap_err();
    assert!(error.to_string().contains("was cut off"), "{error}");
    assert_nothing_left(&cache);
    assert_eq!(server.requests(), 3);
}

#[test]
fn an_archive_that_is_cut_short_is_refused() {
    let archive = tar_gz(&good_items());
    let short = archive[..archive.len() - 4].to_vec(); // every entry is whole
    let message = refusal_of("cut_short", "tool.tar.gz", short);
    assert!(message.contains("the archive is damaged"), "{message}");
}

#[test]
fn a_missing_file_is_not_tried_again() {
    let cache = Cache::new(empty_folder("missing"));
    let server = Server::start(|_| status("404 Not Found"));
    let url = server.url("tool.zip");
    let error = install_from(&cache, &url, Expected::Unknown).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("tool 1.0 cannot be downloaded. {url}: there is nothing at this address")
    );
    assert_nothing_left(&cache);
    assert_eq!(server.requests(), 1);
}

#[test]
fn a_server_error_that_passes_does_not_matter() {
    let cache = Cache::new(empty_folder("server_error"));
    let archive = zip(&good_items());
    let server = Server::start(move |number| match number {
        0 => status("500 Internal Server Error"),
        _ => ok(&archive),
    });
    install_from(&cache, &server.url("tool.zip"), Expected::Unknown).unwrap();
    assert_good(&tool(&cache));
    assert_eq!(server.requests(), 2);
}

#[test]
fn a_path_out_of_the_folder_is_refused() {
    let items = [
        Item::File("tool-1.0/good.txt", ""),
        Item::File("tool-1.0/../../escaped.txt", ""),
    ];
    for (name, archive) in [("tool.tar.gz", tar_gz(&items)), ("tool.zip", zip(&items))] {
        let test = format!("path_out_{name}");
        let message = refusal_of(&test, name, archive);
        assert!(
            message.contains("would land outside its folder"),
            "{message}"
        );
        let root = empty_folder(&test);
        assert!(!root.parent().unwrap().join("escaped.txt").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_refused() {
    let outside = empty_folder("link_out_target");
    let outside_name = outside.to_str().unwrap();
    for (test, links) in [
        ("parent", vec![Item::Link("t/out", "../..")]),
        ("absolute", vec![Item::Link("t/out", "/")]),
        ("nowhere", vec![Item::Link("t/out", "missing")]),
        (
            "through_another", // each looks harmless by its name alone
            vec![
                Item::Link("t/inside/up", ".."),
                Item::Link("t/out", "inside/up/.."),
            ],
        ),
        (
            "written_through",
            vec![
                Item::Link("t/out", "/tmp"),
                Item::File("t/out/escaped.txt", ""),
            ],
        ),
    ] {
        let message = refusal_of(&format!("link_out_{test}"), "tool.tar.gz", tar_gz(&links));
        assert!(message.contains("link"), "{test}: {message}");
    }
    let through_a_link = [
        Item::Link("t/out", outside_name),
        Item::Link("t/out/escaped", "."),
    ];
    refusal_of("link_through_link", "tool.zip", zip(&through_a_link));
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[test]
fn what_an_interrupted_install_left_is_replaced() {
    let cache = Cache::new(empty_folder("interrupted"));
    let entry = tool(&cache);
    for folder in [entry.folder(), entry.unfinished()] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("half.txt"), "").unwrap();
    }
    fs::create_dir_all(cache.downloads()).unwrap();
    fs::write(entry.download(), "half an archive").unwrap();

    let archive = zip(&good_items());
    let server = Server::start(move |_| ok(&archive));
    install_from(&cache, &server.url("tool.zip"), Expected::Unknown).unwrap();
    assert_good(&entry);
    assert!(!entry.folder().join("half.txt").exists());
}

#[test]
fn an_entry_that_turns_up_meanwhile_is_used() {
    let root = empty_folder("meanwhile");
    let cache = Cache::new(root.clone());
    let archive = zip(&good_items());
    let server = Server::start(move |_| {
        let theirs = tool(&Cache::new(root.clone()));
        fs::create_dir_all(theirs.folder()).unwrap();
        fs::write(theirs.folder().join("theirs.txt"), "").unwrap();
        theirs.mark_ready().unwrap();
        ok(&archive)
    });
    let installed = install_from(&cache, &server.url("tool.zip"), Expected::Unknown).unwrap();
    assert_eq!(installed, Installed::AlreadyThere);
    let entry = tool(&cache);
    assert!(entry.folder().join("theirs.txt").exists());
    assert!(!entry.unfinished().exists());
}

#[test]
fn an_entry_that_cannot_be_finished_does_not_stay() {
    let cache = Cache::new(empty_folder("unfinished"));
    let archive = zip(&good_items());
    let server = Server::start(move |_| ok(&archive));
    let url = server.url("tool.zip");
    let source = Source {
        url: &url,
        expected: Expected::Unknown,
        strip: 1,
    };
    let error = install(&tool(&cache), &source, Output::Quiet, &|folder| {
        assert_eq!(folder, tool(&cache).folder());
        assert!(folder.join("bin/tool").exists());
        assert!(!tool(&cache).is_ready());
        Err(Error::Failed("npm did not work".to_string()))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "npm did not work");
    assert_nothing_left(&cache);
}

#[test]
fn an_archive_cannot_mark_itself_ready() {
    let mut items = good_items();
    items.push(Item::File("tool-1.0/.cogs-ready", "theirs"));
    for (name, archive) in [("tool.tar.gz", tar_gz(&items)), ("tool.zip", zip(&items))] {
        let cache = Cache::new(empty_folder(&format!("ready_mark_{name}")));
        let server = Server::start(move |_| ok(&archive));
        let source = Source {
            url: &server.url(name),
            expected: Expected::Unknown,
            strip: 1,
        };
        install(&tool(&cache), &source, Output::Quiet, &|folder| {
            assert!(folder.join("bin/tool").exists());
            assert!(!tool(&cache).is_ready());
            Ok(())
        })
        .unwrap();
        assert_good(&tool(&cache));
    }
}

#[test]
fn only_a_missing_entry_needs_the_network() {
    let cache = Cache::new(empty_folder("offline"));
    // nothing listens on port 1, and nothing may ask it again once the entry is ready
    let url = "http://127.0.0.1:1/tool.zip";
    let error = install_from(&cache, url, Expected::Unknown).unwrap_err();
    assert!(
        error.to_string().starts_with(
            "tool 1.0 is not on this computer yet and cannot be downloaded, because this \
             computer seems to be offline. http://127.0.0.1:1/tool.zip: "
        ),
        "{error}"
    );
    assert_nothing_left(&cache);

    fs::create_dir_all(tool(&cache).folder()).unwrap();
    tool(&cache).mark_ready().unwrap();
    let installed = install_from(&cache, url, Expected::Unknown).unwrap();
    assert_eq!(installed, Installed::AlreadyThere);
}

#[test]
fn two_processes_can_install_the_same_entry_at_once() {
    let root = empty_folder("two_processes");
    let archive = zip(&good_items());
    let server = Server::start(move |_| {
        thread::sleep(LONG_ENOUGH_TO_MEET);
        ok(&archive)
    });
    let url = server.url("tool.zip");
    let mut installers = [start_installer(&root, &url), start_installer(&root, &url)];
    for installer in &mut installers {
        assert!(installer.wait().unwrap().success());
    }
    assert_good(&tool(&Cache::new(root)));
    assert_eq!(server.requests(), 1);
}

/// Not a test of its own: each process of the one above.
#[test]
#[ignore = "started by the test with two processes"]
fn install_as_told() {
    let (Some(root), Ok(url)) = (env::var_os(CACHE_VARIABLE), env::var(URL_VARIABLE)) else {
        return;
    };
    install_from(&Cache::new(root.into()), &url, Expected::Unknown).unwrap();
}

fn start_installer(root: &Path, url: &str) -> Child {
    Command::new(env::current_exe().unwrap())
        .args(["--exact", "install_as_told", "--ignored"])
        .env(CACHE_VARIABLE, root)
        .env(URL_VARIABLE, url)
        .spawn()
        .unwrap()
}

/// Ninja's own archive, over TLS. Skipped on a computer that is not behind a proxy.
#[test]
fn a_real_file_comes_through_the_proxy() {
    if env::var_os("HTTPS_PROXY").is_none() || env::var_os("SSL_CERT_FILE").is_none() {
        println!("skipped: HTTPS_PROXY and SSL_CERT_FILE are not both set");
        return;
    }
    let fixture = Path::new("cli.json");
    let text = include_str!("fixtures/cli.json");
    let contract = Contract::parse(fixture, text, Version::of_this_tool()).unwrap();
    let archive = contract.archive(ToolName::Ninja, Host::LinuxX64).unwrap();
    let source = Source {
        url: &archive.url,
        expected: Expected::Sha256(&archive.sha256),
        strip: archive.strip,
    };
    let entry = Cache::new(empty_folder("proxy")).tool("ninja", "1.13.0");
    let installed = install(&entry, &source, Output::Normal, &|_| Ok(())).unwrap();
    assert_eq!(installed, Installed::Fetched);
    assert!(entry.folder().join("ninja").is_file());
}
