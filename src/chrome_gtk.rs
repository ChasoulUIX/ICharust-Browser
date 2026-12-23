//! Chrome UI native berbasis GTK3 untuk ICharust Browser.
//! Menggantikan WebView chrome agar hanya ada 1 proses WebKit untuk konten tab,
//! sehingga penggunaan RAM & GPU turun drastis.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;

use crate::config;

/// Logo orbital IC tertanam untuk brand di titlebar & dialog About (PNG8 ~4 KB).
const BRAND_MARK_PNG: &[u8] = include_bytes!("../assets/brand-mark.png");

pub(crate) fn brand_pixbuf(size: i32) -> Option<Pixbuf> {
    let bytes = gtk::glib::Bytes::from_static(BRAND_MARK_PNG);
    let stream = gio::MemoryInputStream::from_bytes(&bytes);
    let pix = Pixbuf::from_stream(&stream, None::<&gio::Cancellable>).ok()?;
    pix.scale_simple(size, size, gtk::gdk_pixbuf::InterpType::Hyper)
}

/// Aksi yang dikirim dari widget chrome GTK3 ke inti `Browser`.
#[derive(Clone, Debug)]
pub enum ChromeAction {
    Navigate(String),
    NewTab { private: bool },
    ActivateTab(u64),
    CloseTab(u64),
    Back,
    Forward,
    Reload { hard: bool },
    Home,
    ToggleBookmark,
    Zoom(String), // "in" | "out" | "reset"
    ToggleFullscreen,
    ToggleDevtools,
    WindowAction(String), // "minimize" | "toggleMaximize" | "close"
    BeginMove(u32, f64, f64, u32), // button, x_root, y_root, time
    FindSet(String),
    FindNext(bool),
    FindClose,
    FindOpen,
    SetTheme(String), // "dark" | "light" | "system"
    SetForceDarkWeb(bool),
    ToggleAdblock(bool),
    ToggleList(String, bool),
    UpdateFilters,
    OpenModal(String), // "bookmarks" | "history" | "downloads" | "settings"
    OmniboxFocus(bool),
    Quit,
}

#[derive(Clone, Debug)]
pub struct TabView {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub loading: bool,
    pub private: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub zoom: f64,
    pub error: bool,
}

#[derive(Clone, Debug)]
pub struct ShieldView {
    pub enabled: bool,
    pub easylist: bool,
    pub easyprivacy: bool,
    pub total_rules: u64,
    pub updating: bool,
    pub last_error: Option<String>,
}

