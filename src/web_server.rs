//! A small web server that lets a browser on this computer, and nobody else, read one folder.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::error::{Error, Result};

/// Tried first when no port is asked for. A browser keeps a game's saves by address, so they are
/// found again only on the same port.
const USUAL_PORT: u16 = 8640;
const LONGEST_REQUEST: u64 = 64 * 1024;
const SILENCE_TIMEOUT: Duration = Duration::from_secs(10); // browsers open connections they never use

pub struct WebServer {
    folder: PathBuf,
    listener: TcpListener,
    pub port: u16,
}

impl WebServer {
    /// Gets ready to serve `folder` on port `asked` of 127.0.0.1, or on any free one.
    pub fn open(folder: &Path, asked: Option<u16>) -> Result<WebServer> {
        let folder = fs::canonicalize(folder)
            .map_err(|cause| Error::io(folder, "cannot be read", &cause))?;
        let listener = match asked {
            Some(port) => listen(port),
            None => listen(USUAL_PORT).or_else(|_| listen(0)), // 0 is any that is free
        };
        let opened = listener.and_then(|listener| Ok((listener.local_addr()?.port(), listener)));
        let (port, listener) = opened.map_err(|cause| {
            let port = asked.map_or("a port".to_string(), |port| format!("port {port}"));
            Error::Failed(format!(
                "cannot serve the game on {port} of 127.0.0.1: {cause}"
            ))
        })?;
        Ok(WebServer {
            folder,
            listener,
            port,
        })
    }

    /// Answers browsers until the program is stopped.
    pub fn serve(&self) -> ! {
        loop {
            // a browser that has gone before it is answered is not a problem
            if let Ok((connection, _)) = self.listener.accept() {
                let folder = self.folder.clone();
                let port = self.port;
                thread::spawn(move || answer(&connection, &folder, port));
            }
        }
    }
}

fn listen(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

/// Answers the one request that comes over `connection`.
fn answer(mut connection: &TcpStream, folder: &Path, port: u16) -> io::Result<()> {
    connection.set_read_timeout(Some(SILENCE_TIMEOUT))?;
    let mut lines = BufReader::new(connection.take(LONGEST_REQUEST)).lines();
    let request = lines.next().unwrap_or(Ok(String::new()))?;
    let mut host = String::new();
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break; // the end of the headers
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("host")
        {
            host = value.trim().to_string();
        }
    }
    if !is_own_host(&host, port) {
        return write_head(connection, "403 Forbidden", "text/plain", 0);
    }

    let mut words = request.split(' ');
    let method = words.next().unwrap_or_default();
    let address = words.next().unwrap_or_default();
    if method != "GET" && method != "HEAD" {
        return write_head(connection, "405 Method Not Allowed", "text/plain", 0);
    }
    let Some((file, mut contents)) = open(folder, address) else {
        return write_head(connection, "404 Not Found", "text/plain", 0);
    };
    let length = contents.metadata()?.len();
    write_head(connection, "200 OK", content_type(&file), length)?;
    if method == "GET" {
        io::copy(&mut contents, &mut connection)?;
    }
    Ok(())
}

/// Whether `host`, which a browser takes from the page's address, is this server. A web site can
/// make its own name lead to 127.0.0.1, and its pages could then read what is served here.
fn is_own_host(host: &str, port: u16) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, given)) if given == port.to_string() => name,
        None if port == 80 => host, // which browsers leave out
        _ => return false,
    };
    name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
}

fn write_head(
    mut connection: &TcpStream,
    status: &str,
    content_type: &str,
    length: u64,
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    connection.write_all(head.as_bytes())
}

/// Opens the file in `folder` that `address` names, eg `/my_game.html?args=--exit`.
fn open(folder: &Path, address: &str) -> Option<(PathBuf, File)> {
    let path = address.split(['?', '#']).next()?.strip_prefix('/')?;
    let path = PathBuf::from(decode(path)?);
    let is_plain = |part| matches!(part, Component::Normal(_));
    if !path.components().all(is_plain) {
        return None;
    }
    let file = fs::canonicalize(folder.join(path)).ok()?; // a link may lead out of the folder
    if !file.starts_with(folder) || !file.is_file() {
        return None;
    }
    let contents = File::open(&file).ok()?;
    Some((file, contents))
}

fn content_type(file: &Path) -> &'static str {
    let extension = file.extension().unwrap_or_default();
    match extension.to_str() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm", // or browsers do not compile it as it arrives
        _ => "application/octet-stream",    // `.data` among them
    }
}

/// `text` as it can stand in the query of an address.
pub fn encode(text: &str) -> String {
    let encode_byte = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
            char::from(byte).to_string()
        }
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(encode_byte).collect()
}

