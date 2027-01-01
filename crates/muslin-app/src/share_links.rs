//! Short share links and link history for the desktop editor.
//!
//! The desktop uses the same short-link server as the browser (`muslin-share-server`,
//! `muslin_core::share_link`): `POST <base>/api/share` stores one long share payload behind a
//! short id and `GET <base>/<id>` returns it. The base URL comes from the field in the Run
//! link dialog, else the `MUSLIN_SHARE_BASE` environment variable. With no base URL
//! configured, or when the server cannot be reached, the long `#run=v3p.` link stays the
//! fallback and nothing breaks.
//!
//! The client speaks plain `http://` only (a small std TcpStream request; no TLS stack is
//! bundled), so `https://` base URLs are refused with a clear message. Link history is kept in
//! `~/.muslin/share_history.json` (override with `MUSLIN_SHARE_HISTORY_FILE`) with the same
//! entry shape and trimming as the browser localStorage history.

use muslin_core::share_link::{
    normalize_share_base, parse_short_link_url, push_share_history, short_link_url,
    validate_share_payload, ShareCreateRequest, ShareCreateResponse, ShareHistoryEntry,
    SHARE_BASE_ENV, SHARE_CREATE_ROUTE,
};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Environment variable that overrides the desktop history file path.
pub const SHARE_HISTORY_FILE_ENV: &str = "MUSLIN_SHARE_HISTORY_FILE";
/// Environment variable that overrides the desktop saved base URL file path.
pub const SHARE_BASE_FILE_ENV: &str = "MUSLIN_SHARE_BASE_FILE";
/// Request timeout for short-link server calls.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);
/// Largest response body accepted from the short-link server, in bytes.
const RESPONSE_MAX_BYTES: usize = 2 * 1024 * 1024;

fn home_muslin_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".muslin")
}

/// Path of the saved base URL file (`MUSLIN_SHARE_BASE_FILE`, else `~/.muslin/share_base`).
pub fn share_base_file_path() -> PathBuf {
    if let Some(path) = std::env::var_os(SHARE_BASE_FILE_ENV) {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    home_muslin_dir().join("share_base")
}

/// Path of the link history file (`MUSLIN_SHARE_HISTORY_FILE`, else
/// `~/.muslin/share_history.json`).
pub fn history_file_path() -> PathBuf {
    if let Some(path) = std::env::var_os(SHARE_HISTORY_FILE_ENV) {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    home_muslin_dir().join("share_history.json")
}

/// The configured short-link server base URL: the `MUSLIN_SHARE_BASE` environment variable
/// when set and non-empty, else the saved base URL file, else empty (no server configured).
pub fn load_share_base() -> String {
    if let Ok(value) = std::env::var(SHARE_BASE_ENV) {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    read_base_file(&share_base_file_path())
}

/// Read a saved base URL from one file (empty when missing).
pub fn read_base_file(path: &Path) -> String {
    std::fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Validate and save a base URL to one file. An empty value removes the file and returns
/// `Ok("")`.
pub fn write_base_file(path: &Path, base: &str) -> Result<String, String> {
    let trimmed = base.trim();
    if trimmed.is_empty() {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("cannot clear {}: {err}", path.display())),
        }
        return Ok(String::new());
    }
    let normalized = normalize_share_base(trimmed).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, format!("{normalized}\n"))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(normalized)
}

/// Save (or clear) the configured base URL file. Returns the normalised value.
pub fn save_share_base(base: &str) -> Result<String, String> {
    write_base_file(&share_base_file_path(), base)
}

/// Load the link history from one file (empty on a missing or malformed file).
pub fn read_history_file(path: &Path) -> Vec<ShareHistoryEntry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ShareHistoryEntry>>(&text).unwrap_or_default()
}

/// Write the link history to one file (atomic temp + rename).
pub fn write_history_file(path: &Path, entries: &[ShareHistoryEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("cannot serialize history: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot store {}: {e}", path.display()))
}

/// Load the link history (`~/.muslin/share_history.json` or the override).
pub fn load_history() -> Vec<ShareHistoryEntry> {
    read_history_file(&history_file_path())
}

