use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "ICharust";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const NEWTAB_URL: &str = "icharust://newtab";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub force_dark_web: bool,
    pub search_engine: String,
    pub homepage: String,
    pub restore_session: bool,
    pub adblock_enabled: bool,
    pub adblock_easylist: bool,
    pub adblock_easyprivacy: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            force_dark_web: true,
            search_engine: "google".to_string(),
            homepage: NEWTAB_URL.to_string(),
            restore_session: true,
            adblock_enabled: true,
            // EasyList & EasyPrivacy dikompilasi menjadi ~37 MB rule store dan
            // memakai >200 MB RAM di proses utama. Default dimatikan agar RAM
            // minimal; ICharust Shield Core (bawaan offline, ~54 KB) tetap aktif.
            adblock_easylist: false,
            adblock_easyprivacy: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub added_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at: u64,
    pub visit_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Session {
    pub tabs: Vec<String>,
    pub active: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DownloadEntry {
    pub id: u64,
    pub filename: String,
    pub url: String,
    pub destination: String,
    pub received: u64,
    pub total: u64,
    pub progress: f64,
    pub status: String, // "active" | "done" | "failed" | "cancelled"
    pub started_at: u64,
}

#[derive(Clone, Copy)]
pub struct SearchEngine {
    pub id: &'static str,
    pub name: &'static str,
    pub template: &'static str,
    pub host: &'static str,
}

pub const ENGINES: &[SearchEngine] = &[
    SearchEngine {
        id: "google",
        name: "Google",
        template: "https://www.google.com/search?q=",
        host: "google.com",
    },
    SearchEngine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        template: "https://duckduckgo.com/?q=",
        host: "duckduckgo.com",
    },
    SearchEngine {
        id: "brave",
        name: "Brave Search",
        template: "https://search.brave.com/search?q=",
        host: "search.brave.com",
    },
    SearchEngine {
        id: "bing",
        name: "Bing",
        template: "https://www.bing.com/search?q=",
        host: "bing.com",
    },
    SearchEngine {
        id: "startpage",
        name: "Startpage",
        template: "https://www.startpage.com/sp/search?query=",
        host: "startpage.com",
    },
    SearchEngine {
        id: "ecosia",
        name: "Ecosia",
        template: "https://www.ecosia.org/search?q=",
        host: "ecosia.org",
    },
];

pub fn engine_by_id(id: &str) -> &'static SearchEngine {
    ENGINES.iter().find(|e| e.id == id).unwrap_or(&ENGINES[0])
}

pub fn search_url(engine_id: &str, query: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    format!("{}{}", engine_by_id(engine_id).template, encoded)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_newtab_url(url: &str) -> bool {
    let u = url.trim();
    if u.is_empty() {
        return true;
    }
    for prefix in ["icharust://newtab", "about:newtab"] {
        if let Some(rest) = u.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#') {
                return true;
            }
        }
    }
    false
}

/// Ubah input omnibox menjadi URL yang bisa dibuka.
pub fn resolve_input(raw: &str, engine_id: &str) -> String {
    let input = raw.trim();
    if is_newtab_url(input) {
        return NEWTAB_URL.to_string();
    }
    let lower = input.to_ascii_lowercase();
    for scheme in ["https://", "http://", "file://", "about:", "view-source:", "data:"] {
        if lower.starts_with(scheme) {
            return input.to_string();
        }
    }
    if lower.starts_with("localhost") || lower.starts_with("127.0.0.1") || lower.starts_with("[::1]") {
        return format!("http://{input}");
    }
    // Domain / IP tanpa spasi dianggap URL.
    let first = input.split('/').next().unwrap_or("");
    let host_like = !input.contains(char::is_whitespace)
        && (first.contains('.') || first.contains(':'))
        && !first.starts_with('.')
        && !first.ends_with('.');
    if host_like {
        let host_only = first.split(':').next().unwrap_or(first);
        let tld = host_only.rsplit('.').next().unwrap_or("");
        let is_ip = host_only.chars().all(|c| c.is_ascii_digit() || c == '.');
        if is_ip || (tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())) {
            return format!("https://{input}");
        }
    }
    search_url(engine_id, input)
}