const DARK_CSS: &str = r#"
window, .ic-root {
    background-color: #0b0d12;
    color: #f4f1eb;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 13px;
}
.ic-chrome {
    background-color: #0e1016;
    background-image:
        radial-gradient(620px 170px at 50% 0px, rgba(255, 122, 69, 0.16), transparent 78%),
        radial-gradient(circle at 100% 0px, transparent 42px, rgba(255, 158, 94, 0.14) 43px, transparent 44px),
        radial-gradient(circle at 100% 0px, transparent 78px, rgba(255, 222, 190, 0.07) 79px, transparent 80px);
    border-bottom: 1px solid rgba(255, 158, 94, 0.16);
}
.ic-titlebar {
    background-color: transparent;
    padding: 6px 8px 0 10px;
}
.ic-brand {
    color: #fff6ec;
    font-weight: 700;
    font-size: 12.5px;
    padding: 0 8px 0 2px;
}
.ic-brand-dot {
    min-width: 20px;
    min-height: 20px;
}
.ic-private-badge {
    background-color: rgba(177, 140, 255, 0.16);
    color: #c9b2ff;
    border: 1px solid rgba(177, 140, 255, 0.24);
    border-radius: 999px;
    padding: 1px 8px;
    font-size: 10.5px;
    font-weight: 600;
}
.ic-tab {
    background-color: transparent;
    color: #8e96a7;
    border: 1px solid transparent;
    border-radius: 9px;
    padding: 2px 3px 2px 9px;
    min-height: 30px;
    margin: 0 2px 4px;
}
.ic-tab:hover {
    background-color: rgba(255, 255, 255, 0.05);
    color: #e9ebf1;
}
.ic-tab-active {
    background-color: #1b171a;
    color: #fff6ec;
    border-color: rgba(255, 158, 94, 0.24);
    border-bottom: 2px solid rgba(255, 122, 69, 0.78);
    box-shadow: 0 1px 0 rgba(255, 222, 190, 0.05) inset, 0 5px 16px rgba(0, 0, 0, 0.28);
}
.ic-tab-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: inherit;
    padding: 0;
    min-width: 0;
    min-height: 0;
    font-size: 12px;
    font-weight: 500;
}
.ic-tab-close {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #7d8597;
    border-radius: 6px;
    padding: 0;
    min-width: 20px;
    min-height: 20px;
    margin-left: 3px;
}
.ic-tab-close:hover {
    background-color: rgba(255, 255, 255, 0.12);
    color: #ffffff;
}
.ic-toolbar {
    background-color: transparent;
    padding: 2px 10px 9px 10px;
}
.ic-icon-btn {
    background: transparent;
    border: 1px solid transparent;
    box-shadow: none;
    color: #c2c8d5;
    border-radius: 9px;
    min-width: 32px;
    min-height: 32px;
    padding: 0 5px;
}
.ic-icon-btn:hover {
    background-color: rgba(255, 122, 69, 0.13);
    color: #fff6ec;
}
.ic-icon-btn:active {
    background-color: rgba(255, 122, 69, 0.20);
}
.ic-icon-btn:disabled {
    color: rgba(244, 241, 235, 0.22);
}
.ic-win-close:hover {
    background-color: #e5484d;
    color: #ffffff;
}
.ic-omni {
    background-color: #090a0f;
    border: 1px solid rgba(255, 158, 94, 0.15);
    border-radius: 11px;
    padding: 0 4px;
    box-shadow: 0 1px 0 rgba(255, 222, 190, 0.03) inset;
}
.ic-omni.focus {
    background-color: #0d0f15;
    border-color: rgba(255, 122, 69, 0.58);
    box-shadow: 0 0 0 3px rgba(255, 122, 69, 0.15), 0 0 20px rgba(255, 122, 69, 0.14);
}
.ic-omnibox {
    background: transparent;
    color: #fff6ec;
    border: none;
    box-shadow: none;
    padding: 5px 7px;
    min-height: 30px;
    caret-color: #ff7a45;
}
.ic-omnibox:focus {
    border: none;
    box-shadow: none;
}
.ic-omni-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #9aa2b2;
    border-radius: 7px;
    min-width: 28px;
    min-height: 28px;
    padding: 0;
}
.ic-omni-btn:hover {
    background-color: rgba(255, 255, 255, 0.08);
    color: #f2f4f8;
}
.ic-star-active {
    color: #f5b942;
}
.ic-zoom-chip {
    background-color: rgba(255, 122, 69, 0.14);
    color: #ffb98d;
    border-radius: 6px;
    padding: 1px 7px;
    margin: 0 2px;
    font-size: 11px;
    font-weight: 600;
}
.ic-shield-btn {
    background-color: rgba(74, 222, 128, 0.10);
    border: 1px solid rgba(74, 222, 128, 0.28);
    color: #8ce6ac;
    border-radius: 9px;
    padding: 0 11px;
    min-height: 32px;
    font-size: 11.5px;
    font-weight: 600;
    box-shadow: none;
}
.ic-shield-btn:hover {
    background-color: rgba(74, 222, 128, 0.17);
}
.ic-shield-btn-off {
    background-color: rgba(255, 255, 255, 0.05);
    border-color: rgba(255, 255, 255, 0.10);
    color: #8e97a8;
}
.ic-shield-btn-off:hover {
    background-color: rgba(255, 255, 255, 0.09);
}
.ic-findbar {
    background-color: #141216;
    border-bottom: 1px solid rgba(255, 158, 94, 0.14);
    padding: 5px 10px;
}
.ic-findbar .ic-omnibox {
    background-color: #090a0f;
    border: 1px solid rgba(255, 158, 94, 0.15);
    border-radius: 9px;
}
.ic-findbar .ic-omnibox:focus {
    border-color: rgba(255, 122, 69, 0.55);
}
.ic-toast {
    background-color: #1c1718;
    color: #fff6ec;
    border: 1px solid rgba(255, 158, 94, 0.24);
    border-radius: 14px;
    padding: 6px 14px;
    font-size: 12px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.35), 0 0 18px rgba(255, 122, 69, 0.08);
}
popover.ic-popover {
    background-color: #171419;
    border: 1px solid rgba(255, 158, 94, 0.20);
    border-radius: 13px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.52), 0 4px 14px rgba(0, 0, 0, 0.32);
}
.ic-popover-box {
    background: transparent;
    color: #e9ebf1;
    padding: 10px;
}
.ic-popover-box separator {
    background-color: rgba(255, 255, 255, 0.08);
    min-height: 1px;
    margin: 4px 2px;
}
.ic-popover-box checkbutton {
    color: #dfe3ec;
    padding: 4px 6px;
    border-radius: 7px;
}
.ic-popover-box checkbutton:hover {
    background-color: rgba(255, 255, 255, 0.05);
}
.ic-menu-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #dfe3ec;
    border-radius: 8px;
    padding: 7px 10px;
}
.ic-menu-btn:hover {
    background-color: rgba(255, 122, 69, 0.13);
    color: #fff6ec;
}
dialog.ic-dialog {
    background-color: #141218;
    color: #fff6ec;
    border: 1px solid rgba(255, 158, 94, 0.20);
}
"#;

