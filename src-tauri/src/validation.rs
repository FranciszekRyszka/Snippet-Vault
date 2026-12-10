// Input validation and normalization for snippet writes.
//
// The Rust desktop backend previously stored whatever it was handed, while the
// web API (app/api/snippets/route.ts) enforced length limits, a language
// whitelist, and tag/model normalization. That divergence let the desktop
// store rows the web app would reject (and vice-versa). This module mirrors the
// web rules so both runtimes persist identical, well-formed data.

use crate::db::{CreateSnippetInput, Snippet, SyncRecord, UpdateSnippetInput};
use std::collections::HashSet;

const MAX_TITLE_LEN: usize = 255;
const MAX_MODEL_LEN: usize = 100;
const MAX_DEVICE_LEN: usize = 64;
const MAX_COLLECTION_LEN: usize = 100;
// An emoji can be several Unicode scalar values (ZWJ sequences, skin-tone
// modifiers), so allow a small handful of chars rather than exactly one.
const MAX_ICON_LEN: usize = 16;
const MAX_TAGS: usize = 20;
// Match the server's sync ingress caps (app/api/sync/route.ts) so both
// directions bound the same fields to the same sizes.
const MAX_CODE_LEN: usize = 500_000;
const MAX_DESC_LEN: usize = 100_000;
const TIMESTAMP_FMT: &str = "%Y-%m-%d %H:%M:%S";

/// Languages accepted by the app. Kept in sync with lib/languages.ts.
const VALID_LANGUAGES: &[&str] = &[
    "text", "markdown", "javascript", "typescript", "python", "java", "csharp",
    "cpp", "c", "go", "rust", "ruby", "php", "swift", "kotlin", "sql", "html",
    "css", "scss", "bash", "powershell", "yaml", "json", "xml", "toml",
    "dockerfile", "graphql", "lua", "r", "dart", "elixir", "haskell", "scala",
    "perl",
];

fn is_valid_language(lang: &str) -> bool {
    VALID_LANGUAGES.contains(&lang)
}

/// Truncate to at most `max` characters (Unicode scalar values), close enough
/// to JS `String.prototype.slice` for our limits and never splitting a char.
fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// trim → lowercase → drop empties → dedupe → cap at 20, matching the web route.
fn normalize_tags(tags: Option<Vec<String>>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for t in tags.unwrap_or_default() {
        let cleaned = t.trim().to_lowercase();
        if cleaned.is_empty() {
            continue;
        }
        if seen.insert(cleaned.clone()) {
            out.push(cleaned);
            if out.len() >= MAX_TAGS {
                break;
            }
        }
    }
    out
}

fn normalize_model(model: Option<String>) -> String {
    model
        .map(|m| truncate_chars(m.trim(), MAX_MODEL_LEN))
        .unwrap_or_default()
}

/// Coerce an entry kind to the allowed set. Anything that isn't exactly "code"
/// (missing, empty, unknown value from a newer/hostile peer) becomes "prompt" —
/// the safe default for a *prompt* vault. Never rejects.
fn normalize_kind(kind: Option<String>) -> String {
    match kind.as_deref().map(str::trim) {
        Some("code") => "code".to_string(),
        _ => "prompt".to_string(),
    }
}

/// The per-prompt color palette. Kept in sync with lib/prompt-colors.ts and the
/// web `sanitizeColor` allow-list (lib/api-utils.ts).
const VALID_COLORS: &[&str] = &[
    "red", "orange", "amber", "green", "teal", "blue", "violet", "pink",
];

/// Coerce a color to the allowed palette. Anything outside it (missing, empty,
/// unknown value from a newer/hostile peer) becomes "" — no color. Never rejects.
fn normalize_color(color: Option<String>) -> String {
    match color.as_deref().map(str::trim) {
        Some(c) if VALID_COLORS.contains(&c) => c.to_string(),
        _ => String::new(),
    }
}

/// Normalize a collection (folder) label: trim and cap length. A free-form
/// single label ("" = none); never rejects. Mirrors the web `sanitizeCollection`.
fn normalize_collection(collection: Option<String>) -> String {
    collection
        .map(|c| truncate_chars(c.trim(), MAX_COLLECTION_LEN))
        .unwrap_or_default()
}

