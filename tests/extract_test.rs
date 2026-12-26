use glean::extract::{extract_data, scrape_html};
use glean::types::Toggles;

const SAMPLE: &str = r#"
<html lang="en">
<head>
  <title>Acme Corp — Contact</title>
  <meta name="description" content="We build widgets.">
  <meta name="author" content="Jane Doe">
  <meta property="og:title" content="Acme Corp">
  <link rel="canonical" href="https://acme.example.com/contact">
  <script type="application/ld+json">
    {"@context":"https://schema.org","@type":"Person","name":"John Smith","jobTitle":"CEO","email":"john@acme.example.com"}
  </script>
</head>
<body>
  <a href="mailto:hello@acme.example.com">Email us</a>
  <a href="tel:+15551234567">Call</a>
  <p>Contact sales at sales@acme.example.com or reach me [at] acme [dot] example [dot] com</p>
  <a href="https://www.linkedin.com/company/acme">LinkedIn</a>
  <a href="https://twitter.com/acme">Twitter</a>
  <a href="https://github.com/acme">GitHub</a>
  <a href="https://partner.example.org">Partner</a>
  <div class="team-member">
    <h3>Jane Doe</h3>
    <span class="title">CTO</span>
    <a href="mailto:jane@acme.example.com">jane@acme.example.com</a>
  </div>
</body>
</html>
"#;

#[test]
fn emails_from_all_sources() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let emails = glean::extract::extract_emails(&doc);
    let values: Vec<&str> = emails.iter().map(|e| e.value.as_str()).collect();
    assert!(values.contains(&"hello@acme.example.com"), "mailto missing: {values:?}");
    assert!(values.contains(&"sales@acme.example.com"), "text missing");
    assert!(values.contains(&"me@acme.example"), "obfuscated missing");
    assert!(values.contains(&"john@acme.example.com"), "jsonld missing");
    assert!(emails.iter().any(|e| e.source == "mailto"));
    assert!(emails.iter().any(|e| e.source == "obfuscated"));
    assert!(emails.iter().all(|e| e.value == e.value.to_lowercase()));
}

#[test]
fn phones_from_tel() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let phones = glean::extract::extract_phones(&doc);
    assert!(phones.iter().any(|p| p.value == "+15551234567"), "phone missing: {phones:?}");
}

#[test]
fn socials_grouped_by_platform() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let socials = glean::extract::extract_socials(&doc, "https://acme.example.com/contact");
    assert!(socials.contains_key("linkedin"));
    assert!(socials.contains_key("twitter"));
    assert!(socials.contains_key("github"));
    assert!(socials.get("linkedin").unwrap()[0].contains("linkedin.com"));
}

#[test]
fn domains_external_only_and_sorted() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let domains = glean::extract::extract_domains(&doc, "https://acme.example.com/contact");
    assert!(domains.contains(&"www.linkedin.com".to_string()));
    assert!(domains.contains(&"twitter.com".to_string()));
    assert!(!domains.contains(&"acme.example.com".to_string()), "internal domain leaked");
    let mut sorted = domains.clone();
    sorted.sort();
    assert_eq!(domains, sorted);
}

#[test]
fn meta_title_description_og() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let meta = glean::extract::extract_meta(&doc);
    assert_eq!(meta.get("title").unwrap(), "Acme Corp — Contact");
    assert_eq!(meta.get("description").unwrap(), "We build widgets.");
    assert_eq!(meta.get("og:title").unwrap(), "Acme Corp");
    assert_eq!(meta.get("author").unwrap(), "Jane Doe");
    assert_eq!(meta.get("canonical").unwrap(), "https://acme.example.com/contact");
    assert_eq!(meta.get("lang").unwrap(), "en");
}

#[test]
fn names_from_jsonld_and_structure() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let names = glean::extract::extract_names(&doc);
    assert!(names.iter().any(|n| n.name.as_deref() == Some("John Smith")
        && n.source == "jsonld"
        && n.title.as_deref() == Some("CEO")));
    assert!(names.iter().any(|n| n.name.as_deref() == Some("Jane Doe")
        && n.source == "structure"
        && n.email.as_deref() == Some("jane@acme.example.com")));
    assert!(names.iter().any(|n| n.name.as_deref() == Some("Jane Doe") && n.source == "meta"));
}

#[test]
fn toggles_respected_and_response_shape() {
    let t = Toggles { emails: true, phones: false, domains: false, socials: false, meta: true, names: false };
    let resp = scrape_html(SAMPLE, Some("https://acme.example.com/contact"), &t);
    assert_eq!(resp.url, "https://acme.example.com/contact");
    assert!(resp.data.emails.is_some());
    assert!(resp.data.phones.is_none());
    assert!(resp.data.socials.is_none());
    assert!(resp.data.names.is_none());
    assert_eq!(resp.stats.get("emails"), Some(&5));
    assert!(resp.scraped_at.contains("T"));
    assert!(resp.scraped_at.ends_with('Z'));
}

#[test]
fn full_extract_data_assembles_all_fields() {
    let doc = scraper::Html::parse_document(SAMPLE);
    let data = extract_data(&doc, "https://acme.example.com/contact", &Toggles::all());
    assert!(data.emails.is_some() && data.phones.is_some() && data.domains.is_some()
        && data.socials.is_some() && data.meta.is_some() && data.names.is_some());
}
