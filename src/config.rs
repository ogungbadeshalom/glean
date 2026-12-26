pub const PORT: u16 = 3100;
pub const FETCH_TIMEOUT_MS: u64 = 15_000;
pub const USER_AGENT: &str = "Glean/1.0 (+https://github.com/ogungbadeshalom/glean)";
pub const MAX_RESULTS_PER_FIELD: usize = 500;
pub const MAX_BATCH_SIZE: usize = 25;
pub const BATCH_CONCURRENCY: usize = 5;

/// Accept header for fetches (matches original behavior).
pub const ACCEPT: &str = "text/html,application/xhtml+xml,*/*";

/// Xtract fallback service URL. Set XTRACT_URL=off to disable escalation.
pub fn xtract_url() -> Option<String> {
    match std::env::var("XTRACT_URL") {
        Ok(v) if v.eq_ignore_ascii_case("off") => None,
        Ok(v) if !v.is_empty() => Some(v),
        _ => Some("http://127.0.0.1:8765".to_string()),
    }
}

/// Platform -> URL patterns. Mirrors the original socialPlatforms table.
pub fn social_platform_of(resolved_url: &str) -> Option<&'static str> {
    let u = resolved_url.to_ascii_lowercase();
    let has = |needle: &str| u.contains(needle);
    if has("linkedin.com/") { Some("linkedin") }
    else if has("twitter.com/") || has("x.com/") { Some("twitter") }
    else if has("github.com/") { Some("github") }
    else if has("facebook.com/") || has("fb.com/") { Some("facebook") }
    else if has("instagram.com/") { Some("instagram") }
    else if has("youtube.com/") || has("youtu.be/") { Some("youtube") }
    else if has("tiktok.com/") { Some("tiktok") }
    else if has("reddit.com/") { Some("reddit") }
    else if has("discord.com/") || has("discord.gg/") { Some("discord") }
    else if has("t.me/") || has("telegram.me/") { Some("telegram") }
    else if has("wa.me/") || has("whatsapp.com/") { Some("whatsapp") }
    else if has("pinterest.com/") || has("pinterest.ca/") { Some("pinterest") }
    else if has("medium.com/") { Some("medium") }
    else if has("twitch.tv/") { Some("twitch") }
    else if has("bsky.app/") { Some("bluesky") }
    else if u.contains("mastodon.") { Some("mastodon") }
    else if has("threads.net/") { Some("threads") }
    else { None }
}
