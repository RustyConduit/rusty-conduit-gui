//! `conduit-blocklists` — one HTTPS GET from `raw.githubusercontent.com`.
//!
//! The connection is direct, never through one of the app's own Proxies. TLS is checked against
//! the OS trust store, redirects are errors, and nothing that identifies the user is sent.
//! Error texts are short sentences without a final period, for the UI.

use std::future::Future;
use std::io::Read;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use flate2::read::MultiGzDecoder;
use http_body_util::{BodyExt, Empty};
use hyper::body::Bytes;
use hyper::header::{
    HeaderValue, ACCEPT_ENCODING, CONTENT_ENCODING, ETAG, HOST, IF_NONE_MATCH, USER_AGENT,
};
use hyper::{Request, StatusCode};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use rustls::ClientConfig;
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

/// Most bytes one list may have, both as sent and after decompression.
pub const MAX_LIST_SIZE: usize = 64 * 1024 * 1024;

const GITHUB_HOST: &str = "raw.githubusercontent.com";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const LIST_TIMEOUT: Duration = Duration::from_secs(5 * 60);

const UNREACHABLE: &str = "Could not reach GitHub";
const INTERRUPTED: &str = "The download from GitHub was interrupted";
const TOO_LARGE: &str = "The downloaded list is too large";
const UNREADABLE: &str = "The downloaded list could not be read";

/// The answer to one download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// The list still has the etag that was sent; `text` is empty.
    pub not_modified: bool,
    pub etag: Option<String>,
    pub text: String,
}

/// Downloads a list by its catalogue path. Object-safe so tests can replace the network.
pub trait Fetch: Send + Sync {
    /// The error is a short sentence without a final period, ready to show to the user.
    fn fetch<'a>(
        &'a self,
        path: &'a str,
        etag: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = Result<Download, String>> + Send + 'a>>;
}

/// Downloads from `https://raw.githubusercontent.com/`.
pub struct GithubFetch;

impl Fetch for GithubFetch {
    fn fetch<'a>(
        &'a self,
        path: &'a str,
        etag: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = Result<Download, String>> + Send + 'a>> {
        Box::pin(async move {
            let download = async {
                let stream = timeout(CONNECT_TIMEOUT, connect())
                    .await
                    .map_err(|_| UNREACHABLE.to_string())??;
                request(stream, path, etag, MAX_LIST_SIZE).await
            };
            timeout(LIST_TIMEOUT, download)
                .await
                .map_err(|_| "The download from GitHub took too long".to_string())?
        })
    }
}

/// Open a verified TLS connection to GitHub.
async fn connect() -> Result<TlsStream<TcpStream>, String> {
    let insecure = |_| "Could not make a secure connection to GitHub".to_string();
    // Deprecated only for its lack of post-quantum key exchange; the alternative is a C library.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(|builder| builder.with_platform_verifier())
        .map_err(insecure)?
        .with_no_client_auth();
    let tcp =
        TcpStream::connect((GITHUB_HOST, 443)).await.map_err(|_| UNREACHABLE.to_string())?;
    TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from(GITHUB_HOST).expect("a valid host name"), tcp)
        .await
        .map_err(|_| "Could not make a secure connection to GitHub".to_string())
}

/// Send one GET over `stream` and read the answer, holding at most `limit` bytes of it.
async fn request<S>(
    stream: S,
    path: &str,
    etag: Option<&str>,
    limit: usize,
) -> Result<Download, String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // An etag that is not a valid header value can only come from a damaged state file.
    let etag = etag.and_then(|etag| HeaderValue::from_str(etag).ok());
    let mut builder = Request::get(format!("/{path}"))
        .header(HOST, GITHUB_HOST)
        .header(USER_AGENT, "rusty-conduit-gui")
        .header(ACCEPT_ENCODING, "gzip");
    if let Some(etag) = &etag {
        builder = builder.header(IF_NONE_MATCH, etag);
    }
    let request = builder
        .body(Empty::<Bytes>::new())
        .map_err(|_| "The list's address is not valid".to_string())?;

    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| INTERRUPTED.to_string())?;
    let exchange = async move {
        let response =
            sender.send_request(request).await.map_err(|_| INTERRUPTED.to_string())?;
        let status = response.status();
        let header = |name| {
            response.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string)
        };
        let new_etag = header(ETAG);
        if status == StatusCode::NOT_MODIFIED && etag.is_some() {
            return Ok(Download { not_modified: true, etag: new_etag, text: String::new() });
        }
        if status != StatusCode::OK {
            return Err(format!("GitHub answered with error {}", status.as_u16()));
        }
        let encoding = header(CONTENT_ENCODING);

        let mut body = response.into_body();
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|_| INTERRUPTED.to_string())?;
            if let Some(data) = frame.data_ref() {
                if bytes.len() + data.len() > limit {
                    return Err(TOO_LARGE.to_string());
                }
                bytes.extend_from_slice(data);
            }
        }
        // Up to 64 MiB of decompression is too much work for an async thread.
        let text = tokio::task::spawn_blocking(move || decode(bytes, encoding.as_deref(), limit))
            .await
            .map_err(|_| UNREADABLE.to_string())??;
        Ok(Download { not_modified: false, etag: new_etag, text })
    };

    // The connection only makes progress while it is polled, and dropping it closes it.
    tokio::pin!(exchange);
    tokio::select! {
        result = &mut exchange => result,
        _ = connection => exchange.await,
    }
}

