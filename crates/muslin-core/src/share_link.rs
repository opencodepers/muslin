//! Short share links: shared payload rules, short ids, server URL shapes and link history.
//!
//! Share links are long URL fragments (`#run=v5z...`, up to 64,000 characters). An optional
//! small server (`muslin-share-server`) can store one payload behind a short id:
//!
//! - `POST /api/share` with JSON `{"payload":"<share link>"}` (or `text/plain` raw payload)
//!   returns `201` `{"id":"<id>","url":"<base>/<id>","chars":<n>}`.
//! - `GET /<id>` returns the stored payload as `text/plain`.
//!
//! The long link stays the offline fallback: with no base URL configured, or when the server
//! cannot be reached, clients keep using the long link and nothing breaks.
//!
//! This module holds the rules both clients share: the 64,000-character payload cap, base URL
//! normalisation, short id validation and generation, short link parsing and history entries.

use crate::error::{MuslinError, Result};
use serde::{Deserialize, Serialize};

/// Hard cap on one share payload in characters. Matches the browser v5 link cap (`V5_MAX`).
pub const SHARE_PAYLOAD_MAX_CHARS: usize = 64_000;
/// Minimum short id length.
pub const SHORT_ID_MIN_LEN: usize = 4;
/// Maximum short id length.
pub const SHORT_ID_MAX_LEN: usize = 32;
/// Maximum number of entries kept in the link history.
pub const SHARE_HISTORY_MAX: usize = 50;
/// Maximum total URL characters kept in the link history (oldest entries drop first).
pub const SHARE_HISTORY_MAX_CHARS: usize = 2_000_000;
/// Default listen address of the short-link server (loopback only).
pub const SHARE_SERVER_DEFAULT_BIND: &str = "127.0.0.1:8787";
/// Route that creates one short link.
pub const SHARE_CREATE_ROUTE: &str = "/api/share";
/// Maximum request body accepted by the short-link server, in bytes.
pub const SHARE_SERVER_BODY_MAX_BYTES: usize = 1_000_000;
/// Environment variable that sets the short-link server base URL for desktop clients.
pub const SHARE_BASE_ENV: &str = "MUSLIN_SHARE_BASE";

