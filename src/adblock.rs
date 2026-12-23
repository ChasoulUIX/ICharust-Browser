//! ICharust Shield — adblock bawaan.
//!
//! Dua lapis:
//! 1. Daftar bawaan (offline) yang selalu tersedia.
//! 2. EasyList + EasyPrivacy yang diunduh & dikonversi dari format ABP
//!    menjadi format WebKit Content Blocker di dalam proses Rust ini.
//!
//! Aturan dieksekusi oleh WebKit sebelum request jaringan / render terjadi,
//! bukan dengan menyembunyikan elemen setelah halaman dimuat.

use std::collections::{BTreeMap, HashSet};
use std::ffi::{CStr, CString, c_void};
use std::ptr;
use std::sync::OnceLock;
use std::time::Duration;

use gtk::glib;
use gtk::glib::translate::ToGlibPtr;
use serde::{Deserialize, Serialize};
use webkit2gtk::ffi;

pub const LIST_BUILTIN: &str = "builtin";
pub const LIST_EASYLIST: &str = "easylist";
pub const LIST_EASYPRIVACY: &str = "easyprivacy";

pub const EASYLIST_URL: &str = "https://easylist.to/easylist/easylist.txt";
pub const EASYPRIVACY_URL: &str = "https://easylist.to/easylist/easyprivacy.txt";

const STORE_ID_BUILTIN: &str = "icharust_builtin";
const STORE_ID_EASYLIST: &str = "icharust_easylist";
const STORE_ID_EASYPRIVACY: &str = "icharust_easyprivacy";

pub fn store_id(list: &str) -> &'static str {
    match list {
        LIST_EASYLIST => STORE_ID_EASYLIST,
        LIST_EASYPRIVACY => STORE_ID_EASYPRIVACY,
        _ => STORE_ID_BUILTIN,
    }
}

