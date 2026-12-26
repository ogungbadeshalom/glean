use std::collections::{BTreeMap, HashSet};

use scraper::{ElementRef, Html, Node, Selector};
use url::Url;

use crate::config::{social_platform_of, MAX_RESULTS_PER_FIELD};
use crate::normalize::{
    clean_email, email_re, is_external_domain, is_valid_email, normalize_phone,
    obfuscated_email_res, phone_patterns,
};
use crate::types::{ExtractedData, FoundItem, NamedContact, ScrapeResponse, Toggles};

// ---------------------------------------------------------------- text helper

/// Whole-document text, including <script>/<style> contents — matches cheerio's `.text()`.
pub fn full_text(doc: &Html) -> String {
    fn walk(node: ego_tree::NodeRef<'_, Node>, out: &mut String) {
        if let Node::Text(t) = node.value() {
            out.push_str(&t.text);
        }
        for child in node.children() {
            walk(child, out);
        }
    }
    let mut out = String::new();
    walk(doc.tree.root(), &mut out);
    out
}

fn sel(html: &str) -> Selector {
    Selector::parse(html).expect("static selector")
}

fn attr_of(el: &ElementRef, name: &str) -> Option<String> {
    el.value().attr(name).map(|s| s.to_string())
}

fn first_text(el: &ElementRef, selector: &Selector) -> String {
    el.select(selector)
        .next()
        .map(|e| e.text().collect::<String>().trim().to_string())
        .unwrap_or_default()
}

fn resolve(href: &str, base: &Url) -> Option<Url> {
    Url::parse(href).or_else(|_| base.join(href)).ok()
}

// ---------------------------------------------------------------- emails

pub fn extract_emails(doc: &Html) -> Vec<FoundItem> {
    let mut results: Vec<FoundItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mailto_sel = sel("a[href^=\"mailto:\"]");
    let jsonld_sel = sel("script[type=\"application/ld+json\"]");

    for el in doc.select(&mailto_sel) {
        if let Some(href) = attr_of(&el, "href") {
            let email = href.strip_prefix("mailto:").unwrap_or("").split('?').next().unwrap_or("");
            push_email(&mut results, &mut seen, email, "mailto");
        }
    }

    let text = full_text(doc);
    for m in email_re().find_iter(&text) {
        push_email(&mut results, &mut seen, m.as_str(), "text");
    }

    for re in obfuscated_email_res() {
        for caps in re.captures_iter(&text) {
            let reconstructed = format!(
                "{}@{}.{}",
                caps.get(1).map(|m| m.as_str()).unwrap_or(""),
                caps.get(2).map(|m| m.as_str()).unwrap_or(""),
                caps.get(3).map(|m| m.as_str()).unwrap_or("")
            );
            push_email(&mut results, &mut seen, &reconstructed, "obfuscated");
        }
    }

    for el in doc.select(&jsonld_sel) {
        let raw = el.text().collect::<String>();
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        walk_json_strings(&parsed, &mut |s| {
            if s.contains('@') {
                push_email(&mut results, &mut seen, s, "jsonld");
            }
        });
    }

    results
}

fn push_email(results: &mut Vec<FoundItem>, seen: &mut HashSet<String>, value: &str, source: &str) {
    if results.len() >= MAX_RESULTS_PER_FIELD {
        return;
    }
    let cleaned = clean_email(value);
    if cleaned.is_empty() || seen.contains(&cleaned) || !is_valid_email(&cleaned) {
        return;
    }
    seen.insert(cleaned.clone());
    results.push(FoundItem { value: cleaned, source: source.to_string() });
}