/// True when `id` is a valid short id: 4 to 32 ASCII letters, digits, `_` or `-`.
pub fn validate_short_id(id: &str) -> bool {
    let len = id.len();
    (SHORT_ID_MIN_LEN..=SHORT_ID_MAX_LEN).contains(&len)
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Normalise a configurable short-link server base URL (`http://host[:port]`, optional
/// `https://` scheme and optional path prefix). Trailing slashes are removed. An empty value
/// means "no server configured" and is an error here; callers fall back to the long link.
pub fn normalize_share_base(base: &str) -> Result<String> {
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return Err(MuslinError::Simulation(
            "no short-link server base URL configured; the long share link is used".to_owned(),
        ));
    }
    if trimmed.len() > 2048 {
        return Err(MuslinError::Simulation(
            "short-link server base URL is longer than 2,048 characters".to_owned(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    let scheme_len = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return Err(MuslinError::Simulation(
            "short-link server base URL must start with http:// or https://".to_owned(),
        ));
    };
    if trimmed.chars().any(|c| {
        c.is_control() || c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>'
    }) {
        return Err(MuslinError::Simulation(
            "short-link server base URL contains a control, space or quote character".to_owned(),
        ));
    }
    let rest = &trimmed[scheme_len..];
    let host_and_path = rest.trim_end_matches('/');
    if host_and_path.is_empty() {
        return Err(MuslinError::Simulation(
            "short-link server base URL has no host".to_owned(),
        ));
    }
    if host_and_path.contains('?') || host_and_path.contains('#') {
        return Err(MuslinError::Simulation(
            "short-link server base URL must not carry a query or fragment".to_owned(),
        ));
    }
    let host = host_and_path.split('/').next().unwrap_or("");
    if host.is_empty()
        || host.starts_with(':')
        || host.ends_with(':')
        || host.contains("::")
        || host.contains('@')
    {
        return Err(MuslinError::Simulation(
            "short-link server base URL host is invalid (use http://host or http://host:port)"
                .to_owned(),
        ));
    }
    if let Some((_, port)) = host.rsplit_once(':') {
        if !port.is_empty() && port.parse::<u16>().is_err() {
            return Err(MuslinError::Simulation(
                "short-link server base URL port is not a number in 0..=65535".to_owned(),
            ));
        }
    }
    Ok(format!("{}{}", &trimmed[..scheme_len], host_and_path))
}

/// Build the short URL for `base` and `id` (`<base>/<id>`), with the base normalised.
pub fn short_link_url(base: &str, id: &str) -> Result<String> {
    if !validate_short_id(id) {
        return Err(MuslinError::Simulation(format!(
            "short link id '{id}' is not 4 to 32 ASCII letters, digits, '_' or '-'"
        )));
    }
    let base = normalize_share_base(base)?;
    let url = format!("{base}/{id}");
    if url.len() > 2048 {
        return Err(MuslinError::Simulation(
            "short link URL is longer than 2,048 characters".to_owned(),
        ));
    }
    Ok(url)
}

/// Validate one share payload (a long share link or fragment) and return its character count.
///
/// The payload must be one line of printable text and at most 64,000 characters. A longer
/// payload is refused with its length and the cap; it is never truncated.
pub fn validate_share_payload(payload: &str) -> Result<usize> {
    let chars = payload.chars().count();
    if chars == 0 {
        return Err(MuslinError::Simulation("share payload is empty".to_owned()));
    }
    if chars > SHARE_PAYLOAD_MAX_CHARS {
        return Err(MuslinError::Simulation(format!(
            "share payload is {chars} characters, above the {SHARE_PAYLOAD_MAX_CHARS}-character cap"
        )));
    }
    if payload
        .chars()
        .any(|c| c == '\n' || c == '\r' || (c.is_control() && c != '\t'))
    {
        return Err(MuslinError::Simulation(
            "share payload must be a single line without control characters".to_owned(),
        ));
    }
    if payload.trim().is_empty() {
        return Err(MuslinError::Simulation("share payload is blank".to_owned()));
    }
    Ok(chars)
}

fn fnv1a64(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}

/// Derive a short id from a payload and a salt. Ids are 13 base36 characters (valid short ids).
/// The payload hash makes the same payload give the same id for the same salt; callers try
/// `salt + 1` on a collision with different payload.
pub fn share_short_id(payload: &str, salt: u64) -> String {
    let first = mix64(fnv1a64(0, payload.as_bytes()));
    let second = mix64(fnv1a64(
        salt ^ 0x9e37_79b9_7f4a_7c15,
        first.to_le_bytes().as_slice(),
    ));
    let value = first ^ second.rotate_left(17);
    let mut digits = Vec::with_capacity(13);
    let mut rest = value;
    for _ in 0..13 {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(rest % 36) as usize]);
        rest /= 36;
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// Parse a short link URL (`http(s)://host[:port]/<id>`) into its base URL and id.
/// Returns `None` for anything else, including long share links that carry `#` fragments.
pub fn parse_short_link_url(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let (scheme, rest) = if lower.starts_with("http://") {
        ("http://", &trimmed[7..])
    } else if lower.starts_with("https://") {
        ("https://", &trimmed[8..])
    } else {
        return None;
    };
    if rest.contains('#') || rest.contains('?') {
        return None;
    }
    let (host, path) = rest.split_once('/')?;
    let id = path;
    if host.is_empty() || id.is_empty() || id.contains('/') {
        return None;
    }
    if !validate_short_id(id) {
        return None;
    }
    let base = normalize_share_base(&format!("{scheme}{host}")).ok()?;
    Some((base, id.to_owned()))
}

/// Request body of `POST /api/share` (JSON form).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareCreateRequest {
    /// The long share link or fragment to store.
    pub payload: String,
}

/// Response body of `POST /api/share`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareCreateResponse {
    /// Short id.
    pub id: String,
    /// Short link URL (`<base>/<id>`).
    pub url: String,
    /// Payload length in characters.
    pub chars: usize,
}

/// Response body of `GET /api/share/<id>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareFetchResponse {
    /// Short id.
    pub id: String,
    /// Stored payload.
    pub payload: String,
}

/// One entry of the link history kept by the browser (localStorage) and the desktop (JSON file).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareHistoryEntry {
    /// Short id when the link is a short link, else empty.
    #[serde(default)]
    pub id: String,
    /// `pattern` or `run`.
    #[serde(default)]
    pub kind: String,
    /// The link that can be reopened: the short URL for short links, the long link otherwise.
    pub url: String,
    /// True for a short link served by a short-link server.
    pub short: bool,
    /// Server base URL for a short link, else empty.
    #[serde(default)]
    pub base: String,
    /// Template id or short label shown in the history list.
    #[serde(default)]
    pub template: String,
    /// Length of the reopenable `url` in characters.
    #[serde(default)]
    pub chars: usize,
    /// Length of the stored long payload in characters (0 when unknown).
    #[serde(default)]
    pub payload_chars: usize,
    /// Creation time in milliseconds since the Unix epoch.
    pub created_at_ms: u64,
    /// Short human summary of the carried content.
    #[serde(default)]
    pub label: String,
}

