use std::time::Duration;

use crate::config::{ACCEPT, FETCH_TIMEOUT_MS, USER_AGENT};

pub async fn fetch_and_parse(url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| e.to_string())?;

    let res = client
        .get(url)
        .timeout(Duration::from_millis(FETCH_TIMEOUT_MS))
        .header("Accept", ACCEPT)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "fetch failed (timeout)".to_string()
            } else if e.is_connect() || e.is_request() {
                format!("fetch failed: {e}")
            } else {
                e.to_string()
            }
        })?;

    let status = res.status();
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("")
        ));
    }
    res.text().await.map_err(|e| e.to_string())
}

/// Fallback fetch chain (ported from the original scraper.ts): when plain fetch is
/// blocked (403/429/Cloudflare/JS walls), escalate to the xtract engine
/// (curl_cffi TLS impersonation -> real browser) running as a local HTTP service.
/// Disable with XTRACT_URL=off.
pub async fn fetch_and_parse_with_fallback(url: &str) -> Result<String, String> {
    match fetch_and_parse(url).await {
        Ok(html) => Ok(html),
        Err(err) => {
            let Some(xtract_base) = crate::config::xtract_url() else { return Err(err); };
            // only escalate on transport/HTTP errors — not on malformed URLs
            let is_transport = regex::Regex::new(r"HTTP \d|fetch failed|abort")
                .unwrap()
                .is_match(&err);
            if !is_transport {
                return Err(err);
            }

            let client = reqwest::Client::builder()
                .timeout(Duration::from_millis(FETCH_TIMEOUT_MS * 2))
                .build()
                .map_err(|e| e.to_string())?;

            let first = client
                .get(format!("{}/fetch?url={}", xtract_base, urlencode(url)))
                .send()
                .await;
            let first = match first {
                Ok(r) => r,
                Err(e) => return Err(format!("xtract fallback failed: {e}")),
            };

            if !first.status().is_success() {
                let status = first.status().as_u16();
                let body = first.text().await.unwrap_or_default();
                if is_cloudflareish(&body) {
                    return browser_fallback(&xtract_base, url).await;
                }
                return Err(format!(
                    "xtract fallback failed ({status}): {}",
                    truncate(&body, 200)
                ));
            }

            let json: serde_json::Value = first.json().await.map_err(|e| e.to_string())?;
            html_or_text_from(&json).ok_or_else(|| format!("xtract: {}", json.get("error").and_then(|e| e.as_str()).unwrap_or("empty response")))
        }
    }
}

fn is_cloudflareish(body: &str) -> bool {
    body.contains("Cloudflare") || body.contains("challenge") || body.contains("security")
}

async fn browser_fallback(xtract_base: &str, url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(FETCH_TIMEOUT_MS * 3))
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .get(format!(
            "{}/fetch?url={}&prefer_browser=true",
            xtract_base,
            urlencode(url)
        ))
        .send()
        .await
        .map_err(|e| format!("xtract browser fallback failed: {e}"))?;
    let body = res.text().await.unwrap_or_default();
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| format!("xtract browser fallback failed: {}", truncate(&body, 200)))?;
    if let Some(html) = html_or_text_from(&json) {
        return Ok(html);
    }
    Err(format!(
        "xtract browser fallback failed: {}",
        truncate(&body, 200)
    ))
}

fn html_or_text_from(json: &serde_json::Value) -> Option<String> {
    if let Some(html) = json.get("html").and_then(|v| v.as_str()) {
        if !html.is_empty() {
            return Some(html.to_string());
        }
    }
    if json.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    json.get("text")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn truncate(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "-._~".contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
