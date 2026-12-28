//! Downloads one file and checks its SHA-256 on the way. Certificates are always checked: against
//! the system's own, and those in the file `SSL_CERT_FILE` names. A proxy comes from
//! `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`.

use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rustls::crypto::aws_lc_rs;
use sha2::{Digest, Sha256};
use ureq::http::Uri;
use ureq::tls::{self, PemItem, RootCerts, TlsConfig};
use ureq::{Agent, Body, Proxy};

use crate::error::{Error, Result};
use crate::output::Output;
use crate::progress::Progress;

const CERTIFICATES_VARIABLE: &str = "SSL_CERT_FILE";
const PAUSES: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)]; // between tries
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const SILENCE_TIMEOUT: Duration = Duration::from_secs(60);
const LONGEST_TEXT: u64 = 16 * 1024 * 1024; // many times what is ever read as text
const USER_AGENT: &str = concat!("cogs/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy, Debug)]
pub enum Expected<'a> {
    /// The file's SHA-256 in hexadecimal.
    Sha256(&'a str),
    /// Nobody has said what the hash is, as with the engine's own archive.
    Unknown,
}

/// Why one try did not work.
#[derive(Debug)]
pub struct Failure {
    kind: FailureKind,
    pub reason: String,
    /// What the server answered, if it is the server that refused.
    pub status: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureKind {
    /// Trying again would give the same.
    Lasting,
    /// Trying again may work.
    Passing,
    /// Nothing answered, as when the computer is offline. Trying again may work.
    Unreachable,
}

impl Failure {
    fn new(kind: FailureKind, reason: impl Into<String>) -> Failure {
        Failure {
            kind,
            reason: reason.into(),
            status: None,
        }
    }
}

/// Downloads `url` to `file`, trying three times when the problem may pass. `what` is what to call
/// it to a person, eg "cmake 4.5.2". After a failure there is no `file`.
///
/// The address is `https://`, or for something on this computer `http://127.0.0.1` or `file://`
/// with a path that is taken as it stands.
pub fn download(
    what: &str,
    url: &str,
    expected: Expected,
    file: &Path,
    output: Output,
) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(|cause| Error::io(folder, "cannot be made", &cause))?;
    }
    try_three_times(url, output, &|| save_once(what, url, file, output))
        .and_then(|actual| check(expected, &actual))
        .map_err(|failure| {
            let _ = fs::remove_file(file); // may never have been made
            Error::Failed(explain(what, url, &failure))
        })
}

/// Gives the text at `url`, an address like those `download` takes, trying three times when the
/// problem may pass.
pub fn read_text(url: &str, output: Output) -> std::result::Result<String, Failure> {
    try_three_times(url, output, &|| {
        let mut text = String::new();
        let (_, contents) = open(url)?;
        contents
            .take(LONGEST_TEXT)
            .read_to_string(&mut text)
            .map_err(|cause| Failure::new(FailureKind::Passing, cause.to_string()))?;
        Ok(text)
    })
}

/// Says whether something answers at `url`, without downloading it. Fails with the reason.
pub fn check_address(url: &str) -> std::result::Result<(), String> {
    match url.strip_prefix("file://") {
        Some(path) => open_local(path)
            .map(|_| ())
            .map_err(|cause| cause.to_string()),
        None => request(url).map(|_| ()).map_err(|failure| failure.reason),
    }
}

fn explain(what: &str, url: &str, failure: &Failure) -> String {
    let reason = &failure.reason;
    if failure.kind == FailureKind::Unreachable {
        format!(
            "{what} is not on this computer yet and cannot be downloaded, because this computer \
             seems to be offline. {url}: {reason}"
        )
    } else {
        format!("{what} cannot be downloaded. {url}: {reason}")
    }
}

fn check(expected: Expected, actual: &str) -> std::result::Result<(), Failure> {
    match expected {
        Expected::Sha256(sha256) if !sha256.eq_ignore_ascii_case(actual) => Err(Failure::new(
            FailureKind::Lasting,
            format!("its SHA-256 is {actual}, but it should be {sha256}"),
        )),
        _ => Ok(()),
    }
}

fn try_three_times(
    url: &str,
    output: Output,
    try_once: &dyn Fn() -> std::result::Result<String, Failure>,
) -> std::result::Result<String, Failure> {
    for pause in PAUSES {
        match try_once() {
            Err(failure) if failure.kind != FailureKind::Lasting => {
                output.note(&format!("{url}: {}. Trying again", failure.reason));
                thread::sleep(pause);
            }
            finished => return finished,
        }
    }
    try_once()
}

/// Gives the SHA-256 of what was written to `file`.
fn save_once(
    what: &str,
    url: &str,
    file: &Path,
    output: Output,
) -> std::result::Result<String, Failure> {
    let (total, mut contents) = open(url)?;
    let mut progress = Progress::start(what, total, output);
    save(&mut contents, file, &mut progress)
}

