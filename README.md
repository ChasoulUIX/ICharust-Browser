# ICharust Browser

Browser native berbasis **Rust** (`GTK3` + `WebKitGTK 4.1`) dengan antarmuka modern dan **ICharust Shield** (adblock & anti-tracker bawaan).

## Fitur Utama

- **ICharust Shield**: adblock native di level WebKit (daftar bawaan offline + dukungan EasyList & EasyPrivacy).
- **UI modern**: jendela frameless dengan tab strip, omnibox cerdas, popover, toast, tema gelap/terang/mengikuti sistem, dan mode gelap paksa agar situs yang mengabaikan `prefers-color-scheme` tetap tampil gelap.
- **Fitur browser lengkap**: tab privat (`--private`), bookmark, riwayat, manajer unduhan, find-in-page (`Ctrl+F`), zoom, restore sesi, dan DevTools (`F12`).
- **Ringan & cepat**: aset UI dan font tertanam langsung ke dalam binary Rust (~5.4 MB setelah *strip*).

---

## Instalasi Cepat (Copy–Paste di Terminal)

> **Catatan:** Pastikan file rilis (`.deb`, `.rpm`, dan nantinya `.exe`) sudah diunggah ke menu **GitHub Releases** dengan nama file yang sama agar tautan `releases/latest/download/...` di bawah bisa langsung diunduh.

### Linux — Debian / Ubuntu (`.deb`)

```bash
curl -fL "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser_0.1.0_amd64.deb" -o /tmp/icharust-browser.deb && sudo apt install -y /tmp/icharust-browser.deb && rm -f /tmp/icharust-browser.deb
```

### Linux — Fedora / RHEL (`.rpm`)

```bash
curl -fL "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser-0.1.0-1.x86_64.rpm" -o /tmp/icharust-browser.rpm && sudo dnf install -y /tmp/icharust-browser.rpm && rm -f /tmp/icharust-browser.rpm
```

### Windows (`.exe`) — PowerShell

> **Status:** Binary `.exe` belum tersedia di repositori ini karena codebase saat ini masih memakai `GTK3` + `WebKitGTK 4.1` (khusus Linux). Setelah versi Windows (`.exe`) dibangun dan diunggah ke GitHub Releases, perintah di bawah ini siap dipakai:

```powershell
Invoke-WebRequest -Uri "https://github.com/ChasoulUIX/ICharust-Browser/releases/latest/download/icharust-browser-0.1.0-x64.exe" -OutFile "$env:TEMP\icharust-browser-setup.exe"; Start-Process "$env:TEMP\icharust-browser-setup.exe"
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
sudo apt install ./dist/icharust-browser_0.1.0_amd64.deb

# Fedora / RHEL
sudo dnf install ./dist/icharust-browser-0.1.0-1.x86_64.rpm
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
