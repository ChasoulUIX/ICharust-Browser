# ICharust Browser

P="https://"; S="img.shields.io/github/downloads/ChasoulUIX/ICharust-Browser"; G="https://github.com"
cat << EOF > badges.tmp
[![Total Downloads](${P}${S}/total?style=flat-square&label=Total%20Downloads)](${P}${G})
[![Debian/Ubuntu (.deb)](${P}${S}/latest/icharust-browser_0.5.0_amd64.deb?style=flat-square&label=.deb)](${P}${G})
[![Fedora/RHEL (.rpm)](${P}${S}/latest/icharust-browser-0.5.0-1.x86_64.rpm?style=flat-square&label=.rpm)](${P}${G})
EOF
cat badges.tmp


**Browser native Linux yang ~3–4× lebih hemat RAM dari Chrome & Brave.**
Dibangun dengan **Rust + GTK3 + WebKitGTK 4.1**, antarmuka gelap modern, dan **ICharust Shield** (adblock & anti-tracker bawaan). Tanpa telemetry, tanpa sinkronisasi akun, tanpa proses background yang menyedot memori.

<p align="center">
  <img src="assets/poster-ram-landscape.png" alt="Poster perbandingan RAM browser: ICharust 187 MB vs Chrome 725 MB vs Brave 568 MB" width="100%">
</p>

## Kenapa RAM-nya jauh lebih kecil?

| Browser | RAM tipikal (1 jendela, 3 tab) | vs ICharust | Beban arsitektur |
| :--- | :---: | :---: | :--- |
| Google Chrome | ≈ 650–900 MB | ~4× | UI + renderer Chromium multi-proses, layanan sinkronisasi & background |
| Brave Browser | ≈ 550–800 MB | ~3× | Basis Chromium + engine Shield/Rewards & komponen tambahan |
| Mozilla Firefox | ≈ 500–750 MB | ~3× | UI berbasis HTML + Gecko dengan proses konten terpisah |
| LibreWolf | ≈ 450–700 MB | ~2,5× | Fork Firefox tanpa telemetry, tetapi tetap arsitektur multi-proses Gecko |
| **ICharust Browser** | **≈ 180–220 MB** | **1×** | **Chrome GTK3 native + 1 proses WebKit + cache minimal + tab idle dibekukan** |

**Ukur di Fedora 44 (3 URL identik, memori PSS per proses):** ICharust **187 MB** · Chrome **725 MB** · Brave **568 MB** · selisih **~3,9× lebih hemat dari Chrome** dan **~3× dari Brave**.

> Angka di atas adalah estimasi tipikal untuk kelas arsitektur masing-masing browser pada Linux x86_64, bukan benchmark resmi lintas perangkat. Pemakaian aktual bergantung pada situs, ekstensi, dan versi. Verifikasi sendiri di mesin Anda dengan `smem` (tersedia di repo Fedora/Debian):
>
> ```bash
> sudo dnf install smem      # atau: sudo apt install smem
> smem -P icharust -t        # ganti dengan google-chrome / firefox / brave-browser / librewolf
> ```

**Rahasia efisiensinya:**
- **Chrome GTK3 native, bukan web app.** Tab strip, omnibox, menu, dan popover dirender langsung oleh GTK, bukan oleh satu lagi WebView seperti pada browser berbasis Chromium. Seluruh aset UI dan font tertanam di binary (~5,5 MB setelah *strip*).
- **Satu proses WebKit untuk konten tab.** Tidak ada renderer terpisah per tab yang terus bertambah saat membuka banyak halaman.
- **Manajemen memori ketat.** `CacheModel::DocumentViewer`, *page cache* dimatikan, tab latar belakang dibekukan setelah 3 menit, arena allocator dibatasi, dan compositing dibiarkan *on-demand* agar GPU hanya aktif saat perlu. Mode hemat RAM ekstrem (mematikan compositing/DMABUF) tersedia lewat `ICHARUST_LOW_RAM=1`.
- **ICharust Shield di level WebKit.** Pemblokiran iklan & tracker berjalan sebagai filter native, tanpa proses ekstensi JavaScript tambahan seperti uBlock Origin.
- **Bebas layanan berat.** Tidak ada telemetry, sinkronisasi akun, asisten AI, atau proses latar belakang yang diam-diam mengisi RAM.

## Fitur Utama