/// Gives how many bytes there are at `url`, if that is known, and the bytes.
fn open(url: &str) -> std::result::Result<(Option<u64>, Box<dyn Read>), Failure> {
    if let Some(path) = url.strip_prefix("file://") {
        let source = open_local(path)
            .map_err(|cause| Failure::new(FailureKind::Lasting, cause.to_string()))?;
        let length = source.metadata().ok().map(|data| data.len());
        Ok((length, Box::new(source)))
    } else {
        let body = request(url)?;
        Ok((body.content_length(), Box::new(body.into_reader())))
    }
}

fn open_local(path: &str) -> io::Result<File> {
    // file:///C:/folder names C:/folder
    let path = if cfg!(windows) {
        path.trim_start_matches('/')
    } else {
        path
    };
    File::open(path)
}

/// Writes `contents` to `file` and gives their SHA-256.
fn save(
    contents: &mut dyn Read,
    file: &Path,
    progress: &mut Progress,
) -> std::result::Result<String, Failure> {
    let cannot_write = |cause: io::Error| {
        let reason = format!("{} cannot be written: {cause}", file.display());
        Failure::new(FailureKind::Lasting, reason)
    };
    let mut saved = File::create(file).map_err(cannot_write)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let count = contents.read(&mut buffer).map_err(|cause| {
            let reason = format!("the download was cut off: {cause}");
            Failure::new(FailureKind::Passing, reason)
        })?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        saved.write_all(&buffer[..count]).map_err(cannot_write)?;
        progress.add(count);
    }
    let digest = hash.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn request(url: &str) -> std::result::Result<Body, Failure> {
    let on_this_computer = is_on_this_computer(url)?;
    match get(url, on_this_computer, RootCerts::PlatformVerifier) {
        // the system's check does not look at SSL_CERT_FILE on Windows and macOS
        Err(error) if is_about_certificates(&error) => match certificates_from_environment()? {
            Some(certificates) => get(url, on_this_computer, certificates),
            None => Err(error),
        },
        answer => answer,
    }
    .map_err(|error| describe(&error))
}

/// Only such an address may do without TLS, since nothing between here and there can change it.
fn is_on_this_computer(url: &str) -> std::result::Result<bool, Failure> {
    let refuse = |reason: &str| Err(Failure::new(FailureKind::Lasting, reason));
    let Ok(address) = url.parse::<Uri>() else {
        return refuse("is not an address");
    };
    match (address.scheme_str(), address.host()) {
        (Some("https"), _) => Ok(false),
        (Some("http"), Some("127.0.0.1")) => Ok(true),
        _ => refuse("must start with https://"),
    }
}

fn get(
    url: &str,
    on_this_computer: bool,
    certificates: RootCerts,
) -> std::result::Result<Body, ureq::Error> {
    let tls = TlsConfig::builder()
        .root_certs(certificates)
        .unversioned_rustls_crypto_provider(Arc::new(aws_lc_rs::default_provider()))
        .build();
    let proxy = if on_this_computer {
        None
    } else {
        Proxy::try_from_env()
    };
    let agent: Agent = Agent::config_builder()
        .tls_config(tls)
        .proxy(proxy)
        .https_only(!on_this_computer) // redirects too
        .user_agent(USER_AGENT)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(SILENCE_TIMEOUT))
        .timeout_per_read(Some(SILENCE_TIMEOUT))
        .build()
        .into();
    Ok(agent.get(url).call()?.into_body())
}

fn certificates_from_environment() -> std::result::Result<Option<RootCerts>, Failure> {
    let Some(file) = env::var_os(CERTIFICATES_VARIABLE).filter(|file| !file.is_empty()) else {
        return Ok(None);
    };
    let text = fs::read(&file).map_err(|cause| {
        let name = file.to_string_lossy();
        let reason = format!("{CERTIFICATES_VARIABLE} names {name}, which cannot be read: {cause}");
        Failure::new(FailureKind::Lasting, reason)
    })?;
    let certificates = tls::parse_pem(&text).filter_map(|item| match item {
        Ok(PemItem::Certificate(certificate)) => Some(certificate),
        _ => None,
    });
    Ok(Some(certificates.collect::<Vec<_>>().into()))
}

fn is_about_certificates(error: &ureq::Error) -> bool {
    let cause = match error {
        ureq::Error::Rustls(cause) => Some(cause),
        ureq::Error::Io(cause) => cause.get_ref().and_then(|inner| inner.downcast_ref()),
        _ => None,
    };
    // General is what the system's check says when it has no certificates to go by
    matches!(
        cause,
        Some(rustls::Error::InvalidCertificate(_) | rustls::Error::General(_))
    )
}