const LIGHT_CSS: &str = r#"
window, .ic-root {
    background-color: #f7f4ee;
    color: #1d1a16;
    font-family: "Inter", "Noto Sans", sans-serif;
    font-size: 13px;
}
.ic-chrome {
    background-color: #fbf9f5;
    background-image:
        radial-gradient(620px 170px at 50% 0px, rgba(255, 138, 76, 0.16), transparent 78%),
        radial-gradient(circle at 100% 0px, transparent 42px, rgba(228, 88, 28, 0.14) 43px, transparent 44px),
        radial-gradient(circle at 100% 0px, transparent 78px, rgba(228, 88, 28, 0.08) 79px, transparent 80px);
    border-bottom: 1px solid rgba(228, 88, 28, 0.18);
}
.ic-titlebar {
    background-color: transparent;
    padding: 6px 8px 0 10px;
}
.ic-brand {
    color: #1d1a16;
    font-weight: 700;
    font-size: 12.5px;
    padding: 0 8px 0 2px;
}
.ic-brand-dot {
    min-width: 20px;
    min-height: 20px;
}
.ic-private-badge {
    background-color: rgba(124, 58, 237, 0.10);
    color: #6d28d9;
    border: 1px solid rgba(124, 58, 237, 0.20);
    border-radius: 999px;
    padding: 1px 8px;
    font-size: 10.5px;
    font-weight: 600;
}
.ic-tab {
    background-color: transparent;
    color: #6f685e;
    border: 1px solid transparent;
    border-radius: 9px;
    padding: 2px 3px 2px 9px;
    min-height: 30px;
    margin: 0 2px 4px;
}
.ic-tab:hover {
    background-color: rgba(32, 26, 18, 0.05);
    color: #1d1a16;
}
.ic-tab-active {
    background-color: #ffffff;
    color: #1d1a16;
    border-color: rgba(228, 88, 28, 0.24);
    border-bottom: 2px solid rgba(228, 88, 28, 0.78);
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.70) inset, 0 4px 12px rgba(64, 45, 22, 0.10);
}
.ic-tab-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: inherit;
    padding: 0;
    min-width: 0;
    min-height: 0;
    font-size: 12px;
    font-weight: 500;
}
.ic-tab-close {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #8a8276;
    border-radius: 6px;
    padding: 0;
    min-width: 20px;
    min-height: 20px;
    margin-left: 3px;
}
.ic-tab-close:hover {
    background-color: rgba(32, 26, 18, 0.10);
    color: #1d1a16;
}
.ic-toolbar {
    background-color: transparent;
    padding: 2px 10px 9px 10px;
}
.ic-icon-btn {
    background: transparent;
    border: 1px solid transparent;
    box-shadow: none;
    color: #4b463f;
    border-radius: 9px;
    min-width: 32px;
    min-height: 32px;
    padding: 0 5px;
}
.ic-icon-btn:hover {
    background-color: rgba(32, 26, 18, 0.06);
    color: #1d1a16;
}
.ic-icon-btn:active {
    background-color: rgba(32, 26, 18, 0.10);
}
.ic-icon-btn:disabled {
    color: rgba(29, 26, 22, 0.25);
}
.ic-win-close:hover {
    background-color: #e5484d;
    color: #ffffff;
}
.ic-omni {
    background-color: #f3eee6;
    border: 1px solid rgba(228, 88, 28, 0.18);
    border-radius: 11px;
    padding: 0 4px;
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.60) inset;
}
.ic-omni.focus {
    background-color: #ffffff;
    border-color: rgba(228, 88, 28, 0.52);
    box-shadow: 0 0 0 3px rgba(228, 88, 28, 0.13), 0 0 18px rgba(228, 88, 28, 0.10);
}
.ic-omnibox {
    background: transparent;
    color: #1d1a16;
    border: none;
    box-shadow: none;
    padding: 5px 7px;
    min-height: 30px;
    caret-color: #e4581c;
}
.ic-omnibox:focus {
    border: none;
    box-shadow: none;
}
.ic-omni-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #6f685e;
    border-radius: 7px;
    min-width: 28px;
    min-height: 28px;
    padding: 0;
}
.ic-omni-btn:hover {
    background-color: rgba(32, 26, 18, 0.07);
    color: #1d1a16;
}
.ic-star-active {
    color: #d97706;
}
.ic-zoom-chip {
    background-color: rgba(228, 88, 28, 0.10);
    color: #c2410c;
    border-radius: 6px;
    padding: 1px 7px;
    margin: 0 2px;
    font-size: 11px;
    font-weight: 600;
}
.ic-shield-btn {
    background-color: rgba(22, 163, 74, 0.10);
    border: 1px solid rgba(22, 163, 74, 0.30);
    color: #15803d;
    border-radius: 9px;
    padding: 0 11px;
    min-height: 32px;
    font-size: 11.5px;
    font-weight: 600;
    box-shadow: none;
}
.ic-shield-btn:hover {
    background-color: rgba(22, 163, 74, 0.16);
}
.ic-shield-btn-off {
    background-color: rgba(32, 26, 18, 0.05);
    border-color: rgba(32, 26, 18, 0.12);
    color: #6f685e;
}
.ic-shield-btn-off:hover {
    background-color: rgba(32, 26, 18, 0.09);
}
.ic-findbar {
    background-color: #f3efe8;
    border-bottom: 1px solid rgba(32, 26, 18, 0.08);
    padding: 5px 10px;
}
.ic-findbar .ic-omnibox {
    background-color: #ffffff;
    border: 1px solid rgba(32, 26, 18, 0.12);
    border-radius: 9px;
}
.ic-findbar .ic-omnibox:focus {
    border-color: rgba(228, 88, 28, 0.50);
}
.ic-toast {
    background-color: #1d2230;
    color: #f4f6fb;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 999px;
    padding: 6px 14px;
    font-size: 12px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.35);
}
popover.ic-popover {
    background-color: #ffffff;
    border: 1px solid rgba(32, 26, 18, 0.12);
    border-radius: 13px;
    box-shadow: 0 24px 60px rgba(48, 33, 16, 0.20), 0 4px 14px rgba(48, 33, 16, 0.10);
}
.ic-popover-box {
    background: transparent;
    color: #1d1a16;
    padding: 10px;
}
.ic-popover-box separator {
    background-color: rgba(32, 26, 18, 0.09);
    min-height: 1px;
    margin: 4px 2px;
}
.ic-popover-box checkbutton {
    color: #2a261f;
    padding: 4px 6px;
    border-radius: 7px;
}
.ic-popover-box checkbutton:hover {
    background-color: rgba(32, 26, 18, 0.05);
}
.ic-menu-btn {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #2a261f;
    border-radius: 8px;
    padding: 7px 10px;
}
.ic-menu-btn:hover {
    background-color: rgba(228, 88, 28, 0.11);
    color: #1d1a16;
}
dialog.ic-dialog {
    background-color: #fbf9f5;
    color: #1d1a16;
    border: 1px solid rgba(228, 88, 28, 0.20);
}
"#;