/// Add one entry to the link history file with the shared trimming rules.
pub fn add_history(entry: ShareHistoryEntry) -> Result<Vec<ShareHistoryEntry>, String> {
    let path = history_file_path();
    let mut entries = read_history_file(&path);
    push_share_history(&mut entries, entry);
    write_history_file(&path, &entries)?;
    Ok(entries)
}

/// Clear the link history file.
pub fn clear_history() -> Result<(), String> {
    let path = history_file_path();
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("cannot clear {}: {err}", path.display())),
    }
}

/// Current time in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Build one history entry with the current time.
#[allow(clippy::too_many_arguments)]
pub fn history_entry(
    kind: &str,
    url: &str,
    short: bool,
    base: &str,
    id: &str,
    template: &str,
    payload_chars: usize,
    label: &str,
) -> ShareHistoryEntry {
    ShareHistoryEntry {
        id: id.to_owned(),
        kind: kind.to_owned(),
        url: url.to_owned(),
        short,
        base: base.to_owned(),
        template: template.to_owned(),
        chars: url.chars().count(),
        payload_chars,
        created_at_ms: now_ms(),
        label: label.to_owned(),
    }
}

struct HttpBase {
    host: String,
    port: u16,
    path_prefix: String,
}

fn parse_http_base(base: &str) -> Result<HttpBase, String> {
    let normalized = normalize_share_base(base).map_err(|e| e.to_string())?;
    if normalized.to_ascii_lowercase().starts_with("https://") {
        return Err(
            "short-link server base URL uses https://, but the desktop client only speaks plain http:// (no TLS stack is bundled); use an http:// base URL or the browser app"
                .to_owned(),
        );
    }
    let rest = &normalized["http://".len()..];
    let (host_port, path_prefix) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{}", path.trim_end_matches('/'))),
        None => (rest, String::new()),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (
            host.to_owned(),
            port.parse::<u16>()
                .map_err(|_| format!("short-link server base URL port '{port}' is not a number"))?,
        ),
        None => (host_port.to_owned(), 80),
    };
    if host.is_empty() {
        return Err("short-link server base URL has no host".to_owned());
    }
    Ok(HttpBase {
        host,
        port,
        path_prefix,
    })
}

/// One plain-HTTP request to the short-link server. Returns (status, content type, body).
pub fn http_request(
    base: &str,
    method: &str,
    route: &str,
    body: Option<&str>,
    content_type: Option<&str>,
) -> Result<(u16, String, String), String> {
    use std::io::{Read, Write};
    let parts = parse_http_base(base)?;
    let addr_text = format!("{}:{}", parts.host, parts.port);
    let addr = addr_text
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve short-link server '{addr_text}': {e}"))?
        .next()
        .ok_or_else(|| format!("cannot resolve short-link server '{addr_text}'"))?;
    let mut stream = TcpStream::connect_timeout(&addr, REQUEST_TIMEOUT)
        .map_err(|e| format!("cannot reach short-link server {addr_text}: {e}"))?;
    let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
    let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
    let path = format!("{}{}", parts.path_prefix, route);
    let host_header = if parts.port == 80 {
        parts.host.clone()
    } else {
        format!("{}:{}", parts.host, parts.port)
    };
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n"
    );
    if let Some(content_type) = content_type {
        request.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    if let Some(body) = body {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    if let Some(body) = body {
        request.push_str(body);
    }
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("cannot send request to {addr_text}: {e}"))?;
    let _ = stream.flush();
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() > RESPONSE_MAX_BYTES {
                    return Err(format!(
                        "short-link server response is larger than {RESPONSE_MAX_BYTES} bytes"
                    ));
                }
            }
            Err(err) => {
                return Err(format!("cannot read response from {addr_text}: {err}"));
            }
        }
    }
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "short-link server sent a malformed response (no header end)".to_owned())?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("short-link server sent a malformed status line '{status_line}'"))?;
    let mut content_type = String::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-type") {
                content_type = value.trim().to_owned();
            }
        }
    }
    Ok((status, content_type, body.to_owned()))
}