fn describe(error: &ureq::Error) -> Failure {
    use FailureKind::{Lasting, Passing, Unreachable};
    if is_about_certificates(error) {
        let reason = format!(
            "{error}. If your network checks encrypted traffic, set {CERTIFICATES_VARIABLE} to \
             the file with its certificates"
        );
        return Failure::new(Lasting, reason);
    }
    match error {
        ureq::Error::StatusCode(404) => Failure::new(Lasting, "there is nothing at this address"),
        ureq::Error::StatusCode(status) => Failure {
            kind: kind_of_status(*status),
            reason: format!("the server answered {status}"),
            status: Some(*status),
        },
        ureq::Error::ConnectProxyFailed(reason) => Failure::new(
            kind_of_proxy_refusal(reason),
            format!("the proxy refused: {reason}"),
        ),
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => {
            Failure::new(Unreachable, error.to_string())
        }
        ureq::Error::Io(cause) => Failure::new(kind_of_io(cause.kind()), cause.to_string()),
        ureq::Error::Timeout(_) | ureq::Error::Protocol(_) => {
            Failure::new(Passing, error.to_string())
        }
        _ => Failure::new(Lasting, error.to_string()),
    }
}

fn kind_of_status(status: u16) -> FailureKind {
    match status {
        408 | 429 | 500.. => FailureKind::Passing, // took too long, too many requests, its own fault
        _ => FailureKind::Lasting,
    }
}

/// `reason` is ureq's, eg "proxy server responded 403/403".
fn kind_of_proxy_refusal(reason: &str) -> FailureKind {
    reason
        .rsplit('/')
        .next()
        .and_then(|status| status.parse().ok())
        .map_or(FailureKind::Passing, kind_of_status)
}

fn kind_of_io(kind: io::ErrorKind) -> FailureKind {
    match kind {
        io::ErrorKind::ConnectionRefused
        | io::ErrorKind::HostUnreachable
        | io::ErrorKind::NetworkUnreachable
        | io::ErrorKind::NetworkDown
        | io::ErrorKind::AddrNotAvailable => FailureKind::Unreachable,
        _ => FailureKind::Passing,
    }
}

#[cfg(test)]
mod tests {
    use rustls::CertificateError;

    use super::*;

    #[test]
    fn only_a_problem_that_may_pass_is_worth_another_try() {
        for (error, kind) in [
            (ureq::Error::StatusCode(404), FailureKind::Lasting),
            (ureq::Error::StatusCode(403), FailureKind::Lasting),
            (ureq::Error::StatusCode(429), FailureKind::Passing),
            (ureq::Error::StatusCode(503), FailureKind::Passing),
            (ureq::Error::HostNotFound, FailureKind::Unreachable),
            (
                ureq::Error::ConnectProxyFailed("proxy server responded 403/403".to_string()),
                FailureKind::Lasting,
            ),
            (
                ureq::Error::ConnectProxyFailed("proxy server responded 503/503".to_string()),
                FailureKind::Passing,
            ),
            (
                ureq::Error::ConnectProxyFailed("proxy server did not respond".to_string()),
                FailureKind::Passing,
            ),
        ] {
            assert_eq!(describe(&error).kind, kind, "{error}");
        }
    }

    #[test]
    fn only_the_servers_own_refusal_has_a_status() {
        let refusal = "proxy server responded 403/403".to_string();
        let by_proxy = describe(&ureq::Error::ConnectProxyFailed(refusal));
        assert_eq!(by_proxy.status, None);
        assert_eq!(describe(&ureq::Error::StatusCode(403)).status, Some(403));
    }

    #[test]
    fn a_certificate_nobody_vouches_for_is_known_however_it_is_wrapped() {
        let cause = rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer);
        let wrapped = io::Error::new(io::ErrorKind::InvalidData, cause.clone());
        for error in [ureq::Error::Rustls(cause), ureq::Error::Io(wrapped)] {
            assert!(is_about_certificates(&error));
            let failure = describe(&error);
            assert_eq!(failure.kind, FailureKind::Lasting);
            assert!(failure.reason.contains("SSL_CERT_FILE"));
        }
        assert!(!is_about_certificates(&ureq::Error::HostNotFound));
    }

    #[test]
    fn an_address_without_tls_must_be_on_this_computer() {
        assert!(!is_on_this_computer("https://example.com/a.zip").unwrap());
        assert!(is_on_this_computer("http://127.0.0.1:8080/a.zip").unwrap());
        for url in [
            "http://example.com/a.zip",
            "http://127.0.0.1.example.com/a.zip",
            "ftp://example.com/a.zip",
            "a.zip",
        ] {
            is_on_this_computer(url).unwrap_err();
        }
    }
}
