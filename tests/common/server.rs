//! A small web server on a free port of this computer, and archives for it to serve.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tar::{EntryType, Header};

pub struct Server {
    address: String,
    requests: Arc<AtomicUsize>,
}

impl Server {
    /// Answers each request with the bytes `answer` gives for its number, from 0. Ends with the
    /// test program.
    pub fn start(answer: impl Fn(usize) -> Vec<u8> + Send + 'static) -> Server {
        Server::listen(move |number, _| answer(number))
    }

    /// Serves the files in `folder`. Ends with the test program.
    #[allow(dead_code)] // each test file needs some of it
    pub fn serving(folder: PathBuf) -> Server {
        Server::listen(move |_, path| match fs::read(folder.join(path)) {
            Ok(contents) => ok(&contents),
            Err(_) => status("404 Not Found"),
        })
    }

    /// `answer` gets each request's number and its path, without the `/` at its start.
    fn listen(answer: impl Fn(usize, &str) -> Vec<u8> + Send + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&requests);
        thread::spawn(move || {
            for connection in listener.incoming() {
                let mut connection = connection.unwrap();
                let mut lines = BufReader::new(&connection).lines();
                let request = lines.next().and_then(Result::ok).unwrap_or_default();
                let path = request.split(' ').nth(1).unwrap_or("/");
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let number = counter.fetch_add(1, Ordering::SeqCst);
                let _ = connection.write_all(&answer(number, &path[1..])); // the client may have gone
            }
        });
        Server { address, requests }
    }

    pub fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.address)
    }

    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

/// An answer that says it holds `length` bytes, whatever is in `body`.
pub fn answer_of_length(status: &str, length: usize, body: &[u8]) -> Vec<u8> {
    let mut answer =
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
            .into_bytes();
    answer.extend(body);
    answer
}

pub fn ok(body: &[u8]) -> Vec<u8> {
    answer_of_length("200 OK", body.len(), body)
}

pub fn status(status: &str) -> Vec<u8> {
    answer_of_length(status, 0, b"")
}

pub enum Item<'a> {
    Folder(&'a str),
    File(&'a str, &'a str),
    Program(&'a str, &'a str),
    /// The link's name, then where it leads.
    Link(&'a str, &'a str),
}

pub fn tar_gz(items: &[Item]) -> Vec<u8> {
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    for item in items {
        let (kind, name, contents, leads_to, mode) = match item {
            Item::Folder(name) => (EntryType::Directory, name, "", "", 0o755),
            Item::File(name, contents) => (EntryType::Regular, name, *contents, "", 0o644),
            Item::Program(name, contents) => (EntryType::Regular, name, *contents, "", 0o755),
            Item::Link(name, leads_to) => (EntryType::Symlink, name, "", *leads_to, 0o777),
        };
        let mut header = Header::new_gnu();
        header.set_entry_type(kind);
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes()); // allows `../`
        header.as_old_mut().linkname[..leads_to.len()].copy_from_slice(leads_to.as_bytes());
        header.set_mode(mode);
        header.set_mtime(MODIFIED);
        header.set_size(contents.len() as u64);
        header.set_cksum();
        archive.append(&header, contents.as_bytes()).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

/// When every file in `tar_gz` was last changed, in seconds since 1970.
pub const MODIFIED: u64 = 1_700_000_000;

pub fn zip(items: &[Item]) -> Vec<u8> {
    use zip::write::{SimpleFileOptions, ZipWriter};
    let mut archive = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let plain = SimpleFileOptions::default();
    for item in items {
        match *item {
            Item::Folder(name) => archive.add_directory(name, plain).unwrap(),
            Item::Link(name, leads_to) => archive.add_symlink(name, leads_to, plain).unwrap(),
            Item::File(name, contents) => {
                archive.start_file(name, plain).unwrap();
                archive.write_all(contents.as_bytes()).unwrap();
            }
            Item::Program(name, contents) => {
                archive
                    .start_file(name, plain.unix_permissions(0o755))
                    .unwrap();
                archive.write_all(contents.as_bytes()).unwrap();
            }
        }
    }
    archive.finish().unwrap().into_inner()
}

pub fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
