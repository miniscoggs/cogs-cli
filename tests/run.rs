//! `cogs run`, with stand-ins for the engine, its tools and the browser.

mod common;
#[path = "common/fake_engine.rs"]
#[allow(dead_code)] // each test file needs some of it
mod fake_engine;
#[path = "common/server.rs"]
#[allow(dead_code)]
mod server;

use fake_engine::{Setup, text};

#[test]
fn options_that_do_not_go_together_are_refused_before_anything_is_fetched() {
    let setup = Setup::new("run_refusals");
    let web = ["run", "--target", "web"];
    let profile = ["run", "--watch", "--profile", "release"];
    let profile_problem = if cfg!(target_os = "linux") {
        "--watch does not work for web" // which is what a game is built for there
    } else {
        "--watch works only with the debug profile, not release"
    };
    for (arguments, problem) in [
        (
            [&web[..], &["--watch"]].concat(),
            "--watch does not work for web",
        ),
        (
            [&web[..], &["--", "two words"]].concat(),
            "'two words' cannot be given",
        ),
        (profile.to_vec(), profile_problem),
    ] {
        let output = setup.cogs(&arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        let said = text(&output.stderr);
        assert!(said.contains(problem), "{said}");
        assert!(!setup.cache().root().exists());
    }
}

/// The stand-ins are shell scripts, which cannot be a `cmake.exe`.
#[cfg(unix)]
mod on_web {
    use std::env;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::{Child, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// Stops the program at the end of a test, also one that fails.
    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Starts `cogs run` for web, with programs of the user's in `bin`, and gives the address it
    /// prints.
    fn start(setup: &Setup, arguments: &[&str], bin: &Path) -> (Running, String) {
        let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
        let mut child = setup
            .command(&[&["run", "--target", "web"], arguments].concat())
            .env("PATH", path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let running = Running(child);
        let address = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .find(|line| line.starts_with("http://"))
            .expect("an address is printed");
        (running, address)
    }

    /// Makes `bin/<name>`, a browser opener that writes down what it was given.
    fn add_opener(setup: &Setup) {
        let bin = setup.folder.join("bin");
        fs::create_dir(&bin).unwrap();
        for name in ["xdg-open", "open"] {
            let file = bin.join(name);
            let opened = setup.folder.join("opened.txt");
            fs::write(
                &file,
                format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display()),
            )
            .unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn add_page(setup: &Setup, folder: &str) {
        let folder = setup.folder.join("game/build").join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("my_game.html"), "the page").unwrap();
    }

    #[test]
    fn the_page_is_served_and_opened_with_the_games_arguments() {
        let setup = Setup::new("run_web");
        add_opener(&setup);
        add_page(&setup, "web-release/dist/my_game");
        let bin = setup.folder.join("bin");
        let arguments = ["--profile", "release", "--", "--frames", "9"];
        let (_running, address) = start(&setup, &arguments, &bin);

        let (host, page) = address["http://".len()..].split_once('/').unwrap();
        assert!(host.starts_with("127.0.0.1:"), "{address}");
        assert_eq!(page, "my_game.html?args=--frames%209");
        let mut connection = TcpStream::connect(host).unwrap();
        write!(connection, "GET /{page} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        assert!(answer.ends_with("\r\n\r\nthe page"), "{answer}");

        let deadline = Instant::now() + Duration::from_secs(10);
        let opened = setup.folder.join("opened.txt");
        while fs::read_to_string(&opened).unwrap_or_default().trim_end() != address {
            assert!(Instant::now() < deadline, "no browser was opened");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn no_open_leaves_the_browser_alone() {
        let setup = Setup::new("run_web_no_open");
        add_opener(&setup);
        add_page(&setup, "web-debug");
        let (_running, address) = start(&setup, &["--no-open"], &setup.folder.join("bin"));
        assert!(address.ends_with("/my_game.html"), "{address}");
        thread::sleep(Duration::from_millis(300));
        assert!(!setup.folder.join("opened.txt").exists());
    }

    #[test]
    fn a_build_without_a_page_is_reported() {
        let setup = Setup::new("run_web_no_page");
        let output = setup.cogs(&["run", "--target", "web"]);
        assert_eq!(output.status.code(), Some(1));
        let said = text(&output.stderr);
        assert!(said.contains("my_game.html: is not there"), "{said}");
    }
}