pub struct NativeChrome {
    pub root: gtk::Box,
    css_provider: gtk::CssProvider,
    tabs_box: gtk::Box,
    private_badge: gtk::Label,
    win_max_btn: gtk::Button,
    back_btn: gtk::Button,
    forward_btn: gtk::Button,
    reload_btn: gtk::Button,
    omnibox: gtk::Entry,
    zoom_chip: gtk::Label,
    bookmark_btn: gtk::Button,
    shield_btn: gtk::Button,
    menu_btn: gtk::Button,
    find_bar: gtk::Box,
    find_entry: gtk::Entry,
    find_count: gtk::Label,
    toast_label: gtk::Label,
    toast_timer: RefCell<Option<gtk::glib::SourceId>>,
    emit: Rc<dyn Fn(ChromeAction)>,
    last_shield: RefCell<ShieldView>,
    last_theme_setting: RefCell<String>,
    last_force_dark_web: Cell<bool>,
    last_tabs_sig: RefCell<String>,
    last_reload_loading: RefCell<bool>,
}

impl NativeChrome {
    pub fn new(emit: Rc<dyn Fn(ChromeAction)>) -> Rc<Self> {
        let css_provider = gtk::CssProvider::new();
        let _ = css_provider.load_from_data(DARK_CSS.as_bytes());
        if let Some(screen) = gtk::gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &css_provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.style_context().add_class("ic-chrome");

        // --- Titlebar (brand, tabs, +, window controls) ---
        let title_ev = gtk::EventBox::new();
        title_ev.set_visible_window(false);
        let titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        titlebar.style_context().add_class("ic-titlebar");
        title_ev.add(&titlebar);

        let brand_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let brand_dot = gtk::Image::new();
        if let Some(pixbuf) = brand_pixbuf(20) {
            brand_dot.set_from_pixbuf(Some(&pixbuf));
        }
        brand_dot.style_context().add_class("ic-brand-dot");
        let brand_lbl = gtk::Label::new(Some("ICharust"));
        brand_lbl.style_context().add_class("ic-brand");
        let private_badge = gtk::Label::new(Some("Privat"));
        private_badge.style_context().add_class("ic-private-badge");
        private_badge.set_no_show_all(true);
        private_badge.hide();
        brand_box.pack_start(&brand_dot, false, false, 0);
        brand_box.pack_start(&brand_lbl, false, false, 0);
        brand_box.pack_start(&private_badge, false, false, 0);
        titlebar.pack_start(&brand_box, false, false, 0);

        let tabs_scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        tabs_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        tabs_scroll.set_propagate_natural_width(true);
        tabs_scroll.set_propagate_natural_height(true);
        let tabs_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tabs_scroll.add(&tabs_box);
        titlebar.pack_start(&tabs_scroll, false, true, 2);

        let new_tab_btn = make_icon_btn("tab-new-symbolic", "+", "Tab baru (Ctrl+T)");
        {
            let emit = emit.clone();
            new_tab_btn.connect_clicked(move |_| emit(ChromeAction::NewTab { private: false }));
        }
        titlebar.pack_start(&new_tab_btn, false, false, 0);

        // Spacer untuk drag jendela
        let spacer = gtk::Label::new(None);
        spacer.set_hexpand(true);
        titlebar.pack_start(&spacer, true, true, 0);

        // Drag / double-click maximize pada area titlebar kosong
        {
            let emit = emit.clone();
            title_ev.connect_button_press_event(move |_w, ev| {
                if ev.button() == 1 {
                    if ev.event_type() == gdk::EventType::DoubleButtonPress {
                        emit(ChromeAction::WindowAction("toggleMaximize".into()));
                    } else {
                        let (xr, yr) = ev.root();
                        emit(ChromeAction::BeginMove(ev.button(), xr, yr, ev.time()));
                    }
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
        }

        // Kontrol jendela
        let win_min = make_icon_btn("window-minimize-symbolic", "−", "Minimalkan");
        let win_max_btn = make_icon_btn("window-maximize-symbolic", "□", "Perbesar");
        let win_close = make_icon_btn("window-close-symbolic", "✕", "Tutup");
        win_close.style_context().add_class("ic-win-close");
        for (btn, act) in [
            (&win_min, "minimize"),
            (&win_max_btn, "toggleMaximize"),
            (&win_close, "close"),
        ] {
            let emit = emit.clone();
            let act = act.to_string();
            btn.connect_clicked(move |_| emit(ChromeAction::WindowAction(act.clone())));
        }
        titlebar.pack_start(&win_min, false, false, 0);
        titlebar.pack_start(&win_max_btn, false, false, 0);
        titlebar.pack_start(&win_close, false, false, 0);

        // --- Toolbar (nav, omnibox, zoom, star, shield, menu) ---
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.style_context().add_class("ic-toolbar");

        let back_btn = make_icon_btn("go-previous-symbolic", "←", "Kembali (Alt+←)");
        let forward_btn = make_icon_btn("go-next-symbolic", "→", "Maju (Alt+→)");
        let reload_btn = make_icon_btn("view-refresh-symbolic", "↻", "Muat ulang (Ctrl+R)");
        let home_btn = make_icon_btn("go-home-symbolic", "⌂", "Beranda (Alt+Home)");

        {
            let emit = emit.clone();
            back_btn.connect_clicked(move |_| emit(ChromeAction::Back));
        }
        {
            let emit = emit.clone();
            forward_btn.connect_clicked(move |_| emit(ChromeAction::Forward));
        }
        {
            let emit = emit.clone();
            reload_btn.connect_clicked(move |_| emit(ChromeAction::Reload { hard: false }));
        }
        {
            let emit = emit.clone();
            home_btn.connect_clicked(move |_| emit(ChromeAction::Home));
        }

        toolbar.pack_start(&back_btn, false, false, 0);
        toolbar.pack_start(&forward_btn, false, false, 0);
        toolbar.pack_start(&reload_btn, false, false, 0);
        toolbar.pack_start(&home_btn, false, false, 0);

        let omni_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        omni_box.style_context().add_class("ic-omni");

        let omnibox = gtk::Entry::new();
        omnibox.style_context().add_class("ic-omnibox");
        omnibox.set_placeholder_text(Some("Telusuri web atau masukkan alamat"));
        omnibox.set_hexpand(true);
        omnibox.set_has_frame(false);
        {
            let emit = emit.clone();
            omnibox.connect_activate(move |e| {
                let txt = e.text().to_string();
                emit(ChromeAction::Navigate(txt));
            });
        }
        {
            let emit = emit.clone();
            let omni_box_c = omni_box.clone();
            omnibox.connect_focus_in_event(move |_e, _| {
                omni_box_c.style_context().add_class("focus");
                emit(ChromeAction::OmniboxFocus(true));
                gtk::glib::Propagation::Proceed
            });
        }
        {
            let emit = emit.clone();
            let omni_box_c = omni_box.clone();
            omnibox.connect_focus_out_event(move |_e, _| {
                omni_box_c.style_context().remove_class("focus");
                emit(ChromeAction::OmniboxFocus(false));
                gtk::glib::Propagation::Proceed
            });
        }
        omni_box.pack_start(&omnibox, true, true, 0);

        let zoom_chip = gtk::Label::new(Some("100%"));
        zoom_chip.style_context().add_class("ic-zoom-chip");
        zoom_chip.set_no_show_all(true);
        zoom_chip.hide();
        omni_box.pack_start(&zoom_chip, false, false, 0);

        let bookmark_btn = gtk::Button::with_label("☆");
        bookmark_btn.style_context().add_class("ic-icon-btn");
        bookmark_btn.style_context().add_class("ic-omni-btn");
        bookmark_btn.set_relief(gtk::ReliefStyle::None);
        bookmark_btn.set_focus_on_click(false);
        bookmark_btn.set_tooltip_text(Some("Bookmark (Ctrl+D)"));
        {
            let emit = emit.clone();
            bookmark_btn.connect_clicked(move |_| emit(ChromeAction::ToggleBookmark));
        }
        omni_box.pack_start(&bookmark_btn, false, false, 0);

        toolbar.pack_start(&omni_box, true, true, 4);

        let shield_btn = gtk::Button::with_label("Shield");
        shield_btn.style_context().add_class("ic-shield-btn");
        shield_btn.set_tooltip_text(Some("ICharust Shield — adblock"));
        shield_btn.set_relief(gtk::ReliefStyle::None);
        toolbar.pack_start(&shield_btn, false, false, 2);

        let menu_btn = make_icon_btn("open-menu-symbolic", "☰", "Menu");
        toolbar.pack_start(&menu_btn, false, false, 0);

        // --- Find bar ---
        let find_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        find_bar.style_context().add_class("ic-findbar");
        find_bar.set_no_show_all(true);
        find_bar.hide();

        let find_entry = gtk::Entry::new();
        find_entry.style_context().add_class("ic-omnibox");
        find_entry.set_placeholder_text(Some("Temukan di halaman"));
        find_entry.set_width_chars(28);
        let find_count = gtk::Label::new(Some("0/0"));
        let find_prev = make_icon_btn("go-up-symbolic", "↑", "Sebelumnya (Shift+Enter)");
        let find_next = make_icon_btn("go-down-symbolic", "↓", "Berikutnya (Enter)");
        let find_close = make_icon_btn("window-close-symbolic", "✕", "Tutup (Esc)");
        {
            let emit = emit.clone();
            find_entry.connect_changed(move |e| emit(ChromeAction::FindSet(e.text().to_string())));
        }
        {
            let emit = emit.clone();
            find_entry.connect_activate(move |_| emit(ChromeAction::FindNext(true)));
        }
        {
            let emit = emit.clone();
            find_entry.connect_key_press_event(move |_e, ev| {
                if ev.keyval() == gdk::keys::constants::Escape {
                    emit(ChromeAction::FindClose);
                    return gtk::glib::Propagation::Stop;
                }
                if ev.keyval() == gdk::keys::constants::Return
                    && ev.state().contains(gdk::ModifierType::SHIFT_MASK)
                {
                    emit(ChromeAction::FindNext(false));
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
        }
        {
            let emit = emit.clone();
            find_prev.connect_clicked(move |_| emit(ChromeAction::FindNext(false)));
        }
        {
            let emit = emit.clone();
            find_next.connect_clicked(move |_| emit(ChromeAction::FindNext(true)));
        }
        {
            let emit = emit.clone();
            find_close.connect_clicked(move |_| emit(ChromeAction::FindClose));
        }
        find_bar.pack_start(&find_entry, false, false, 0);
        find_bar.pack_start(&find_count, false, false, 4);
        find_bar.pack_start(&find_prev, false, false, 0);
        find_bar.pack_start(&find_next, false, false, 0);
        let find_spacer = gtk::Label::new(None);
        find_spacer.set_hexpand(true);
        find_bar.pack_start(&find_spacer, true, true, 0);
        find_bar.pack_start(&find_close, false, false, 0);

        // --- Toast bar ---
        let toast_label = gtk::Label::new(None);
        toast_label.style_context().add_class("ic-toast");
        toast_label.set_no_show_all(true);
        toast_label.set_halign(gtk::Align::Center);
        toast_label.set_margin_top(2);
        toast_label.set_margin_bottom(2);
        toast_label.hide();

        root.pack_start(&title_ev, false, false, 0);
        root.pack_start(&toolbar, false, false, 0);
        root.pack_start(&find_bar, false, false, 0);
        root.pack_start(&toast_label, false, false, 0);

        let chrome = Rc::new(Self {
            root,
            css_provider,
            tabs_box,
            private_badge,
            win_max_btn,
            back_btn,
            forward_btn,
            reload_btn,
            omnibox,
            zoom_chip,
            bookmark_btn,
            shield_btn,
            menu_btn,
            find_bar,
            find_entry,
            find_count,
            toast_label,
            toast_timer: RefCell::new(None),
            emit,
            last_shield: RefCell::new(ShieldView {
                enabled: true,
                easylist: false,
                easyprivacy: false,
                total_rules: 0,
                updating: false,
                last_error: None,
            }),
            last_theme_setting: RefCell::new("dark".to_string()),
            last_force_dark_web: Cell::new(true),
            last_tabs_sig: RefCell::new(String::new()),
            last_reload_loading: RefCell::new(false),
        });

        // Popover Shield
        {
            let c = Rc::downgrade(&chrome);
            chrome.shield_btn.connect_clicked(move |_| {
                if let Some(c) = c.upgrade() {
                    c.show_shield_popover();
                }
            });
        }
        // Popover Menu
        {
            let c = Rc::downgrade(&chrome);
            chrome.menu_btn.connect_clicked(move |_| {
                if let Some(c) = c.upgrade() {
                    c.show_menu_popover();
                }
            });
        }

        chrome
    }

    pub fn set_theme(&self, resolved: &str, setting: &str) {
        let css = if resolved == "light" { LIGHT_CSS } else { DARK_CSS };
        let _ = self.css_provider.load_from_data(css.as_bytes());
        *self.last_theme_setting.borrow_mut() = setting.to_string();
    }

    pub fn set_force_dark_web(&self, enabled: bool) {
        self.last_force_dark_web.set(enabled);
    }

    pub fn set_visible(&self, visible: bool) {
        self.root.set_visible(visible);
    }

    pub fn set_maximized(&self, maximized: bool) {
        set_btn_icon(
            &self.win_max_btn,
            if maximized { "window-restore-symbolic" } else { "window-maximize-symbolic" },
            if maximized { "❐" } else { "□" },
            16,
        );
        self.win_max_btn
            .set_tooltip_text(Some(if maximized { "Pulihkan" } else { "Perbesar" }));
    }

    pub fn focus_omnibox(&self) {
        self.omnibox.grab_focus();
        self.omnibox.select_region(0, -1);
    }

    pub fn open_find(&self) {
        self.find_bar.show_all();
        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
    }

    pub fn close_find(&self) {
        self.find_bar.hide();
    }

    pub fn set_find_count(&self, current: u32, total: u32) {
        self.find_count.set_text(&format!("{current}/{total}"));
    }

    pub fn show_toast(&self, text: &str) {
        self.toast_label.set_text(text);
        self.toast_label.show();
        if let Some(old) = self.toast_timer.borrow_mut().take() {
            old.remove();
        }
        let lbl = self.toast_label.clone();
        let id = gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
            lbl.hide();
        });
        *self.toast_timer.borrow_mut() = Some(id);
    }

    pub fn sync_state(
        &self,
        tabs: &[TabView],
        active_id: u64,
        bookmarked: bool,
        shield: &ShieldView,
        find_open: bool,
        find_current: u32,
        find_total: u32,
        input_focused: bool,
    ) {
        // Bangun ulang tab strip hanya jika daftar/judul/status tab berubah
        let sig: String = tabs
            .iter()
            .map(|t| {
                format!(
                    "{}:{}:{}:{}:{}|",
                    t.id,
                    t.id == active_id,
                    t.loading,
                    t.private,
                    t.title
                )
            })
            .collect();
        if *self.last_tabs_sig.borrow() != sig {
            *self.last_tabs_sig.borrow_mut() = sig;
            for child in self.tabs_box.children() {
                self.tabs_box.remove(&child);
            }
            for t in tabs {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
                row.style_context().add_class("ic-tab");
                if t.id == active_id {
                    row.style_context().add_class("ic-tab-active");
                }
                let raw_title = if t.title.trim().is_empty() {
                    if config::is_newtab_url(&t.url) {
                        if t.private { "Tab privat" } else { "Tab baru" }
                    } else {
                        "Tab"
                    }
                } else {
                    t.title.as_str()
                };
                let prefix = if t.private { "• " } else { "" };
                let label_txt = format!("{prefix}{raw_title}");
                let sel_btn = gtk::Button::with_label(&label_txt);
                sel_btn.style_context().add_class("ic-tab-btn");
                sel_btn.set_relief(gtk::ReliefStyle::None);
                if let Some(child) = sel_btn.child() {
                    if let Ok(lbl) = child.downcast::<gtk::Label>() {
                        lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        lbl.set_max_width_chars(20);
                        lbl.set_width_chars(8);
                        lbl.set_xalign(0.0);
                    }
                }
                sel_btn.set_tooltip_text(Some(raw_title));
                {
                    let emit = self.emit.clone();
                    let id = t.id;
                    sel_btn.connect_clicked(move |_| {
                        let emit = emit.clone();
                        gtk::glib::idle_add_local_once(move || emit(ChromeAction::ActivateTab(id)));
                    });
                }

                let close_btn = gtk::Button::new();
                close_btn.style_context().add_class("ic-tab-close");
                close_btn.set_relief(gtk::ReliefStyle::None);
                close_btn.set_focus_on_click(false);
                close_btn.set_tooltip_text(Some("Tutup tab (Ctrl+W)"));
                set_btn_icon(&close_btn, "window-close-symbolic", "×", 12);
                {
                    let emit = self.emit.clone();
                    let id = t.id;
                    close_btn.connect_clicked(move |_| {
                        let emit = emit.clone();
                        gtk::glib::idle_add_local_once(move || emit(ChromeAction::CloseTab(id)));
                    });
                }

                if t.loading {
                    let spinner = gtk::Spinner::new();
                    spinner.set_size_request(12, 12);
                    spinner.start();
                    row.pack_start(&spinner, false, false, 0);
                }
                row.pack_start(&sel_btn, true, true, 0);
                row.pack_start(&close_btn, false, false, 0);
                self.tabs_box.pack_start(&row, false, false, 0);
            }
            self.tabs_box.show_all();
        }

        // Update tombol toolbar berdasarkan tab aktif
        if let Some(active) = tabs.iter().find(|t| t.id == active_id) {
            self.private_badge.set_visible(active.private);
            self.back_btn.set_sensitive(active.can_back);
            self.forward_btn.set_sensitive(active.can_forward);
            if *self.last_reload_loading.borrow() != active.loading {
                *self.last_reload_loading.borrow_mut() = active.loading;
                set_btn_icon(
                    &self.reload_btn,
                    if active.loading { "process-stop-symbolic" } else { "view-refresh-symbolic" },
                    if active.loading { "✕" } else { "↻" },
                    16,
                );
            }
            self.reload_btn.set_tooltip_text(Some(if active.loading {
                "Hentikan pemuatan (Esc)"
            } else {
                "Muat ulang (Ctrl+R)"
            }));
            if !input_focused && !self.omnibox.has_focus() {
                let display = if config::is_newtab_url(&active.url) {
                    ""
                } else {
                    active.url.as_str()
                };
                if self.omnibox.text().as_str() != display {
                    self.omnibox.set_text(display);
                }
            }
            let pct = (active.zoom * 100.0).round() as i32;
            if (active.zoom - 1.0).abs() > 0.01 {
                self.zoom_chip.set_text(&format!("{pct}%"));
                self.zoom_chip.show();
            } else {
                self.zoom_chip.hide();
            }
        }

        // Bookmark star
        self.bookmark_btn.set_label(if bookmarked { "★" } else { "☆" });
        let sc = self.bookmark_btn.style_context();
        if bookmarked {
            sc.add_class("ic-star-active");
        } else {
            sc.remove_class("ic-star-active");
        }

        // Shield button
        *self.last_shield.borrow_mut() = shield.clone();
        let ssc = self.shield_btn.style_context();
        if shield.enabled {
            ssc.remove_class("ic-shield-btn-off");
            self.shield_btn.set_label("Shield");
            self.shield_btn.set_tooltip_text(Some(&format!(
                "ICharust Shield aktif ({} aturan)",
                shield.total_rules
            )));
        } else {
            ssc.add_class("ic-shield-btn-off");
            self.shield_btn.set_label("Shield Off");
            self.shield_btn
                .set_tooltip_text(Some("ICharust Shield nonaktif"));
        }

        // Find bar
        if find_open {
            self.find_bar.show_all();
            self.find_count
                .set_text(&format!("{find_current}/{find_total}"));
        } else {
            self.find_bar.hide();
        }
    }

    fn show_shield_popover(&self) {
        let sh = self.last_shield.borrow().clone();
        let pop = gtk::Popover::new(Some(&self.shield_btn));
        pop.style_context().add_class("ic-popover");
        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 8);
        vbox.style_context().add_class("ic-popover-box");
        vbox.set_width_request(260);

        let title = gtk::Label::new(Some("ICharust Shield"));
        title.set_xalign(0.0);
        vbox.pack_start(&title, false, false, 0);

        let info = gtk::Label::new(Some(&format!(
            "Status: {} · {} aturan aktif",
            if sh.enabled { "Aktif" } else { "Nonaktif" },
            sh.total_rules
        )));
        info.set_xalign(0.0);
        vbox.pack_start(&info, false, false, 0);

        let sw_main = gtk::CheckButton::with_label("Aktifkan adblock bawaan");
        sw_main.set_active(sh.enabled);
        {
            let emit = self.emit.clone();
            sw_main.connect_toggled(move |b| emit(ChromeAction::ToggleAdblock(b.is_active())));
        }
        vbox.pack_start(&sw_main, false, false, 0);

        let sw_el = gtk::CheckButton::with_label("EasyList (berat RAM)");
        sw_el.set_active(sh.easylist);
        {
            let emit = self.emit.clone();
            sw_el.connect_toggled(move |b| {
                emit(ChromeAction::ToggleList(
                    "easylist".to_string(),
                    b.is_active(),
                ))
            });
        }
        vbox.pack_start(&sw_el, false, false, 0);

        let sw_ep = gtk::CheckButton::with_label("EasyPrivacy (berat RAM)");
        sw_ep.set_active(sh.easyprivacy);
        {
            let emit = self.emit.clone();
            sw_ep.connect_toggled(move |b| {
                emit(ChromeAction::ToggleList(
                    "easyprivacy".to_string(),
                    b.is_active(),
                ))
            });
        }
        vbox.pack_start(&sw_ep, false, false, 0);

        let upd = gtk::Button::with_label(if sh.updating {
            "Memperbarui..."
        } else {
            "Perbarui daftar filter"
        });
        upd.set_sensitive(!sh.updating && sh.enabled);
        {
            let emit = self.emit.clone();
            let pop_c = pop.clone();
            upd.connect_clicked(move |_| {
                emit(ChromeAction::UpdateFilters);
                pop_c.popdown();
            });
        }
        vbox.pack_start(&upd, false, false, 2);

        if let Some(err) = &sh.last_error {
            let err_lbl = gtk::Label::new(Some(err));
            err_lbl.set_line_wrap(true);
            err_lbl.set_xalign(0.0);
            vbox.pack_start(&err_lbl, false, false, 0);
        }

        pop.add(&vbox);
        pop.show_all();
    }

    fn show_menu_popover(&self) {
        let pop = gtk::Popover::new(Some(&self.menu_btn));
        pop.style_context().add_class("ic-popover");
        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 2);
        vbox.style_context().add_class("ic-popover-box");
        vbox.set_width_request(210);

        let add_item = |label: &str, action: ChromeAction| {
            let btn = gtk::Button::with_label(label);
            btn.style_context().add_class("ic-menu-btn");
            btn.set_relief(gtk::ReliefStyle::None);
            if let Some(child) = btn.child() {
                if let Ok(lbl) = child.downcast::<gtk::Label>() {
                    lbl.set_xalign(0.0);
                }
            }
            let emit = self.emit.clone();
            let pop_c = pop.clone();
            btn.connect_clicked(move |_| {
                pop_c.popdown();
                emit(action.clone());
            });
            vbox.pack_start(&btn, false, false, 0);
        };

        add_item("Tab baru (Ctrl+T)", ChromeAction::NewTab { private: false });
        add_item(
            "Tab privat baru (Ctrl+Shift+N)",
            ChromeAction::NewTab { private: true },
        );
        vbox.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 3);
        add_item("Bookmark (Ctrl+Shift+O)", ChromeAction::OpenModal("bookmarks".into()));
        add_item("Riwayat (Ctrl+H)", ChromeAction::OpenModal("history".into()));
        add_item("Unduhan (Ctrl+J)", ChromeAction::OpenModal("downloads".into()));
        add_item("Temukan di halaman (Ctrl+F)", ChromeAction::FindOpen);
        vbox.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 3);

        let zoom_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let z_lbl = gtk::Label::new(Some("Zoom"));
        z_lbl.set_xalign(0.0);
        z_lbl.set_hexpand(true);
        zoom_row.pack_start(&z_lbl, true, true, 6);
        for (txt, dir) in [("−", "out"), ("100%", "reset"), ("+", "in")] {
            let b = gtk::Button::with_label(txt);
            b.style_context().add_class("ic-icon-btn");
            let emit = self.emit.clone();
            let dir = dir.to_string();
            b.connect_clicked(move |_| emit(ChromeAction::Zoom(dir.clone())));
            zoom_row.pack_start(&b, false, false, 0);
        }
        vbox.pack_start(&zoom_row, false, false, 2);

        let theme_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let t_lbl = gtk::Label::new(Some("Tema"));
        t_lbl.set_xalign(0.0);
        t_lbl.set_hexpand(true);
        theme_row.pack_start(&t_lbl, true, true, 6);
        for (txt, val) in [("Gelap", "dark"), ("Terang", "light"), ("Sistem", "system")] {
            let b = gtk::Button::with_label(txt);
            b.style_context().add_class("ic-menu-btn");
            let emit = self.emit.clone();
            let val = val.to_string();
            let pop_c = pop.clone();
            b.connect_clicked(move |_| {
                pop_c.popdown();
                emit(ChromeAction::SetTheme(val.clone()));
            });
            theme_row.pack_start(&b, false, false, 0);
        }
        vbox.pack_start(&theme_row, false, false, 2);

        let dark_web = gtk::CheckButton::with_label("Mode gelap untuk situs");
        dark_web.set_active(self.last_force_dark_web.get());
        dark_web.style_context().add_class("ic-menu-btn");
        let emit = self.emit.clone();
        dark_web.connect_toggled(move |b| emit(ChromeAction::SetForceDarkWeb(b.is_active())));
        vbox.pack_start(&dark_web, false, false, 2);

        vbox.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 3);
        add_item("Layar penuh (F11)", ChromeAction::ToggleFullscreen);
        add_item("Inspektur / DevTools (F12)", ChromeAction::ToggleDevtools);
        add_item("Pengaturan", ChromeAction::OpenModal("settings".into()));
        add_item("Tentang ICharust", ChromeAction::OpenModal("about".into()));
        vbox.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 3);
        add_item("Keluar", ChromeAction::Quit);

        pop.add(&vbox);
        pop.show_all();
    }
}

fn has_icon(name: &str) -> bool {
    gtk::IconTheme::default()
        .map(|theme| theme.has_icon(name))
        .unwrap_or(false)
}

/// Ganti isi tombol dengan ikon simbolik dari tema, atau glyph teks jika ikon tidak tersedia.
fn set_btn_icon(btn: &gtk::Button, icon_name: &str, fallback: &str, size: i32) {
    for child in btn.children() {
        btn.remove(&child);
    }
    if has_icon(icon_name) {
        let img = gtk::Image::from_icon_name(Some(icon_name), gtk::IconSize::Menu);
        img.set_pixel_size(size);
        btn.add(&img);
    } else {
        btn.add(&gtk::Label::new(Some(fallback)));
    }
    btn.show_all();
}

fn make_icon_btn(icon_name: &str, fallback: &str, tooltip: &str) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.style_context().add_class("ic-icon-btn");
    btn.set_relief(gtk::ReliefStyle::None);
    btn.set_focus_on_click(false);
    btn.set_tooltip_text(Some(tooltip));
    set_btn_icon(&btn, icon_name, fallback, 16);
    btn
}
