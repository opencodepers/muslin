//! Small std-only server that stores one Muslin share payload behind a short id.
//!
//! Routes:
//!
//! - `POST /api/share` with JSON `{"payload":"<share link>"}` or `text/plain` raw payload:
//!   returns `201` `{"id":"<id>","url":"<base>/<id>","chars":<n>}`. A payload longer than
//!   64,000 characters is refused with `413`; malformed requests get `400`/`405`/`413`/`415`
//!   with a JSON error body and a plain reason.
//! - `GET /<id>` returns the stored payload as `text/plain`.
//! - `GET /api/share/<id>` returns `{"id":"<id>","payload":"<payload>"}` as JSON.
//! - `GET /health` returns `{"ok":true}`.
//!
//! Short links expire after a TTL (default 7 days, `ServerOptions::ttl`, 0
//! seconds disables) and get `410 Gone` after expiry. Requests are rate limited
//! per client address (default 600 per 60 s, `rate_limit` / `rate_window`) and
//! get `429 Too Many Requests` with `Retry-After` above the limit.
//!
//! Every response carries `access-control-allow-origin: *` so a browser app on another
//! origin can create and fetch links. The server binds loopback (`127.0.0.1:8787`) by default.
//! With `--data-dir DIR` payloads are written to one file per id (atomic temp + rename), so
//! ids survive a restart; without it they live in memory only.

use muslin_core::{
    normalize_share_base, share_short_id, short_link_url, validate_share_payload,
    validate_short_id, ShareCreateRequest, ShareCreateResponse, ShareFetchResponse,
    SHARE_CREATE_ROUTE, SHARE_SERVER_BODY_MAX_BYTES, SHARE_SERVER_DEFAULT_BIND,
};
use serde_json::json;
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Default lifetime of a stored short link.
pub const DEFAULT_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Default request limit per client address and rate window.
pub const DEFAULT_RATE_LIMIT: u32 = 600;
/// Default rate-limit window.
pub const DEFAULT_RATE_WINDOW: Duration = Duration::from_secs(60);

/// Options for [`bind`].
#[derive(Clone, Debug)]
pub struct ServerOptions {
    /// Listen address (`host:port`); empty uses [`SHARE_SERVER_DEFAULT_BIND`].
    pub bind: String,
    /// Public base URL used in returned short links; empty uses the request `Host` header,
    /// else the local listen address with `http://`.
    pub base_url: String,
    /// Optional folder for one payload file per id.
    pub data_dir: Option<PathBuf>,
    /// Lifetime of a stored short link; `None` disables expiry.
    pub ttl: Option<Duration>,
    /// Requests allowed per client address per `rate_window`; 0 disables the limit.
    pub rate_limit: u32,
    /// Window for `rate_limit`.
    pub rate_window: Duration,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            bind: String::new(),
            base_url: String::new(),
            data_dir: None,
            ttl: Some(DEFAULT_TTL),
            rate_limit: DEFAULT_RATE_LIMIT,
            rate_window: DEFAULT_RATE_WINDOW,
        }
    }
}

#[derive(Clone)]
struct Stored {
    payload: String,
    created: SystemTime,
}

/// Result of looking up a short id.
pub enum Lookup {
    /// The payload is stored and not expired.
    Found(String),
    /// The payload was stored but its TTL has passed (and it was removed).
    Expired,
    /// No payload is stored under this id.
    Missing,
}

/// Stored payloads: an in-memory map plus optional files under `data_dir`.
pub struct ShareStore {
    memory: Mutex<HashMap<String, Stored>>,
    data_dir: Option<PathBuf>,
    ttl: Option<Duration>,
}

impl ShareStore {
    /// Create a store; when `data_dir` is set the folder is created if needed.
    pub fn new(data_dir: Option<PathBuf>, ttl: Option<Duration>) -> Result<Self, String> {
        if let Some(dir) = &data_dir {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create data dir {}: {e}", dir.display()))?;
        }
        Ok(Self {
            memory: Mutex::new(HashMap::new()),
            data_dir,
            ttl,
        })
    }