fn walk_json_strings(v: &serde_json::Value, f: &mut impl FnMut(&str)) {
    match v {
        serde_json::Value::Array(items) => items.iter().for_each(|i| walk_json_strings(i, f)),
        serde_json::Value::Object(map) => {
            for val in map.values() {
                if let serde_json::Value::String(s) = val {
                    f(s);
                }
                walk_json_strings(val, f);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- phones

pub fn extract_phones(doc: &Html) -> Vec<FoundItem> {
    let mut results: Vec<FoundItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let tel_sel = sel("a[href^=\"tel:\"]");
    let jsonld_sel = sel("script[type=\"application/ld+json\"]");

    for el in doc.select(&tel_sel) {
        if let Some(href) = attr_of(&el, "href") {
            let phone = href.strip_prefix("tel:").unwrap_or("").split('?').next().unwrap_or("");
            push_phone(&mut results, &mut seen, &percent_decode(phone), "tel");
        }
    }

    let text = full_text(doc);
    for re in phone_patterns() {
        for m in re.find_iter(&text) {
            push_phone(&mut results, &mut seen, m.as_str(), "text");
        }
    }

    for el in doc.select(&jsonld_sel) {
        let raw = el.text().collect::<String>();
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        walk_json_phone_keys(&parsed, &mut |s| {
            push_phone(&mut results, &mut seen, s, "jsonld");
        });
    }

    results
}

fn push_phone(results: &mut Vec<FoundItem>, seen: &mut HashSet<String>, value: &str, source: &str) {
    if results.len() >= MAX_RESULTS_PER_FIELD {
        return;
    }
    if let Some(normalized) = normalize_phone(value) {
        if seen.contains(&normalized) {
            return;
        }
        seen.insert(normalized.clone());
        results.push(FoundItem { value: normalized, source: source.to_string() });
    }
}

fn walk_json_phone_keys(v: &serde_json::Value, f: &mut impl FnMut(&str)) {
    match v {
        serde_json::Value::Array(items) => items.iter().for_each(|i| walk_json_phone_keys(i, f)),
        serde_json::Value::Object(map) => {
            for (key, val) in map {
                if let serde_json::Value::String(s) = val {
                    let k = key.to_lowercase();
                    if k.contains("phone") || k.contains("telephone") {
                        f(s);
                    }
                }
                walk_json_phone_keys(val, f);
            }
        }
        _ => {}
    }
}

fn percent_decode(s: &str) -> String {
    let mut bytes = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 2 < chars.len() {
            if let (Some(h), Some(l)) = (chars[i + 1].to_digit(16), chars[i + 2].to_digit(16)) {
                bytes.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        let mut buf = [0u8; 4];
        bytes.extend_from_slice(chars[i].encode_utf8(&mut buf).as_bytes());
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

// ---------------------------------------------------------------- domains

pub fn extract_domains(doc: &Html, source_url: &str) -> Vec<String> {
    let mut results: HashSet<String> = HashSet::new();
    let Ok(parsed_source) = Url::parse(source_url) else { return Vec::new(); };
    let source_hostname = parsed_source.host_str().unwrap_or("").to_string();
    if source_hostname.is_empty() {
        return Vec::new();
    }

    let mut seen_hrefs: HashSet<String> = HashSet::new();

    let a_sel = sel("a[href]");
    let link_sel = sel("link[href]");
    for el in doc.select(&a_sel) {
        if results.len() >= MAX_RESULTS_PER_FIELD {
            break;
        }
        let Some(href) = attr_of(&el, "href") else { continue };
        if href.is_empty()
            || href.starts_with('#')
            || href.starts_with("javascript:")
            || href.starts_with("mailto:")
            || href.starts_with("tel:")
            || seen_hrefs.contains(&href)
        {
            continue;
        }
        seen_hrefs.insert(href.clone());
        if let Some(u) = resolve(&href, &parsed_source) {
            let hostname = u.host_str().unwrap_or("").to_string();
            if is_external_domain(&hostname, &source_hostname) {
                results.insert(hostname);
            }
        }
    }

    for el in doc.select(&link_sel) {
        if results.len() >= MAX_RESULTS_PER_FIELD {
            break;
        }
        let Some(href) = attr_of(&el, "href") else { continue };
        if let Some(u) = resolve(&href, &parsed_source) {
            let hostname = u.host_str().unwrap_or("").to_string();
            if is_external_domain(&hostname, &source_hostname) {
                results.insert(hostname);
            }
        }
    }

    let mut list: Vec<String> = results.into_iter().collect();
    list.sort();
    list
}

// ---------------------------------------------------------------- socials

pub fn extract_socials(doc: &Html, source_url: &str) -> BTreeMap<String, Vec<String>> {
    let mut results: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let Ok(base) = Url::parse(source_url) else { return results; };

    let a_sel = sel("a[href]");
    for el in doc.select(&a_sel) {
        if seen.len() >= MAX_RESULTS_PER_FIELD {
            break;
        }
        let Some(href) = attr_of(&el, "href") else { continue };
        if href.is_empty() {
            continue;
        }
        let Some(resolved) = resolve(&href, &base) else { continue };
        let resolved = resolved.as_str().to_string();
        if seen.contains(&resolved) {
            continue;
        }
        seen.insert(resolved.clone());
        if let Some(platform) = social_platform_of(&resolved) {
            results.entry(platform.to_string()).or_default().push(resolved);
        }
    }

    for urls in results.values_mut() {
        let uniq: HashSet<String> = urls.drain(..).collect();
        *urls = uniq.into_iter().collect();
        urls.sort();
    }
    results
}

// ---------------------------------------------------------------- meta

pub fn extract_meta(doc: &Html) -> BTreeMap<String, String> {
    let mut meta: BTreeMap<String, String> = BTreeMap::new();

    let title_sel = sel("title");
    if let Some(t) = doc.select(&title_sel).next() {
        let title = t.text().collect::<String>().trim().to_string();
        if !title.is_empty() {
            meta.insert("title".into(), title);
        }
    }

    let description_sel = sel("meta[name=\"description\"]");
    if let Some(d) = doc.select(&description_sel).next() {
        if let Some(content) = attr_of(&d, "content") {
            let c = content.trim().to_string();
            if !c.is_empty() {
                meta.insert("description".into(), c);
            }
        }
    }

    let canonical_sel = sel("link[rel=\"canonical\"]");
    if let Some(c) = doc.select(&canonical_sel).next() {
        if let Some(href) = attr_of(&c, "href") {
            let h = href.trim().to_string();
            if !h.is_empty() {
                meta.insert("canonical".into(), h);
            }
        }
    }

    let charset_sel = sel("meta[charset]");
    let charset = doc
        .select(&charset_sel)
        .next()
        .and_then(|e| attr_of(&e, "charset"));
    let charset = match charset {
        Some(c) if !c.trim().is_empty() => Some(c.trim().to_string()),
        _ => doc
            .select(&sel("meta[http-equiv=\"Content-Type\"]"))
            .next()
            .and_then(|e| attr_of(&e, "content"))
            .and_then(|content| {
                content
                    .split("charset=")
                    .nth(1)
                    .map(|s| s.split(';').next().unwrap_or(s).trim().to_string())
            }),
    };
    if let Some(c) = charset {
        if !c.is_empty() {
            meta.insert("charset".into(), c);
        }
    }

    let lang_sel = sel("html");
    if let Some(l) = doc.select(&lang_sel).next() {
        if let Some(lang) = attr_of(&l, "lang") {
            let lang = lang.trim().to_string();
            if !lang.is_empty() {
                meta.insert("lang".into(), lang);
            }
        }
    }

    for rel in ["icon", "shortcut icon", "apple-touch-icon"] {
        let s = sel(&format!("link[rel=\"{rel}\"]"));
        if let Some(el) = doc.select(&s).next() {
            if let Some(href) = attr_of(&el, "href") {
                let h = href.trim().to_string();
                if !h.is_empty() {
                    meta.entry("favicon".into()).or_insert(h);
                    break;
                }
            }
        }
    }

    let author_sel = sel("meta[name=\"author\"]");
    if let Some(a) = doc.select(&author_sel).next() {
        if let Some(content) = attr_of(&a, "content") {
            let c = content.trim().to_string();
            if !c.is_empty() {
                meta.insert("author".into(), c);
            }
        }
    }

    let keywords_sel = sel("meta[name=\"keywords\"]");
    if let Some(k) = doc.select(&keywords_sel).next() {
        if let Some(content) = attr_of(&k, "content") {
            let c = content.trim().to_string();
            if !c.is_empty() {
                meta.insert("keywords".into(), c);
            }
        }
    }

    for attr in ["title", "description", "image", "url", "type", "site_name", "locale"] {
        let s = sel(&format!("meta[property=\"og:{attr}\"]"));
        if let Some(el) = doc.select(&s).next() {
            if let Some(content) = attr_of(&el, "content") {
                let c = content.trim().to_string();
                if !c.is_empty() {
                    meta.insert(format!("og:{attr}"), c);
                }
            }
        }
    }

    for attr in ["card", "site", "creator", "title", "description", "image"] {
        let by_name = sel(&format!("meta[name=\"twitter:{attr}\"]"));
        let by_prop = sel(&format!("meta[property=\"twitter:{attr}\"]"));
        let val = doc
            .select(&by_name)
            .next()
            .and_then(|e| attr_of(&e, "content"))
            .or_else(|| doc.select(&by_prop).next().and_then(|e| attr_of(&e, "content")));
        if let Some(content) = val {
            let c = content.trim().to_string();
            if !c.is_empty() {
                meta.insert(format!("twitter:{attr}"), c);
            }
        }
    }

    meta
}

// ---------------------------------------------------------------- names

pub fn extract_names(doc: &Html) -> Vec<NamedContact> {
    let mut results: Vec<NamedContact> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let jsonld_sel = sel("script[type=\"application/ld+json\"]");
    let author_sel = sel("meta[name=\"author\"]");
    let mailto_sel = sel("a[href^=\"mailto:\"]");
    let name_sel = sel("h1, h2, h3, h4, .name, [class*=\"name\"]");
    let title_sel = sel(".title, .role, [class*=\"title\"], [class*=\"role\"]");
    let nearby_title_sel = sel(".title, .role, [class*=\"title\"]");
    let nearby_name_sel = sel("h1, h2, h3, h4, strong, .name");

    // 1) JSON-LD Person nodes
    for el in doc.select(&jsonld_sel) {
        let raw = el.text().collect::<String>();
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        walk_json_persons(&parsed, &mut |mut c| {
            c.source = "jsonld".into();
            push_name(&mut results, &mut seen, c);
        });
    }

    // 2) meta author
    if let Some(a) = doc.select(&author_sel).next() {
        if let Some(content) = attr_of(&a, "content") {
            let name = content.trim().to_string();
            if !name.is_empty() {
                push_name(
                    &mut results,
                    &mut seen,
                    NamedContact { name: Some(name), title: None, email: None, source: "meta".into() },
                );
            }
        }
    }

    // 3) team/structure selectors
    let team_selectors = [
        ".team-member",
        ".staff",
        ".team",
        ".people",
        "[class*=\"team\"]",
        "[class*=\"member\"]",
        "[class*=\"staff\"]",
    ];
    let mut processed: HashSet<ego_tree::NodeId> = HashSet::new();
    for team_sel in &team_selectors {
        for el in doc.select(&sel(team_sel)) {
            if processed.contains(&el.id()) {
                continue;
            }
            processed.insert(el.id());
            let name = first_text(&el, &name_sel);
            if name.is_empty() {
                continue;
            }
            let title = first_text(&el, &title_sel);
            let email = el
                .select(&mailto_sel)
                .next()
                .and_then(|m| attr_of(&m, "href"))
                .map(|h| {
                    h.strip_prefix("mailto:")
                        .unwrap_or("")
                        .split('?')
                        .next()
                        .unwrap_or("")
                        .to_string()
                })
                .unwrap_or_default();
            push_name(
                &mut results,
                &mut seen,
                NamedContact {
                    name: Some(name),
                    title: (!title.is_empty()).then_some(title),
                    email: (!email.is_empty()).then_some(email),
                    source: "structure".into(),
                },
            );
        }
    }

    // 4) mailto proximity walk (up to 5 ancestors)
    for el in doc.select(&mailto_sel) {
        let Some(href) = attr_of(&el, "href") else { continue };
        let email = href
            .strip_prefix("mailto:")
            .unwrap_or("")
            .split('?')
            .next()
            .unwrap_or("")
            .to_string();
        if email.is_empty() {
            continue;
        }
        let mut current = el.parent();
        let mut depth = 0;
        while let Some(node) = current {
            if depth >= 5 {
                break;
            }
            depth += 1;
            if let Some(pel) = ElementRef::wrap(node) {
                let nearby_name = first_text(&pel, &nearby_name_sel);
                if !nearby_name.is_empty() {
                    let nearby_title = first_text(&pel, &nearby_title_sel);
                    push_name(
                        &mut results,
                        &mut seen,
                        NamedContact {
                            name: Some(nearby_name),
                            title: (!nearby_title.is_empty()).then_some(nearby_title),
                            email: Some(email.clone()),
                            source: "proximity".into(),
                        },
                    );
                    break;
                }
            }
            current = node.parent();
        }
    }

    results
}

fn push_name(results: &mut Vec<NamedContact>, seen: &mut HashSet<String>, c: NamedContact) {
    let name_empty = c.name.as_deref().unwrap_or("").is_empty();
    let email_empty = c.email.as_deref().unwrap_or("").is_empty();
    if name_empty && email_empty {
        return;
    }
    let key = format!(
        "{}|{}",
        c.name.as_deref().unwrap_or(""),
        c.email.as_deref().unwrap_or("")
    );
    if seen.contains(&key) || results.len() >= MAX_RESULTS_PER_FIELD {
        return;
    }
    seen.insert(key);
    results.push(c);
}

fn walk_json_persons(v: &serde_json::Value, f: &mut impl FnMut(NamedContact)) {
    match v {
        serde_json::Value::Array(items) => items.iter().for_each(|i| walk_json_persons(i, f)),
        serde_json::Value::Object(map) => {
            let type_str = map.get("@type").and_then(|t| t.as_str()).unwrap_or("");
            if type_str == "Person" || type_str.contains("Person") {
                let get = |k: &str| map.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
                let name = match (get("givenName"), get("familyName")) {
                    (Some(g), Some(f)) if !g.is_empty() && !f.is_empty() => Some(format!("{g} {f}")),
                    _ => get("name"),
                };
                f(NamedContact {
                    name,
                    title: get("jobTitle").filter(|s: &String| !s.is_empty()),
                    email: get("email").filter(|s: &String| !s.is_empty()),
                    source: String::new(), // caller stamps jsonld
                });
            }
            for val in map.values() {
                walk_json_persons(val, f);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- assembly

pub fn extract_data(doc: &Html, source_url: &str, toggles: &Toggles) -> ExtractedData {
    let mut data = ExtractedData::default();
    if toggles.emails {
        data.emails = Some(extract_emails(doc));
    }
    if toggles.phones {
        data.phones = Some(extract_phones(doc));
    }
    if toggles.domains {
        data.domains = Some(extract_domains(doc, source_url));
    }
    if toggles.socials {
        data.socials = Some(extract_socials(doc, source_url));
    }
    if toggles.meta {
        data.meta = Some(extract_meta(doc));
    }
    if toggles.names {
        data.names = Some(extract_names(doc));
    }
    data
}

pub fn build_response(url: &str, data: ExtractedData) -> ScrapeResponse {
    let mut stats: BTreeMap<String, i64> = BTreeMap::new();
    if let Some(v) = &data.emails { stats.insert("emails".into(), v.len() as i64); }
    if let Some(v) = &data.phones { stats.insert("phones".into(), v.len() as i64); }
    if let Some(v) = &data.domains { stats.insert("domains".into(), v.len() as i64); }
    if let Some(v) = &data.socials { stats.insert("socials".into(), v.len() as i64); }
    if let Some(v) = &data.meta { stats.insert("meta".into(), v.len() as i64); }
    if let Some(v) = &data.names { stats.insert("names".into(), v.len() as i64); }

    ScrapeResponse {
        url: url.to_string(),
        scraped_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        data,
        stats,
    }
}

pub fn scrape_html(html: &str, url: Option<&str>, toggles: &Toggles) -> ScrapeResponse {
    let doc = Html::parse_document(html);
    let source_url = url.unwrap_or("https://unknown");
    let data = extract_data(&doc, source_url, toggles);
    build_response(source_url, data)
}
