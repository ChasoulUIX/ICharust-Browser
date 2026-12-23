//! Pembangun dokumen HTML untuk chrome browser, halaman tab baru, dan halaman error.
//! Semua aset (font, CSS, JS) ditanam ke dalam binary lewat `include_str!`/`include_bytes!`.

use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;

const INDEX_HTML: &str = include_str!("../ui/index.html");
const STYLE_CSS: &str = include_str!("../ui/style.css");
const APP_JS: &str = include_str!("../ui/app.js");
const NEWTAB_HTML: &str = include_str!("../ui/newtab.html");
const ERROR_HTML: &str = include_str!("../ui/error.html");

const FONT_INTER: &[u8] = include_bytes!("../assets/fonts/inter-var.woff2");
const FONT_SERIF: &[u8] = include_bytes!("../assets/fonts/instrument-serif-400.woff2");
const FONT_SERIF_ITALIC: &[u8] = include_bytes!("../assets/fonts/instrument-serif-400-italic.woff2");
const FONT_MONO: &[u8] = include_bytes!("../assets/fonts/jetbrains-mono-400.woff2");

fn data_uri(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", B64.encode(bytes))
}

fn fill_fonts(html: &str) -> String {
    static URIS: OnceLock<[String; 4]> = OnceLock::new();
    let [inter, serif_italic, serif, mono] = URIS.get_or_init(|| {
        [
            data_uri(FONT_INTER, "font/woff2"),
            data_uri(FONT_SERIF_ITALIC, "font/woff2"),
            data_uri(FONT_SERIF, "font/woff2"),
            data_uri(FONT_MONO, "font/woff2"),
        ]
    });
    html.replace("__FONT_INTER__", inter)
        .replace("__FONT_SERIF_ITALIC__", serif_italic)
        .replace("__FONT_SERIF__", serif)
        .replace("__FONT_MONO__", mono)
}

fn font_css() -> String {
    fill_fonts(STYLE_CSS)
}

/// Dokumen chrome browser (title bar, tab strip, toolbar, omnibox, popover, modal).
pub fn chrome_html() -> String {
    let mut css = font_css();
    // Cegah urutan `</style>` tak terduga di dalam CSS tertanam.
    css = css.replace("</style", "<\\/style");
    INDEX_HTML
        .replace("/*__STYLE__*/", &css)
        .replace("/*__SCRIPT__*/", APP_JS)
}

fn embed_json(value: &serde_json::Value) -> String {
    // `</script>` di dalam data tidak boleh menutup tag script lebih awal.
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".to_string())
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Halaman tab baru. `data` berisi: theme, private, engine, bookmarks, historyTop, shield, version.
pub fn newtab_html(data: &serde_json::Value) -> String {
    static TEMPLATE: OnceLock<String> = OnceLock::new();
    let tpl = TEMPLATE.get_or_init(|| fill_fonts(NEWTAB_HTML));
    let theme = if data.get("theme").and_then(|v| v.as_str()) == Some("light") { "light" } else { "dark" };
    tpl.replace("__THEME__", theme)
        .replace("/*__DATA__*/null", &embed_json(data))
}

/// Halaman error muat. `data` berisi: theme, url, code, msg, version.
pub fn error_html(data: &serde_json::Value) -> String {
    static TEMPLATE: OnceLock<String> = OnceLock::new();
    let tpl = TEMPLATE.get_or_init(|| fill_fonts(ERROR_HTML));
    let theme = if data.get("theme").and_then(|v| v.as_str()) == Some("light") { "light" } else { "dark" };
    tpl.replace("__THEME__", theme)
        .replace("/*__DATA__*/null", &embed_json(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_has_no_leftover_placeholders() {
        let html = chrome_html();
        assert!(!html.contains("__STYLE__"));
        assert!(!html.contains("__SCRIPT__"));
        assert!(!html.contains("__FONT_INTER__"));
        assert!(html.contains("data:font/woff2;base64,"));
        assert!(html.contains("window.ICHarust"));
    }

    #[test]
    fn newtab_escapes_script_close() {
        let data = serde_json::json!({ "theme": "light", "bookmarks": [{ "title": "</script><b>x", "url": "https://x.test" }] });
        let html = newtab_html(&data);
        assert!(html.contains("data-theme=\"light\""));
        assert!(html.contains("\\u003c/script>"));
        assert!(!html.contains("</script><b>"));
    }

    #[test]
    fn error_page_embeds_data() {
        let data = serde_json::json!({ "theme": "dark", "url": "https://nope.invalid/", "code": 1, "msg": "Name resolution failed" });
        let html = error_html(&data);
        assert!(html.contains("nope.invalid"));
        assert!(html.contains("data:font/woff2;base64,"));
    }
}
