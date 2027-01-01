//! `muslin-share-server`: small std-only server that stores one Muslin share payload
//! behind a short id. See `lib.rs` for the routes.

use muslin_core::SHARE_SERVER_DEFAULT_BIND;
use muslin_share_server::{bind, ServerOptions};
use std::path::PathBuf;

fn usage() -> String {
    format!(
        "muslin-share-server: store Muslin share links behind a short id\n\n\
         Usage:\n  muslin-share-server [--bind HOST:PORT] [--base-url URL] [--data-dir DIR]\n\n\
         Options:\n  \
         --bind HOST:PORT   listen address (default {SHARE_SERVER_DEFAULT_BIND}, loopback only)\n  \
         --base-url URL     public base URL written into short links (default: request Host header)\n  \
         --data-dir DIR     store one payload file per id under DIR so ids survive a restart\n  \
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
            other => {
                eprintln!("unknown argument '{other}'\n\n{}", usage());
                std::process::exit(2);
            }
        }
        i += 1;
    }
    match bind(options.clone()) {
        Ok(server) => {
            let base = if options.base_url.trim().is_empty() {
                format!("http://{}", server.addr())
            } else {
                options.base_url.clone()
            };
            println!(
                "muslin-share-server listening on http://{} (base {}, data dir {})",
                server.addr(),
                base,
                options
                    .data_dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_else(|| "none (memory only)".to_owned())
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