pub fn list_url(list: &str) -> Option<&'static str> {
    match list {
        LIST_EASYLIST => Some(EASYLIST_URL),
        LIST_EASYPRIVACY => Some(EASYPRIVACY_URL),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ListMeta {
    #[serde(default)]
    pub updated_at: Option<u64>,
    #[serde(default)]
    pub rules: u64,
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct FilterMeta {
    #[serde(default)]
    pub builtin: ListMeta,
    #[serde(default)]
    pub easylist: ListMeta,
    #[serde(default)]
    pub easyprivacy: ListMeta,
    #[serde(default)]
    pub auto_attempted: bool,
}

impl FilterMeta {
    pub fn get(&self, list: &str) -> &ListMeta {
        match list {
            LIST_EASYLIST => &self.easylist,
            LIST_EASYPRIVACY => &self.easyprivacy,
            _ => &self.builtin,
        }
    }

    pub fn get_mut(&mut self, list: &str) -> &mut ListMeta {
        match list {
            LIST_EASYLIST => &mut self.easylist,
            LIST_EASYPRIVACY => &mut self.easyprivacy,
            _ => &mut self.builtin,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ListStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub rules: u64,
    pub active: bool,
    pub compiled: bool,
    pub updated_at: Option<u64>,
    pub version: String,
    pub can_update: bool,
}

pub fn list_title(list: &str) -> (&'static str, &'static str) {
    match list {
        LIST_EASYLIST => ("EasyList", "Filter iklan populer untuk situs di seluruh dunia"),
        LIST_EASYPRIVACY => ("EasyPrivacy", "Memblokir skrip pelacak, analitik, dan fingerprinting"),
        _ => ("ICharust Shield Core", "Perlindungan bawaan yang bekerja offline"),
    }
}

// ---------------------------------------------------------------------------
// WebKit user content filter bindings (manual FFI — gtk-rs tidak membungkus
// WebKitUserContentFilterStore secara lengkap).
// ---------------------------------------------------------------------------

pub struct FilterStore(*mut ffi::WebKitUserContentFilterStore);

pub struct UserContentFilter(*mut ffi::WebKitUserContentFilter);

impl UserContentFilter {
    fn from_ptr(ptr: *mut ffi::WebKitUserContentFilter) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    fn ptr(&self) -> *mut ffi::WebKitUserContentFilter {
        self.0
    }
}

impl Clone for UserContentFilter {
    fn clone(&self) -> Self {
        unsafe {
            let p = ffi::webkit_user_content_filter_ref(self.0);
            Self(p)
        }
    }
}

impl Drop for UserContentFilter {
    fn drop(&mut self) {
        unsafe { ffi::webkit_user_content_filter_unref(self.0) }
    }
}

impl Drop for FilterStore {
    fn drop(&mut self) {
        unsafe { glib::gobject_ffi::g_object_unref(self.0 as *mut _) }
    }
}

impl FilterStore {
    pub fn new(storage_path: &str) -> Option<Self> {
        let c_path = CString::new(storage_path).ok()?;
        let ptr = unsafe { ffi::webkit_user_content_filter_store_new(c_path.as_ptr()) };
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    /// Simpan + kompilasi daftar filter. Callback selalu dipanggil di main thread.
    pub fn save<F>(&self, identifier: &str, json: &str, callback: F)
    where
        F: FnOnce(Result<UserContentFilter, String>) + 'static,
    {
        let Ok(c_ident) = CString::new(identifier) else {
            callback(Err("identifier tidak valid".into()));
            return;
        };
        let bytes = glib::Bytes::from(json.as_bytes());
        let data = Box::new(AsyncData {
            store: self.0,
            callback: Box::new(callback),
        });
        unsafe {
            ffi::webkit_user_content_filter_store_save(
                self.0,
                c_ident.as_ptr(),
                bytes.to_glib_none().0,
                ptr::null_mut(),
                Some(save_trampoline),
                Box::into_raw(data) as *mut c_void,
            );
        }
    }

    /// Muat filter yang sudah pernah dikompilasi.
    pub fn load<F>(&self, identifier: &str, callback: F)
    where
        F: FnOnce(Result<UserContentFilter, String>) + 'static,
    {
        let Ok(c_ident) = CString::new(identifier) else {
            callback(Err("identifier tidak valid".into()));
            return;
        };
        let data = Box::new(AsyncData {
            store: self.0,
            callback: Box::new(callback),
        });
        unsafe {
            ffi::webkit_user_content_filter_store_load(
                self.0,
                c_ident.as_ptr(),
                ptr::null_mut(),
                Some(load_trampoline),
                Box::into_raw(data) as *mut c_void,
            );
        }
    }
}

struct AsyncData {
    store: *mut ffi::WebKitUserContentFilterStore,
    callback: Box<dyn FnOnce(Result<UserContentFilter, String>)>,
}

fn error_message(err: *mut glib::ffi::GError) -> String {
    if err.is_null() {
        return "kesalahan tidak diketahui".to_string();
    }
    unsafe {
        let msg = CStr::from_ptr((*err).message).to_string_lossy().into_owned();
        glib::ffi::g_error_free(err);
        msg
    }
}

unsafe extern "C" fn save_trampoline(
    _source: *mut glib::gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let data = unsafe { Box::from_raw(user_data as *mut AsyncData) };
    let mut err: *mut glib::ffi::GError = ptr::null_mut();
    let ptr = unsafe {
        ffi::webkit_user_content_filter_store_save_finish(data.store, res, &mut err)
    };
    if ptr.is_null() {
        (data.callback)(Err(format!("Gagal mengompilasi filter: {}", error_message(err))));
    } else {
        (data.callback)(Ok(UserContentFilter(ptr)));
    }
}

unsafe extern "C" fn load_trampoline(
    _source: *mut glib::gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let data = unsafe { Box::from_raw(user_data as *mut AsyncData) };
    let mut err: *mut glib::ffi::GError = ptr::null_mut();
    let ptr = unsafe {
        ffi::webkit_user_content_filter_store_load_finish(data.store, res, &mut err)
    };
    if ptr.is_null() {
        (data.callback)(Err(error_message(err)));
    } else {
        (data.callback)(Ok(UserContentFilter(ptr)));
    }
}

pub fn add_filter_to_manager(manager: &webkit2gtk::UserContentManager, filter: &UserContentFilter) {
    use gtk::glib::prelude::Cast;
    let obj: &glib::Object = manager.upcast_ref();
    let stash: glib::translate::Stash<'_, *mut glib::gobject_ffi::GObject, glib::Object> =
        glib::translate::ToGlibPtr::to_glib_none(obj);
    unsafe {
        ffi::webkit_user_content_manager_add_filter(
            stash.0 as *mut ffi::WebKitUserContentManager,
            filter.ptr(),
        );
    }
}

pub fn remove_all_filters_from_manager(manager: &webkit2gtk::UserContentManager) {
    use gtk::glib::prelude::Cast;
    let obj: &glib::Object = manager.upcast_ref();
    let stash: glib::translate::Stash<'_, *mut glib::gobject_ffi::GObject, glib::Object> =
        glib::translate::ToGlibPtr::to_glib_none(obj);
    unsafe {
        ffi::webkit_user_content_manager_remove_all_filters(
            stash.0 as *mut ffi::WebKitUserContentManager,
        );
    }
}

// ---------------------------------------------------------------------------
// Built-in offline list
// ---------------------------------------------------------------------------

pub fn builtin_rules_json() -> &'static str {
    static CACHE: OnceLock<String> = OnceLock::new();
    CACHE.get_or_init(build_builtin_json)
}

fn build_builtin_json() -> String {
    let mut rules: Vec<serde_json::Value> = Vec::new();
    let mut push_block = |domain: &str, load_type: Option<&str>| {
        let rx = format!("^[^:]+://+([^:/]+\\.)?{}[:/].*", escape_re(domain));
        let mut trigger = serde_json::json!({ "url-filter": rx });
        if let Some(lt) = load_type {
            trigger["load-type"] = serde_json::json!([lt]);
        }
        rules.push(serde_json::json!({
            "trigger": trigger,
            "action": { "type": "block" }
        }));
    };

    // Jaringan iklan utama — diblokir di semua konteks.
    const AD_DOMAINS: &[&str] = &[
        "doubleclick.net", "googlesyndication.com", "googleadservices.com",
        "googletagservices.com", "googletagmanager.com", "adservice.google.com",
        "2mdn.net", "adsrvr.org", "amazon-adsystem.com", "adnxs.com", "pubmatic.com",
        "rubiconproject.com", "magnite.com", "openx.net", "casalemedia.com",
        "contextweb.com", "sharethrough.com", "smartadserver.com", "adform.net",
        "flashtalking.com", "adsafeprotected.com", "moatads.com", "teads.tv",
        "spotxchange.com", "spotx.tv", "yieldmo.com", "indexww.com", "sovrn.com",
        "lijit.com", "gumgum.com", "districtm.io", "bidswitch.net", "adroll.com",
        "criteo.com", "criteo.net", "taboola.com", "outbrain.com", "zedo.com",
        "exponential.com", "tribalfusion.com", "advertising.com", "adap.tv",
        "yieldmanager.com", "rightmedia.com", "atwola.com", "revsci.net",
        "serving-sys.com", "mediaplex.com", "adbrite.com", "buysellads.com",
        "carbonads.com", "carbonads.net", "popads.net", "popcash.net",
        "propellerads.com", "adsterra.com", "hilltopads.net", "exoclick.com",
        "juicyads.com", "trafficjunky.net", "clickadu.com", "adcash.com",
        "mgid.com", "revcontent.com", "bidvertiser.com", "infolinks.com",
        "adf.ly", "shorte.st", "linkbucks.com", "adfly.com", "mellowads.com",
        "coinzilla.com", "a-ads.com", "cointraffic.io", "hilltopads.com",
        "adcolony.com", "applovin.com", "unityads.unity3d.com", "chartboost.com",
        "vungle.com", "inmobi.com", "startapp.com", "tapjoy.com",
        "yandexadexchange.net", "an.yandex.ru", "adfox.ru", "directadvert.ru",
        "marketgid.com", "lentainform.com", "smi2.ru", "relap.io",
        "adskeeper.com", "adskeeper.co.uk", "mediasota.com", "adxpremium.services",
    ];
    for d in AD_DOMAINS {
        push_block(d, None);
    }

    // Pelacak & analytics — hanya pihak ketiga agar tidak merusak login/pemilik situs.
    const TRACKERS: &[&str] = &[
        "google-analytics.com", "analytics.google.com", "scorecardresearch.com",
        "quantserve.com", "comscore.com", "hotjar.com", "fullstory.com",
        "mouseflow.com", "crazyegg.com", "mixpanel.com", "segment.io", "segment.com",
        "amplitude.com", "heap.io", "clarity.ms", "connect.facebook.net",
        "bat.bing.com", "analytics.tiktok.com", "sc-static.net", "snap.licdn.com",
        "px.ads.linkedin.com", "stats.wp.com", "pixel.wp.com", "mc.yandex.ru",
        "top-fwz1.mail.ru", "counter.yadro.ru", "newrelic.com", "nr-data.net",
        "bugsnag.com", "sentry-cdn.com", "branch.io", "appsflyer.com",
        "adjust.com", "kochava.com", "singular.net", "branchmetrics.io",
        "bluekai.com", "demdex.net", "omtrdc.net", "everesttech.net",
        "adsymptotic.com", "tapad.com", "krxd.net", "exelator.com",
        "agkn.com", "mathtag.com", "simpli.fi", "turn.com", "addthis.com",
        "sharethis.com", "optimizely.com", "vwo.com", "kissmetrics.com",
        "userzoom.com", "qualaroo.com", "surveymonkey.com", "qualtrics.com",
    ];
    for d in TRACKERS {
        push_block(d, Some("third-party"));
    }

    // Popup / redirect iklan.
    const POPUP_DOMAINS: &[&str] = &[
        "popads.net", "popcash.net", "propellerads.com", "adsterra.com",
        "hilltopads.net", "clickadu.com", "adcash.com", "popmyads.com",
        "popunder.net", "onclickads.net", "onclkds.com", "clickfuse.com",
    ];
    for d in POPUP_DOMAINS {
        let rx = format!("^[^:]+://+([^:/]+\\.)?{}[:/].*", escape_re(d));
        rules.push(serde_json::json!({
            "trigger": { "url-filter": rx, "resource-type": ["popup", "document"] },
            "action": { "type": "block" }
        }));
    }

    // Cosmetic: elemen iklan yang tersisa / placeholder.
    const GENERIC_COSMETIC: &[&str] = &[
        "ins.adsbygoogle", ".adsbygoogle", "#google_ads_iframe",
        "iframe[id^=\"google_ads_iframe\"]", "iframe[name^=\"google_ads_iframe\"]",
        "iframe[src*=\"doubleclick.net\"]", "iframe[src*=\"googlesyndication.com\"]",
        "div[id^=\"div-gpt-ad\"]", "div[id^=\"google_ads_iframe\"]",
        "iframe[id^=\"aswift_\"]", "ins[data-ad-client]", "ins[data-ad-slot]",
        "[id^=\"taboola-\"]", "[class^=\"trc_rbox\"]", ".trc_rbox_div",
        ".OUTBRAIN", "[class*=\"outbrain-widget\"]", "[id^=\"criteo-\"]",
        ".adsbox", ".ad-banner", ".advertisement", ".ad-slot", ".ad-unit",
        ".ad-wrapper", ".ad-container", ".advert", "[data-ad-slot]",
        "[data-ad-unit]", "[data-advertisement]", ".sponsored-ad",
        ".ads-container", ".ad-placeholder", ".ad-holder", ".banner-ad",
        ".dfp-ad", ".gpt-ad", ".adsense", "#ad-banner", "#ad-wrapper",
    ];
    let mut chunks: Vec<String> = Vec::new();
    for chunk in GENERIC_COSMETIC.chunks(12) {
        chunks.push(chunk.join(", "));
    }
    for selector in chunks {
        rules.push(serde_json::json!({
            "trigger": { "url-filter": ".*" },
            "action": { "type": "css-display-none", "selector": selector }
        }));
    }

    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
}

pub fn builtin_rule_count() -> u64 {
    serde_json::from_str::<Vec<serde_json::Value>>(builtin_rules_json())
        .map(|v| v.len() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// ABP -> WebKit Content Blocker converter
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct Rule {
    trigger: Trigger,
    action: Action,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Trigger {
    #[serde(rename = "url-filter")]
    url_filter: String,
    #[serde(rename = "resource-type", skip_serializing_if = "Option::is_none")]
    resource_type: Option<Vec<String>>,
    #[serde(rename = "load-type", skip_serializing_if = "Option::is_none")]
    load_type: Option<Vec<String>>,
    #[serde(rename = "if-domain", skip_serializing_if = "Option::is_none")]
    if_domain: Option<Vec<String>>,
    #[serde(rename = "unless-domain", skip_serializing_if = "Option::is_none")]
    unless_domain: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Action {
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    selector: Option<String>,
}

pub struct ConvertedList {
    pub json: String,
    pub rules: u64,
    pub version: String,
    pub skipped: u64,
}

fn escape_re(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' | '.' | '+' | '*' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|' => {
                out.push('\\');
                out.push(ch);
            }
            ' ' => out.push_str("%20"),
            _ => out.push(ch),
        }
    }
    out
}

const SEP: &str = r"[^a-zA-Z0-9_.%\-]";
const SEP_END: &str = r"([^a-zA-Z0-9_.%\-].*)?$";

fn abp_pattern_to_regex(pat: &str, domain_anchor: bool) -> Option<String> {
    if pat.is_empty() {
        return None;
    }
    let mut pat = pat.to_string();
    let mut start_anchor = false;
    let mut end_anchor = false;
    if domain_anchor {
        start_anchor = true;
    } else if let Some(rest) = pat.strip_prefix('|') {
        start_anchor = true;
        pat = rest.to_string();
    }
    if let Some(rest) = pat.strip_suffix('|') {
        end_anchor = true;
        pat = rest.to_string();
    }
    if pat.contains("||") {
        return None;
    }
    // ||host^ -> host diikuti ':' atau '/'
    if domain_anchor && pat.ends_with('^') && !pat.contains('/') && !pat.contains('*') {
        let host = &pat[..pat.len() - 1];
        if !host.is_empty() && !host.starts_with('.') && !host.starts_with('*') {
            return Some(format!(
                r"^[^:]+://+([^:/]+\.)?{}[:/].*",
                escape_re(host)
            ));
        }
    }
    let mut out = String::new();
    if domain_anchor {
        out.push_str(r"^[^:]+://+([^:/]+\.)?");
    } else if start_anchor {
        out.push('^');
    } else {
        out.push_str(".*");
    }
    let n = pat.len();
    for (i, ch) in pat.char_indices() {
        match ch {
            '*' => out.push_str(".*"),
            '^' => {
                if i + ch.len_utf8() == n {
                    out.push_str(SEP_END);
                } else {
                    out.push_str(SEP);
                }
            }
            '|' => return None,
            _ => {
                let mut buf = [0u8; 4];
                out.push_str(&escape_re(ch.encode_utf8(&mut buf)));
            }
        }
    }
    if !end_anchor && !out.ends_with(".*") && !out.ends_with('$') {
        out.push_str(".*");
    }
    while out.contains(".*.*") {
        out = out.replace(".*.*", ".*");
    }
    Some(out)
}

struct ParsedOptions {
    resource_types: Vec<String>,
    load_type: Option<String>,
    if_domains: Vec<String>,
    unless_domains: Vec<String>,
}

fn parse_options(optstr: &str) -> Option<ParsedOptions> {
    let mut types: Vec<String> = Vec::new();
    let mut load: Option<String> = None;
    let mut if_dom: Vec<String> = Vec::new();
    let mut un_dom: Vec<String> = Vec::new();

    const IGNORE: &[&str] = &[
        "important", "redirect", "empty", "mp4", "doc", "xhr", "css", "js", "frame",
    ];
    const UNSUPPORTED: &[&str] = &[
        "subdocument", "object", "object-subrequest", "ping", "websocket", "webrtc",
        "other", "csp", "rewrite", "removeparam", "header", "permissions", "method",
        "to", "from", "denyallow", "all", "elemhide", "generichide", "genericblock",
        "specifichide", "inline-script", "inline-font", "match-case", "sitekey",
        "cookie", "cname", "strict1p", "strict3p", "ipaddress", "uritransform",
    ];

    for raw in optstr.split(',') {
        let o = raw.trim();
        if o.is_empty() {
            continue;
        }
        let neg = o.starts_with('~');
        let body = if neg { &o[1..] } else { o };
        let (name_raw, val) = match body.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (body, None),
        };
        let name = name_raw.to_ascii_lowercase();
        if name == "badfilter" {
            return None;
        }
        if name == "third-party" || name == "3p" {
            load = Some(if neg { "first-party" } else { "third-party" }.to_string());
            continue;
        }
        if name == "first-party" || name == "1p" {
            load = Some(if neg { "third-party" } else { "first-party" }.to_string());
            continue;
        }
        if name == "domain" || name == "from" {
            if neg {
                return None;
            }
            for part in val.unwrap_or("").split('|') {
                let part = part.trim().to_ascii_lowercase();
                if part.is_empty() {
                    continue;
                }
                if let Some(d) = part.strip_prefix('~') {
                    if !d.is_empty() {
                        un_dom.push(d.to_string());
                    }
                } else {
                    if_dom.push(part);
                }
            }
            continue;
        }
        if name == "to" {
            return None;
        }
        if name == "popup" {
            if !neg {
                types.push("popup".to_string());
            }
            continue;
        }
        let mapped = match name.as_str() {
            "script" => Some("script"),
            "image" => Some("image"),
            "stylesheet" => Some("style-sheet"),
            "xmlhttprequest" => Some("raw"),
            "media" => Some("media"),
            "font" => Some("font"),
            "document" => Some("document"),
            _ => None,
        };
        if let Some(m) = mapped {
            if neg {
                return None;
            }
            types.push(m.to_string());
            continue;
        }
        if UNSUPPORTED.contains(&name.as_str()) {
            return None;
        }
        if IGNORE.contains(&name.as_str()) {
            continue;
        }
        // Opsi tak dikenal: lewati aturan agar tidak salah blokir.
        return None;
    }

    if !if_dom.is_empty() && !un_dom.is_empty() {
        return None;
    }
    types.sort();
    types.dedup();
    Some(ParsedOptions {
        resource_types: types,
        load_type: load,
        if_domains: if_dom,
        unless_domains: un_dom,
    })
}

fn domain_variants(dom: &str) -> Vec<String> {
    let dom = dom.trim().to_ascii_lowercase();
    let dom = dom.trim_end_matches('.').to_string();
    if dom.is_empty() || dom.contains(' ') || dom.contains('/') {
        return Vec::new();
    }
    if dom.contains('*') && !dom.starts_with("*.") {
        return Vec::new();
    }
    if let Some(base) = dom.strip_prefix("*.") {
        if base.is_empty() {
            return Vec::new();
        }
        return vec![base.to_string(), dom.clone()];
    }
    vec![dom.clone(), format!("*.{dom}")]
}

const PROC_TOKENS: &[&str] = &[
    ":has-text(", ":xpath(", ":upward(", ":remove(", ":style(", ":matches-css",
    ":matches-attr(", ":matches-path(", ":watch-attr(", ":others(", ":if(", ":if-not(",
    ":min-text-length(", ":shadow(", ":contains(", ":-abp-", "+js(", "#$#", "#?#",
];

fn selector_supported(sel: &str) -> bool {
    if sel.is_empty() || sel.len() > 400 || !sel.is_ascii() {
        return false;
    }
    if PROC_TOKENS.iter().any(|t| sel.contains(t)) {
        return false;
    }
    if sel.contains('\\') || sel.contains('{') || sel.contains('}') || sel.contains('<') {
        return false;
    }
    true
}

/// Konversi teks filter bergaya ABP menjadi JSON WebKit Content Blocker.
pub fn convert_abp(text: &str, source_name: &str) -> Result<ConvertedList, String> {
    let mut block: Vec<Rule> = Vec::new();
    let mut exceptions: Vec<Rule> = Vec::new();
    let mut generic_cos: Vec<String> = Vec::new();
    let mut generic_exc: HashSet<String> = HashSet::new();
    let mut domain_cos: Vec<Rule> = Vec::new();
    let mut seen_generic: HashSet<String> = HashSet::new();
    let mut skipped: u64 = 0;
    let mut title = source_name.to_string();
    let mut version = String::new();

    // Kumpulkan exception generik lebih dulu (urutan baris tidak terlalu penting).
    for raw in text.lines() {
        let line = raw.trim_matches(|c| c == '\u{feff}' || c == '\r' || c == ' ' || c == '\t');
        if let Some(sel) = line.strip_prefix("#@#") {
            generic_exc.insert(sel.trim().to_string());
        }
    }

    for raw in text.lines() {
        let line = raw.trim_matches(|c| c == '\u{feff}' || c == '\r' || c == ' ' || c == '\t');
        if line.is_empty() {
            continue;
        }
        if let Some(t) = line.strip_prefix("! Title:") {
            title = t.trim().to_string();
            continue;
        }
        if let Some(v) = line.strip_prefix("! Version:") {
            version = v.trim().to_string();
            continue;
        }
        if line.starts_with('!') || line.starts_with('[') {
            continue;
        }
        if !line.is_ascii() {
            skipped += 1;
            continue;
        }

        // --- Cosmetic ---
        if line.contains("##") || line.contains("#@#") || line.contains("#?#") || line.contains("#$#") {
            if line.contains("#?#") || line.contains("#$#") {
                skipped += 1;
                continue;
            }
            if let Some((doms, sel)) = line.split_once("#@#") {
                let _ = (doms, sel);
                skipped += 1;
                continue;
            }
            let (doms, sel) = line.split_once("##").unwrap();
            let sel = sel.trim();
            if !selector_supported(sel) {
                skipped += 1;
                continue;
            }
            if doms.is_empty() {
                if generic_exc.contains(sel) || !seen_generic.insert(sel.to_string()) {
                    continue;
                }
                generic_cos.push(sel.to_string());
            } else {
                let mut if_dom: Vec<String> = Vec::new();
                let mut un_dom: Vec<String> = Vec::new();
                let mut bad = false;
                for d in doms.split(',') {
                    let d = d.trim().to_ascii_lowercase();
                    if d.is_empty() {
                        continue;
                    }
                    if let Some(neg) = d.strip_prefix('~') {
                        let vs = domain_variants(neg);
                        if vs.is_empty() {
                            bad = true;
                            break;
                        }
                        un_dom.extend(vs);
                    } else {
                        let vs = domain_variants(&d);
                        if vs.is_empty() {
                            bad = true;
                            break;
                        }
                        if_dom.extend(vs);
                    }
                }
                if bad || (!if_dom.is_empty() && !un_dom.is_empty()) || (if_dom.is_empty() && un_dom.is_empty()) {
                    skipped += 1;
                    continue;
                }
                if_dom.sort();
                if_dom.dedup();
                un_dom.sort();
                un_dom.dedup();
                domain_cos.push(Rule {
                    trigger: Trigger {
                        url_filter: ".*".to_string(),
                        if_domain: if if_dom.is_empty() { None } else { Some(if_dom) },
                        unless_domain: if un_dom.is_empty() { None } else { Some(un_dom) },
                        ..Default::default()
                    },
                    action: Action {
                        kind: "css-display-none".to_string(),
                        selector: Some(sel.to_string()),
                    },
                });
            }
            continue;
        }

        // --- Regex rule /.../ ---
        if line.starts_with('/') && line.len() > 2 && line.ends_with('/') {
            skipped += 1;
            continue;
        }

        // --- Network ---
        let is_exception = line.starts_with("@@");
        let line = line.strip_prefix("@@").unwrap_or(line);
        let mut pat = line;
        let mut optstr: Option<&str> = None;
        if let Some(idx) = line.rfind('$') {
            let cand = &line[idx + 1..];
            if !cand.is_empty()
                && cand
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '~' | '=' | '|' | ',' | '.' | '-'))
            {
                pat = &line[..idx];
                optstr = Some(cand);
            }
        }
        if pat.is_empty() {
            skipped += 1;
            continue;
        }
        let domain_anchor = pat.starts_with("||");
        let exc_anchored = domain_anchor || pat.starts_with('|');
        let pat_body = if domain_anchor { &pat[2..] } else { pat };
        if pat_body.is_empty() || pat_body == "*" || !pat_body.is_ascii() {
            skipped += 1;
            continue;
        }
        let Some(rx) = abp_pattern_to_regex(pat_body, domain_anchor) else {
            skipped += 1;
            continue;
        };
        if rx.len() > 900 {
            skipped += 1;
            continue;
        }
        let mut trigger = Trigger {
            url_filter: rx,
            ..Default::default()
        };
        if let Some(opts) = optstr {
            let Some(parsed) = parse_options(opts) else {
                skipped += 1;
                continue;
            };
            if !parsed.resource_types.is_empty() {
                trigger.resource_type = Some(parsed.resource_types);
            }
            if let Some(lt) = parsed.load_type {
                trigger.load_type = Some(vec![lt]);
            }
            if !parsed.if_domains.is_empty() {
                let mut variants: Vec<String> = Vec::new();
                let mut bad = false;
                for d in &parsed.if_domains {
                    let vs = domain_variants(d);
                    if vs.is_empty() {
                        bad = true;
                        break;
                    }
                    variants.extend(vs);
                }
                if bad {
                    skipped += 1;
                    continue;
                }
                variants.sort();
                variants.dedup();
                trigger.if_domain = Some(variants);
            }
            if !parsed.unless_domains.is_empty() {
                let mut variants: Vec<String> = Vec::new();
                let mut bad = false;
                for d in &parsed.unless_domains {
                    let vs = domain_variants(d);
                    if vs.is_empty() {
                        bad = true;
                        break;
                    }
                    variants.extend(vs);
                }
                if bad {
                    skipped += 1;
                    continue;
                }
                variants.sort();
                variants.dedup();
                trigger.unless_domain = Some(variants);
            }
        }
        if is_exception {
            if exc_anchored {
                exceptions.push(Rule {
                    trigger,
                    action: Action {
                        kind: "ignore-previous-rules".to_string(),
                        selector: None,
                    },
                });
            } else {
                skipped += 1;
            }
        } else {
            block.push(Rule {
                trigger,
                action: Action {
                    kind: "block".to_string(),
                    selector: None,
                },
            });
        }
    }

    // Selektor generik dikelompokkan agar jumlah aturan tetap kecil.
    for chunk in generic_cos.chunks(25) {
        domain_cos.push(Rule {
            trigger: Trigger {
                url_filter: ".*".to_string(),
                ..Default::default()
            },
            action: Action {
                kind: "css-display-none".to_string(),
                selector: Some(chunk.join(", ")),
            },
        });
    }

    let mut rules = block;
    rules.extend(domain_cos);
    // Exception harus berada setelah aturan blokir agar ignore-previous-rules bekerja.
    rules.extend(exceptions);

    let json = serde_json::to_string(&rules).map_err(|e| format!("gagal serialisasi filter: {e}"))?;
    Ok(ConvertedList {
        json,
        rules: rules.len() as u64,
        version,
        skipped,
    })
}

pub fn fetch_and_convert(list: &str) -> Result<ConvertedList, String> {
    let url = list_url(list).ok_or_else(|| "daftar ini tidak dapat diunduh".to_string())?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(45)))
        .build();
    let agent = config.new_agent();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "ICharust-Browser/0.1 (+https://icharust.local)")
        .header("Accept", "text/plain,*/*")
        .call()
        .map_err(|e| format!("Gagal mengunduh {list}: {e}"))?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(24 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca {list}: {e}"))?;
    convert_abp(&body, list)
}

pub fn describe_rules(rules: &[BTreeMap<String, String>]) -> usize {
    rules.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_domain_rule() {
        let rx = abp_pattern_to_regex("doubleclick.net^", true).unwrap();
        assert_eq!(rx, r"^[^:]+://+([^:/]+\.)?doubleclick\.net[:/].*");
    }

    #[test]
    fn converts_path_rule_with_options() {
        let src = "||example.com/ads.js$script,third-party\n@@||example.com/ads.js$script\n";
        let out = convert_abp(src, "test").unwrap();
        let rules: Vec<serde_json::Value> = serde_json::from_str(&out.json).unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0]["action"]["type"], "block");
        assert_eq!(rules[0]["trigger"]["resource-type"][0], "script");
        assert_eq!(rules[0]["trigger"]["load-type"][0], "third-party");
        assert_eq!(rules[1]["action"]["type"], "ignore-previous-rules");
    }

    #[test]
    fn skips_disjunction_regex() {
        // Pola dengan | di tengah tidak didukung WebKit dan harus dilewati.
        let out = convert_abp("/ads|banner/\n||ads.example^$domain=a.com|~b.a.com\n", "test").unwrap();
        assert_eq!(out.rules, 0);
    }

    #[test]
    fn builtin_json_is_valid() {
        let rules: Vec<serde_json::Value> = serde_json::from_str(builtin_rules_json()).unwrap();
        assert!(rules.len() > 100);
    }
}