    fn payload_path(&self, id: &str) -> Option<PathBuf> {
        self.data_dir
            .as_ref()
            .map(|dir| dir.join(format!("{id}.txt")))
    }

    fn expired(&self, created: SystemTime) -> bool {
        match self.ttl {
            None => false,
            Some(ttl) => SystemTime::now()
                .duration_since(created)
                .map(|age| age > ttl)
                .unwrap_or(false),
        }
    }

    /// Look up `id`, removing an expired entry (memory and file).
    pub fn lookup(&self, id: &str) -> Lookup {
        if !validate_short_id(id) {
            return Lookup::Missing;
        }
        let hit = self
            .memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned();
        if let Some(stored) = hit {
            if self.expired(stored.created) {
                // Keep a tombstone in memory so repeated fetches also get 410.
                if let Some(path) = self.payload_path(id) {
                    let _ = std::fs::remove_file(path);
                }
                return Lookup::Expired;
            }
            return Lookup::Found(stored.payload);
        }
        if let Some(path) = self.payload_path(id) {
            if let Ok(bytes) = std::fs::read(&path) {
                let created = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or_else(|_| SystemTime::now());
                if self.expired(created) {
                    let _ = std::fs::remove_file(&path);
                    self.memory
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(
                            id.to_owned(),
                            Stored {
                                payload: String::new(),
                                created,
                            },
                        );
                    return Lookup::Expired;
                }
                if let Ok(text) = String::from_utf8(bytes) {
                    if validate_share_payload(&text).is_ok() {
                        self.memory
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(
                                id.to_owned(),
                                Stored {
                                    payload: text.clone(),
                                    created,
                                },
                            );
                        return Lookup::Found(text);
                    }
                }
            }
        }
        Lookup::Missing
    }

    /// Fetch the payload stored under `id`, if any (expired entries return `None`).
    pub fn get(&self, id: &str) -> Option<String> {
        match self.lookup(id) {
            Lookup::Found(payload) => Some(payload),
            Lookup::Expired | Lookup::Missing => None,
        }
    }

    /// Store one validated payload and return its new short id. The same payload gives the
    /// same id while it is stored; a different payload colliding on an id gets the next salt.
    pub fn create(&self, payload: &str) -> Result<String, String> {
        validate_share_payload(payload).map_err(|e| e.to_string())?;
        for attempt in 0..64_u64 {
            let id = share_short_id(payload, attempt);
            match self.lookup(&id) {
                Lookup::Found(existing) if existing != payload => continue,
                Lookup::Found(_) => return Ok(id),
                Lookup::Expired | Lookup::Missing => {
                    if let Some(path) = self.payload_path(&id) {
                        let tmp = path.with_extension("txt.tmp");
                        std::fs::write(&tmp, payload)
                            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
                        std::fs::rename(&tmp, &path)
                            .map_err(|e| format!("cannot store {}: {e}", path.display()))?;
                    }
                    self.memory
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(
                            id.clone(),
                            Stored {
                                payload: payload.to_owned(),
                                created: SystemTime::now(),
                            },
                        );
                    return Ok(id);
                }
            }
        }
        Err("could not allocate a short id for this payload".to_owned())
    }
}

struct RateLimiter {
    limit: u32,
    window: Duration,
    hits: Mutex<HashMap<IpAddr, (Instant, u32)>>,
}

impl RateLimiter {
    fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `Ok(())` when the request may run, or the seconds to wait.
    fn check(&self, ip: IpAddr) -> Result<(), u64> {
        if self.limit == 0 || self.window.is_zero() {
            return Ok(());
        }
        let now = Instant::now();
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        let slot = hits.entry(ip).or_insert((now, 0));
        if now.duration_since(slot.0) >= self.window {
            *slot = (now, 0);
        }
        if slot.1 >= self.limit {
            let elapsed = now.duration_since(slot.0);
            let remaining = self.window.saturating_sub(elapsed);
            return Err(remaining.as_secs().max(1));
        }
        slot.1 += 1;
        Ok(())
    }
}

