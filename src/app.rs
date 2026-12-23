//! Inti aplikasi ICharust Browser: jendela GTK3 frameless dengan chrome native GTK3
//! (hemat RAM, hanya 1 proses WebKit untuk konten tab) serta adblock native.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use gtk::glib;
use gtk::glib::prelude::Cast as _;
use gtk::prelude::*;
use java_script_core::ValueExt as _;
use serde_json::{json, Value};
use webkit2gtk::{
    DownloadExt, FindControllerExt, FindOptions, LoadEvent, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, NetworkError,
    PermissionRequestExt, PolicyDecision, PolicyDecisionExt, PolicyDecisionType, PolicyError,
    ResponsePolicyDecision, ResponsePolicyDecisionExt, SettingsExt, URIRequestExt, URIResponseExt,
    URISchemeRequestExt, WebContextExt, WebInspectorExt, WebViewExt,
    WebViewExtManual,
};

use crate::adblock::{
    self, FilterMeta, FilterStore, UserContentFilter, LIST_BUILTIN, LIST_EASYLIST,
    LIST_EASYPRIVACY,
};
use crate::chrome_gtk::{ChromeAction, NativeChrome, ShieldView, TabView};
use crate::config::{
    self, Bookmark, DownloadEntry, HistoryEntry, Session, Settings, Storage, APP_VERSION,
};
use crate::ui;