/// Store one long share link behind a short id (`POST <base>/api/share`).
/// With an empty base URL this returns an error naming the offline fallback; the caller keeps
/// the long link.
pub fn create_short_link(base: &str, long_link: &str) -> Result<ShareCreateResponse, String> {
    let base_norm = normalize_share_base(base).map_err(|e| e.to_string())?;
    validate_share_payload(long_link).map_err(|e| e.to_string())?;
    let body = serde_json::to_string(&ShareCreateRequest {
        payload: long_link.to_owned(),
    })
    .map_err(|e| format!("cannot serialize share request: {e}"))?;
    let (status, _content_type, response) = http_request(
        &base_norm,
        "POST",
        SHARE_CREATE_ROUTE,
        Some(&body),
        Some("application/json"),
    )?;
    if status != 201 && status != 200 {
        let reason = serde_json::from_str::<serde_json::Value>(&response)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
            .unwrap_or_else(|| response.trim().to_owned());
        return Err(format!(
            "short-link server refused the link (HTTP {status}): {reason}"
        ));
    }
    let parsed: ShareCreateResponse = serde_json::from_str(&response)
        .map_err(|e| format!("short-link server sent an unexpected response: {e}"))?;
    if !muslin_core::validate_short_id(&parsed.id) {
        return Err("short-link server returned an invalid short id".to_owned());
    }
    let url = short_link_url(&base_norm, &parsed.id).map_err(|e| e.to_string())?;
    Ok(ShareCreateResponse {
        id: parsed.id,
        url,
        chars: long_link.chars().count(),
    })
}

/// Fetch the long payload stored behind a short id (`GET <base>/<id>`).
pub fn fetch_short_payload(base: &str, id: &str) -> Result<String, String> {
    let base_norm = normalize_share_base(base).map_err(|e| e.to_string())?;
    if !muslin_core::validate_short_id(id) {
        return Err(format!("'{id}' is not a valid short id"));
    }
    let route = format!("/{id}");
    let (status, _content_type, payload) = http_request(&base_norm, "GET", &route, None, None)?;
    if status != 200 {
        let reason = serde_json::from_str::<serde_json::Value>(&payload)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
            .unwrap_or_else(|| payload.trim().to_owned());
        return Err(format!(
            "short-link server returned HTTP {status}: {reason}"
        ));
    }
    if payload.trim().is_empty() {
        return Err("short-link server returned an empty payload".to_owned());
    }
    Ok(payload)
}

