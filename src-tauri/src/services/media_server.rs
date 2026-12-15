//! Loopback media server for the embedded video player.
//!
//! Why: WebKitGTK's media player cannot load from app-registered schemes (`asset://` fails with
//! MEDIA_ERR_SRC_NOT_SUPPORTED, `blob:` stalls), but plays plain HTTP (verified 2026-12-09).
//!
//! Rules: bound to 127.0.0.1 on a random port; serves only files that Rust validated and
//! registered under a random 128-bit token (`/media/<token>`); GET and HEAD only; Range support for
//! seeking; the Host header must name this exact address (blocks DNS rebinding from web pages);
//! no directory listing, no other paths.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

/// Started once, when Studio starts, so its exact origin can go into the app's Content Security
/// Policy (`services::csp`). If it could not start, previews report that error; it is not retried
/// on another port, which the policy would not allow anyway.
pub struct MediaServer {
    state: Result<Running, String>,
}

struct Running {
    port: u16,
    files: Arc<Mutex<HashMap<String, PathBuf>>>,
}

/// A random 128-bit id as 32 hex digits.
pub(crate) fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("no randomness: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

impl MediaServer {
    /// Binds 127.0.0.1 on a free port and starts serving.
    pub fn start() -> Self {
        Self { state: start() }
    }

    /// `http://127.0.0.1:<port>`, or `None` if the server did not start.
    pub fn origin(&self) -> Option<String> {
        self.state
            .as_ref()
            .ok()
            .map(|r| format!("http://127.0.0.1:{}", r.port))
    }

    /// Registers a validated file and returns its URL. The same file keeps its token for the
    /// session.
    pub fn url_for(&self, path: &Path) -> Result<String, String> {
        let running = self.state.as_ref().map_err(Clone::clone)?;
        let mut files = running
            .files
            .lock()
            .map_err(|_| "media server lock".to_string())?;
        let existing = files
            .iter()
            .find(|(_, p)| p.as_path() == path)
            .map(|(t, _)| t.clone());
        let t = match existing {
            Some(t) => t,
            None => {
                let t = token()?;
                files.insert(t.clone(), path.to_path_buf());
                t
            }
        };
        Ok(format!("http://127.0.0.1:{}/media/{t}", running.port))
    }
}

fn start() -> Result<Running, String> {
    let server = Server::http("127.0.0.1:0")
        .map_err(|e| format!("could not start the media server: {e}"))?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or("media server has no address")?;
    let files: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
    let shared = files.clone();
    std::thread::Builder::new()
        .name("media-server".into())
        .spawn(move || {
            for request in server.incoming_requests() {
                let files = shared.clone();
                std::thread::spawn(move || handle(request, &files, port));
            }
        })
        .map_err(|e| format!("could not start the media server: {e}"))?;
    Ok(Running { port, files })
}

/// Media type by extension (the file was validated before it was registered).
pub fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

fn plain(code: u16, text: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(text).with_status_code(StatusCode(code))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static header")
}

/// Parses "bytes=a-b", "bytes=a-" and "bytes=-n" for a file of `len` bytes.
pub fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (s, "") => (s.parse().ok()?, len - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len - 1)),
    };
    (start <= end && start < len).then_some((start, end))
}