/// Tinggi chrome normal (titlebar 42 + toolbar 62).
const CHROME_HEIGHT: i32 = 104;
/// Waktu diam sebelum tab latar belakang dibekukan untuk menghemat RAM.
const TAB_DISCARD_AFTER: Duration = Duration::from_secs(180);
/// Batas maksimum entri riwayat di memori & disk.
const MAX_HISTORY_ENTRIES: usize = 1000;
const ZOOM_STEPS: [f64; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

pub struct LaunchOptions {
    pub urls: Vec<String>,
    pub private: bool,
}

enum FilterEvent {
    Fetched {
        list: String,
        result: Result<adblock::ConvertedList, String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeySource {
    Chrome,
    Content,
    Window,
}

struct Tab {
    id: u64,
    view: webkit2gtk::WebView,
    manager: webkit2gtk::UserContentManager,
    private: bool,
    url: String,
    title: String,
    favicon: Option<String>,
    loading: bool,
    progress: f64,
    zoom: f64,
    error: bool,
    find_count: u32,
    find_current: u32,
    loaded: bool,
    last_active: Instant,
}

struct Browser {
    window: gtk::Window,
    overlay: gtk::Overlay,
    content_box: gtk::Box,
    chrome: Rc<NativeChrome>,
    chrome_ready: bool,
    normal_ctx: webkit2gtk::WebContext,
    private_ctx: Option<webkit2gtk::WebContext>,
    storage: Storage,
    settings: Settings,
    theme: String,
    tabs: Vec<Tab>,
    active: u64,
    next_tab_id: u64,
    overlay_height: i32,
    viewport: (i32, i32),
    input_focused: bool,
    modal_open: bool,
    fullscreen: bool,
    maximized: bool,
    find_open: bool,
    bookmarks: Vec<Bookmark>,
    history: Vec<HistoryEntry>,
    downloads: Vec<DownloadEntry>,
    next_bookmark_id: u64,
    next_download_id: u64,
    filter_store: Option<FilterStore>,
    filter_meta: FilterMeta,
    filters: HashMap<String, UserContentFilter>,
    filter_fetching: HashSet<String>,
    filter_updating: bool,
    filter_last_error: Option<String>,
    fetch_tx: mpsc::Sender<FilterEvent>,
    weak_self: Weak<RefCell<Browser>>,
    debug: bool,
    last_progress_sync: Instant,
    last_download_emit: Instant,
    closing: bool,
}

// ---------------------------------------------------------------------------
// Utilitas kecil
// ---------------------------------------------------------------------------

fn with_browser<F: FnOnce(&mut Browser)>(weak: &Weak<RefCell<Browser>>, f: F) {
    if let Some(rc) = weak.upgrade() {
        if let Ok(mut b) = rc.try_borrow_mut() {
            f(&mut b);
        }
    }
}

/// Jalankan aksi setelah borrow saat ini dilepas (aman untuk operasi yang memicu
/// nested main loop seperti drag jendela atau penutupan window).
fn post_ui<F: FnOnce(&mut Browser) + 'static>(weak: &Weak<RefCell<Browser>>, f: F) {
    let weak = weak.clone();
    glib::idle_add_local_once(move || with_browser(&weak, f));
}

fn default_newtab_data(private: bool) -> Value {
    json!({
        "theme": "dark",
        "private": private,
        "engine": "google",
        "bookmarks": [],
        "historyTop": [],
        "shield": { "enabled": false, "totalRules": 0, "activeLists": 0 },
        "version": APP_VERSION,
    })
}

fn resolve_theme(settings: &Settings) -> String {
    match settings.theme.as_str() {
        "light" => "light".to_string(),
        "dark" => "dark".to_string(),
        _ => {
            let dark = gtk::Settings::default()
                .map(|s| s.is_gtk_application_prefer_dark_theme())
                .unwrap_or(true);
            if dark { "dark".to_string() } else { "light".to_string() }
        }
    }
}

fn load_valid_settings(storage: &Storage) -> Settings {
    let mut settings: Settings = storage.load("settings.json");
    if !["dark", "light", "system"].contains(&settings.theme.as_str()) {
        settings.theme = "dark".to_string();
    }
    if !config::ENGINES.iter().any(|e| e.id == settings.search_engine) {
        settings.search_engine = "google".to_string();
    }
    if settings.homepage.trim().is_empty() {
        settings.homepage = config::NEWTAB_URL.to_string();
    }
    settings
}

fn newtab_url(private: bool) -> String {
    if private {
        format!("{}?private=1", config::NEWTAB_URL)
    } else {
        config::NEWTAB_URL.to_string()
    }
}

fn list_enabled(settings: &Settings, list: &str) -> bool {
    match list {
        LIST_EASYLIST => settings.adblock_easylist,
        LIST_EASYPRIVACY => settings.adblock_easyprivacy,
        _ => true,
    }
}

/// URL dari argumen CLI atau bookmarks: pastikan punya skema yang bisa dimuat.
fn normalize_url(raw: &str, engine: &str) -> String {
    let u = raw.trim();
    if u.is_empty() || config::is_newtab_url(u) {
        return config::NEWTAB_URL.to_string();
    }
    if let Ok(parsed) = url::Url::parse(u) {
        if !parsed.scheme().is_empty() && parsed.scheme() != "about" {
            return u.to_string();
        }
    }
    config::resolve_input(u, engine)
}

fn finish_html(req: &webkit2gtk::URISchemeRequest, html: &str) {
    let bytes = glib::Bytes::from(html.as_bytes());
    let stream = gio::MemoryInputStream::from_bytes(&bytes);
    req.finish(&stream, html.len() as i64, Some("text/html; charset=utf-8"));
}

fn favicon_data_url(view: &webkit2gtk::WebView) -> Option<String> {
    let surface = view.favicon()?;
    if surface.type_() != cairo::SurfaceType::Image {
        return None;
    }
    let raw = surface.to_raw_none();
    let (w, h) = unsafe {
        (
            cairo::ffi::cairo_image_surface_get_width(raw),
            cairo::ffi::cairo_image_surface_get_height(raw),
        )
    };
    if w <= 0 || h <= 0 || w > 128 || h > 128 {
        return None;
    }
    let mut img = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
    {
        let cr = cairo::Context::new(&img).ok()?;
        cr.set_source_surface(&surface, 0.0, 0.0).ok()?;
        let _ = cr.paint();
    }
    img.flush();
    let mut png: Vec<u8> = Vec::new();
    img.write_to_png(&mut png).ok()?;
    Some(format!("data:image/png;base64,{}", B64.encode(&png)))
}

// ---------------------------------------------------------------------------
// Handler skema kustom `icharust://`
// ---------------------------------------------------------------------------

fn scheme_request(req: &webkit2gtk::URISchemeRequest, weak: &Weak<RefCell<Browser>>) {
    let uri = req.uri().map(|s| s.to_string()).unwrap_or_default();
    let parsed = url::Url::parse(&uri).ok();
    let host = parsed
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or("")
        .to_string();
    match host.as_str() {
        "newtab" => {
            let private = parsed
                .as_ref()
                .map(|u| {
                    u.query_pairs()
                        .any(|(k, v)| k == "private" && (v == "1" || v == "true"))
                })
                .unwrap_or(false);
            let data = weak
                .upgrade()
                .and_then(|b| b.try_borrow().ok().map(|br| br.newtab_data(private)))
                .unwrap_or_else(|| default_newtab_data(private));
            finish_html(req, &ui::newtab_html(&data));
        }
        "error" => {
            let mut url = String::new();
            let mut code: i64 = 0;
            let mut msg = String::new();
            let mut tls = false;
            if let Some(u) = parsed.as_ref() {
                for (k, v) in u.query_pairs() {
                    match k.as_ref() {
                        "url" => url = v.into_owned(),
                        "code" => code = v.parse().unwrap_or(0),
                        "msg" => msg = v.into_owned(),
                        "tls" => tls = v == "1" || v == "true",
                        "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
                    }
                }
            }
            let theme = weak
                .upgrade()
                .and_then(|b| b.try_borrow().ok().map(|br| br.theme.clone()))
                .unwrap_or_else(|| "dark".to_string());
            let data = json!({
                "theme": theme,
                "url": url,
                "code": code,
                "msg": msg,
                "tls": tls,
                "version": APP_VERSION,
            });
            finish_html(req, &ui::error_html(&data));
        }
        _ => {
            finish_html(
                req,
                "<!doctype html><meta charset=\"utf-8\"><body style=\"background:#0d0f14;color:#9aa3b2;font:14px sans-serif;padding:24px\">Halaman tidak ditemukan.</body>",
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Unduhan
// ---------------------------------------------------------------------------

fn download_started(dl: &webkit2gtk::Download, weak: &Weak<RefCell<Browser>>) {
    let w = weak.clone();
    dl.connect_decide_destination(move |dl, suggested| {
        let mut accepted = false;
        let _ = with_browser(&w, |b| {
            accepted = b.prepare_download(dl, suggested);
        });
        accepted
    });
}

// ---------------------------------------------------------------------------
// Titik masuk aplikasi
// ---------------------------------------------------------------------------

pub fn run(options: LaunchOptions) {
    let storage = Storage::init();
    let debug = std::env::var("ICHARUST_DEBUG").map(|v| v == "1").unwrap_or(false);
    let settings = load_valid_settings(&storage);
    let (fetch_tx, fetch_rx) = mpsc::channel::<FilterEvent>();

    // Data WebKit diisolasi mengikuti direktori data/cache ICharust.
    let data_dir = storage.data_dir.join("webkit");
    let cache_dir = storage.cache_dir.join("webkit");
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::create_dir_all(&cache_dir);
    let dm = webkit2gtk::WebsiteDataManager::builder()
        .base_data_directory(data_dir.to_string_lossy().into_owned())
        .base_cache_directory(cache_dir.to_string_lossy().into_owned())
        .build();
    let normal_ctx = webkit2gtk::WebContext::with_website_data_manager(&dm);
    normal_ctx.set_cache_model(webkit2gtk::CacheModel::DocumentViewer);
    let fav_dir = storage.cache_dir.join("favicons");
    let _ = std::fs::create_dir_all(&fav_dir);
    let fav_str = fav_dir.to_string_lossy().into_owned();
    normal_ctx.set_favicon_database_directory(Some(&fav_str));

    // Identitas aplikasi & jendela frameless + visual RGBA agar chrome transparan di atas konten.
    glib::set_prgname(Some("icharust"));
    glib::set_application_name("ICharust Browser");
    gtk::Window::set_default_icon_name("icharust");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("ICharust Browser");
    window.set_icon_name(Some("icharust"));
    if let Some(icon_path) = [
        dirs::data_local_dir().map(|d| d.join("icons/hicolor/scalable/apps/icharust.svg")),
        Some(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.svg"))),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.exists())
    {
        let _ = window.set_icon_from_file(&icon_path);
    }
    window.set_default_size(1280, 820);
    window.set_decorated(false);
    window.set_position(gtk::WindowPosition::Center);
    window.set_app_paintable(true);
    if let Some(screen) = gtk::prelude::WidgetExt::screen(&window) {
        if let Some(visual) = screen.rgba_visual() {
            window.set_visual(Some(&visual));
        }
    }

    let root_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root_box.set_hexpand(true);
    root_box.set_vexpand(true);

    let overlay = gtk::Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);

    let content_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content_box.set_hexpand(true);
    content_box.set_vexpand(true);

    let weak_slot: Rc<RefCell<Weak<RefCell<Browser>>>> = Rc::new(RefCell::new(Weak::new()));
    let emit_weak = weak_slot.clone();
    let chrome = NativeChrome::new(Rc::new(move |action: ChromeAction| {
        let weak = emit_weak.borrow().clone();
        with_browser(&weak, |b| b.handle_chrome_action(action));
    }));

    root_box.pack_start(&chrome.root, false, false, 0);
    root_box.pack_start(&content_box, true, true, 0);
    overlay.add(&root_box);
    window.add(&overlay);

    let browser = Rc::new(RefCell::new(Browser::new(
        storage,
        settings,
        window.clone(),
        overlay.clone(),
        content_box,
        chrome.clone(),
        normal_ctx.clone(),
        fetch_tx,
        debug,
    )));
    let weak = Rc::downgrade(&browser);
    *weak_slot.borrow_mut() = weak.clone();
    browser.borrow_mut().weak_self = weak.clone();

    // Skema kustom + sinyal unduhan untuk konteks normal.
    // Konteks privat dibuat secara lazy saat tab privat pertama dibuka.
    {
        let w = weak.clone();
        normal_ctx.register_uri_scheme("icharust", move |req| scheme_request(req, &w));
        let w = weak.clone();
        normal_ctx.connect_download_started(move |_ctx, dl| download_started(dl, &w));
    }

    // Event keyboard & jendela.
    {
        let w = weak.clone();
        window.connect_key_press_event(move |_v, ev| shortcut(&w, KeySource::Window, ev));
    }
    {
        let w = weak.clone();
        overlay.connect_size_allocate(move |_o, a| {
            let (ww, hh) = (a.width(), a.height());
            with_browser(&w, |b| b.on_overlay_resize(ww, hh));
        });
    }
    {
        let w = weak.clone();
        window.connect_window_state_event(move |_win, ev| {
            let st = ev.new_window_state();
            let fs = st.contains(gdk::WindowState::FULLSCREEN);
            let max = st.contains(gdk::WindowState::MAXIMIZED);
            with_browser(&w, |b| b.update_window_state(fs, max));
            glib::Propagation::Proceed
        });
    }
    {
        let w = weak.clone();
        window.connect_delete_event(move |_win, _ev| {
            with_browser(&w, |b| b.on_close());
            glib::Propagation::Proceed
        });
    }
    window.connect_destroy(|_win| gtk::main_quit());

    // Perubahan tema sistem.
    if let Some(gs) = gtk::Settings::default() {
        let w = weak.clone();
        gs.connect_gtk_application_prefer_dark_theme_notify(move |_s| {
            with_browser(&w, |b| b.on_system_theme_changed());
        });
    }

    // Hasil unduhan daftar filter dari thread pekerja.
    {
        let w = weak.clone();
        glib::timeout_add_local(Duration::from_millis(120), move || {
            while let Ok(ev) = fetch_rx.try_recv() {
                match ev {
                    FilterEvent::Fetched { list, result } => {
                        with_browser(&w, |b| b.on_filter_fetched(&list, result));
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Bebaskan RAM dari tab latar belakang yang lama tidak dipakai.
    {
        let w = weak.clone();
        glib::timeout_add_local(Duration::from_secs(30), move || {
            with_browser(&w, |b| b.discard_idle_tabs());
            glib::ControlFlow::Continue
        });
    }

    if debug {
        spawn_debug_console(weak.clone());
    }
    chrome.set_theme(&browser.borrow().theme, &browser.borrow().settings.theme);
    window.show_all();
    window.present();
    {
        let mut b = browser.borrow_mut();
        b.chrome_ready = true;
        b.initialize(&options);
    }
    gtk::main();
}

fn shortcut(
    weak: &Weak<RefCell<Browser>>,
    source: KeySource,
    ev: &gdk::EventKey,
) -> glib::Propagation {
    let mut handled = false;
    with_browser(weak, |b| {
        handled = b.handle_shortcut(source, ev);
    });
    if handled {
        glib::Propagation::Stop
    } else {
        glib::Propagation::Proceed
    }
}

// ---------------------------------------------------------------------------
// Implementasi Browser: state, event ke chrome, halaman khusus
// ---------------------------------------------------------------------------

impl Browser {
    #[allow(clippy::too_many_arguments)]
    fn new(
        storage: Storage,
        settings: Settings,
        window: gtk::Window,
        overlay: gtk::Overlay,
        content_box: gtk::Box,
        chrome: Rc<NativeChrome>,
        normal_ctx: webkit2gtk::WebContext,
        fetch_tx: mpsc::Sender<FilterEvent>,
        debug: bool,
    ) -> Self {
        let theme = resolve_theme(&settings);
        let bookmarks: Vec<Bookmark> = storage.load("bookmarks.json");
        let history: Vec<HistoryEntry> = storage.load("history.json");
        let mut downloads: Vec<DownloadEntry> = storage.load("downloads.json");
        let mut downloads_dirty = false;
        for d in downloads.iter_mut() {
            if d.status == "active" {
                d.status = "failed".to_string();
                downloads_dirty = true;
            }
        }
        if downloads_dirty {
            storage.save("downloads.json", &downloads);
        }
        let filter_meta = storage.load_filter_meta();
        let next_bookmark_id = bookmarks.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let next_download_id = downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        Self {
            window,
            overlay,
            content_box,
            chrome,
            chrome_ready: false,
            normal_ctx,
            private_ctx: None,
            storage,
            settings,
            theme,
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            overlay_height: CHROME_HEIGHT,
            viewport: (1280, 820),
            input_focused: false,
            modal_open: false,
            fullscreen: false,
            maximized: false,
            find_open: false,
            bookmarks,
            history,
            downloads,
            next_bookmark_id,
            next_download_id,
            filter_store: None,
            filter_meta,
            filters: HashMap::new(),
            filter_fetching: HashSet::new(),
            filter_updating: false,
            filter_last_error: None,
            fetch_tx,
            weak_self: Weak::new(),
            debug,
            last_progress_sync: Instant::now(),
            last_download_emit: Instant::now(),
            closing: false,
        }
    }

    fn initialize(&mut self, options: &LaunchOptions) {
        let engine = self.settings.search_engine.clone();
        let mut plan: Vec<(String, bool)> = Vec::new();
        let mut active_idx = 0usize;

        if !options.urls.is_empty() {
            for u in &options.urls {
                plan.push((normalize_url(u, &engine), options.private));
            }
        } else if options.private {
            plan.push((config::NEWTAB_URL.to_string(), true));
        } else if self.settings.restore_session {
            let session: Session = self.storage.load("session.json");
            let tabs: Vec<String> = session
                .tabs
                .into_iter()
                .filter(|u| !u.trim().is_empty())
                .collect();
            if !tabs.is_empty() {
                active_idx = session.active.min(tabs.len() - 1);
                for u in tabs {
                    plan.push((u, false));
                }
            }
        }
        if plan.is_empty() {
            plan.push((config::NEWTAB_URL.to_string(), false));
            active_idx = 0;
        }

        let mut ids = Vec::new();
        for (url, private) in &plan {
            if let Some(id) = self.create_tab_opts(url, *private, false, false, false) {
                ids.push(id);
            }
        }
        if let Some(id) = ids.get(active_idx).copied().or_else(|| ids.first().copied()) {
            self.activate_tab(id, false, false);
        }
        self.save_session();
        self.init_adblock();
        self.sync();
    }

    fn window_json(&self) -> Value {
        json!({ "maximized": self.maximized, "fullscreen": self.fullscreen })
    }

    fn tabs_json(&self) -> Vec<Value> {
        self.tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "url": t.url,
                    "title": t.title,
                    "favicon": t.favicon,
                    "loading": t.loading,
                    "progress": t.progress,
                    "zoom": t.zoom,
                    "private": t.private,
                    "canBack": t.view.can_go_back(),
                    "canForward": t.view.can_go_forward(),
                    "error": t.error,
                })
            })
            .collect()
    }

    fn history_top(&self) -> Vec<Value> {
        let mut map: HashMap<String, (u64, usize)> = HashMap::new();
        for (i, h) in self.history.iter().enumerate() {
            let host = config::pretty_host(&h.url);
            if host.is_empty() {
                continue;
            }
            let entry = map.entry(host).or_insert((0, i));
            entry.0 = entry.0.saturating_add(h.visit_count);
            if h.visit_count > self.history[entry.1].visit_count {
                entry.1 = i;
            }
        }
        let mut rows: Vec<(String, u64, usize)> = map
            .into_iter()
            .map(|(host, (visits, idx))| (host, visits, idx))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        rows.into_iter()
            .take(12)
            .map(|(host, visits, idx)| {
                let h = &self.history[idx];
                json!({ "title": h.title, "url": h.url, "host": host, "visits": visits })
            })
            .collect()
    }

    fn total_active_rules(&self) -> u64 {
        if !self.settings.adblock_enabled {
            return 0;
        }
        let mut total = 0u64;
        for list in [LIST_BUILTIN, LIST_EASYLIST, LIST_EASYPRIVACY] {
            if list_enabled(&self.settings, list) && self.filters.contains_key(list) {
                total = total.saturating_add(self.filter_meta.get(list).rules);
            }
        }
        total
    }

    fn active_list_count(&self) -> usize {
        if !self.settings.adblock_enabled {
            return 0;
        }
        [LIST_BUILTIN, LIST_EASYLIST, LIST_EASYPRIVACY]
            .iter()
            .filter(|list| list_enabled(&self.settings, list) && self.filters.contains_key(**list))
            .count()
    }

    fn newtab_data(&self, private: bool) -> Value {
        let bookmarks: Vec<Value> = self
            .bookmarks
            .iter()
            .map(|b| json!({ "title": b.title, "url": b.url }))
            .collect();
        json!({
            "theme": self.theme,
            "private": private,
            "engine": self.settings.search_engine,
            "bookmarks": bookmarks,
            "historyTop": self.history_top(),
            "shield": {
                "enabled": self.settings.adblock_enabled,
                "totalRules": self.total_active_rules(),
                "activeLists": self.active_list_count(),
            },
            "version": APP_VERSION,
        })
    }

    // --- Pengiriman event ke chrome native GTK3 -------------------------

    fn send(&self, _value: Value) {}

    fn send_command(&mut self, name: &str) {
        match name {
            "focusOmnibox" => {
                self.input_focused = true;
                self.chrome.focus_omnibox();
            }
            "openFind" => {
                self.chrome.open_find();
            }
            "escape" => {
                if self.find_open {
                    self.chrome.close_find();
                }
            }
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
        }
    }

    fn send_command_section(&mut self, _name: &str, section: &str) {
        self.open_native_modal(section);
    }

    fn toast(&self, _kind: &str, text: &str) {
        self.chrome.show_toast(text);
    }

    fn sync(&self) {
        let tabs: Vec<TabView> = self
            .tabs
            .iter()
            .map(|t| TabView {
                id: t.id,
                title: t.title.clone(),
                url: t.url.clone(),
                loading: t.loading,
                private: t.private,
                can_back: t.view.can_go_back(),
                can_forward: t.view.can_go_forward(),
                zoom: t.zoom,
                error: t.error,
            })
            .collect();
        let active_url = self.active_tab().map(|t| t.url.as_str()).unwrap_or("");
        let bookmarked = !active_url.is_empty() && self.bookmarks.iter().any(|b| b.url == active_url);
        let shield = ShieldView {
            enabled: self.settings.adblock_enabled,
            easylist: self.settings.adblock_easylist,
            easyprivacy: self.settings.adblock_easyprivacy,
            total_rules: self.total_active_rules(),
            updating: self.filter_updating,
            last_error: self.filter_last_error.clone(),
        };
        let (fc, ft) = self
            .active_tab()
            .map(|t| (t.find_current, t.find_count))
            .unwrap_or((0, 0));
        self.chrome.sync_state(
            &tabs,
            self.active,
            bookmarked,
            &shield,
            self.find_open,
            fc,
            ft,
            self.input_focused,
        );
    }

    fn handle_chrome_action(&mut self, action: ChromeAction) {
        match action {
            ChromeAction::Navigate(raw) => {
                self.navigate_active(&raw);
                self.focus_content();
            }
            ChromeAction::NewTab { private } => {
                self.create_tab(config::NEWTAB_URL, private, true, !private);
                self.input_focused = true;
                let w = self.weak_self.clone();
                post_ui(&w, |b| b.chrome.focus_omnibox());
            }
            ChromeAction::ActivateTab(id) => self.activate_tab(id, true, true),
            ChromeAction::CloseTab(id) => self.close_tab(id),
            ChromeAction::Back => self.go_back_active(),
            ChromeAction::Forward => self.go_forward_active(),
            ChromeAction::Reload { hard } => self.reload_active(hard),
            ChromeAction::Home => self.navigate_home(),
            ChromeAction::ToggleBookmark => self.toggle_bookmark(),
            ChromeAction::Zoom(dir) => self.zoom_active(&dir),
            ChromeAction::ToggleFullscreen => self.toggle_fullscreen(),
            ChromeAction::ToggleDevtools => self.toggle_devtools(),
            ChromeAction::WindowAction(act) => self.window_action(&act),
            ChromeAction::BeginMove(btn, xr, yr, time) => {
                self.window.begin_move_drag(btn as i32, xr as i32, yr as i32, time);
            }
            ChromeAction::FindSet(txt) => self.find_set(&txt),
            ChromeAction::FindNext(fwd) => self.find_next(fwd),
            ChromeAction::FindClose => {
                self.find_close();
                self.chrome.close_find();
            }
            ChromeAction::FindOpen => {
                self.find_open = true;
                self.chrome.open_find();
            }
            ChromeAction::SetTheme(val) => {
                self.apply_settings_patch(&json!({ "theme": val }));
                self.chrome.set_theme(&self.theme, &self.settings.theme);
            }
            ChromeAction::ToggleAdblock(en) => {
                self.apply_settings_patch(&json!({ "adblock_enabled": en }));
            }
            ChromeAction::ToggleList(list, en) => {
                self.toggle_list(&list, en);
            }
            ChromeAction::UpdateFilters => self.update_all_filters(),
            ChromeAction::OpenModal(section) => self.open_native_modal(&section),
            ChromeAction::OmniboxFocus(focused) => {
                self.input_focused = focused;
            }
            ChromeAction::Quit => self.quit(),
        }
    }

    fn open_native_modal(&mut self, section: &str) {
        let dialog = gtk::Dialog::with_buttons(
            Some(match section {
                "bookmarks" => "Bookmark — ICharust",
                "history" => "Riwayat — ICharust",
                "downloads" => "Unduhan — ICharust",
                "about" => "Tentang — ICharust Browser",
                _ => "Pengaturan — ICharust",
            }),
            Some(&self.window),
            gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
            &[("Tutup", gtk::ResponseType::Close)],
        );
        dialog.set_default_size(520, 420);
        let area = dialog.content_area();
        area.set_margin_top(12);
        area.set_margin_bottom(12);
        area.set_margin_start(14);
        area.set_margin_end(14);
        area.set_spacing(8);

        let w = self.weak_self.clone();
        match section {
            "bookmarks" => {
                let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
                scroll.set_vexpand(true);
                let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
                if self.bookmarks.is_empty() {
                    list.pack_start(&gtk::Label::new(Some("Belum ada bookmark.")), false, false, 8);
                } else {
                    for bm in &self.bookmarks {
                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                        let open = gtk::Button::with_label(&format!("{}  —  {}", bm.title, bm.url));
                        open.set_relief(gtk::ReliefStyle::None);
                        let url = bm.url.clone();
                        let w2 = w.clone();
                        let d2 = dialog.clone();
                        open.connect_clicked(move |_| {
                            with_browser(&w2, |b| b.navigate_active(&url));
                            d2.close();
                        });
                        row.pack_start(&open, true, true, 0);
                        list.pack_start(&row, false, false, 0);
                    }
                }
                scroll.add(&list);
                area.pack_start(&scroll, true, true, 0);
            }
            "history" => {
                let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
                scroll.set_vexpand(true);
                let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
                if self.history.is_empty() {
                    list.pack_start(&gtk::Label::new(Some("Riwayat kosong.")), false, false, 8);
                } else {
                    for h in self.history.iter().take(100) {
                        let lbl = if h.title.trim().is_empty() { &h.url } else { &h.title };
                        let open = gtk::Button::with_label(&format!("{lbl}  —  {}", h.url));
                        open.set_relief(gtk::ReliefStyle::None);
                        let url = h.url.clone();
                        let w2 = w.clone();
                        let d2 = dialog.clone();
                        open.connect_clicked(move |_| {
                            with_browser(&w2, |b| b.navigate_active(&url));
                            d2.close();
                        });
                        list.pack_start(&open, false, false, 0);
                    }
                }
                scroll.add(&list);
                area.pack_start(&scroll, true, true, 0);
            }
            "downloads" => {
                let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
                scroll.set_vexpand(true);
                let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
                if self.downloads.is_empty() {
                    list.pack_start(&gtk::Label::new(Some("Belum ada unduhan.")), false, false, 8);
                } else {
                    for dl in &self.downloads {
                        let txt = format!("{} ({} — {}%)", dl.filename, dl.status, (dl.progress * 100.0).round() as i32);
                        let l = gtk::Label::new(Some(&txt));
                        l.set_xalign(0.0);
                        list.pack_start(&l, false, false, 2);
                    }
                }
                scroll.add(&list);
                area.pack_start(&scroll, true, true, 0);
            }
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {
                let restore = gtk::CheckButton::with_label("Pulihkan sesi tab saat dibuka");
                restore.set_active(self.settings.restore_session);
                let w2 = w.clone();
                restore.connect_toggled(move |b| {
                    let en = b.is_active();
                    with_browser(&w2, |br| br.apply_settings_patch(&json!({ "restore_session": en })));
                });
                area.pack_start(&restore, false, false, 0);

                let home_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                home_row.pack_start(&gtk::Label::new(Some("Beranda:")), false, false, 0);
                let home_entry = gtk::Entry::new();
                home_entry.set_text(&self.settings.homepage);
                home_entry.set_hexpand(true);
                let w2 = w.clone();
                home_entry.connect_activate(move |e| {
                    let val = e.text().to_string();
                    with_browser(&w2, |br| br.apply_settings_patch(&json!({ "homepage": val })));
                });
                home_row.pack_start(&home_entry, true, true, 0);
                area.pack_start(&home_row, false, false, 0);

                let eng_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                eng_row.pack_start(&gtk::Label::new(Some("Mesin pencari:")), false, false, 0);
                let combo = gtk::ComboBoxText::new();
                for eng in config::ENGINES {
                    combo.append(Some(eng.id), eng.name);
                }
                combo.set_active_id(Some(&self.settings.search_engine));
                let w2 = w.clone();
                combo.connect_changed(move |c| {
                    if let Some(id) = c.active_id() {
                        let id = id.to_string();
                        with_browser(&w2, |br| br.apply_settings_patch(&json!({ "search_engine": id })));
                    }
                });
                eng_row.pack_start(&combo, true, true, 0);
                area.pack_start(&eng_row, false, false, 0);
            }
        }

        dialog.connect_response(|d, _| d.close());
        dialog.show_all();
    }

    fn emit_init(&self) {
        let engines: Vec<Value> = config::ENGINES
            .iter()
            .map(|e| json!({ "id": e.id, "name": e.name, "template": e.template, "host": e.host }))
            .collect();
        self.send(json!({
            "type": "init",
            "tabs": self.tabs_json(),
            "activeId": self.active,
            "settings": &self.settings,
            "theme": self.theme,
            "version": APP_VERSION,
            "engines": engines,
            "filter": self.filter_json(),
            "downloads": &self.downloads,
            "bookmarks": &self.bookmarks,
            "historyTop": self.history_top(),
            "window": self.window_json(),
            "viewport": { "w": self.viewport.0, "h": self.viewport.1 },
        }));
    }

    fn emit_settings(&self) {
        self.chrome.set_theme(&self.theme, &self.settings.theme);
        self.send(json!({
            "type": "settings",
            "settings": &self.settings,
            "theme": self.theme,
        }));
    }

    fn emit_library(&self) {
        self.send(json!({
            "type": "library",
            "bookmarks": &self.bookmarks,
            "historyTop": self.history_top(),
        }));
    }

    fn emit_downloads(&self) {
        self.send(json!({ "type": "downloads", "items": &self.downloads }));
    }

    fn emit_history(&self) {
        let items: Vec<Value> = self
            .history
            .iter()
            .map(|h| {
                json!({
                    "title": h.title,
                    "url": h.url,
                    "visitedAt": h.visited_at,
                    "visitCount": h.visit_count,
                })
            })
            .collect();
        self.send(json!({ "type": "history", "items": items }));
    }

    fn push_newtab(&self, id: u64) {
        let Some(tab) = self.tab(id) else { return };
        if tab.error || !config::is_newtab_url(&tab.url) {
            return;
        }
        let data = self.newtab_data(tab.private);
        let js = format!(
            "window.ICNewtab && window.ICNewtab.update({});",
            serde_json::to_string(&data).unwrap_or_else(|_| "null".to_string())
        );
        tab.view
            .evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
    }

    /// Perbarui halaman tab baru (bookmark, riwayat, shield, tema, mesin pencari)
    /// dan tema halaman error yang sedang tampil.
    fn push_special_pages(&self) {
        let theme = if self.theme == "light" { "light" } else { "dark" };
        let theme_js = format!(
            "document.documentElement && (document.documentElement.dataset.theme = '{theme}');"
        );
        for tab in &self.tabs {
            if tab.error {
                tab.view
                    .evaluate_javascript(&theme_js, None, None, None::<&gio::Cancellable>, |_| {});
            } else if config::is_newtab_url(&tab.url) {
                let data = self.newtab_data(tab.private);
                let js = format!(
                    "window.ICNewtab && window.ICNewtab.update({});",
                    serde_json::to_string(&data).unwrap_or_else(|_| "null".to_string())
                );
                tab.view
                    .evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
            }
        }
    }

    fn emit_filters(&self) {
        self.send(json!({ "type": "filters", "filter": self.filter_json() }));
        self.push_special_pages();
    }

    fn emit_window_state(&self) {
        self.send(json!({
            "type": "windowState",
            "maximized": self.maximized,
            "fullscreen": self.fullscreen,
        }));
    }

    fn save_settings(&self) {
        self.storage.save("settings.json", &self.settings);
    }

    fn save_bookmarks(&self) {
        self.storage.save("bookmarks.json", &self.bookmarks);
    }

    fn save_history(&self) {
        self.storage.save("history.json", &self.history);
    }

    fn save_downloads(&self) {
        self.storage.save("downloads.json", &self.downloads);
    }

    fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn active_tab(&self) -> Option<&Tab> {
        if self.active == 0 {
            return None;
        }
        self.tab(self.active)
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active;
        if id == 0 {
            return None;
        }
        self.tab_mut(id)
    }
}

// ---------------------------------------------------------------------------
// Manajemen tab + sinyal WebView
// ---------------------------------------------------------------------------

impl Browser {
    fn apply_filters_manager(&self, manager: &webkit2gtk::UserContentManager) {
        adblock::remove_all_filters_from_manager(manager);
        if !self.settings.adblock_enabled {
            return;
        }
        for list in [LIST_BUILTIN, LIST_EASYLIST, LIST_EASYPRIVACY] {
            if list_enabled(&self.settings, list) {
                if let Some(f) = self.filters.get(list) {
                    adblock::add_filter_to_manager(manager, f);
                }
            }
        }
    }

    fn apply_filters_all(&self) {
        for tab in &self.tabs {
            self.apply_filters_manager(&tab.manager);
        }
    }

    fn create_tab(
        &mut self,
        url: &str,
        private: bool,
        foreground: bool,
        persist: bool,
    ) -> Option<u64> {
        self.create_tab_opts(url, private, foreground, persist, true)
    }

    fn ensure_private_ctx(&mut self) -> webkit2gtk::WebContext {
        if let Some(ctx) = &self.private_ctx {
            return ctx.clone();
        }
        let ctx = webkit2gtk::WebContext::new_ephemeral();
        ctx.set_cache_model(webkit2gtk::CacheModel::DocumentViewer);
        let w = self.weak_self.clone();
        ctx.register_uri_scheme("icharust", move |req| scheme_request(req, &w));
        let w = self.weak_self.clone();
        ctx.connect_download_started(move |_ctx, dl| download_started(dl, &w));
        self.private_ctx = Some(ctx.clone());
        ctx
    }

    fn create_tab_opts(
        &mut self,
        url: &str,
        private: bool,
        foreground: bool,
        persist: bool,
        load_now: bool,
    ) -> Option<u64> {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let ctx = if private {
            self.ensure_private_ctx()
        } else {
            self.normal_ctx.clone()
        };
        let manager = webkit2gtk::UserContentManager::new();
        let view = webkit2gtk::WebView::new_with_context_and_user_content_manager(&ctx, &manager);
        if let Some(s) = WebViewExt::settings(&view) {
            s.set_enable_developer_extras(true);
            s.set_enable_write_console_messages_to_stdout(self.debug);
            s.set_enable_smooth_scrolling(true);
            s.set_enable_media(true);
            s.set_enable_webrtc(false);
            s.set_enable_media_stream(false);
            s.set_javascript_can_access_clipboard(false);
            s.set_enable_page_cache(false);
            s.set_enable_webgl(true);
            s.set_enable_fullscreen(true);
            s.set_allow_modal_dialogs(false);
            s.set_enable_dns_prefetching(false);
            s.set_enable_html5_local_storage(true);
            s.set_enable_site_specific_quirks(true);
            s.set_enable_back_forward_navigation_gestures(false);
        }
        view.set_hexpand(true);
        view.set_vexpand(true);
        self.apply_filters_manager(&manager);
        self.wire_tab(id, &view);

        let target = if url.trim().is_empty() || config::is_newtab_url(url) {
            newtab_url(private)
        } else {
            normalize_url(url, &self.settings.search_engine)
        };
        let title = if config::is_newtab_url(&target) {
            if private {
                "Tab privat".to_string()
            } else {
                "Tab baru".to_string()
            }
        } else {
            config::pretty_host(&target)
        };
        let should_load = load_now || foreground;
        let tab = Tab {
            id,
            view: view.clone(),
            manager,
            private,
            url: target.clone(),
            title,
            favicon: None,
            loading: should_load,
            progress: 0.0,
            zoom: 1.0,
            error: false,
            find_count: 0,
            find_current: 0,
            loaded: should_load,
            last_active: Instant::now(),
        };
        self.tabs.push(tab);
        self.content_box.pack_start(&view, true, true, 0);
        view.show();
        // Hanya tab aktif yang terlihat; sisanya menunggu di belakang.
        view.set_visible(false);
        if foreground {
            self.activate_tab(id, true, persist);
        }
        if should_load {
            view.load_uri(&target);
        }
        self.sync();
        Some(id)
    }

    fn activate_tab(&mut self, id: u64, allow_focus: bool, persist: bool) {
        if self.tab(id).is_none() {
            return;
        }
        let prev = self.active;
        let changed = prev != id;
        let now = Instant::now();
        if changed && prev != 0 {
            if let Some(prev_tab) = self.tab_mut(prev) {
                prev_tab.last_active = now;
            }
        }
        self.active = id;
        let mut load_url: Option<(webkit2gtk::WebView, String)> = None;
        for tab in &mut self.tabs {
            let is_active = tab.id == id;
            tab.view.set_visible(is_active);
            if is_active {
                tab.last_active = now;
                if !tab.loaded {
                    tab.loaded = true;
                    tab.loading = true;
                    tab.progress = 0.0;
                    load_url = Some((tab.view.clone(), tab.url.clone()));
                }
            }
        }
        if let Some((view, url)) = load_url {
            view.load_uri(&url);
        }
        if changed {
            self.input_focused = false;
            self.find_open = false;
        }
        if allow_focus && !self.input_focused {
            if let Some(tab) = self.tab(id) {
                tab.view.grab_focus();
            }
        }
        if persist {
            self.save_session();
        }
        self.sync();
    }

    fn discard_idle_tabs(&mut self) {
        let active = self.active;
        let mut discarded = false;
        for tab in &mut self.tabs {
            if tab.id == active
                || !tab.loaded
                || tab.loading
                || tab.private
                || config::is_newtab_url(&tab.url)
                || tab.last_active.elapsed() < TAB_DISCARD_AFTER
            {
                continue;
            }
            tab.loaded = false;
            tab.loading = false;
            tab.progress = 0.0;
            tab.view.stop_loading();
            tab.view.load_uri("about:blank");
            tab.view.terminate_web_process();
            discarded = true;
        }
        if discarded {
            self.sync();
        }
    }

    fn close_tab(&mut self, id: u64) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = self.tabs.remove(idx);
        self.content_box.remove(&tab.view);
        tab.view.stop_loading();
        tab.view.terminate_web_process();
        drop(tab);

        if self.active == id {
            self.find_open = false;
            if self.tabs.is_empty() {
                self.active = 0;
                self.create_tab(config::NEWTAB_URL, false, true, true);
                return;
            }
            let new_idx = idx.min(self.tabs.len() - 1);
            let new_id = self.tabs[new_idx].id;
            self.active = 0;
            self.activate_tab(new_id, true, true);
        } else {
            self.save_session();
            self.sync();
        }
    }

    fn cycle_tab(&mut self, delta: i32) {
        let n = self.tabs.len();
        if n < 2 {
            return;
        }
        let cur = self
            .tabs
            .iter()
            .position(|t| t.id == self.active)
            .unwrap_or(0) as i32;
        let next = ((cur + delta) % n as i32 + n as i32) % n as i32;
        let id = self.tabs[next as usize].id;
        self.activate_tab(id, true, true);
    }

    fn select_tab_index(&mut self, idx: usize) {
        if self.tabs.is_empty() {
            return;
        }
        let i = idx.min(self.tabs.len() - 1);
        let id = self.tabs[i].id;
        self.activate_tab(id, true, true);
    }

    fn reorder_tabs(&mut self, order: &[u64]) {
        let mut ordered: Vec<Tab> = Vec::with_capacity(self.tabs.len());
        let mut old: Vec<Option<Tab>> = self.tabs.drain(..).map(Some).collect();
        for oid in order {
            if let Some(pos) = old
                .iter()
                .position(|t| t.as_ref().map(|t| t.id) == Some(*oid))
            {
                if let Some(t) = old[pos].take() {
                    ordered.push(t);
                }
            }
        }
        for t in old.into_iter().flatten() {
            ordered.push(t);
        }
        self.tabs = ordered;
        self.save_session();
        self.sync();
    }

    fn save_session(&self) {
        let mut urls: Vec<String> = Vec::new();
        let mut active = 0usize;
        for tab in &self.tabs {
            if tab.private {
                continue;
            }
            if tab.id == self.active {
                active = urls.len();
            }
            let u = tab.url.trim();
            urls.push(if u.is_empty() {
                config::NEWTAB_URL.to_string()
            } else {
                u.to_string()
            });
        }
        let session = Session { tabs: urls, active };
        self.storage.save("session.json", &session);
    }

    fn focus_content(&mut self) {
        self.input_focused = false;
        self.modal_open = false;
        if let Some(tab) = self.active_tab() {
            tab.view.grab_focus();
        }
    }

    fn wire_tab(&self, id: u64, view: &webkit2gtk::WebView) {
        {
            let w = self.weak_self.clone();
            view.connect_load_changed(move |v, ev| {
                with_browser(&w, |b| b.on_load_changed(id, v, ev));
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_load_failed(move |v, _ev, failing_uri, err| {
                let mut handled = false;
                with_browser(&w, |b| {
                    handled = b.on_load_failed(id, v, failing_uri, err);
                });
                handled
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_decide_policy(move |v, decision, dtype| {
                let mut handled = false;
                with_browser(&w, |b| {
                    handled = b.on_decide_policy(id, v, decision, dtype);
                });
                handled
            });
        }
        view.connect_permission_request(|_v, req| {
            req.deny();
            true
        });
        view.connect_create(|_v, _action| None);
        {
            let w = self.weak_self.clone();
            view.connect_title_notify(move |v| with_browser(&w, |b| b.on_title_changed(id, v)));
        }
        {
            let w = self.weak_self.clone();
            view.connect_uri_notify(move |v| with_browser(&w, |b| b.on_uri_changed(id, v)));
        }
        {
            let w = self.weak_self.clone();
            view.connect_favicon_notify(move |v| {
                with_browser(&w, |b| b.on_favicon_changed(id, v))
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_estimated_load_progress_notify(move |v| {
                with_browser(&w, |b| b.on_progress_changed(id, v))
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_is_loading_notify(move |v| {
                with_browser(&w, |b| b.on_loading_changed(id, v))
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_zoom_level_notify(move |v| {
                with_browser(&w, |b| b.on_zoom_changed(id, v))
            });
        }
        {
            let w = self.weak_self.clone();
            view.connect_key_press_event(move |_v, ev| shortcut(&w, KeySource::Content, ev));
        }

        // Pencarian dalam halaman (find bar).
        if let Some(fc) = view.find_controller() {
            {
                let w = self.weak_self.clone();
                fc.connect_counted_matches(move |_fc, count| {
                    with_browser(&w, |b| {
                        if let Some(t) = b.tab_mut(id) {
                            t.find_count = count;
                        }
                        if b.active == id {
                            let current = b.tab(id).map(|t| t.find_current).unwrap_or(0);
                            b.send(json!({ "type": "findResult", "count": count, "current": current }));
                        }
                    });
                });
            }
            {
                let w = self.weak_self.clone();
                fc.connect_found_text(move |_fc, match_num| {
                    with_browser(&w, |b| {
                        let current = match_num + 1;
                        if let Some(t) = b.tab_mut(id) {
                            t.find_current = current;
                        }
                        if b.active == id {
                            let count = b.tab(id).map(|t| t.find_count).unwrap_or(0);
                            b.send(json!({ "type": "findResult", "count": count, "current": current }));
                        }
                    });
                });
            }
            {
                let w = self.weak_self.clone();
                fc.connect_failed_to_find_text(move |_fc| {
                    with_browser(&w, |b| {
                        if let Some(t) = b.tab_mut(id) {
                            t.find_count = 0;
                            t.find_current = 0;
                        }
                        if b.active == id {
                            b.send(json!({ "type": "findResult", "count": 0, "current": 0 }));
                        }
                    });
                });
            }
        }
    }

    fn on_load_changed(&mut self, id: u64, v: &webkit2gtk::WebView, ev: LoadEvent) {
        match ev {
            LoadEvent::Started => self.on_load_started(id, v),
            LoadEvent::Committed => self.on_load_committed(id, v),
            LoadEvent::Finished => self.on_load_finished(id, v),
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
        }
    }

    fn on_load_started(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(uri) = v.uri().map(|s| s.to_string()) else {
            return;
        };
        if uri.is_empty() || uri == "about:blank" || uri.starts_with("icharust://error") {
            return;
        }
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        tab.error = false;
        tab.url = uri;
        tab.loading = true;
        tab.progress = 0.0;
        tab.favicon = None;
        tab.find_count = 0;
        tab.find_current = 0;
        tab.title = if config::is_newtab_url(&tab.url) {
            if tab.private {
                "Tab privat".to_string()
            } else {
                "Tab baru".to_string()
            }
        } else {
            config::pretty_host(&tab.url)
        };
        self.sync();
    }

    fn on_load_committed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(uri) = v.uri().map(|s| s.to_string()) else {
            return;
        };
        if uri.is_empty() || uri == "about:blank" || uri.starts_with("icharust://error") {
            return;
        }
        let mut changed = false;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if tab.error {
                return;
            }
            if tab.url != uri && !config::is_newtab_url(&uri) {
                tab.url = uri;
                changed = true;
            }
        }
        if changed {
            self.sync();
        }
    }

    fn on_load_finished(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(uri) = v.uri().map(|s| s.to_string()) else {
            return;
        };
        if uri.starts_with("icharust://error") {
            return;
        }
        let mut record: Option<(String, String)> = None;
        let newtab_page;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if tab.error {
                return;
            }
            let title = v.title().map(|s| s.to_string()).unwrap_or_default();
            newtab_page = config::is_newtab_url(&uri) || config::is_newtab_url(&tab.url);
            if newtab_page {
                if !uri.is_empty() && uri != "about:blank" {
                    tab.url = uri;
                }
                tab.title = if tab.private {
                    "Tab privat".to_string()
                } else {
                    "Tab baru".to_string()
                };
                tab.favicon = None;
                tab.loading = false;
                tab.progress = 1.0;
            } else {
                if !uri.is_empty() && uri != "about:blank" {
                    tab.url = uri;
                }
                if !title.is_empty() {
                    tab.title = title.clone();
                }
                tab.loading = false;
                tab.progress = 1.0;
                let scheme = url::Url::parse(&tab.url)
                    .map(|u| u.scheme().to_string())
                    .unwrap_or_default();
                if !tab.private && (scheme == "http" || scheme == "https") {
                    let hist_title = if title.trim().is_empty() {
                        config::pretty_host(&tab.url)
                    } else {
                        title
                    };
                    record = Some((tab.url.clone(), hist_title));
                }
            }
        }
        if let Some((url, title)) = record {
            self.record_history(&url, &title);
        }
        self.save_session();
        self.sync();
        if newtab_page {
            self.push_newtab(id);
        }
    }

    fn record_history(&mut self, url: &str, title: &str) {
        let now = config::now_secs();
        if let Some(pos) = self.history.iter().position(|h| h.url == url) {
            let mut entry = self.history.remove(pos);
            if !title.trim().is_empty() {
                entry.title = title.to_string();
            }
            entry.visited_at = now;
            entry.visit_count = entry.visit_count.saturating_add(1);
            self.history.insert(0, entry);
        } else {
            self.history.insert(
                0,
                HistoryEntry {
                    url: url.to_string(),
                    title: title.to_string(),
                    visited_at: now,
                    visit_count: 1,
                },
            );
            if self.history.len() > MAX_HISTORY_ENTRIES {
                self.history.truncate(MAX_HISTORY_ENTRIES);
            }
        }
        self.save_history();
        self.emit_library();
        self.push_special_pages();
    }

    fn on_load_failed(
        &mut self,
        id: u64,
        _v: &webkit2gtk::WebView,
        failing_uri: &str,
        err: &glib::Error,
    ) -> bool {
        // Navigasi yang sengaja dibatalkan/diubah menjadi unduhan bukan error.
        if err.kind::<PolicyError>().is_some() {
            return false;
        }
        if matches!(err.kind::<NetworkError>(), Some(NetworkError::Cancelled)) {
            return false;
        }
        let fallback = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
        let target_url = if failing_uri.trim().is_empty() {
            fallback.as_str()
        } else {
            failing_uri
        };
        if target_url.trim().is_empty() {
            return false;
        }
        let code = err.code();
        let msg = err.message().to_string();
        let low = msg.to_ascii_lowercase();
        let tls = low.contains("tls") || low.contains("certificate") || low.contains("ssl");
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("url", target_url)
            .append_pair("code", &code.to_string())
            .append_pair("msg", &msg)
            .append_pair("tls", if tls { "1" } else { "0" })
            .finish();
        let error_url = format!("icharust://error/?{query}");
        {
            let Some(tab) = self.tab_mut(id) else {
                return false;
            };
            tab.error = true;
            tab.url = target_url.to_string();
            tab.loading = false;
            tab.progress = 0.0;
            tab.favicon = None;
            tab.find_count = 0;
            tab.find_current = 0;
            tab.title = "Tidak dapat memuat halaman".to_string();
        }
        let weak = self.weak_self.clone();
        glib::idle_add_local_once(move || {
            if let Some(rc) = weak.upgrade() {
                if let Ok(b) = rc.try_borrow() {
                    if let Some(t) = b.tab(id) {
                        if t.error {
                            t.view.load_uri(&error_url);
                        }
                    }
                }
            }
        });
        self.sync();
        self.save_session();
        true
    }

    fn on_uri_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(uri) = v.uri().map(|s| s.to_string()) else {
            return;
        };
        if uri.is_empty() || uri == "about:blank" || uri.starts_with("icharust://error") {
            return;
        }
        let changed;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if !tab.loaded || tab.error || tab.url == uri {
                return;
            }
            tab.url = uri;
            changed = true;
        }
        if changed {
            self.sync();
        }
    }

    fn on_title_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(title) = v.title().map(|s| s.to_string()) else {
            return;
        };
        if title.is_empty() {
            return;
        }
        let mut changed = false;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if !tab.loaded || tab.error || config::is_newtab_url(&tab.url) || tab.title == title {
                return;
            }
            tab.title = title;
            changed = true;
        }
        if changed {
            self.sync();
        }
    }

    fn on_favicon_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let Some(tab) = self.tab(id) else { return };
        if !tab.loaded || tab.error || config::is_newtab_url(&tab.url) {
            return;
        }
        let fav = favicon_data_url(v);
        let changed;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if tab.favicon == fav {
                return;
            }
            tab.favicon = fav;
            changed = true;
        }
        if changed {
            self.sync();
        }
    }

    fn on_progress_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let p = v.estimated_load_progress().clamp(0.0, 1.0);
        let active = self.active == id;
        let due = self.last_progress_sync.elapsed() >= Duration::from_millis(70);
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if !tab.loaded || tab.error {
                return;
            }
            tab.progress = p;
        }
        if active && due {
            self.last_progress_sync = Instant::now();
            self.sync();
        }
    }

    fn on_loading_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let loading = v.is_loading();
        let uri = v.uri().map(|s| s.to_string()).unwrap_or_default();
        let mut changed = false;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if !tab.loaded || tab.error || uri.starts_with("icharust://error") {
                return;
            }
            if tab.loading != loading {
                tab.loading = loading;
                if !loading && tab.progress < 1.0 {
                    tab.progress = 1.0;
                }
                changed = true;
            }
        }
        if changed {
            self.sync();
        }
    }

    fn on_zoom_changed(&mut self, id: u64, v: &webkit2gtk::WebView) {
        let z = v.zoom_level();
        let mut changed = false;
        {
            let Some(tab) = self.tab_mut(id) else {
                return;
            };
            if (tab.zoom - z).abs() > 0.0001 {
                tab.zoom = z;
                changed = true;
            }
        }
        if changed {
            self.sync();
        }
    }

    fn handle_action_uri(&mut self, uri: &str) {
        let Ok(u) = url::Url::parse(uri) else {
            return;
        };
        if u.host_str() != Some("action") {
            return;
        }
        let mut name = String::new();
        let mut value = String::new();
        for (k, v) in u.query_pairs() {
            match k.as_ref() {
                "name" => name = v.into_owned(),
                "value" => value = v.into_owned(),
                "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
            }
        }
        match name.as_str() {
            "openShield" => self.send_command("openShield"),
            "setEngine" => {
                if config::ENGINES.iter().any(|e| e.id == value)
                    && self.settings.search_engine != value
                {
                    self.settings.search_engine = value;
                    self.save_settings();
                    self.emit_settings();
                    self.push_special_pages();
                }
            }
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
        }
    }

    fn on_decide_policy(
        &mut self,
        tab_id: u64,
        _view: &webkit2gtk::WebView,
        decision: &PolicyDecision,
        dtype: PolicyDecisionType,
    ) -> bool {
        match dtype {
            PolicyDecisionType::NavigationAction => {
                let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else {
                    return false;
                };
                let Some(action) = nav.navigation_action() else {
                    return false;
                };
                let uri = action
                    .request()
                    .and_then(|r| r.uri())
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                if uri.starts_with("icharust://action") {
                    decision.ignore();
                    self.handle_action_uri(&uri);
                    return true;
                }
                if let Ok(u) = url::Url::parse(&uri) {
                    let scheme = u.scheme();
                    if !matches!(
                        scheme,
                        "http" | "https" | "file" | "about" | "data" | "view-source" | "icharust" | "blob"
                    ) {
                        let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
                        decision.ignore();
                        return true;
                    }
                }
                false
            }
            PolicyDecisionType::NewWindowAction => {
                let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else {
                    return false;
                };
                let Some(action) = nav.navigation_action() else {
                    return false;
                };
                let uri = action
                    .request()
                    .and_then(|r| r.uri())
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                decision.ignore();
                if !action.is_user_gesture() {
                    return true;
                }
                if uri.starts_with("icharust://action") {
                    self.handle_action_uri(&uri);
                    return true;
                }
                let private = self.tab(tab_id).map(|t| t.private).unwrap_or(false);
                if uri.is_empty() || uri == "about:blank" {
                    self.create_tab(config::NEWTAB_URL, private, true, true);
                } else if !uri.starts_with("icharust://error") {
                    self.create_tab(&uri, private, true, true);
                }
                true
            }
            PolicyDecisionType::Response => {
                let Some(resp) = decision.downcast_ref::<ResponsePolicyDecision>() else {
                    return false;
                };
                if !resp.is_mime_type_supported() {
                    resp.download();
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// ICharust Shield: kompilasi, cache, unduh, terapkan ke semua tab
// ---------------------------------------------------------------------------

impl Browser {
    fn init_adblock(&mut self) {
        let path = self.storage.filter_store_path();
        let _ = std::fs::create_dir_all(&path);
        let path_str = path.to_string_lossy().into_owned();
        self.filter_store = FilterStore::new(&path_str);
        self.filter_meta = self.storage.load_filter_meta();

        if let Some(store) = self.filter_store.as_ref() {
            let w = self.weak_self.clone();
            store.save(
                adblock::store_id(LIST_BUILTIN),
                adblock::builtin_rules_json(),
                move |res| {
                    with_browser(&w, |b| b.on_builtin_compiled(res));
                },
            );
        } else {
            self.filter_last_error =
                Some("Penyimpanan filter tidak dapat diinisialisasi".to_string());
        }

        let mut to_fetch: Vec<&'static str> = Vec::new();
        for list in [LIST_EASYLIST, LIST_EASYPRIVACY] {
            if !list_enabled(&self.settings, list) {
                continue;
            }
            if self.filter_meta.get(list).rules > 0 {
                if let Some(store) = self.filter_store.as_ref() {
                    let w = self.weak_self.clone();
                    store.load(adblock::store_id(list), move |res| {
                        with_browser(&w, |b| b.on_filter_loaded(list, res));
                    });
                } else {
                    to_fetch.push(list);
                }
            } else if !self.filter_meta.auto_attempted {
                to_fetch.push(list);
            }
        }
        if !to_fetch.is_empty() {
            self.filter_meta.auto_attempted = true;
            self.storage.save_filter_meta(&self.filter_meta);
            for list in to_fetch {
                self.fetch_list(list);
            }
        }
    }

    fn filter_json(&self) -> Value {
        let enabled = self.settings.adblock_enabled;
        let mut lists = Vec::new();
        let mut total = 0u64;
        let mut active_count = 0usize;
        let mut last_updated: u64 = 0;
        for list in [LIST_BUILTIN, LIST_EASYLIST, LIST_EASYPRIVACY] {
            let (name, desc) = adblock::list_title(list);
            let meta = self.filter_meta.get(list);
            let compiled = self.filters.contains_key(list);
            let list_on = list_enabled(&self.settings, list);
            let active = enabled && list_on && compiled;
            let rules = if compiled { meta.rules } else { 0 };
            if active {
                total = total.saturating_add(rules);
                active_count += 1;
            }
            if compiled {
                if let Some(ts) = meta.updated_at {
                    last_updated = last_updated.max(ts);
                }
            }
            lists.push(json!({
                "id": list,
                "name": name,
                "description": desc,
                "enabled": list_on,
                "active": active,
                "rules": rules,
                "updatedAt": meta.updated_at,
                "fetching": self.filter_fetching.contains(list),
                "canUpdate": list != LIST_BUILTIN,
            }));
        }
        json!({
            "enabled": enabled,
            "updating": self.filter_updating || !self.filter_fetching.is_empty(),
            "totalRules": total,
            "activeLists": active_count,
            "lastError": self.filter_last_error,
            "lastUpdated": if last_updated > 0 { Some(last_updated) } else { None },
            "lists": lists,
        })
    }

    fn on_builtin_compiled(&mut self, res: Result<UserContentFilter, String>) {
        match res {
            Ok(filter) => {
                self.filters.insert(LIST_BUILTIN.to_string(), filter);
                let rules = adblock::builtin_rule_count();
                let now = config::now_secs();
                {
                    let m = self.filter_meta.get_mut(LIST_BUILTIN);
                    m.rules = rules;
                    m.version = APP_VERSION.to_string();
                    m.updated_at = Some(now);
                }
                self.storage.save_filter_meta(&self.filter_meta);
                self.apply_filters_all();
            }
            Err(e) => {
                self.filter_last_error = Some(format!("Gagal menyiapkan filter bawaan: {e}"));
            }
        }
        self.emit_filters();
    }

    fn on_filter_loaded(&mut self, list: &'static str, res: Result<UserContentFilter, String>) {
        match res {
            Ok(filter) => {
                self.filters.insert(list.to_string(), filter);
                self.apply_filters_all();
                self.emit_filters();
            }
            Err(_) => {
                if self.settings.adblock_enabled
                    && list_enabled(&self.settings, list)
                    && !self.filter_meta.auto_attempted
                {
                    self.filter_meta.auto_attempted = true;
                    self.storage.save_filter_meta(&self.filter_meta);
                    self.fetch_list(list);
                }
            }
        }
    }

    fn fetch_list(&mut self, list: &str) {
        if list == LIST_BUILTIN || self.filter_fetching.contains(list) {
            return;
        }
        if adblock::list_url(list).is_none() {
            return;
        }
        self.filter_fetching.insert(list.to_string());
        if !self.filter_updating {
            self.filter_updating = true;
            self.filter_last_error = None;
            self.send(json!({ "type": "filterUpdate", "running": true, "ok": null, "message": "" }));
        }
        let tx = self.fetch_tx.clone();
        let l = list.to_string();
        let _ = std::thread::Builder::new()
            .name(format!("filter-{list}"))
            .spawn(move || {
                let result = adblock::fetch_and_convert(&l);
                let _ = tx.send(FilterEvent::Fetched { list: l, result });
            });
        self.emit_filters();
    }

    fn on_filter_fetched(&mut self, list: &str, result: Result<adblock::ConvertedList, String>) {
        match result {
            Ok(conv) => {
                let Some(store) = self.filter_store.as_ref() else {
                    self.filter_fetching.remove(list);
                    self.filter_last_error =
                        Some("Penyimpanan filter tidak tersedia".to_string());
                    self.finish_fetch_if_done();
                    self.emit_filters();
                    return;
                };
                let id = adblock::store_id(list);
                let l = list.to_string();
                let rules = conv.rules;
                let version = conv.version;
                let w = self.weak_self.clone();
                store.save(id, &conv.json, move |res| {
                    with_browser(&w, |b| b.on_filter_saved(&l, rules, &version, res));
                });
            }
            Err(e) => {
                self.filter_fetching.remove(list);
                self.filter_last_error = Some(e);
                self.finish_fetch_if_done();
                self.emit_filters();
            }
        }
    }

    fn on_filter_saved(
        &mut self,
        list: &str,
        rules: u64,
        version: &str,
        res: Result<UserContentFilter, String>,
    ) {
        self.filter_fetching.remove(list);
        match res {
            Ok(filter) => {
                self.filters.insert(list.to_string(), filter);
                let now = config::now_secs();
                {
                    let m = self.filter_meta.get_mut(list);
                    m.rules = rules;
                    m.version = version.to_string();
                    m.updated_at = Some(now);
                }
                self.storage.save_filter_meta(&self.filter_meta);
                self.apply_filters_all();
            }
            Err(e) => {
                let name = adblock::list_title(list).0;
                self.filter_last_error = Some(format!("Gagal mengompilasi {name}: {e}"));
            }
        }
        self.finish_fetch_if_done();
        self.emit_filters();
    }

    fn finish_fetch_if_done(&mut self) {
        if !self.filter_fetching.is_empty() {
            return;
        }
        let was = self.filter_updating;
        self.filter_updating = false;
        if was {
            let ok = self.filter_last_error.is_none();
            let message = if ok {
                "Daftar filter berhasil diperbarui".to_string()
            } else {
                self.filter_last_error
                    .clone()
                    .unwrap_or_else(|| "Gagal memperbarui daftar filter".to_string())
            };
            self.send(json!({
                "type": "filterUpdate",
                "running": false,
                "ok": ok,
                "message": message,
            }));
        }
    }

    fn update_all_filters(&mut self) {
        let lists: Vec<&'static str> = [LIST_EASYLIST, LIST_EASYPRIVACY]
            .into_iter()
            .filter(|l| list_enabled(&self.settings, l))
            .collect();
        if lists.is_empty() {
            self.send(json!({
                "type": "filterUpdate",
                "running": false,
                "ok": false,
                "message": "Aktifkan EasyList atau EasyPrivacy terlebih dahulu.",
            }));
            return;
        }
        let mut started = false;
        if !self.filter_updating {
            self.filter_last_error = None;
        }
        for list in lists {
            if !self.filter_fetching.contains(list) {
                self.fetch_list(list);
                started = true;
            }
        }
        if !started && !self.filter_updating {
            self.send(json!({
                "type": "filterUpdate",
                "running": false,
                "ok": true,
                "message": "Daftar filter sudah terbaru.",
            }));
        }
    }

    fn toggle_list(&mut self, list: &str, enabled: bool) {
        let list = match list {
            LIST_EASYLIST => LIST_EASYLIST,
            LIST_EASYPRIVACY => LIST_EASYPRIVACY,
            _ => return,
        };
        let slot = if list == LIST_EASYLIST {
            &mut self.settings.adblock_easylist
        } else {
            &mut self.settings.adblock_easyprivacy
        };
        if *slot == enabled {
            return;
        }
        *slot = enabled;
        self.save_settings();
        self.apply_filters_all();
        if enabled
            && !self.filters.contains_key(list)
            && !self.filter_fetching.contains(list)
        {
            self.fetch_list(list);
        }
        self.emit_settings();
        self.emit_filters();
    }

    fn apply_settings_patch(&mut self, patch: &Value) {
        let Some(obj) = patch.as_object() else {
            return;
        };
        let before = [self.settings.adblock_easylist, self.settings.adblock_easyprivacy];
        let mut adblock_touched = false;
        for (k, v) in obj {
            match k.as_str() {
                "theme" => {
                    if let Some(s) = v.as_str() {
                        if matches!(s, "dark" | "light" | "system") {
                            self.settings.theme = s.to_string();
                        }
                    }
                }
                "search_engine" => {
                    if let Some(s) = v.as_str() {
                        if config::ENGINES.iter().any(|e| e.id == s) {
                            self.settings.search_engine = s.to_string();
                        }
                    }
                }
                "homepage" => {
                    if let Some(s) = v.as_str() {
                        let s = s.trim();
                        self.settings.homepage = if s.is_empty() {
                            config::NEWTAB_URL.to_string()
                        } else {
                            s.to_string()
                        };
                    }
                }
                "restore_session" => {
                    if let Some(b) = v.as_bool() {
                        self.settings.restore_session = b;
                    }
                }
                "adblock_enabled" => {
                    if let Some(b) = v.as_bool() {
                        if self.settings.adblock_enabled != b {
                            self.settings.adblock_enabled = b;
                            adblock_touched = true;
                        }
                    }
                }
                "adblock_easylist" => {
                    if let Some(b) = v.as_bool() {
                        if self.settings.adblock_easylist != b {
                            self.settings.adblock_easylist = b;
                            adblock_touched = true;
                        }
                    }
                }
                "adblock_easyprivacy" => {
                    if let Some(b) = v.as_bool() {
                        if self.settings.adblock_easyprivacy != b {
                            self.settings.adblock_easyprivacy = b;
                            adblock_touched = true;
                        }
                    }
                }
                "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
            }
        }
        let after = [self.settings.adblock_easylist, self.settings.adblock_easyprivacy];
        self.save_settings();
        let theme = resolve_theme(&self.settings);
        self.theme = theme;
        self.emit_settings();
        if adblock_touched {
            self.apply_filters_all();
            for (i, list) in [LIST_EASYLIST, LIST_EASYPRIVACY].iter().enumerate() {
                if after[i]
                    && !before[i]
                    && !self.filters.contains_key(*list)
                    && !self.filter_fetching.contains(*list)
                {
                    self.fetch_list(list);
                }
            }
            self.emit_filters();
        } else {
            self.push_special_pages();
        }
    }

    fn reset_settings(&mut self) {
        let before = [self.settings.adblock_easylist, self.settings.adblock_easyprivacy];
        self.settings = Settings::default();
        self.save_settings();
        self.theme = resolve_theme(&self.settings);
        self.apply_filters_all();
        for (i, list) in [LIST_EASYLIST, LIST_EASYPRIVACY].iter().enumerate() {
            if !before[i]
                && list_enabled(&self.settings, list)
                && !self.filters.contains_key(*list)
                && !self.filter_fetching.contains(*list)
            {
                self.fetch_list(list);
            }
        }
        self.emit_settings();
        self.emit_filters();
        self.toast("success", "Pengaturan dikembalikan ke bawaan");
    }

    fn on_system_theme_changed(&mut self) {
        if self.settings.theme != "system" {
            return;
        }
        let theme = resolve_theme(&self.settings);
        if theme != self.theme {
            self.theme = theme;
            self.emit_settings();
            self.push_special_pages();
        }
    }
}

// ---------------------------------------------------------------------------
// IPC chrome → native
// ---------------------------------------------------------------------------

impl Browser {
    fn handle_ipc(&mut self, msg: Value) {
        let ty = msg.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        match ty.as_str() {
            "setOverlayHeight" => {
                let h = msg.get("height").and_then(Value::as_f64).unwrap_or(CHROME_HEIGHT as f64);
                self.set_overlay_height(h.round() as i32);
            }
            "setModal" => {
                let open = msg.get("open").and_then(Value::as_bool).unwrap_or(false);
                self.modal_open = open;
                if open {
                    self.input_focused = false;
                }
            }
            "inputFocus" => {
                self.input_focused = msg.get("focused").and_then(Value::as_bool).unwrap_or(false);
            }
            "focusContent" => self.focus_content(),
            "navigate" => {
                let new_tab = msg.get("newTab").and_then(Value::as_bool).unwrap_or(false);
                let url = if let Some(input) = msg.get("input").and_then(Value::as_str) {
                    config::resolve_input(input, &self.settings.search_engine)
                } else if let Some(u) = msg.get("url").and_then(Value::as_str) {
                    normalize_url(u, &self.settings.search_engine)
                } else {
                    String::new()
                };
                if !url.is_empty() {
                    if new_tab {
                        self.create_tab(&url, false, true, true);
                    } else {
                        self.navigate_active(&url);
                    }
                }
            }
            "activateTab" => {
                if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                    self.activate_tab(id, true, true);
                }
            }
            "closeTab" => {
                if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                    self.close_tab(id);
                }
            }
            "newTab" => {
                let private = msg.get("private").and_then(Value::as_bool).unwrap_or(false);
                self.create_tab(config::NEWTAB_URL, private, true, true);
            }
            "reorderTabs" => {
                if let Some(arr) = msg.get("ids").and_then(Value::as_array) {
                    let ids: Vec<u64> = arr.iter().filter_map(Value::as_u64).collect();
                    self.reorder_tabs(&ids);
                }
            }
            "back" => self.go_back_active(),
            "forward" => self.go_forward_active(),
            "reload" => {
                let hard = msg.get("hard").and_then(Value::as_bool).unwrap_or(false);
                self.reload_active(hard);
            }
            "stop" => {
                if let Some(tab) = self.active_tab() {
                    tab.view.stop_loading();
                }
            }
            "home" => self.navigate_home(),
            "toggleBookmark" => self.toggle_bookmark(),
            "updateSettings" => {
                if let Some(patch) = msg.get("patch") {
                    self.apply_settings_patch(patch);
                }
            }
            "toggleList" => {
                let list = msg.get("list").and_then(Value::as_str).unwrap_or("");
                let enabled = msg.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                self.toggle_list(list, enabled);
            }
            "updateFilters" => self.update_all_filters(),
            "getHistory" => self.emit_history(),
            "getDownloads" => self.emit_downloads(),
            "deleteHistory" => {
                if let Some(url) = msg.get("url").and_then(Value::as_str) {
                    let before = self.history.len();
                    self.history.retain(|h| h.url != url);
                    if self.history.len() != before {
                        self.save_history();
                        self.emit_library();
                        self.emit_history();
                        self.push_special_pages();
                        self.toast("info", "Riwayat dihapus");
                    }
                }
            }
            "clearHistory" => {
                if !self.history.is_empty() {
                    self.history.clear();
                    self.save_history();
                    self.emit_library();
                    self.emit_history();
                    self.push_special_pages();
                }
                self.toast("success", "Riwayat penjelajahan dibersihkan");
            }
            "deleteBookmark" => {
                if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                    let before = self.bookmarks.len();
                    self.bookmarks.retain(|b| b.id != id);
                    if self.bookmarks.len() != before {
                        self.save_bookmarks();
                        self.emit_library();
                        self.push_special_pages();
                        self.toast("info", "Bookmark dihapus");
                    }
                }
            }
            "clearBookmarks" => {
                if !self.bookmarks.is_empty() {
                    self.bookmarks.clear();
                    self.save_bookmarks();
                    self.emit_library();
                    self.push_special_pages();
                }
                self.toast("success", "Semua bookmark dihapus");
            }
            "clearDownloads" => {
                let before = self.downloads.len();
                self.downloads.retain(|d| d.status == "active");
                if self.downloads.len() != before {
                    self.save_downloads();
                }
                self.emit_downloads();
                self.toast("success", "Daftar unduhan dibersihkan");
            }
            "openDownloadFolder" => {
                let dir = self.storage.download_dir.clone();
                let _ = std::fs::create_dir_all(&dir);
                if let Ok(u) = url::Url::from_directory_path(&dir) {
                    let _ = gio::AppInfo::launch_default_for_uri(u.as_str(), None::<&gio::AppLaunchContext>);
                }
            }
            "clearCache" => {
                self.normal_ctx.clear_cache();
                self.toast("success", "Cache halaman & gambar dibersihkan");
            }
            "resetSettings" => self.reset_settings(),
            "find" => {
                let text = msg.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                self.find_set(&text);
            }
            "findNext" => {
                let forward = msg.get("forward").and_then(Value::as_bool).unwrap_or(true);
                self.find_next(forward);
            }
            "findClose" => self.find_close(),
            "window" => {
                let action = msg.get("action").and_then(Value::as_str).unwrap_or("").to_string();
                self.window_action(&action);
            }
            "beginMoveDrag" => {
                let w = self.weak_self.clone();
                post_ui(&w, |b| b.begin_move());
            }
            "toggleFullscreen" => self.toggle_fullscreen(),
            "zoom" => {
                let dir = msg.get("dir").and_then(Value::as_str).unwrap_or("");
                self.zoom_active(dir);
            }
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
        }
    }

    // --- Navigasi --------------------------------------------------------

    fn navigate_active(&mut self, raw: &str) {
        let url = normalize_url(raw, &self.settings.search_engine);
        let Some(tab) = self.active_tab() else {
            return;
        };
        let view = tab.view.clone();
        let target = if config::is_newtab_url(&url) {
            newtab_url(tab.private)
        } else {
            url
        };
        {
            let Some(tab) = self.active_tab_mut() else {
                return;
            };
            tab.loaded = true;
            tab.last_active = Instant::now();
            tab.error = false;
            tab.url = target.clone();
            tab.loading = true;
            tab.progress = 0.0;
            tab.favicon = None;
            tab.find_count = 0;
            tab.find_current = 0;
            tab.title = if config::is_newtab_url(&target) {
                if tab.private {
                    "Tab privat".to_string()
                } else {
                    "Tab baru".to_string()
                }
            } else {
                config::pretty_host(&target)
            };
        }
        self.find_open = false;
        self.input_focused = false;
        self.modal_open = false;
        view.load_uri(&target);
        self.sync();
    }

    fn navigate_home(&mut self) {
        let raw = self.settings.homepage.trim().to_string();
        let url = if raw.is_empty() || config::is_newtab_url(&raw) {
            config::NEWTAB_URL.to_string()
        } else {
            normalize_url(&raw, &self.settings.search_engine)
        };
        self.navigate_active(&url);
    }

    fn reload_active(&mut self, hard: bool) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let error = tab.error;
        let url = tab.url.clone();
        let view = tab.view.clone();
        let private = tab.private;
        if error {
            if !url.is_empty() {
                self.navigate_active(&url);
            }
            return;
        }
        if url.is_empty() || config::is_newtab_url(&url) || url.starts_with("icharust://") {
            self.navigate_active(&newtab_url(private));
            return;
        }
        if hard {
            view.reload_bypass_cache();
        } else {
            view.reload();
        }
    }

    fn go_back_active(&mut self) {
        if let Some(tab) = self.active_tab() {
            if tab.view.can_go_back() {
                tab.view.go_back();
            }
        }
    }

    fn go_forward_active(&mut self) {
        if let Some(tab) = self.active_tab() {
            if tab.view.can_go_forward() {
                tab.view.go_forward();
            }
        }
    }

    fn zoom_active(&mut self, dir: &str) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let current = tab.view.zoom_level();
        let view = tab.view.clone();
        let next = match dir {
            "in" => {
                let n = ZOOM_STEPS
                    .iter()
                    .copied()
                    .find(|z| *z > current + 0.001)
                    .unwrap_or(*ZOOM_STEPS.last().unwrap_or(&3.0));
                n
            }
            "out" => ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|z| *z < current - 0.001)
                .unwrap_or(ZOOM_STEPS[0]),
            _ => 1.0,
        };
        view.set_zoom_level(next);
        if let Some(tab) = self.active_tab_mut() {
            tab.zoom = next;
        }
        self.sync();
    }

    // --- Bookmark, riwayat, unduhan --------------------------------------

    fn toggle_bookmark(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let url = tab.url.clone();
        if url.is_empty() || config::is_newtab_url(&url) || url.starts_with("icharust://") || tab.error {
            return;
        }
        let title = if tab.title.trim().is_empty() {
            config::pretty_host(&url)
        } else {
            tab.title.clone()
        };
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            self.save_bookmarks();
            self.emit_library();
            self.push_special_pages();
            self.toast("info", "Bookmark dihapus");
        } else {
            let id = self.next_bookmark_id;
            self.next_bookmark_id += 1;
            self.bookmarks.insert(
                0,
                Bookmark {
                    id,
                    title,
                    url,
                    added_at: config::now_secs(),
                },
            );
            self.save_bookmarks();
            self.emit_library();
            self.push_special_pages();
            self.toast("success", "Halaman disimpan ke bookmark");
        }
    }

    fn prepare_download(&mut self, dl: &webkit2gtk::Download, suggested: &str) -> bool {
        let suggested = if suggested.trim().is_empty() { "unduhan" } else { suggested };
        let dest = config::unique_download_path(&self.storage.download_dir, suggested);
        let _ = std::fs::create_dir_all(&self.storage.download_dir);
        let filename = dest
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unduhan")
            .to_string();
        let dest_str = dest.to_string_lossy().into_owned();
        dl.set_destination(&dest_str);
        let url = dl
            .request()
            .and_then(|r| r.uri())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let total = dl.response().map(|r| r.content_length()).unwrap_or(0);
        let id = self.next_download_id;
        self.next_download_id += 1;
        let entry = DownloadEntry {
            id,
            filename: filename.clone(),
            url,
            destination: dest_str,
            received: 0,
            total,
            progress: 0.0,
            status: "active".to_string(),
            started_at: config::now_secs(),
        };
        self.downloads.insert(0, entry);
        self.save_downloads();
        self.emit_downloads();
        self.toast("info", &format!("Mengunduh {filename}"));

        let w = self.weak_self.clone();
        dl.connect_received_data(move |dl, _len| {
            with_browser(&w, |b| b.on_download_progress(id, dl));
        });
        let w = self.weak_self.clone();
        dl.connect_finished(move |dl| {
            with_browser(&w, |b| b.on_download_finished(id, dl));
        });
        let w = self.weak_self.clone();
        dl.connect_failed(move |_dl, err| {
            let msg = err.message().to_string();
            with_browser(&w, |b| b.on_download_failed(id, &msg));
        });
        true
    }

    fn on_download_progress(&mut self, id: u64, dl: &webkit2gtk::Download) {
        let mut changed = false;
        {
            let Some(e) = self.downloads.iter_mut().find(|d| d.id == id) else {
                return;
            };
            if e.status != "active" {
                return;
            }
            e.received = dl.received_data_length();
            if e.total == 0 {
                e.total = dl.response().map(|r| r.content_length()).unwrap_or(0);
            }
            let p = dl.estimated_progress();
            e.progress = if p.is_finite() {
                p.clamp(0.0, 1.0)
            } else if e.total > 0 {
                (e.received as f64 / e.total as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if self.last_download_emit.elapsed() >= Duration::from_millis(250) {
                self.last_download_emit = Instant::now();
                changed = true;
            }
        }
        if changed {
            self.save_downloads();
            self.emit_downloads();
        }
    }

    fn on_download_finished(&mut self, id: u64, dl: &webkit2gtk::Download) {
        let filename = {
            let Some(e) = self.downloads.iter_mut().find(|d| d.id == id) else {
                return;
            };
            let received = dl.received_data_length();
            e.received = if e.total > 0 { e.total.max(received) } else { received };
            if e.total == 0 {
                e.total = e.received;
            }
            e.progress = 1.0;
            e.status = "done".to_string();
            e.filename.clone()
        };
        self.save_downloads();
        self.emit_downloads();
        self.toast("success", &format!("Unduhan selesai — {filename}"));
    }

    fn on_download_failed(&mut self, id: u64, msg: &str) {
        let filename = {
            let Some(e) = self.downloads.iter_mut().find(|d| d.id == id) else {
                return;
            };
            e.status = "failed".to_string();
            e.filename.clone()
        };
        self.save_downloads();
        self.emit_downloads();
        let short: String = msg.chars().take(120).collect();
        self.toast("error", &format!("Unduhan gagal — {filename} ({short})"));
    }

    // --- Pencarian dalam halaman -----------------------------------------

    fn find_set(&mut self, text: &str) {
        self.find_open = true;
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.find_count = 0;
        tab.find_current = 0;
        let Some(fc) = tab.view.find_controller() else {
            return;
        };
        if text.is_empty() {
            fc.search_finish();
            self.send(json!({ "type": "findResult", "count": 0, "current": 0 }));
            return;
        }
        let opts = FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND;
        fc.search(text, opts.bits(), 1000);
    }

    fn find_next(&mut self, forward: bool) {
        if !self.find_open {
            return;
        }
        let Some(tab) = self.active_tab() else {
            return;
        };
        let Some(fc) = tab.view.find_controller() else {
            return;
        };
        if forward {
            fc.search_next();
        } else {
            fc.search_previous();
        }
    }

    fn find_close(&mut self) {
        self.find_open = false;
        if let Some(tab) = self.active_tab_mut() {
            tab.find_count = 0;
            tab.find_current = 0;
            if let Some(fc) = tab.view.find_controller() {
                fc.search_finish();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Jendela, overlay, layar penuh, dan pintasan keyboard
// ---------------------------------------------------------------------------

impl Browser {
    fn on_overlay_resize(&mut self, w: i32, h: i32) {
        if w <= 0 || h <= 0 || self.viewport == (w, h) {
            return;
        }
        self.viewport = (w, h);
    }

    fn set_overlay_height(&mut self, _requested: i32) {}

    fn update_window_state(&mut self, fullscreen: bool, maximized: bool) {
        let fs_changed = self.fullscreen != fullscreen;
        let max_changed = self.maximized != maximized;
        self.fullscreen = fullscreen;
        self.maximized = maximized;
        if fs_changed {
            self.chrome.set_visible(!fullscreen);
            if fullscreen {
                self.input_focused = false;
            }
        }
        if max_changed {
            self.chrome.set_maximized(maximized);
        }
        if fs_changed || max_changed {
            self.emit_window_state();
        }
        if fs_changed {
            self.sync();
            if !fullscreen {
                self.focus_content();
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        if self.fullscreen {
            self.window.unfullscreen();
            self.update_window_state(false, self.window.is_maximized());
        } else {
            self.window.fullscreen();
            self.update_window_state(true, self.window.is_maximized());
        }
    }

    fn toggle_maximize(&mut self) {
        let max = if self.window.is_maximized() {
            self.window.unmaximize();
            false
        } else {
            self.window.maximize();
            true
        };
        self.update_window_state(self.fullscreen, max);
    }

    fn window_action(&mut self, action: &str) {
        match action {
            "minimize" => self.window.iconify(),
            "toggleMaximize" => self.toggle_maximize(),
            "close" => self.quit(),
            "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
        }
    }

    fn begin_move(&mut self) {
        if let Some(display) = gdk::Display::default() {
            if let Some(seat) = display.default_seat() {
                if let Some(ptr) = seat.pointer() {
                    let (_, x, y) = ptr.position();
                    self.window.begin_move_drag(1, x, y, gtk::current_event_time());
                }
            }
        }
    }

    fn begin_resize(&mut self) {
        if let Some(display) = gdk::Display::default() {
            if let Some(seat) = display.default_seat() {
                if let Some(ptr) = seat.pointer() {
                    let (_, x, y) = ptr.position();
                    self.window.begin_resize_drag(
                        gdk::WindowEdge::SouthEast,
                        1,
                        x,
                        y,
                        gtk::current_event_time(),
                    );
                }
            }
        }
    }

    fn toggle_devtools(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let Some(insp) = tab.view.inspector() else {
            return;
        };
        if insp.is_attached() {
            insp.close();
        } else {
            insp.show();
        }
    }

    fn quit(&mut self) {
        self.on_close();
        let w = self.weak_self.clone();
        post_ui(&w, |b| b.window.close());
    }

    fn on_close(&mut self) {
        if self.closing {
            return;
        }
        self.save_session();
        self.save_settings();
        self.save_bookmarks();
        self.save_history();
        self.save_downloads();
        self.storage.save_filter_meta(&self.filter_meta);
        self.closing = true;
    }

    fn close_active_tab(&mut self) {
        if self.active != 0 {
            self.close_tab(self.active);
        }
    }

    fn handle_shortcut(&mut self, source: KeySource, ev: &gdk::EventKey) -> bool {
        let state = ev.state();
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gdk::ModifierType::MOD1_MASK);
        let keyname = ev
            .keyval()
            .name()
            .map(|n| n.to_ascii_lowercase())
            .unwrap_or_default();
        self.handle_shortcut_parts(source, &keyname, ctrl, shift, alt)
    }

    fn handle_shortcut_parts(
        &mut self,
        source: KeySource,
        name: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
    ) -> bool {
        if name == "f11" && !ctrl && !alt {
            self.toggle_fullscreen();
            return true;
        }
        if name == "f12" && !ctrl && !alt {
            self.toggle_devtools();
            return true;
        }

        if self.modal_open {
            if source == KeySource::Chrome {
                // Modal milik chrome: semua tombol (Esc, mengetik, dsb.) diproses JS.
                return false;
            }
            if name == "escape" {
                self.send_command("escape");
                return true;
            }
            return false;
        }

        if alt && !ctrl {
            match name {
                "f8" => {
                    let w = self.weak_self.clone();
                    post_ui(&w, |b| b.begin_resize());
                    return true;
                }
                "f" => {
                    self.send_command("openMenu");
                    return true;
                }
                "left" => {
                    self.go_back_active();
                    return true;
                }
                "right" => {
                    self.go_forward_active();
                    return true;
                }
                "home" => {
                    self.navigate_home();
                    return true;
                }
                "d" => {
                    self.send_command("focusOmnibox");
                    return true;
                }
                _ => return false,
            }
        }

        if ctrl {
            match name {
                "tab" => {
                    self.cycle_tab(if shift { -1 } else { 1 });
                }
                "t" => {
                    self.create_tab(config::NEWTAB_URL, shift, true, true);
                }
                "w" => {
                    self.close_active_tab();
                }
                "l" => {
                    self.send_command("focusOmnibox");
                }
                "r" => {
                    self.reload_active(shift);
                }
                "d" => {
                    self.toggle_bookmark();
                }
                "h" => {
                    self.send_command("openHistory");
                }
                "j" => {
                    self.send_command("openDownloads");
                }
                "f" => {
                    self.find_open = true;
                    self.send_command("openFind");
                }
                "n" if shift => {
                    self.create_tab(config::NEWTAB_URL, true, true, true);
                }
                "o" if shift => {
                    self.send_command("openBookmarks");
                }
                "comma" => {
                    self.send_command_section("openSettings", "general");
                }
                "q" => {
                    self.quit();
                }
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" => {
                    if let Ok(n) = name.parse::<usize>() {
                        self.select_tab_index(n.saturating_sub(1));
                    }
                }
                "9" => {
                    if !self.tabs.is_empty() {
                        self.select_tab_index(self.tabs.len() - 1);
                    }
                }
                "plus" | "equal" | "kp_add" => self.zoom_active("in"),
                "minus" | "kp_subtract" => self.zoom_active("out"),
                "0" | "kp_0" => self.zoom_active("reset"),
                _ => return false,
            }
            return true;
        }

        if !alt {
            match name {
                "f5" => {
                    self.reload_active(shift);
                    return true;
                }
                "escape" => {
                    if self.find_open {
                        self.find_open = false;
                        self.send_command("escape");
                        return true;
                    }
                }
                "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Konsol otomasi QA (hanya aktif bila ICHARUST_DEBUG=1; membaca perintah dari stdin)
//   eval-chrome <base64-js> | eval-tab <base64-js> | ipc <json>
//   key <nama> [ctrl] [shift] [alt] | state | quit
// ---------------------------------------------------------------------------

fn spawn_debug_console(weak: Weak<RefCell<Browser>>) {
    use std::io::BufRead;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::Builder::new()
        .name("qa-console".to_string())
        .spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if tx.send(line).is_err() {
                    break;
                }
            }
        })
        .ok();
    glib::timeout_add_local(Duration::from_millis(60), move || {
        while let Ok(line) = rx.try_recv() {
            debug_command(&weak, &line);
        }
        glib::ControlFlow::Continue
    });
}

fn debug_command(weak: &Weak<RefCell<Browser>>, line: &str) {
    let (cmd, rest) = match line.split_once(' ') {
        Some((a, b)) => (a, b.trim_start()),
        None => (line, ""),
    };
    match cmd {
        "eval-chrome" | "eval-tab" => {
            let Ok(bytes) = B64.decode(rest.trim()) else {
                eprintln!("[qa] base64 tidak valid");
                return;
            };
            let Ok(js) = String::from_utf8(bytes) else {
                return;
            };
            with_browser(weak, |b| {
                let target = if cmd == "eval-chrome" {
                    None
                } else {
                    b.active_tab().map(|t| t.view.clone())
                };
                let Some(view) = target else {
                    eprintln!("[qa] tidak ada target");
                    return;
                };
                let tag = if cmd == "eval-chrome" { "chrome" } else { "tab" };
                view.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, move |res| {
                    match res {
                        Ok(val) => {
                            let s = val.to_str().to_string();
                            if !s.is_empty() && s != "undefined" {
                                println!("[qa:{tag}] {s}");
                            }
                        }
                        Err(e) => eprintln!("[qa:{tag}:error] {e}"),
                    }
                });
            });
        }
        "ipc" => match serde_json::from_str::<Value>(rest) {
            Ok(v) => with_browser(weak, |b| b.handle_ipc(v)),
            Err(e) => eprintln!("[qa] json tidak valid: {e}"),
        },
        "key" => {
            let mut parts = rest.split_whitespace();
            let name = parts.next().unwrap_or("").to_ascii_lowercase();
            let (mut ctrl, mut shift, mut alt) = (false, false, false);
            for m in parts {
                match m {
                    "ctrl" => ctrl = true,
                    "shift" => shift = true,
                    "alt" => alt = true,
                    "about" => {
                let title = gtk::Label::new(Some(&format!("ICharust Browser v{}", APP_VERSION)));
                title.set_xalign(0.0);
                area.pack_start(&title, false, false, 4);

                let desc = gtk::Label::new(Some(
                    "Browser native Rust (GTK3 + WebKitGTK 4.1) yang ringan dengan ICharust Shield bawaan.",
                ));
                desc.set_line_wrap(true);
                desc.set_xalign(0.0);
                area.pack_start(&desc, false, false, 2);

                let support_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                support_row.pack_start(&gtk::Label::new(Some("Support Dev :")), false, false, 0);
                let ig_btn = gtk::Button::with_label("https://www.instagram.com/chasoul.uix/");
                ig_btn.set_relief(gtk::ReliefStyle::None);
                let w2 = w.clone();
                let d2 = dialog.clone();
                ig_btn.connect_clicked(move |_| {
                    with_browser(&w2, |b| {
                        b.create_tab("https://www.instagram.com/chasoul.uix/", false, true, true);
                    });
                    d2.close();
                });
                support_row.pack_start(&ig_btn, false, false, 0);
                area.pack_start(&support_row, false, false, 6);
            }
            _ => {}
                }
            }
            with_browser(weak, |b| {
                let source = if b.modal_open {
                    KeySource::Content
                } else {
                    KeySource::Chrome
                };
                let handled = b.handle_shortcut_parts(source, &name, ctrl, shift, alt);
                println!("[qa:key] {name} handled={handled}");
            });
        }
        "state" => with_browser(weak, |b| {
            let mut tabs = Vec::new();
            for t in &b.tabs {
                tabs.push(json!({
                    "id": t.id, "url": t.url, "title": t.title, "private": t.private,
                    "loading": t.loading, "error": t.error, "zoom": t.zoom,
                    "canBack": t.view.can_go_back(), "canForward": t.view.can_go_forward(),
                    "find": [t.find_count, t.find_current], "favicon": t.favicon.is_some(),
                }));
            }
            println!("[qa:state] {}", json!({
                "tabs": tabs, "active": b.active, "modal": b.modal_open,
                "fullscreen": b.fullscreen, "maximized": b.maximized,
                "overlayHeight": b.overlay_height, "viewport": [b.viewport.0, b.viewport.1],
                "findOpen": b.find_open, "bookmarks": b.bookmarks.len(),
                "history": b.history.len(), "downloads": b.downloads.len(),
                "filterErrors": b.filter_last_error, "fetching": b.filter_fetching,
                "filters": b.filters.keys().cloned().collect::<Vec<_>>(),
                "chromeReady": b.chrome_ready,
            }));
        }),
        "quit" => with_browser(weak, |b| b.quit()),
        _ => eprintln!("[qa] perintah tidak dikenal: {cmd}"),
    }
}
