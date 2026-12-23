//! ICharust Browser — browser native Rust (GTK3 + WebKitGTK) dengan adblock bawaan.

mod adblock;
mod app;
mod chrome_gtk;
mod config;
mod ui;

fn print_help() {
    println!(
        "ICharust Browser {} — browser native Rust dengan ICharust Shield (adblock bawaan)\n\n\
         Penggunaan:\n  \
           icharust [opsi] [url ...]\n\n\
         Opsi:\n  \
           -p, --private     Buka jendela dalam mode privat (tab privat)\n  \
           -v, --version     Tampilkan versi\n  \
           -h, --help        Tampilkan bantuan ini\n\n\
         Variabel lingkungan:\n  \
           ICHARUST_DATA_DIR   Direktori data (bookmark, riwayat, filter)\n  \
           ICHARUST_CACHE_DIR  Direktori cache WebKit\n  \
           ICHARUST_DEBUG=1    Log IPC chrome dan pesan konsol halaman\n  \
           ICHARUST_LOW_RAM=1  Mode hemat RAM ekstrem (compositing/DMABUF mati;\n                               CPU video lebih tinggi)\n\n\
         Pintasan: Ctrl+T/W/L/R/F/D/H/J, Ctrl+Shift+T/N/O, Ctrl+Tab, Ctrl+1..9,\n\
         Ctrl++/-/0 (zoom), F11 (layar penuh), F12 (inspektur), Alt+F8 (ubah ukuran jendela).",
        config::APP_VERSION
    );
}

fn main() {
    // Paksa backend X11 secara default: drag/resize jendela frameless & overlay
    // transparan paling stabil di X11/XWayland. Pengguna tetap bisa menimpanya.
    unsafe {
        if std::env::var_os("GDK_BACKEND").is_none() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        // Batasi arena allocator glibc: murah di CPU dan menghemat RSS.
        if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
            std::env::set_var("MALLOC_ARENA_MAX", "2");
        }
        // Mode hemat RAM ekstrem bersifat opt-in (ICHARUST_LOW_RAM=1).
        // Mematikan compositing/DMABUF memaksa video (YouTube dll.) didekode
        // dan digambar di CPU sehingga pemakaian CPU melonjak. Default:
        // biarkan WebKit memakai compositing "on demand" — GPU hanya aktif
        // saat halaman benar-benar butuh (video/animasi), sedangkan halaman
        // biasa tetap tidak dikomposit sehingga RAM tetap rendah.
        let low_ram = std::env::var("ICHARUST_LOW_RAM")
            .map(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);
        if low_ram {
            if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
            if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
                std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            }
        }
    }

    let mut urls: Vec<String> = Vec::new();
    let mut private = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-v" => {
                println!("ICharust Browser {}", config::APP_VERSION);
                return;
            }
            "--help" | "-h" => {
                print_help();
                return;
            }
            "--private" | "-p" | "--incognito" => private = true,
            s if s.starts_with('-') => {
                eprintln!("ICharust: opsi tidak dikenal '{s}' (lihat --help)");
            }
            _ => urls.push(arg),
        }
    }

    if gtk::init().is_err() {
        eprintln!("ICharust: gagal menginisialisasi GTK. Pastikan display (X11/XWayland) tersedia.");
        std::process::exit(1);
    }

    app::run(app::LaunchOptions { urls, private });
}