/// Undo the content encoding, stopping at `limit` bytes so a small body cannot fill the memory.
fn decode(bytes: Vec<u8>, encoding: Option<&str>, limit: usize) -> Result<String, String> {
    let plain = match encoding.map(str::to_ascii_lowercase).as_deref() {
        None | Some("identity") => bytes,
        Some("gzip") => {
            let mut plain = Vec::new();
            MultiGzDecoder::new(bytes.as_slice())
                .take(limit as u64 + 1)
                .read_to_end(&mut plain)
                .map_err(|_| UNREADABLE.to_string())?;
            if plain.len() > limit {
                return Err(TOO_LARGE.to_string());
            }
            plain
        }
        Some(_) => return Err(UNREADABLE.to_string()),
    };
    Ok(String::from_utf8(plain)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Answer one request with `head` and `body`; returns the result and the request's text.
    async fn exchange(
        head: &str,
        body: &[u8],
        etag: Option<&str>,
        limit: usize,
    ) -> (Result<Download, String>, String) {
        let (client, mut server) = tokio::io::duplex(64 * 1024);
        let mut answer =
            format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        answer.extend_from_slice(body);
        let serve = async move {
            let mut seen = Vec::new();
            while !seen.ends_with(b"\r\n\r\n") {
                seen.push(server.read_u8().await.unwrap());
            }
            // The client may hang up early, for example on an error status.
            let _ = server.write_all(&answer).await;
            String::from_utf8(seen).unwrap().to_ascii_lowercase()
        };
        tokio::join!(request(client, "owner/repo/list.txt", etag, limit), serve)
    }

    fn gzip(text: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(text).unwrap();
        encoder.finish().unwrap()
    }

    #[tokio::test]
    async fn ok_with_gzip() {
        let head = "200 OK\r\nContent-Encoding: gzip\r\nETag: \"abc\"";
        let (result, seen) = exchange(head, &gzip(b"ads.example\n"), None, 1000).await;
        assert_eq!(
            result.unwrap(),
            Download {
                not_modified: false,
                etag: Some("\"abc\"".into()),
                text: "ads.example\n".into()
            }
        );
        assert!(seen.starts_with("get /owner/repo/list.txt http/1.1\r\n"), "{seen}");
        assert!(seen.contains("\r\nhost: raw.githubusercontent.com\r\n"), "{seen}");
        assert!(seen.contains("\r\nuser-agent: rusty-conduit-gui\r\n"), "{seen}");
        assert!(seen.contains("\r\naccept-encoding: gzip\r\n"), "{seen}");
        assert!(!seen.contains("if-none-match") && !seen.contains("cookie"), "{seen}");
    }

    #[tokio::test]
    async fn ok_without_gzip() {
        let (result, _) = exchange("200 OK", b"ads.example\n", None, 1000).await;
        let expected =
            Download { not_modified: false, etag: None, text: "ads.example\n".into() };
        assert_eq!(result.unwrap(), expected);
    }

    #[tokio::test]
    async fn not_modified_sends_the_etag() {
        let head = "304 Not Modified\r\nETag: \"abc\"";
        let (result, seen) = exchange(head, b"", Some("\"abc\""), 1000).await;
        let result = result.unwrap();
        assert!(result.not_modified && result.text.is_empty());
        assert!(seen.contains("\r\nif-none-match: \"abc\"\r\n"), "{seen}");

        // Without an etag there is no copy it could refer to.
        let (result, _) = exchange(head, b"", None, 1000).await;
        assert_eq!(result.unwrap_err(), "GitHub answered with error 304");
    }

    #[tokio::test]
    async fn other_statuses_are_errors() {
        let (result, _) = exchange("404 Not Found", b"nope", None, 1000).await;
        assert_eq!(result.unwrap_err(), "GitHub answered with error 404");
        let head = "301 Moved Permanently\r\nLocation: https://elsewhere.example/";
        let (result, _) = exchange(head, b"", None, 1000).await;
        assert_eq!(result.unwrap_err(), "GitHub answered with error 301");
    }

    #[tokio::test]
    async fn too_large_a_body_is_an_error() {
        let (result, _) = exchange("200 OK", &[b'a'; 1000], None, 1000).await;
        assert_eq!(result.unwrap().text.len(), 1000);
        let (result, _) = exchange("200 OK", &[b'a'; 1001], None, 1000).await;
        assert_eq!(result.unwrap_err(), TOO_LARGE);
    }

    #[tokio::test]
    async fn a_gzip_bomb_is_an_error() {
        let bomb = gzip(&vec![0; 100_000]);
        assert!(bomb.len() < 1000);
        let (result, _) = exchange("200 OK\r\nContent-Encoding: gzip", &bomb, None, 1000).await;
        assert_eq!(result.unwrap_err(), TOO_LARGE);
    }

    #[tokio::test]
    async fn damaged_or_unknown_encodings_are_errors() {
        let mut cut = gzip(b"ads.example\n");
        cut.truncate(cut.len() - 6);
        let (result, _) = exchange("200 OK\r\nContent-Encoding: gzip", &cut, None, 1000).await;
        assert_eq!(result.unwrap_err(), UNREADABLE);
        let (result, _) = exchange("200 OK\r\nContent-Encoding: br", b"x", None, 1000).await;
        assert_eq!(result.unwrap_err(), UNREADABLE);
    }
}
