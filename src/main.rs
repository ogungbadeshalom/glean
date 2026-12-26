use axum::extract::Query;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_http::cors::CorsLayer;

use glean::config::{BATCH_CONCURRENCY, MAX_BATCH_SIZE, PORT};
use glean::types::{ScrapeResponse, Toggles};

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT);

    let app = Router::new()
        .route("/", get(index))
        .route("/v1/scrape", get(scrape))
        .route("/v1/extract", post(extract_html))
        .route("/v1/batch", post(batch))
        .layer(CorsLayer::permissive());

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("bind");
    println!("Glean running on http://localhost:{port}");
    println!("  GET  /v1/scrape?url=<url>&emails=true&phones=true");
    println!("  POST /v1/extract (raw HTML)");
    println!("  POST /v1/batch  {{ \"urls\": [\"url1\", \"url2\"], \"emails\": true }}");
    axum::serve(listener, app).await.unwrap();
}

async fn index() -> Json<Value> {
    Json(json!({
        "name": "glean",
        "version": "1.0.0",
        "description": "Extract emails, phones, domains, socials, meta, names from any URL",
        "endpoints": {
            "scrape": "GET /v1/scrape?url=<url>&emails=true&phones=true",
            "extract": "POST /v1/extract  { \"html\": \"...\", \"emails\": true }",
            "batch": "POST /v1/batch  { \"urls\": [\"...\", \"...\"], \"emails\": true }"
        },
        "docs": "https://github.com/ogungbadeshalom/glean"
    }))
}

#[derive(Deserialize)]
struct ScrapeQuery {
    url: String,
    emails: Option<String>,
    phones: Option<String>,
    domains: Option<String>,
    socials: Option<String>,
    meta: Option<String>,
    names: Option<String>,
}

fn parse_toggle(v: &Option<String>) -> Option<bool> {
    match v.as_deref() {
        Some("false") | Some("0") => Some(false),
        Some("true") | Some("1") => Some(true),
        _ => None,
    }
}

async fn scrape(Query(q): Query<ScrapeQuery>) -> Result<Json<ScrapeResponse>, (StatusCode, Json<Value>)> {
    // URL validation (parity with the original zod .url())
    if url::Url::parse(&q.url).is_err() {
        return Err(bad_request("Invalid URL"));
    }
    let toggles = Toggles::from_query(
        parse_toggle(&q.emails),
        parse_toggle(&q.phones),
        parse_toggle(&q.domains),
        parse_toggle(&q.socials),
        parse_toggle(&q.meta),
        parse_toggle(&q.names),
    );
    match scrape_url_now(&q.url, &toggles).await {
        Ok(resp) => Ok(Json(resp)),
        Err(message) => {
            let status = if message.starts_with("HTTP ") {
                StatusCode::BAD_GATEWAY
            } else {
                StatusCode::BAD_REQUEST
            };
            Err((status, Json(json!({ "error": message }))))
        }
    }
}

async fn scrape_url_now(url: &str, toggles: &Toggles) -> Result<ScrapeResponse, String> {
    let html = glean::fetch::fetch_and_parse_with_fallback(url).await?;
    Ok(glean::extract::scrape_html(&html, Some(url), toggles))
}

#[derive(Deserialize)]
struct ExtractBody {
    html: String,
    url: Option<String>,
    #[serde(default)]
    emails: Option<bool>,
    #[serde(default)]
    phones: Option<bool>,
    #[serde(default)]
    domains: Option<bool>,
    #[serde(default)]
    socials: Option<bool>,
    #[serde(default)]
    meta: Option<bool>,
    #[serde(default)]
    names: Option<bool>,
}

async fn extract_html(
    Json(body): Json<ExtractBody>,
) -> Result<Json<ScrapeResponse>, (StatusCode, Json<Value>)> {
    if body.html.is_empty() {
        return Err(bad_request("HTML is required"));
    }
    let toggles = Toggles::from_query(
        body.emails, body.phones, body.domains, body.socials, body.meta, body.names,
    );
    Ok(Json(glean::extract::scrape_html(&body.html, body.url.as_deref(), &toggles)))
}

#[derive(Deserialize)]
struct BatchBody {
    urls: Vec<String>,
    #[serde(default)]
    emails: Option<bool>,
    #[serde(default)]
    phones: Option<bool>,
    #[serde(default)]
    domains: Option<bool>,
    #[serde(default)]
    socials: Option<bool>,
    #[serde(default)]
    meta: Option<bool>,
    #[serde(default)]
    names: Option<bool>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum BatchItem {
    Ok(ScrapeResponse),
    Err { error: String, url: String },
}

#[derive(Serialize)]
struct BatchResult {
    results: Vec<BatchItem>,
    total: usize,
    succeeded: usize,
}

fn bad_request(msg: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg })))
}

async fn batch(
    Json(body): Json<BatchBody>,
) -> Result<Json<BatchResult>, (StatusCode, Json<Value>)> {
    if body.urls.is_empty() {
        return Err(bad_request("At least 1 URL required"));
    }
    if body.urls.len() > MAX_BATCH_SIZE {
        return Err(bad_request(&format!(
            "Max {MAX_BATCH_SIZE} URLs per batch"
        )));
    }
    for u in &body.urls {
        if url::Url::parse(u).is_err() {
            return Err(bad_request("Invalid URL"));
        }
    }
    let toggles = Toggles::from_query(
        body.emails, body.phones, body.domains, body.socials, body.meta, body.names,
    );

    // Bounded concurrency (same as original batchConcurrency), input order preserved.
    let mut handles = Vec::new();
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(BATCH_CONCURRENCY));
    for url in body.urls.clone() {
        let permit = sem.clone().acquire_owned().await.unwrap();
        let toggles = toggles;
        handles.push(tokio::spawn(async move {
            let _permit = permit;
            match scrape_url_now(&url, &toggles).await {
                Ok(resp) => BatchItem::Ok(resp),
                Err(message) => BatchItem::Err { error: message, url },
            }
        }));
    }

    let mut results: Vec<BatchItem> = Vec::new();
    for h in handles {
        match h.await {
            Ok(item) => results.push(item),
            Err(e) => results.push(BatchItem::Err { error: format!("task failed: {e}"), url: String::new() }),
        }
    }

    let total = results.len();
    let succeeded = results
        .iter()
        .filter(|r| matches!(r, BatchItem::Ok(_)))
        .count();
    Ok(Json(BatchResult { results, total, succeeded }))
}