impl ShareHistoryEntry {
    /// One-line summary shown in the history list.
    pub fn summary(&self) -> String {
        let kind = if self.kind.is_empty() {
            "link"
        } else {
            self.kind.as_str()
        };
        let mut text = if self.short {
            format!("short {kind} link · {} chars", self.chars)
        } else {
            format!("{kind} link · {} chars", self.chars)
        };
        if self.payload_chars > 0 {
            text.push_str(&format!(" (payload {} chars)", self.payload_chars));
        }
        if !self.template.is_empty() {
            text.push_str(&format!(" · {}", self.template));
        }
        if !self.label.is_empty() {
            text.push_str(&format!(" · {}", self.label));
        }
        text
    }
}

/// Add one entry to a link history: newest first, duplicate URLs replaced, capped at
/// [`SHARE_HISTORY_MAX`] entries and [`SHARE_HISTORY_MAX_CHARS`] total URL characters.
/// Returns true when the oldest entries were dropped or trimmed.
pub fn push_share_history(entries: &mut Vec<ShareHistoryEntry>, entry: ShareHistoryEntry) -> bool {
    let mut trimmed = false;
    entries.retain(|existing| existing.url != entry.url);
    entries.insert(0, entry);
    while entries.len() > SHARE_HISTORY_MAX {
        entries.pop();
        trimmed = true;
    }
    let mut total: usize = entries.iter().map(|e| e.url.chars().count()).sum();
    while total > SHARE_HISTORY_MAX_CHARS && entries.len() > 1 {
        if let Some(dropped) = entries.pop() {
            total -= dropped.url.chars().count();
            trimmed = true;
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str, short: bool) -> ShareHistoryEntry {
        ShareHistoryEntry {
            id: if short { "abcd1234efghi" } else { "" }.to_owned(),
            kind: "run".to_owned(),
            url: url.to_owned(),
            short,
            base: if short { "http://127.0.0.1:8787" } else { "" }.to_owned(),
            template: "tshirt".to_owned(),
            chars: url.chars().count(),
            payload_chars: 36000,
            created_at_ms: 1,
            label: "60 steps".to_owned(),
        }
    }

    #[test]
    fn base_urls_normalize_and_reject_bad_values() {
        assert_eq!(
            normalize_share_base(" http://127.0.0.1:8787/ ").unwrap(),
            "http://127.0.0.1:8787"
        );
        assert_eq!(
            normalize_share_base("https://share.example.com///").unwrap(),
            "https://share.example.com"
        );
        assert_eq!(
            normalize_share_base("http://localhost:8787/muslin/").unwrap(),
            "http://localhost:8787/muslin"
        );
        for bad in [
            "",
            "   ",
            "127.0.0.1:8787",
            "ftp://host",
            "http://",
            "http://host?x=1",
            "http://host#frag",
            "http://ho st",
            "http://host:99999",
            "http://user@host",
        ] {
            assert!(normalize_share_base(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn short_ids_and_urls_validate() {
        assert!(validate_short_id("abcd"));
        assert!(validate_short_id("Ab_9-ab"));
        assert!(!validate_short_id("abc"));
        assert!(!validate_short_id("has space"));
        assert!(!validate_short_id("../etc"));
        assert!(!validate_short_id(&"a".repeat(33)));
        let id = share_short_id("#run=v5z.abc", 7);
        assert_eq!(id.len(), 13);
        assert!(validate_short_id(&id));
        assert_ne!(id, share_short_id("#run=v5z.abc", 8));
        assert_eq!(id, share_short_id("#run=v5z.abc", 7));
        assert_eq!(
            short_link_url("http://127.0.0.1:8787/", &id).unwrap(),
            format!("http://127.0.0.1:8787/{id}")
        );
        assert!(short_link_url("http://127.0.0.1:8787", "../x").is_err());
    }

    #[test]
    fn payload_cap_refuses_over_cap_and_accepts_the_cap() {
        let at_cap = "a".repeat(SHARE_PAYLOAD_MAX_CHARS);
        assert_eq!(
            validate_share_payload(&at_cap).unwrap(),
            SHARE_PAYLOAD_MAX_CHARS
        );
        let over = "a".repeat(SHARE_PAYLOAD_MAX_CHARS + 1);
        let err = validate_share_payload(&over).unwrap_err().to_string();
        assert!(err.contains("64001 characters"), "{err}");
        assert!(err.contains("64000-character cap"), "{err}");
        for bad in ["", "   ", "a\nb", "a\u{0007}b"] {
            assert!(
                validate_share_payload(bad).is_err(),
                "should reject {bad:?}"
            );
        }
        let ok = format!("http://example.test/{}#run=v5z.{}", "x", "A".repeat(1000));
        assert_eq!(validate_share_payload(&ok).unwrap(), ok.chars().count());
    }

    #[test]
    fn short_link_urls_parse_and_long_links_do_not() {
        assert_eq!(
            parse_short_link_url("http://127.0.0.1:8787/abc12-XYZ"),
            Some(("http://127.0.0.1:8787".to_owned(), "abc12-XYZ".to_owned()))
        );
        assert_eq!(
            parse_short_link_url("https://share.example.com/abcd1234/"),
            None
        );
        assert!(parse_short_link_url("http://127.0.0.1:8787/abc").is_none());
        assert!(parse_short_link_url("http://127.0.0.1:8787/").is_none());
        assert!(parse_short_link_url("http://a/b/c").is_none());
        assert!(parse_short_link_url("http://h/abc#run=v5z.x").is_none());
        assert!(parse_short_link_url("http://h/abc?x=1").is_none());
        assert!(parse_short_link_url("#run=v5z.xxxx").is_none());
    }

    #[test]
    fn history_keeps_newest_dedupes_and_trims() {
        let mut history = Vec::new();
        assert!(!push_share_history(
            &mut history,
            entry("http://h/aaaa1111", true)
        ));
        push_share_history(&mut history, entry("http://h/bbbb2222", true));
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].url, "http://h/bbbb2222");
        // Duplicate URL moves to the front instead of duplicating.
        assert!(!push_share_history(
            &mut history,
            entry("http://h/aaaa1111", true)
        ));
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].url, "http://h/aaaa1111");
        for i in 0..SHARE_HISTORY_MAX + 5 {
            push_share_history(&mut history, entry(&format!("http://h/id{i:05}"), true));
        }
        assert_eq!(history.len(), SHARE_HISTORY_MAX);
        assert_eq!(
            history[0].url,
            format!("http://h/id{:05}", SHARE_HISTORY_MAX + 4)
        );
        let mut big = Vec::new();
        let long = format!("http://h/{}", "x".repeat(1_100_000));
        push_share_history(&mut big, entry(&long, false));
        push_share_history(
            &mut big,
            entry(&format!("http://h/{}", "y".repeat(1_100_000)), false),
        );
        assert_eq!(big.len(), 1, "total URL budget drops the oldest entry");
        assert!(big[0].url.starts_with("http://h/yyy"));
    }

    #[test]
    fn history_entry_json_round_trips_and_summarizes() {
        let e = entry("http://127.0.0.1:8787/abcd1234efghi", true);
        let text = serde_json::to_string(&e).unwrap();
        let back: ShareHistoryEntry = serde_json::from_str(&text).unwrap();
        assert_eq!(e, back);
        let summary = e.summary();
        assert!(summary.contains("short run link"), "{summary}");
        assert!(summary.contains("tshirt"), "{summary}");
        assert!(summary.contains("payload 36000 chars"), "{summary}");
        let long = entry("http://example.test/#run=v5z.x", false);
        assert!(long.summary().starts_with("run link"));
    }
}