/// Normalize a per-prompt icon (an emoji): trim and cap length. Free-form
/// ("" = none); never rejects. Mirrors the web `sanitizeIcon`.
fn normalize_icon(icon: Option<String>) -> String {
    icon
        .map(|i| truncate_chars(i.trim(), MAX_ICON_LEN))
        .unwrap_or_default()
}

/// Return `ts` if it parses as our stored timestamp format, else `fallback`.
fn valid_timestamp_or(ts: &str, fallback: &str) -> String {
    if chrono::NaiveDateTime::parse_from_str(ts, TIMESTAMP_FMT).is_ok() {
        ts.to_string()
    } else {
        fallback.to_string()
    }
}

/// Shared required-field / length / language checks. Mirrors the web POST which
/// rejects empty title or code and an unknown language, and caps the title.
fn validate_core(title: &str, code: &str, language: &str) -> Result<(), String> {
    if title.is_empty() || code.is_empty() {
        return Err("Title and code are required".to_string());
    }
    if title.chars().count() > MAX_TITLE_LEN {
        return Err("Title must be 255 characters or fewer".to_string());
    }
    if !is_valid_language(language) {
        return Err("Invalid language".to_string());
    }
    Ok(())
}

/// Validate and normalize a create payload, or return a user-facing error.
pub fn sanitize_create(mut input: CreateSnippetInput) -> Result<CreateSnippetInput, String> {
    validate_core(&input.title, &input.code, &input.language)?;
    input.tags = Some(normalize_tags(input.tags.take()));
    input.model = Some(normalize_model(input.model.take()));
    input.kind = Some(normalize_kind(input.kind.take()));
    input.color = Some(normalize_color(input.color.take()));
    input.collection = Some(normalize_collection(input.collection.take()));
    input.icon = Some(normalize_icon(input.icon.take()));
    Ok(input)
}

/// Validate and normalize an update payload, or return a user-facing error.
pub fn sanitize_update(mut input: UpdateSnippetInput) -> Result<UpdateSnippetInput, String> {
    validate_core(&input.title, &input.code, &input.language)?;
    input.tags = Some(normalize_tags(input.tags.take()));
    input.model = Some(normalize_model(input.model.take()));
    input.kind = Some(normalize_kind(input.kind.take()));
    input.color = Some(normalize_color(input.color.take()));
    input.collection = Some(normalize_collection(input.collection.take()));
    input.icon = Some(normalize_icon(input.icon.take()));
    Ok(input)
}

/// Validate and normalize a restore payload. Same field rules as create, plus
/// clamping a non-negative usage count (an out-of-range value could later
/// overflow to a REAL and break every read) and rejecting bogus timestamps that
/// would otherwise pin the row to the top of the sort forever.
pub fn sanitize_restore(mut s: Snippet) -> Result<Snippet, String> {
    validate_core(&s.title, &s.code, &s.language)?;
    s.tags = normalize_tags(Some(s.tags));
    s.model = truncate_chars(s.model.trim(), MAX_MODEL_LEN);
    s.kind = normalize_kind(Some(s.kind));
    s.color = normalize_color(Some(s.color));
    s.last_device = truncate_chars(s.last_device.trim(), MAX_DEVICE_LEN);
    s.collection = normalize_collection(Some(s.collection));
    s.icon = normalize_icon(Some(s.icon));
    s.copy_count = s.copy_count.clamp(0, i64::MAX - 1);

    let now = chrono::Utc::now().format(TIMESTAMP_FMT).to_string();
    s.created_at = valid_timestamp_or(&s.created_at, &now);
    s.updated_at = valid_timestamp_or(&s.updated_at, &now);
    s.last_used_at = s
        .last_used_at
        .filter(|ts| chrono::NaiveDateTime::parse_from_str(ts, TIMESTAMP_FMT).is_ok());
    Ok(s)
}