/// A bound short-link server running its accept loop on a background thread.
pub struct BoundShareServer {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl BoundShareServer {
    /// The address actually bound (`port 0` picks a free port).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Ask the accept loop to stop.
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

impl Drop for BoundShareServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Bind and start the server on a background thread.
pub fn bind(options: ServerOptions) -> Result<BoundShareServer, String> {
    let bind_addr = if options.bind.trim().is_empty() {
        SHARE_SERVER_DEFAULT_BIND.to_owned()
    } else {
        options.bind.trim().to_owned()
    };
    let base_override = if options.base_url.trim().is_empty() {
        None
    } else {
        Some(normalize_share_base(&options.base_url).map_err(|e| e.to_string())?)
    };
    let store = Arc::new(ShareStore::new(options.data_dir.clone(), options.ttl)?);
    let limiter = Arc::new(RateLimiter::new(options.rate_limit, options.rate_window));
    let listener =
        TcpListener::bind(&bind_addr).map_err(|e| format!("cannot listen on {bind_addr}: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("cannot read listen address: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot set non-blocking accept: {e}"))?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = shutdown.clone();
    let join = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    // Accepted sockets can inherit non-blocking mode from the listener on
                    // macOS/BSD (not on Linux), which would make the first read return
                    // WouldBlock before the client's bytes arrive. Always block.
                    let _ = stream.set_nonblocking(false);
                    let store = store.clone();
                    let base = base_override.clone();
                    let limiter = limiter.clone();
                    thread::spawn(move || {
                        handle_connection(stream, store, addr, base, limiter, peer.ip());
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });
    Ok(BoundShareServer {
        addr,
        shutdown,
        join: Some(join),
    })
}

struct Request {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    content_type: String,
    body: String,
    extra_headers: Vec<(String, String)>,
}

fn error_response(status: u16, message: impl Into<String>) -> HttpResponse {
    HttpResponse {
        status,
        content_type: "application/json; charset=utf-8".to_owned(),
        body: json!({ "ok": false, "error": message.into() }).to_string(),
        extra_headers: Vec::new(),
    }
}

fn handle_connection(
    mut stream: TcpStream,
    store: Arc<ShareStore>,
    local_addr: SocketAddr,
    base_override: Option<String>,
    limiter: Arc<RateLimiter>,
    peer_ip: IpAddr,
) {
    let _ = stream.set_read_timeout(Some(REQUEST_READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(REQUEST_READ_TIMEOUT));
    let response = match read_request(&mut stream) {
        Ok(request) => match limiter.check(peer_ip) {
            Ok(()) => route(&request, &store, local_addr, base_override.as_deref()),
            Err(retry_after) => {
                let mut response = error_response(
                    429,
                    format!(
                        "rate limit exceeded: {} requests per {} s from this address",
                        limiter.limit,
                        limiter.window.as_secs().max(1)
                    ),
                );
                response
                    .extra_headers
                    .push(("retry-after".to_owned(), retry_after.to_string()));
                response
            }
        },
        Err(response) => response,
    };
    let _ = write_response(&mut stream, &response);
}

fn read_request(stream: &mut TcpStream) -> Result<Request, HttpResponse> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 4096];
    let deadline = Instant::now() + REQUEST_READ_TIMEOUT;
    let header_end = loop {
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(error_response(
                431,
                format!("request headers are above the {MAX_HEADER_BYTES}-byte limit"),
            ));
        }
        match read_some(stream, &mut chunk, deadline, "request read")? {
            0 => return Err(error_response(400, "empty request")),
            n => buffer.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("").to_owned();
    let version = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() || !version.starts_with("HTTP/") {
        return Err(error_response(400, "malformed request line"));
    }
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let body_start = header_end + 4;
    let mut body = buffer[body_start..].to_vec();
    if let Some(length) = headers.get("content-length") {
        let length: usize = length
            .parse()
            .map_err(|_| error_response(400, "content-length is not a number"))?;
        if length > SHARE_SERVER_BODY_MAX_BYTES {
            return Err(error_response(
                413,
                format!(
                    "request body is {length} bytes, above the {SHARE_SERVER_BODY_MAX_BYTES}-byte limit"
                ),
            ));
        }
        while body.len() < length {
            match read_some(stream, &mut chunk, deadline, "request body read")? {
                0 => break,
                n => body.extend_from_slice(&chunk[..n]),
            }
        }
        body.truncate(length);
    } else {
        body.clear();
    }
    Ok(Request {
        method,
        target,
        headers,
        body,
    })
}

/// Read one chunk from `stream` until `deadline`. Retries `Interrupted`; treats
/// `WouldBlock`/`TimedOut` as a 408 only after the deadline; any other I/O error is a
/// named 400 instead of being mislabelled as a timeout.
fn read_some(
    stream: &mut TcpStream,
    chunk: &mut [u8],
    deadline: Instant,
    what: &str,
) -> Result<usize, HttpResponse> {
    loop {
        match stream.read(chunk) {
            Ok(n) => return Ok(n),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err(error_response(408, format!("{what} timed out")));
                }
                thread::sleep(Duration::from_millis(1));
            }
            Err(err) => {
                return Err(error_response(
                    400,
                    format!("{what} failed: {:?}", err.kind()),
                ));
            }
        }
    }
}

fn route(
    request: &Request,
    store: &ShareStore,
    local_addr: SocketAddr,
    base_override: Option<&str>,
) -> HttpResponse {
    let path = request
        .target
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_owned();
    if request.method == "OPTIONS" {
        return HttpResponse {
            status: 204,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: String::new(),
            extra_headers: vec![("allow".to_owned(), "GET, POST, OPTIONS".to_owned())],
        };
    }
    if path == SHARE_CREATE_ROUTE {
        return if request.method == "POST" {
            create_link(request, store, local_addr, base_override)
        } else {
            method_not_allowed("POST, OPTIONS")
        };
    }
    if let Some(rest) = path.strip_prefix("/api/share/") {
        return if request.method == "GET" {
            fetch_link_json(rest, store)
        } else {
            method_not_allowed("GET, OPTIONS")
        };
    }
    if path == "/health" {
        return if request.method == "GET" {
            HttpResponse {
                status: 200,
                content_type: "application/json; charset=utf-8".to_owned(),
                body: json!({ "ok": true, "service": "muslin-share-server" }).to_string(),
                extra_headers: Vec::new(),
            }
        } else {
            method_not_allowed("GET, OPTIONS")
        };
    }
    if path == "/" {
        return if request.method == "GET" {
            HttpResponse {
                status: 200,
                content_type: "application/json; charset=utf-8".to_owned(),
                body: json!({
                    "ok": true,
                    "service": "muslin-share-server",
                    "routes": {
                        "create": "POST /api/share {\"payload\": \"<share link>\"}",
                        "fetch": "GET /<id> (text/plain payload), GET /api/share/<id> (JSON)"
                    }
                })
                .to_string(),
                extra_headers: Vec::new(),
            }
        } else {
            method_not_allowed("GET, OPTIONS")
        };
    }
    let id = path.strip_prefix('/').unwrap_or("");
    if id.is_empty() || id.contains('/') {
        return error_response(404, format!("no route for {path}"));
    }
    if request.method != "GET" {
        return method_not_allowed("GET, OPTIONS");
    }
    if !validate_short_id(id) {
        return error_response(
            400,
            "invalid short id: use 4 to 32 ASCII letters, digits, '_' or '-'",
        );
    }
    match store.lookup(id) {
        Lookup::Found(payload) => HttpResponse {
            status: 200,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: payload,
            extra_headers: Vec::new(),
        },
        Lookup::Expired => error_response(410, format!("share link under '{id}' has expired")),
        Lookup::Missing => error_response(404, format!("no share link stored under '{id}'")),
    }
}

fn method_not_allowed(allow: &str) -> HttpResponse {
    HttpResponse {
        status: 405,
        content_type: "application/json; charset=utf-8".to_owned(),
        body: json!({ "ok": false, "error": format!("method not allowed; use {allow}") })
            .to_string(),
        extra_headers: vec![("allow".to_owned(), allow.to_owned())],
    }
}

fn create_link(
    request: &Request,
    store: &ShareStore,
    local_addr: SocketAddr,
    base_override: Option<&str>,
) -> HttpResponse {
    let content_type = request
        .headers
        .get("content-type")
        .map(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    let payload = if content_type == "application/json" {
        let parsed: std::result::Result<ShareCreateRequest, _> =
            serde_json::from_slice(&request.body);
        match parsed {
            Ok(body) => body.payload,
            Err(err) => {
                return error_response(
                    400,
                    format!(
                        "invalid JSON body: {err} (expected {{\"payload\": \"<share link>\"}})"
                    ),
                )
            }
        }
    } else if content_type.is_empty() || content_type == "text/plain" {
        match String::from_utf8(request.body.clone()) {
            Ok(text) => text,
            Err(_) => return error_response(400, "text/plain body is not UTF-8"),
        }
    } else {
        return error_response(
            415,
            format!(
                "unsupported content type '{content_type}'; use application/json or text/plain"
            ),
        );
    };
    let chars = match validate_share_payload(&payload) {
        Ok(chars) => chars,
        Err(err) => {
            let message = err.to_string();
            let status = if message.contains("character cap") {
                413
            } else {
                400
            };
            return error_response(status, message);
        }
    };
    let base = match base_override {
        Some(base) => base.to_owned(),
        None => request
            .headers
            .get("host")
            .and_then(|host| normalize_share_base(&format!("http://{}", host.trim())).ok())
            .unwrap_or_else(|| format!("http://{local_addr}")),
    };
    let id = match store.create(&payload) {
        Ok(id) => id,
        Err(err) => return error_response(500, err),
    };
    let url = match short_link_url(&base, &id) {
        Ok(url) => url,
        Err(err) => return error_response(500, err.to_string()),
    };
    let body = ShareCreateResponse { id, url, chars };
    HttpResponse {
        status: 201,
        content_type: "application/json; charset=utf-8".to_owned(),
        body: serde_json::to_string(&body).unwrap_or_else(|_| "{}".to_owned()),
        extra_headers: Vec::new(),
    }
}

fn fetch_link_json(id: &str, store: &ShareStore) -> HttpResponse {
    if !validate_short_id(id) {
        return error_response(
            400,
            "invalid short id: use 4 to 32 ASCII letters, digits, '_' or '-'",
        );
    }
    match store.lookup(id) {
        Lookup::Found(payload) => HttpResponse {
            status: 200,
            content_type: "application/json; charset=utf-8".to_owned(),
            body: serde_json::to_string(&ShareFetchResponse {
                id: id.to_owned(),
                payload,
            })
            .unwrap_or_else(|_| "{}".to_owned()),
            extra_headers: Vec::new(),
        },
        Lookup::Expired => error_response(410, format!("share link under '{id}' has expired")),
        Lookup::Missing => error_response(404, format!("no share link stored under '{id}'")),
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        410 => "Gone",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn write_response(stream: &mut TcpStream, response: &HttpResponse) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\ncache-control: no-store\r\nx-content-type-options: nosniff\r\naccess-control-allow-origin: *\r\naccess-control-allow-methods: GET, POST, OPTIONS\r\naccess-control-allow-headers: content-type\r\naccess-control-max-age: 600\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type,
        response.body.len()
    );
    for (name, value) in &response.extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}
