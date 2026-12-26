# Glean

**Extract emails, phones, domains, socials, meta, names from any URL.**

Glean is a lightweight scraping/extraction API written in Rust (axum + reqwest + scraper).
It is a drop-in replacement for the original Pluck API — same endpoints, same response
shapes — with a single compiled binary, no Node runtime, and ~10× lower memory use.

## Endpoints

- `GET /` — service info
- `GET /v1/scrape?url=<url>&emails=true&phones=true` — fetch a URL and extract
- `POST /v1/extract` — `{ "html": "...", "url": "...", "emails": true }` — extract from raw HTML
- `POST /v1/batch` — `{ "urls": ["..."], "emails": true }` — up to 25 URLs, bounded concurrency (5), input order preserved

Field toggles: `emails`, `phones`, `domains`, `socials`, `meta`, `names` — all default **true**;
set any to `false` to skip it.

## Response shape

```json
{
  "url": "https://example.com",
  "scraped_at": "2026-12-24T12:00:00.000Z",
  "data": {
    "emails":   [{ "value": "info@example.com", "source": "mailto" }],
    "phones":   [{ "value": "+15551234567", "source": "tel" }],
    "domains":  ["example.org"],
    "socials":  { "linkedin": ["https://www.linkedin.com/company/example"] },
    "meta":     { "title": "Example", "og:title": "Example" },
    "names":    [{ "name": "John Smith", "title": "CEO", "email": "john@example.com", "source": "jsonld" }]
  },
  "stats": { "emails": 1, "phones": 1, "domains": 1, "socials": 1, "meta": 4, "names": 1 }
}
```

Extraction sources: `mailto` / `tel` anchors, page `text` regex, `obfuscated`
(`[at]`/`(at)`/`[dot]` forms), and `jsonld` structured data. Names come from JSON-LD
`Person` nodes, `meta author`, team/structure selectors, and mailto proximity.

## Escalation fallback

When plain fetch is blocked (403/429/Cloudflare/JS walls), Glean escalates to the local
**xtract** engine (`curl_cffi` TLS impersonation → real browser), exactly like the original:
default `http://127.0.0.1:8765`, override with `XTRACT_URL`, disable with `XTRACT_URL=off`.

## Config (env)

| Var | Default |
|---|---|
| `PORT` | `3100` |
| `XTRACT_URL` | `http://127.0.0.1:8765` (`off` disables) |

## Run

```bash
cargo run --release          # dev
./target/release/glean       # production (listens on 127.0.0.1:3100 by default)
```

## Tests

```bash
cargo test                   # 8 extractor tests on a fixed HTML fixture
```

## Why Rust

Same logic as the original ~1.2k-line TypeScript service, but: one static binary
(~6 MB), no node_modules, no GC pauses, and batch scraping at a fraction of the RAM —
which matters on a $4/mo VPS running 8 other services.