/// Resolve pasted input to a long share link: a short URL (`http(s)://host[:port]/<id>`) is
/// fetched from its server, anything else is returned unchanged.
pub fn resolve_short_link(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    match parse_short_link_url(trimmed) {
        Some((base, id)) => fetch_short_payload(&base, &id),
        None => Ok(trimmed.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "muslin-share-links-{tag}-{}.json",
            std::process::id()
        ))
    }

    #[test]
    fn base_and_history_files_round_trip_and_trim() {
        let base_path = temp_file("base");
        let _ = std::fs::remove_file(&base_path);
        assert_eq!(read_base_file(&base_path), "");
        assert_eq!(
            write_base_file(&base_path, " http://127.0.0.1:8787/ ").unwrap(),
            "http://127.0.0.1:8787"
        );
        assert_eq!(read_base_file(&base_path), "http://127.0.0.1:8787");
        assert!(write_base_file(&base_path, "ftp://nope").is_err());
        assert_eq!(read_base_file(&base_path), "http://127.0.0.1:8787");
        assert_eq!(write_base_file(&base_path, "").unwrap(), "");
        assert_eq!(read_base_file(&base_path), "");
        let _ = std::fs::remove_file(&base_path);

        let history_path = temp_file("history");
        let _ = std::fs::remove_file(&history_path);
        assert!(read_history_file(&history_path).is_empty());
        let mut entries = Vec::new();
        push_share_history(
            &mut entries,
            history_entry(
                "run",
                "http://127.0.0.1:8787/abcd1234efghi",
                true,
                "http://127.0.0.1:8787",
                "abcd1234efghi",
                "tshirt",
                36_000,
                "60 steps",
            ),
        );
        push_share_history(
            &mut entries,
            history_entry(
                "run",
                &format!("http://example.test/#run=v3p.{}", "A".repeat(500)),
                false,
                "",
                "",
                "tshirt",
                520,
                "long link",
            ),
        );
        write_history_file(&history_path, &entries).unwrap();
        let loaded = read_history_file(&history_path);
        assert_eq!(loaded, entries);
        assert!(!loaded[0].short);
        assert!(loaded[1].short);
        assert!(loaded[1].summary().contains("short run link"));
        let _ = std::fs::remove_file(&history_path);
    }

    #[test]
    #[ignore = "measurement: run with --ignored --nocapture and record the printed lines"]
    fn measure_desktop_short_link_round_trip() {
        let server = muslin_share_server::bind(muslin_share_server::ServerOptions {
            bind: "127.0.0.1:0".to_owned(),
            ..muslin_share_server::ServerOptions::default()
        })
        .expect("bind server");
        let base = format!("http://{}", server.addr());
        let long_link = format!("http://app.example/muslin/#run=v5z.{}", "A".repeat(36_000));
        let warm = create_short_link(&base, &long_link).expect("warm-up create");
        let mut post = Vec::new();
        let mut get = Vec::new();
        for _ in 0..30 {
            let t0 = std::time::Instant::now();
            let created = create_short_link(&base, &long_link).expect("create");
            post.push(t0.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(created.id, warm.id);
        }
        for _ in 0..30 {
            let t0 = std::time::Instant::now();
            let payload = fetch_short_payload(&base, &warm.id).expect("fetch");
            get.push(t0.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(payload, long_link);
        }
        let stat = |mut v: Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            (v[v.len() / 2], v[0], v[v.len() - 1])
        };
        let (post_med, post_min, post_max) = stat(post);
        let (get_med, get_min, get_max) = stat(get);
        println!(
            "DESKTOP_SHORT_LINK payload_chars={} short_url={} chars={} post_median_ms={:.3} post_min_ms={:.3} post_max_ms={:.3} get_median_ms={:.3} get_min_ms={:.3} get_max_ms={:.3} runs=30",
            long_link.chars().count(),
            created_url_for_print(&base, &warm.id),
            created_url_for_print(&base, &warm.id).chars().count(),
            post_med,
            post_min,
            post_max,
            get_med,
            get_min,
            get_max
        );
    }

    fn created_url_for_print(base: &str, id: &str) -> String {
        short_link_url(base, id).unwrap_or_default()
    }

    #[test]
    fn short_link_round_trip_against_a_real_server_and_refusals() {
        let server = muslin_share_server::bind(muslin_share_server::ServerOptions {
            bind: "127.0.0.1:0".to_owned(),
            ..muslin_share_server::ServerOptions::default()
        })
        .expect("bind server");
        let base = format!("http://{}", server.addr());
        let long_link = format!("http://app.example/muslin/#run=v5z.{}", "A".repeat(4000));
        let created = create_short_link(&base, &long_link).expect("create short link");
        assert_eq!(created.chars, long_link.chars().count());
        assert_eq!(created.url, format!("{base}/{}", created.id));
        assert!(created.url.len() < 60);
        // Fetch by id, and resolve the short URL back to the same payload.
        let fetched = fetch_short_payload(&base, &created.id).expect("fetch payload");
        assert_eq!(fetched, long_link);
        assert_eq!(resolve_short_link(&created.url).unwrap(), long_link);
        // A long link passes through resolve unchanged.
        assert_eq!(resolve_short_link(&long_link).unwrap(), long_link);
        // Over the 64,000-character cap: refused before any request, with the cap named.
        let over = format!("http://app.example/#run=v5z.{}", "B".repeat(64_000));
        let err = create_short_link(&base, &over).unwrap_err();
        assert!(err.contains("character cap"), "{err}");
        // No base URL: offline fallback message, no request.
        let err = create_short_link("", &long_link).unwrap_err();
        assert!(
            err.contains("no short-link server base URL configured"),
            "{err}"
        );
        // https base URL is refused by the plain-http desktop client.
        let err = create_short_link("https://share.example.test", &long_link).unwrap_err();
        assert!(err.contains("only speaks plain http://"), "{err}");
        // Unreachable port gives a clear error, not a panic.
        let err = create_short_link("http://127.0.0.1:1", &long_link).unwrap_err();
        assert!(err.contains("cannot reach short-link server"), "{err}");
        // Unknown id: clear error naming the id.
        let err = fetch_short_payload(&base, "zzzz9999zzzzz").unwrap_err();
        assert!(err.contains("HTTP 404"), "{err}");
    }
}
