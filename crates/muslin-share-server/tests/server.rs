//! In-process tests for the short-link server: POST create, GET fetch, errors, CORS, caps.

use muslin_core::SHARE_PAYLOAD_MAX_CHARS;
use muslin_share_server::{bind, ServerOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

struct Reply {
    status: u16,
    headers: String,
    body: String,
}

fn request(addr: SocketAddr, raw: &str) -> Reply {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    stream.write_all(raw.as_bytes()).expect("write request");
    stream.flush().expect("flush");
    let mut text = Vec::new();
    stream.read_to_end(&mut text).expect("read reply");
    let text = String::from_utf8(text).expect("utf8 reply");
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Reply {
        status,
        headers: head.to_owned(),
        body: body.to_owned(),
    }
}

fn post_json(addr: SocketAddr, body: &str) -> Reply {
    let raw = format!(
        "POST /api/share HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    request(addr, &raw)
}

fn get(addr: SocketAddr, path: &str) -> Reply {
    let raw = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    request(addr, &raw)
}

fn test_options() -> ServerOptions {
    ServerOptions {
        bind: "127.0.0.1:0".to_owned(),
        ..ServerOptions::default()
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("muslin-share-server-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn create_fetch_round_trip_and_cors_headers() {
    let server = bind(test_options()).expect("bind");
    let addr = server.addr();
    assert!(addr.ip().is_loopback());
    let payload = format!("http://example.test/{}#run=v5z.{}", "page", "A".repeat(500));
    let body = serde_json::json!({ "payload": payload }).to_string();
    let created = post_json(addr, &body);
    assert_eq!(created.status, 201, "{}", created.body);
    let json: serde_json::Value = serde_json::from_str(&created.body).expect("json");
    let id = json["id"].as_str().expect("id").to_owned();
    assert_eq!(id.len(), 13);
    let url = json["url"].as_str().expect("url");
    assert_eq!(url, format!("http://{addr}/{id}"));
    assert_eq!(
        json["chars"].as_u64().unwrap() as usize,
        payload.chars().count()
    );
    assert!(created.headers.contains("access-control-allow-origin: *"));
    let fetched = get(addr, &format!("/{id}"));
    assert_eq!(fetched.status, 200);
    assert_eq!(fetched.body, payload);
    assert!(fetched.headers.contains("content-type: text/plain"));
    assert!(fetched.headers.contains("access-control-allow-origin: *"));
    let fetched_json = get(addr, &format!("/api/share/{id}"));
    assert_eq!(fetched_json.status, 200);
    let json: serde_json::Value = serde_json::from_str(&fetched_json.body).expect("json");
    assert_eq!(json["id"].as_str(), Some(id.as_str()));
    assert_eq!(json["payload"].as_str(), Some(payload.as_str()));
    // Creating the same payload again returns the same id.
    let again = post_json(addr, &body);
    assert_eq!(again.status, 201);
    let json: serde_json::Value = serde_json::from_str(&again.body).expect("json");
    assert_eq!(json["id"].as_str(), Some(id.as_str()));
    // text/plain creation works too.
    let raw = format!(
        "POST /api/share HTTP/1.1\r\nHost: {addr}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let plain = request(addr, &raw);
    assert_eq!(plain.status, 201, "{}", plain.body);
    let json: serde_json::Value = serde_json::from_str(&plain.body).expect("json");
    assert_eq!(json["id"].as_str(), Some(id.as_str()));
}

#[test]
fn bad_requests_refusals_and_unknown_ids() {
    let server = bind(test_options()).expect("bind");
    let addr = server.addr();
    // Unknown id.
    let missing = get(addr, "/abcd1234efghi");
    assert_eq!(missing.status, 404);
    assert!(missing.body.contains("no share link stored"));
    // Bad ids: path traversal, too short, too long, bad characters.
    for bad in ["/..%2fetc", "/abc", &format!("/{}", "a".repeat(40))] {
        let reply = get(addr, bad);
        assert!(
            reply.status == 400 || reply.status == 404,
            "{bad} gave {}",
            reply.status
        );
    }
    let dotdot = get(addr, "/../secret");
    assert_eq!(dotdot.status, 404);
    // Wrong method on a known route.
    let wrong = request(
        addr,
        &format!("GET /api/share HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(wrong.status, 405);
    assert!(wrong.headers.contains("allow: POST, OPTIONS"));
    let wrong_get = request(
        addr,
        &format!("POST /abcd1234efghi HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(wrong_get.status, 405);
    // Unsupported content type.
    let raw = format!(
        "POST /api/share HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/xml\r\nContent-Length: 2\r\nConnection: close\r\n\r\n<x"
    );
    let unsupported = request(addr, &raw);
    assert_eq!(unsupported.status, 415);
    // Malformed JSON.
    let malformed = post_json(addr, "{\"not_payload\": 1}");
    assert_eq!(malformed.status, 400);
    assert!(malformed.body.contains("invalid JSON body"));
    // Empty payload.
    let empty = post_json(addr, "{\"payload\": \"\"}");
    assert_eq!(empty.status, 400);
    // Multi-line payload.
    let multiline = serde_json::json!({ "payload": "line one\nline two" }).to_string();
    assert_eq!(post_json(addr, &multiline).status, 400);
    // Over the 64,000-character cap: refused with 413 and the length named.
    let over = "a".repeat(SHARE_PAYLOAD_MAX_CHARS + 1);
    let body = serde_json::json!({ "payload": over }).to_string();
    let too_big = post_json(addr, &body);
    assert_eq!(too_big.status, 413);
    assert!(
        too_big.body.contains("64001 characters"),
        "{}",
        too_big.body
    );
    assert!(too_big.body.contains("64000-character cap"));
    // Exactly at the cap is accepted.
    let at_cap = "b".repeat(SHARE_PAYLOAD_MAX_CHARS);
    let body = serde_json::json!({ "payload": at_cap }).to_string();
    let ok = post_json(addr, &body);
    assert_eq!(ok.status, 201, "{}", ok.body);
    // OPTIONS preflight.
    let options = request(
        addr,
        &format!("OPTIONS /api/share HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(options.status, 204);
    assert!(options.headers.contains("access-control-allow-methods"));
    // Health and root.
    assert_eq!(get(addr, "/health").status, 200);
    assert_eq!(get(addr, "/").status, 200);
    assert_eq!(get(addr, "/nope/nope").status, 404);
}

#[test]
fn payloads_survive_a_restart_with_a_data_dir() {
    let dir = temp_dir("persist");
    let options = ServerOptions {
        data_dir: Some(dir.clone()),
        ..test_options()
    };
    let server = bind(options.clone()).expect("bind");
    let addr = server.addr();
    let payload = "http://example.test/#run=v5p.abcdefgh";
    let created = post_json(addr, &serde_json::json!({ "payload": payload }).to_string());
    assert_eq!(created.status, 201);
    let json: serde_json::Value = serde_json::from_str(&created.body).expect("json");
    let id = json["id"].as_str().expect("id").to_owned();
    drop(server);
    assert!(dir.join(format!("{id}.txt")).is_file());
    let server2 = bind(options).expect("rebind");
    let fetched = get(server2.addr(), &format!("/{id}"));
    assert_eq!(fetched.status, 200);
    assert_eq!(fetched.body, payload);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn base_url_option_is_used_in_short_links() {
    let server = bind(ServerOptions {
        bind: "127.0.0.1:0".to_owned(),
        base_url: "https://share.example.test/".to_owned(),
        ..ServerOptions::default()
    })
    .expect("bind");
    let created = post_json(
        server.addr(),
        &serde_json::json!({ "payload": "http://example.test/#pattern=v1p.abc" }).to_string(),
    );
    assert_eq!(created.status, 201);
    let json: serde_json::Value = serde_json::from_str(&created.body).expect("json");
    assert!(json["url"]
        .as_str()
        .unwrap()
        .starts_with("https://share.example.test/"));
    assert!(!json["url"].as_str().unwrap().ends_with("//"));
}

#[test]
fn expired_links_are_refused_with_410_and_can_be_created_again() {
    let server = bind(ServerOptions {
        ttl: Some(Duration::from_millis(600)),
        ..test_options()
    })
    .expect("bind");
    let addr = server.addr();
    let payload = "http://example.test/#run=v5z.expiring";
    let body = serde_json::json!({ "payload": payload }).to_string();
    let created = post_json(addr, &body);
    assert_eq!(created.status, 201, "{}", created.body);
    let json: serde_json::Value = serde_json::from_str(&created.body).expect("json");
    let id = json["id"].as_str().expect("id").to_owned();
    assert_eq!(get(addr, &format!("/{id}")).status, 200);
    std::thread::sleep(Duration::from_millis(800));
    let expired = get(addr, &format!("/{id}"));
    assert_eq!(expired.status, 410, "{}", expired.body);
    assert!(expired.body.contains("has expired"), "{}", expired.body);
    let expired_json = get(addr, &format!("/api/share/{id}"));
    assert_eq!(expired_json.status, 410, "{}", expired_json.body);
    // The same payload can be stored again after expiry.
    let again = post_json(addr, &body);
    assert_eq!(again.status, 201, "{}", again.body);
    let json: serde_json::Value = serde_json::from_str(&again.body).expect("json");
    assert_eq!(json["id"].as_str(), Some(id.as_str()));
    assert_eq!(get(addr, &format!("/{id}")).status, 200);
}

#[test]
fn rate_limit_refuses_requests_above_the_limit_with_429() {
    let server = bind(ServerOptions {
        rate_limit: 3,
        rate_window: Duration::from_secs(60),
        ..test_options()
    })
    .expect("bind");
    let addr = server.addr();
    for _ in 0..3 {
        assert_eq!(get(addr, "/health").status, 200);
    }
    let refused = get(addr, "/health");
    assert_eq!(refused.status, 429, "{}", refused.body);
    assert!(
        refused.body.contains("rate limit exceeded"),
        "{}",
        refused.body
    );
    assert!(
        refused.headers.contains("retry-after:"),
        "{}",
        refused.headers
    );
    assert!(refused.headers.contains("access-control-allow-origin: *"));
}
