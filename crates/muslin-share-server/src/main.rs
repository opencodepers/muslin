//! `muslin-share-server`: small std-only server that stores one Muslin share payload
//! behind a short id. See `lib.rs` for the routes.

use muslin_core::SHARE_SERVER_DEFAULT_BIND;
use muslin_share_server::{
    bind, ServerOptions, DEFAULT_RATE_LIMIT, DEFAULT_RATE_WINDOW, DEFAULT_TTL,
};
use std::path::PathBuf;

fn usage() -> String {
    format!(
        "muslin-share-server: store Muslin share links behind a short id\n\n\
         Usage:\n  muslin-share-server [--bind HOST:PORT] [--base-url URL] [--data-dir DIR]\n\n\
         Options:\n  \
         --bind HOST:PORT   listen address (default {SHARE_SERVER_DEFAULT_BIND}, loopback only)\n  \
         --base-url URL     public base URL written into short links (default: request Host header)\n  \
         --data-dir DIR     store one payload file per id under DIR so ids survive a restart\n  \
         --ttl-seconds N    expire short links after N seconds (default 604800 = 7 days, 0 disables)\n  \
         --rate-limit N     allowed requests per client address per window (default 600, 0 disables)\n  \
         --rate-window-seconds N  rate-limit window in seconds (default 60)\n  \
         --help             show this help\n\n\
         Routes:\n  \
         POST /api/share    body {{\"payload\": \"<share link>\"}} (JSON) or raw text/plain payload\n  \
         GET /<id>          returns the stored payload as text/plain\n  \
         GET /api/share/<id>  returns {{\"id\", \"payload\"}} as JSON\n  \
         GET /health        returns {{\"ok\": true}}\n\n\
         Cap: payloads up to 64,000 characters; longer payloads get HTTP 413."
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut options = ServerOptions::default();
    let mut ttl_seconds = DEFAULT_TTL.as_secs();
    let mut rate_limit = DEFAULT_RATE_LIMIT;
    let mut rate_window_seconds = DEFAULT_RATE_WINDOW.as_secs();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                return;
            }
            "--bind" => {
                i += 1;
                match args.get(i) {
                    Some(value) => options.bind = value.clone(),
                    None => {
                        eprintln!("--bind needs HOST:PORT");
                        std::process::exit(2);
                    }
                }
            }
            "--base-url" => {
                i += 1;
                match args.get(i) {
                    Some(value) => options.base_url = value.clone(),
                    None => {
                        eprintln!("--base-url needs URL");
                        std::process::exit(2);
                    }
                }
            }
            "--data-dir" => {
                i += 1;
                match args.get(i) {
                    Some(value) => options.data_dir = Some(PathBuf::from(value)),
                    None => {
                        eprintln!("--data-dir needs DIR");
                        std::process::exit(2);
                    }
                }
            }
            "--ttl-seconds" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u64>().ok()) {
                    Some(value) => ttl_seconds = value,
                    None => {
                        eprintln!("--ttl-seconds needs a number of seconds");
                        std::process::exit(2);
                    }
                }
            }
            "--rate-limit" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u32>().ok()) {
                    Some(value) => rate_limit = value,
                    None => {
                        eprintln!("--rate-limit needs a number");
                        std::process::exit(2);
                    }
                }
            }
            "--rate-window-seconds" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u64>().ok()) {
                    Some(value) => rate_window_seconds = value,
                    None => {
                        eprintln!("--rate-window-seconds needs a number of seconds");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("unknown argument '{other}'\n\n{}", usage());
                std::process::exit(2);
            }
        }
        i += 1;
    }
    options.ttl = if ttl_seconds == 0 {
        None
    } else {
        Some(std::time::Duration::from_secs(ttl_seconds))
    };
    options.rate_limit = rate_limit;
    options.rate_window = std::time::Duration::from_secs(rate_window_seconds.max(1));
    match bind(options.clone()) {
        Ok(server) => {
            let base = if options.base_url.trim().is_empty() {
                format!("http://{}", server.addr())
            } else {
                options.base_url.clone()
            };
            println!(
                "muslin-share-server listening on http://{} (base {}, data dir {}, ttl {}, rate limit {}/{})",
                server.addr(),
                base,
                options
                    .data_dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_else(|| "none (memory only)".to_owned()),
                options
                    .ttl
                    .map(|t| format!("{}s", t.as_secs()))
                    .unwrap_or_else(|| "off".to_owned()),
                options.rate_limit,
                options.rate_window.as_secs()
            );
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        Err(err) => {
            eprintln!("muslin-share-server failed to start: {err}");
            std::process::exit(1);
        }
    }
}