/// Turns each `%20` and its like back into what it stands for.
fn decode(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server of a new folder that has the files of a page, with one more beside the folder.
    fn start(test: &str) -> u16 {
        let top = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tmp")
            .join(format!("unit_web_server_{test}"));
        let folder = top.join("page");
        fs::create_dir_all(folder.join("inner")).unwrap();
        fs::write(top.join("secret.html"), "secret").unwrap();
        for name in [
            "game.html",
            "game.js",
            "game.wasm",
            "game.data",
            "inner/a b.html",
        ] {
            fs::write(folder.join(name), format!("this is {name}")).unwrap();
        }
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(top.join("secret.html"), folder.join("link.html"));
        let server = WebServer::open(&folder, Some(0)).unwrap();
        let port = server.port;
        thread::spawn(move || server.serve());
        port
    }

    fn ask(port: u16, request: &str) -> String {
        ask_with(port, request, &format!("Host: 127.0.0.1:{port}\r\n"))
    }

    fn ask_with(port: u16, request: &str, headers: &str) -> String {
        let mut connection = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(connection, "{request} HTTP/1.1\r\n{headers}\r\n").unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn a_file_comes_with_its_type_and_is_never_kept() {
        let port = start("types");
        for (name, content_type) in [
            ("game.html", "text/html; charset=utf-8"),
            ("game.js", "text/javascript; charset=utf-8"),
            ("game.wasm", "application/wasm"),
            ("game.data", "application/octet-stream"),
        ] {
            let answer = ask(port, &format!("GET /{name}?args=--exit"));
            let body = format!("this is {name}");
            assert_eq!(
                answer,
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
                     Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            );
        }
        assert!(ask(port, "GET /inner/a%20b.html").ends_with("this is inner/a b.html"));
    }

    #[test]
    fn a_head_request_gets_no_body_and_a_post_is_refused() {
        let port = start("methods");
        let answer = ask(port, "HEAD /game.js");
        assert!(answer.contains("Content-Length: 15\r\n"), "{answer}");
        assert!(answer.ends_with("\r\n\r\n"), "{answer}");
        assert!(ask(port, "POST /game.js").starts_with("HTTP/1.1 405 "));
    }

    #[test]
    fn only_a_page_at_the_servers_own_address_is_answered() {
        let port = start("hosts");
        let status = |headers: &str| {
            let answer = ask_with(port, "GET /game.html", headers);
            answer.split(' ').nth(1).unwrap().to_string()
        };
        for host in ["127.0.0.1", "localhost", "LocalHost"] {
            assert_eq!(
                status(&format!("Accept: */*\r\nhost: {host}:{port}\r\n")),
                "200"
            );
        }
        for host in [
            format!("evil.example:{port}"),
            format!("127.0.0.1.evil.example:{port}"),
            format!("localhost:{}", port.wrapping_add(1)),
            "127.0.0.1".to_string(),
            String::new(),
        ] {
            assert_eq!(status(&format!("Host: {host}\r\n")), "403", "{host}");
        }
        assert_eq!(status(""), "403");
        assert!(is_own_host("localhost", 80));
        assert!(!is_own_host("evil.example", 80));
    }

    #[test]
    fn nothing_outside_the_folder_is_served() {
        let port = start("outside");
        for address in [
            "/",
            "/inner",
            "/nothing.html",
            "/../secret.html",
            "/inner/../../secret.html",
            "/%2e%2e/secret.html",
            "/..%5csecret.html",
            "//etc/passwd",
            "/C:/Windows/win.ini",
            "/link.html",
            "/%zz",
            "secret.html",
        ] {
            let answer = ask(port, &format!("GET {address}"));
            assert!(answer.starts_with("HTTP/1.1 404 "), "{address}\n{answer}");
        }
    }

    #[test]
    fn a_port_in_use_is_refused_only_when_it_was_asked_for() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let first = WebServer::open(folder, None).unwrap();
        let second = WebServer::open(folder, None).unwrap();
        assert_ne!(first.port, second.port);
        let error = WebServer::open(folder, Some(first.port)).err().unwrap();
        let start = format!(
            "cannot serve the game on port {} of 127.0.0.1: ",
            first.port
        );
        assert!(error.to_string().starts_with(&start), "{error}");
    }

    #[test]
    fn text_is_encoded_for_an_address_and_back() {
        let text = "--name caf\u{e9}&100%";
        assert_eq!(encode(text), "--name%20caf%C3%A9%26100%25");
        assert_eq!(decode(&encode(text)).unwrap(), text);
    }
}