/// Clamp an untrusted record received *from* the sync server before it's written
/// to the local database. Mirrors the server's own ingress normalization
/// (app/api/sync/route.ts `normalizeIncoming`) so a malicious or MITM'd server
/// can't poison local rows with over-long fields or — the important one — a
/// bogus `updated_at` that, under the string-compared newest-wins merge, would
/// win forever and could never be overwritten by a legitimate later edit.
///
/// Unlike create/update this never *rejects* a record (sync must tolerate peers
/// on newer app versions, e.g. unknown languages) — it only bounds values. An
/// invalid timestamp falls back to "now", which still loses to any genuinely
/// newer edit, so it degrades gracefully instead of pinning the row.
pub fn sanitize_sync_record(mut r: SyncRecord) -> SyncRecord {
    let now = chrono::Utc::now().format(TIMESTAMP_FMT).to_string();
    r.title = truncate_chars(&r.title, MAX_TITLE_LEN);
    r.description = truncate_chars(&r.description, MAX_DESC_LEN);
    r.code = truncate_chars(&r.code, MAX_CODE_LEN);
    r.model = truncate_chars(r.model.trim(), MAX_MODEL_LEN);
    r.kind = normalize_kind(Some(r.kind));
    r.color = normalize_color(Some(r.color));
    r.last_device = truncate_chars(r.last_device.trim(), MAX_DEVICE_LEN);
    r.collection = normalize_collection(Some(r.collection));
    r.icon = normalize_icon(Some(r.icon));
    r.tags = normalize_tags(Some(r.tags));
    r.copy_count = r.copy_count.clamp(0, i64::MAX - 1);
    r.created_at = valid_timestamp_or(&r.created_at, &now);
    r.updated_at = valid_timestamp_or(&r.updated_at, &now);
    r.last_used_at = r
        .last_used_at
        .filter(|ts| chrono::NaiveDateTime::parse_from_str(ts, TIMESTAMP_FMT).is_ok());
    r
}

/// Whether the AI provider endpoint may receive the stored API key. HTTPS is
/// always fine. Plain HTTP is allowed only for loopback and private-network hosts
/// (local LLM servers such as Ollama or LM Studio), never for a public host,
/// where the key would cross the internet in cleartext.
pub fn ai_endpoint_allows_key(url: &str) -> Result<(), String> {
    let parsed = tauri::Url::parse(url.trim())
        .map_err(|_| "Enter a valid AI endpoint URL (https://…).".to_string())?;
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if is_local_host(parsed.host_str().unwrap_or_default()) => Ok(()),
        "http" => Err(
            "Plain http:// is only allowed for a local or private-network AI server. \
             Use https:// for this endpoint."
                .to_string(),
        ),
        _ => Err("The AI endpoint must start with https://.".to_string()),
    }
}

fn is_local_host(host: &str) -> bool {
    use std::net::IpAddr;
    let host = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => {
                let first = v6.segments()[0];
                v6.is_loopback()
                    || (first & 0xfe00) == 0xfc00 // unique local fc00::/7
                    || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
            }
        };
    }
    host == "localhost"
        || [".localhost", ".local", ".lan", ".home.arpa", ".internal"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

#[cfg(test)]
mod ai_endpoint_tests {
    use super::ai_endpoint_allows_key;

    #[test]
    fn https_is_always_allowed() {
        assert!(ai_endpoint_allows_key("https://api.openai.com/v1").is_ok());
        assert!(ai_endpoint_allows_key("https://8.8.8.8/v1").is_ok());
    }

    #[test]
    fn http_is_allowed_for_local_and_private_hosts() {
        for url in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:1234/v1",
            "http://[::1]:8080/v1",
            "http://192.168.1.20:11434/v1",
            "http://10.0.0.5/v1",
            "http://172.16.3.4/v1",
            "http://[fd00::5]/v1",
            "http://gpu-box.local:11434/v1",
            "http://nas.lan/v1",
        ] {
            assert!(ai_endpoint_allows_key(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn http_is_refused_for_public_hosts_and_other_schemes() {
        for url in [
            "http://api.openai.com/v1",
            "http://8.8.8.8/v1",
            "http://172.32.0.1/v1",
            "http://localhost.attacker.example/v1",
            "ftp://example.com/v1",
            "not a url",
        ] {
            assert!(ai_endpoint_allows_key(url).is_err(), "{url}");
        }
    }
}