/// Hostname untuk ditampilkan di UI.
pub fn pretty_host(url: &str) -> String {
    if is_newtab_url(url) {
        return String::new();
    }
    if let Ok(parsed) = url::Url::parse(url) {
        let host = parsed.host_str().unwrap_or("");
        if host.is_empty() {
            return parsed.scheme().to_string();
        }
        let host = host.strip_prefix("www.").unwrap_or(host);
        match parsed.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.to_string(),
        }
    } else {
        String::new()
    }
}

pub fn file_stem_for_title(url: &str) -> String {
    pretty_host(url)
}

// ---------------------------------------------------------------------------
// Penyimpanan berkas
// ---------------------------------------------------------------------------

pub struct Storage {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub download_dir: PathBuf,
    pub filter_dir: PathBuf,
}

impl Storage {
    pub fn init() -> Self {
        let data_dir = std::env::var_os("ICHARUST_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::data_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("icharust-browser")
            });
        let cache_dir = std::env::var_os("ICHARUST_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::cache_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("icharust-browser")
            });
        let download_dir = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .unwrap_or_else(|| data_dir.join("Downloads"));
        let filter_dir = data_dir.join("filters");
        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::create_dir_all(&filter_dir);
        let _ = fs::create_dir_all(&download_dir);
        Self { data_dir, cache_dir, download_dir, filter_dir }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.data_dir.join(name)
    }

    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        fs::read_to_string(self.path(name))
            .ok()
            .and_then(|s| serde_json::from_str::<T>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save<T: Serialize>(&self, name: &str, value: &T) {
        save_json(&self.path(name), value);
    }

    pub fn filter_store_path(&self) -> PathBuf {
        self.filter_dir.join("store")
    }

    pub fn filter_meta_path(&self) -> PathBuf {
        self.filter_dir.join("meta.json")
    }

    pub fn load_filter_meta(&self) -> crate::adblock::FilterMeta {
        load_json_or_default(&self.filter_meta_path())
    }

    pub fn save_filter_meta(&self, meta: &crate::adblock::FilterMeta) {
        save_json(&self.filter_meta_path(), meta);
    }
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(value) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

pub fn load_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<T>(&s).ok())
        .unwrap_or_default()
}

pub fn unique_download_path(download_dir: &Path, suggested: &str) -> PathBuf {
    let base = sanitize_filename(suggested);
    let mut candidate = download_dir.join(&base);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(&base);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("unduhan");
    let ext = path.extension().and_then(|s| s.to_str());
    for i in 1..10000 {
        let name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        candidate = download_dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    download_dir.join(format!("unduhan-{}", now_secs()))
}

pub fn sanitize_filename(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|\0".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() { "unduhan".to_string() } else { cleaned }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_urls_and_searches() {
        assert_eq!(resolve_input("example.com", "google"), "https://example.com");
        assert_eq!(resolve_input("localhost:3000", "google"), "http://localhost:3000");
        assert_eq!(resolve_input("rust programming", "google"), "https://www.google.com/search?q=rust+programming");
        assert_eq!(resolve_input("https://foo.bar/x", "google"), "https://foo.bar/x");
        assert_eq!(resolve_input("", "google"), NEWTAB_URL);
    }

    #[test]
    fn search_encodes_query() {
        let u = search_url("duckduckgo", "apakah ini?");
        assert_eq!(u, "https://duckduckgo.com/?q=apakah+ini%3F");
    }

    #[test]
    fn pretty_host_strips_www() {
        assert_eq!(pretty_host("https://www.example.com/path"), "example.com");
        assert_eq!(pretty_host("https://sub.example.com:8443/x"), "sub.example.com:8443");
    }
}
