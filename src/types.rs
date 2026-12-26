use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FoundItem {
    pub value: String,
    /// mailto | tel | text | obfuscated | jsonld
    pub source: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NamedContact {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// jsonld | meta | proximity | structure
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExtractedData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emails: Option<Vec<FoundItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phones: Option<Vec<FoundItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socials: Option<BTreeMap<String, Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<NamedContact>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScrapeResponse {
    pub url: String,
    pub scraped_at: String,
    pub data: ExtractedData,
    pub stats: BTreeMap<String, i64>,
}

/// Field toggles — default TRUE (extracted unless explicitly disabled).
#[derive(Debug, Clone, Copy, Default)]
pub struct Toggles {
    pub emails: bool,
    pub phones: bool,
    pub domains: bool,
    pub socials: bool,
    pub meta: bool,
    pub names: bool,
}

impl Toggles {
    /// All-on (the original defaults: fields are extracted unless explicitly false).
    pub fn all() -> Self {
        Toggles { emails: true, phones: true, domains: true, socials: true, meta: true, names: true }
    }
    pub fn from_query(emails: Option<bool>, phones: Option<bool>, domains: Option<bool>,
                       socials: Option<bool>, meta: Option<bool>, names: Option<bool>) -> Self {
        let mut t = Toggles::all();
        if let Some(v) = emails { t.emails = v; }
        if let Some(v) = phones { t.phones = v; }
        if let Some(v) = domains { t.domains = v; }
        if let Some(v) = socials { t.socials = v; }
        if let Some(v) = meta { t.meta = v; }
        if let Some(v) = names { t.names = v; }
        t
    }
}