fn handle(request: Request, files: &Mutex<HashMap<String, PathBuf>>, port: u16) {
    let host_ok = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .is_some_and(|h| h.value.as_str() == format!("127.0.0.1:{port}"));
    if !host_ok {
        let _ = request.respond(plain(403, "forbidden"));
        return;
    }
    let head = match request.method() {
        Method::Get => false,
        Method::Head => true,
        _ => {
            let _ = request.respond(plain(405, "method not allowed"));
            return;
        }
    };
    let path = request
        .url()
        .strip_prefix("/media/")
        .filter(|t| t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit()))
        .and_then(|t| files.lock().ok()?.get(t).cloned());
    let Some(path) = path else {
        let _ = request.respond(plain(404, "not found"));
        return;
    };
    let Ok(mut file) = File::open(&path) else {
        let _ = request.respond(plain(404, "not found"));
        return;
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());
    let (status, start, end) = match range.as_deref() {
        None => (200, 0, len.saturating_sub(1)),
        Some(r) => match parse_range(r, len) {
            Some((s, e)) => (206, s, e),
            None => {
                let resp = plain(416, "range not satisfiable")
                    .with_header(header("Content-Range", &format!("bytes */{len}")));
                let _ = request.respond(resp);
                return;
            }
        },
    };
    let count = if len == 0 { 0 } else { end - start + 1 };
    if file.seek(SeekFrom::Start(start)).is_err() {
        let _ = request.respond(plain(500, "read error"));
        return;
    }
    let mut headers = vec![
        header("Content-Type", content_type(&path)),
        header("X-Content-Type-Options", "nosniff"),
        // An SVG opened on its own must not run scripts or load anything.
        header(
            "Content-Security-Policy",
            "default-src 'none'; img-src data:; style-src 'unsafe-inline'; sandbox",
        ),
        header("Accept-Ranges", "bytes"),
        header("Cache-Control", "no-store"),
    ];
    if status == 206 {
        headers.push(header(
            "Content-Range",
            &format!("bytes {start}-{end}/{len}"),
        ));
    }
    let body: Box<dyn Read + Send> = if head {
        Box::new(std::io::empty())
    } else {
        Box::new(file.take(count))
    };
    let response = Response::new(
        StatusCode(status),
        headers,
        body,
        Some(count as usize),
        None,
    );
    let _ = request.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    /// Minimal HTTP client: returns (status line, headers+body as text bytes).
    fn http(port: u16, raw: &str) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let text = String::from_utf8_lossy(&out).to_string();
        let status = text.lines().next().unwrap_or("").to_string();
        let body_at = out
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|i| i + 4)
            .unwrap_or(out.len());
        (status, out[body_at..].to_vec())
    }

    fn setup() -> (tempfile::TempDir, MediaServer, String, u16, String) {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("video.mp4");
        std::fs::write(&file, b"0123456789abcdef").unwrap();
        let server = MediaServer::start();
        let url = server.url_for(&file).unwrap();
        let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, path) = rest.split_once('/').unwrap();
        let port: u16 = port.parse().unwrap();
        (t, server, url.clone(), port, format!("/{path}"))
    }

    #[test]
    fn serves_a_registered_file_with_ranges() {
        let (_t, server, url, port, path) = setup();
        let host = format!("Host: 127.0.0.1:{port}");
        let (status, body) = http(
            port,
            &format!("GET {path} HTTP/1.1\r\n{host}\r\nConnection: close\r\n\r\n"),
        );
        assert!(status.contains("200"), "{status}");
        assert_eq!(body, b"0123456789abcdef");
        let (status, body) = http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\n{host}\r\nRange: bytes=4-7\r\nConnection: close\r\n\r\n"
            ),
        );
        assert!(status.contains("206"), "{status}");
        assert_eq!(body, b"4567");
        let (status, body) = http(
            port,
            &format!("HEAD {path} HTTP/1.1\r\n{host}\r\nConnection: close\r\n\r\n"),
        );
        assert!(status.contains("200"));
        assert!(body.is_empty());
        // The same file keeps its URL.
        let file = _t.path().join("video.mp4");
        assert_eq!(server.url_for(&file).unwrap(), url);
    }

    #[test]
    fn refuses_everything_else() {
        let (_t, _server, _url, port, path) = setup();
        let host = format!("Host: 127.0.0.1:{port}");
        let get = |p: &str, h: &str, extra: &str| {
            http(
                port,
                &format!("GET {p} HTTP/1.1\r\n{h}\r\n{extra}Connection: close\r\n\r\n"),
            )
            .0
        };
        assert!(
            get("/media/00000000000000000000000000000000", &host, "").contains("404"),
            "unknown token"
        );
        assert!(
            get("/media/../../etc/passwd", &host, "").contains("404"),
            "traversal"
        );
        assert!(get("/", &host, "").contains("404"), "no listing");
        assert!(
            get(&path, "Host: evil.example:80", "").contains("403"),
            "DNS rebinding"
        );
        assert!(get(&path, "Host: localhost", "").contains("403"));
        assert!(get(&path, &host, "Range: bytes=99-\r\n").contains("416"));
        let post = http(
            port,
            &format!(
                "POST {path} HTTP/1.1\r\n{host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        )
        .0;
        assert!(post.contains("405"), "{post}");
    }

    #[test]
    fn parses_byte_ranges() {
        assert_eq!(parse_range("bytes=0-0", 10), Some((0, 0)));
        assert_eq!(parse_range("bytes=5-", 10), Some((5, 9)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(parse_range("bytes=2-100", 10), Some((2, 9)));
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(parse_range("bytes=5-2", 10), None);
        assert_eq!(parse_range("bytes=0-1,4-5", 10), None);
        assert_eq!(parse_range("items=0-1", 10), None);
    }
}
