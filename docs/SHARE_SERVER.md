# Muslin short-link server: operations and security notes

`muslin-share-server` is the small std-only binary in
`crates/muslin-share-server`. It stores one Muslin share payload (a v5 link,
at most 64,000 characters) behind a 13-character id.

## Run

```
muslin-share-server --bind 127.0.0.1:8787 --base-url https://share.example.com \
  --data-dir /var/lib/muslin-share --ttl-seconds 604800 \
  --rate-limit 600 --rate-window-seconds 60
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `--bind HOST:PORT` | `127.0.0.1:8787` | Listen address. Loopback by default. |
| `--base-url URL` | request `Host` header | Public base URL written into short links. Set this when a reverse proxy fronts the server. |
| `--data-dir DIR` | memory only | One file per id (`<id>.txt`, atomic temp + rename), survives restart. |
| `--ttl-seconds N` | `604800` (7 days) | Short links older than N seconds return `410 Gone` and are removed (memory/file); the same payload can be created again. `0` disables expiry. |
| `--rate-limit N` | `600` | Requests allowed per client IP address per window; above it the server answers `429 Too Many Requests` with `Retry-After` and body `rate limit exceeded: N requests per W s from this address`. `0` disables the limit. |
| `--rate-window-seconds N` | `60` | Rate-limit window. |

Routes: `POST /api/share` (JSON `{"payload": "<link>"}` or `text/plain`),
`GET /<id>` (text/plain), `GET /api/share/<id>` (JSON), `GET /health`,
`OPTIONS` preflight. Over-cap payloads (more than 64,000 characters) get
`413`; request bodies above 1,000,000 bytes get `413`; malformed requests get
named `400`/`404`/`405`/`415`/`431` responses. Every response carries
`access-control-allow-origin: *`.

## TLS: not in the server; terminate at a reverse proxy

The server has no TLS stack (it is std-only). The browser and the desktop
client talk plain `http://`; the desktop client refuses an `https://` base
URL and says so. To expose it outside loopback, put a TLS-terminating reverse
proxy in front and pass the public URL with `--base-url`:

```
# nginx example
server {
  listen 443 ssl;
  server_name share.example.com;
  ssl_certificate     /etc/ssl/share.crt;
  ssl_certificate_key /etc/ssl/share.key;
  location / {
    proxy_pass http://127.0.0.1:8787;
    proxy_set_header Host $host;
    limit_req zone=share burst=20 nodelay;
  }
}
```

A local self-signed certificate was **not** added: it would require a TLS
implementation in the server and certificate trust in the clients. What is
missing for a production deployment is that proxy (or another TLS front end)
and a browser/desktop client that can fetch `https://` short links (the web
app can; the desktop client cannot yet).

## Authentication and access: none in the server

The server has no accounts, tokens or access control. Anyone with a short id
can fetch the payload, and payloads are stored unencrypted in `--data-dir`
(or in memory). Do not store sensitive data in share links. Put
authentication in the reverse proxy if it is needed (HTTP basic auth, a
forward-auth service, an allow-list of client addresses, or a private
network/VPN). The server's own protections are the loopback default bind,
the 64,000-character payload cap, the 1,000,000-byte body cap, id validation
(`[A-Za-z0-9_-]{4,32}`), link expiry and the per-address rate limit.

## What is not provided

- No TLS inside the binary and no self-signed local certificate mode.
- No authentication, no deletion endpoint, no quota per client beyond the rate
  limit, no encryption at rest.
- Rate limiting keys on the TCP peer address; behind a proxy every request has
  the proxy's address unless the proxy itself limits requests (the nginx
  `limit_req` line above).