- **ICharust Shield**: adblock native di level WebKit (daftar bawaan offline + dukungan EasyList & EasyPrivacy).
- **UI modern**: jendela frameless dengan tab strip, omnibox cerdas, popover, toast, tema gelap/terang/mengikuti sistem, dan mode gelap paksa agar situs yang mengabaikan `prefers-color-scheme` tetap tampil gelap.
- **Fitur browser lengkap**: tab privat (`--private`), bookmark, riwayat, manajer unduhan, find-in-page (`Ctrl+F`), zoom, restore sesi, dan DevTools (`F12`).
- **Ringan & cepat**: hemat RAM dibanding browser arus utama, aset UI dan font tertanam langsung ke dalam binary Rust (~5,5 MB setelah *strip*).

---

## Instalasi Cepat (Copy–Paste di Terminal)

> **Catatan:** Pastikan file rilis (`.deb`, `.rpm`, dan nantinya `.exe`) sudah diunggah ke menu **GitHub Releases** dengan nama file yang sama agar tautan `releases/latest/download/...` di bawah bisa langsung diunduh.

### Linux — Debian / Ubuntu (`.deb`)

```bash
curl -fL "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser_0.5.0_amd64.deb" -o /tmp/icharust-browser.deb && sudo apt install -y /tmp/icharust-browser.deb && rm -f /tmp/icharust-browser.deb
```

### Linux — Fedora / RHEL (`.rpm`)

```bash
curl -fL "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser-0.5.0-1.x86_64.rpm" -o /tmp/icharust-browser.rpm && sudo dnf install -y /tmp/icharust-browser.rpm && rm -f /tmp/icharust-browser.rpm
```

### Windows (`.exe`) — PowerShell

> **Status:** Binary `.exe` belum tersedia di repositori ini karena codebase saat ini masih memakai `GTK3` + `WebKitGTK 4.1` (khusus Linux). Setelah versi Windows (`.exe`) dibangun dan diunggah ke GitHub Releases, perintah di bawah ini siap dipakai:

```powershell
Invoke-WebRequest -Uri "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser-0.5.0-x64.exe" -OutFile "$env:TEMP\icharust-browser-setup.exe"; Start-Process "$env:TEMP\icharust-browser-setup.exe"
```

---

## Build dari Source (Linux)

```bash
git clone https://github.com/ChasoulUIX/ICharust-Browser.git
cd ICharust-Browser
cargo build --release --bin icharust
```

Untuk membungkus hasil build menjadi paket `.deb` dan `.rpm` ke folder `dist/`:

```bash
python3 scripts/build-packages.py
```

Instalasi paket lokal hasil build:

```bash
# Debian / Ubuntu
sudo apt install ./dist/icharust-browser_0.5.0_amd64.deb

# Fedora / RHEL
sudo dnf install ./dist/icharust-browser-0.5.0-1.x86_64.rpm
```

---

## Penggunaan & Opsi CLI

```text
icharust [opsi] [url ...]

Opsi:
  -p, --private     Buka jendela dalam mode privat (tab privat)
  -v, --version     Tampilkan versi
  -h, --help        Tampilkan bantuan ini

Variabel lingkungan:
  ICHARUST_DATA_DIR   Direktori data (bookmark, riwayat, filter)
  ICHARUST_CACHE_DIR  Direktori cache WebKit
  ICHARUST_DEBUG=1    Log IPC chrome dan pesan konsol halaman
  ICHARUST_LOW_RAM=1  Mode hemat RAM ekstrem (compositing/DMABUF mati;
                      CPU video lebih tinggi)
```

### Pintasan Keyboard

| Pintasan | Aksi |
| --- | --- |
| `Ctrl+T` / `Ctrl+W` | Tab baru / Tutup tab |
| `Ctrl+Shift+N` | Jendela/tab privat baru |
| `Ctrl+L` | Fokus ke address bar |
| `Ctrl+R` | Muat ulang halaman |
| `Ctrl+F` | Temukan di halaman |
| `Ctrl+D` | Bookmark halaman |
| `Ctrl+H` / `Ctrl+J` | Riwayat / Unduhan |
| `Ctrl+Tab` / `Ctrl+1..9` | Berpindah tab |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `F11` / `F12` | Layar penuh / Inspektur |

## Tentang

**ICharust Browser** dibuat dengan Rust, GTK3, dan WebKitGTK 4.1 untuk pengalaman browsing yang cepat dan hemat RAM.

- **Support Dev**: [https://www.instagram.com/chasoul.uix/](https://www.instagram.com/chasoul.uix/)

## Lisensi

[MIT](https://opensource.org/licenses/MIT)
