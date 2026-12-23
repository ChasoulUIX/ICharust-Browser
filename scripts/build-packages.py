#!/usr/bin/env python3
"""Build .deb and .rpm packages for ICharust Browser from target/release/icharust."""

from __future__ import annotations

import gzip
import hashlib
import io
import os
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"

PKG_NAME = "icharust-browser"
VERSION = "0.1.0"
RELEASE = "1"
SUMMARY = "Browser native Rust dengan UI modern dan adblock bawaan"
DESCRIPTION = (
    "ICharust Browser adalah web browser native berbasis Rust, GTK3, dan WebKitGTK 4.1 "
    "dengan UI modern serta ICharust Shield (adblock & anti-tracker bawaan)."
)
LICENSE = "MIT"
MAINTAINER = "ICharust <icharust@localhost>"
URL = "https://github.com/ChasoulUIX/ICharust-Browser"

BINARY_SRC = ROOT / "target" / "release" / "icharust"
DESKTOP_SRC = ROOT / "icharust.desktop"
ICON_SRC = ROOT / "assets" / "icon.svg"

FILES = [
    (BINARY_SRC, "/usr/bin/icharust", 0o100755),
    (DESKTOP_SRC, "/usr/share/applications/icharust.desktop", 0o100644),
    (ICON_SRC, "/usr/share/icons/hicolor/scalable/apps/icharust.svg", 0o100644),
]

POST_SCRIPT = """#!/bin/sh
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
"""


def check_inputs() -> None:
    for src, _, _ in FILES:
        if not src.exists():
            sys.exit(f"ERROR: missing input file: {src}")


def build_deb() -> Path:
    out_path = DIST / f"{PKG_NAME}_{VERSION}_amd64.deb"
    now = int(time.time())
    total_bytes = sum(src.stat().st_size for src, _, _ in FILES)
    installed_kb = max(1, (total_bytes + 1023) // 1024)

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)

        # debian-binary
        deb_bin = tmp_dir / "debian-binary"
        deb_bin.write_bytes(b"2.0\n")

        # data.tar.xz
        data_tar = tmp_dir / "data.tar.xz"
        md5_lines: list[str] = []
        created_dirs: set[str] = set()

        with tarfile.open(data_tar, mode="w:xz", format=tarfile.GNU_FORMAT) as tf:
            for _, dest, _ in FILES:
                parts = dest.strip("/").split("/")[:-1]
                cur = ""
                for part in parts:
                    cur = f"{cur}/{part}"
                    if cur not in created_dirs:
                        created_dirs.add(cur)
                        ti = tarfile.TarInfo(name=f".{cur}/")
                        ti.type = tarfile.DIRTYPE
                        ti.mode = 0o755
                        ti.uid = 0
                        ti.gid = 0
                        ti.uname = "root"
                        ti.gname = "root"
                        ti.mtime = now
                        tf.addfile(ti)

            for src, dest, mode in FILES:
                raw = src.read_bytes()
                md5 = hashlib.md5(raw).hexdigest()
                rel = dest.lstrip("/")
                md5_lines.append(f"{md5}  {rel}")

                ti = tarfile.TarInfo(name=f"./{rel}")
                ti.size = len(raw)
                ti.mode = mode & 0o777
                ti.uid = 0
                ti.gid = 0
                ti.uname = "root"
                ti.gname = "root"
                ti.mtime = now
                tf.addfile(ti, io.BytesIO(raw))

        # control.tar.gz
        control_text = (
            f"Package: {PKG_NAME}\n"
            f"Version: {VERSION}-{RELEASE}\n"
            f"Section: web\n"
            f"Priority: optional\n"
            f"Architecture: amd64\n"
            f"Installed-Size: {installed_kb}\n"
            f"Maintainer: {MAINTAINER}\n"
            f"Depends: libc6, libgtk-3-0, libwebkit2gtk-4.1-0, "
            f"libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libcairo2, libglib2.0-0\n"
            f"Recommends: desktop-file-utils, hicolor-icon-theme\n"
            f"Homepage: {URL}\n"
            f"Description: {SUMMARY}\n"
            f" {DESCRIPTION}\n"
        )
        control_tar = tmp_dir / "control.tar.gz"
        with tarfile.open(control_tar, mode="w:gz", format=tarfile.GNU_FORMAT) as tf:
            for name, content, mode in [
                ("control", control_text.encode("utf-8"), 0o644),
                ("md5sums", ("\n".join(md5_lines) + "\n").encode("utf-8"), 0o644),
                ("postinst", POST_SCRIPT.encode("utf-8"), 0o755),
                ("postrm", POST_SCRIPT.encode("utf-8"), 0o755),
            ]:
                ti = tarfile.TarInfo(name=f"./{name}")
                ti.size = len(content)
                ti.mode = mode
                ti.uid = 0
                ti.gid = 0
                ti.uname = "root"
                ti.gname = "root"
                ti.mtime = now
                tf.addfile(ti, io.BytesIO(content))

        if out_path.exists():
            out_path.unlink()

        subprocess.run(
            ["ar", "rcD", str(out_path), str(deb_bin), str(control_tar), str(data_tar)],
            check=True,
        )

    return out_path


# ---------------------------------------------------------------------------
# RPM v4 writer (lead + signature header + main header + gzip newc cpio)
# ---------------------------------------------------------------------------

RPM_TYPE_INT16 = 3
RPM_TYPE_INT32 = 4
RPM_TYPE_INT64 = 5
RPM_TYPE_STRING = 6
RPM_TYPE_BIN = 7
RPM_TYPE_STRING_ARRAY = 8
RPM_TYPE_I18NSTRING = 9

# Signature tags
RPMSIGTAG_SIZE = 1000
RPMSIGTAG_MD5 = 1004
RPMSIGTAG_PAYLOADSIZE = 1007
RPMSIGTAG_SHA1 = 269
RPMSIGTAG_SHA256 = 273

# Main header tags
RPMTAG_HEADERI18NTABLE = 100
RPMTAG_NAME = 1000
RPMTAG_VERSION = 1001
RPMTAG_RELEASE = 1002
RPMTAG_SUMMARY = 1004
RPMTAG_DESCRIPTION = 1005
RPMTAG_BUILDTIME = 1006
RPMTAG_SIZE = 1009
RPMTAG_DISTRIBUTION = 1010
RPMTAG_VENDOR = 1011
RPMTAG_LICENSE = 1014
RPMTAG_PACKAGER = 1015
RPMTAG_GROUP = 1016
RPMTAG_URL = 1020
RPMTAG_OS = 1021
RPMTAG_ARCH = 1022
RPMTAG_PREIN = 1023
RPMTAG_POSTIN = 1024
RPMTAG_POSTUN = 1026
RPMTAG_FILESIZES = 1028
RPMTAG_FILEMODES = 1030
RPMTAG_FILERDEVS = 1033
RPMTAG_FILEMTIMES = 1034
RPMTAG_FILEDIGESTS = 1035
RPMTAG_FILELINKTOS = 1036
RPMTAG_FILEFLAGS = 1037
RPMTAG_FILEUSERNAME = 1039
RPMTAG_FILEGROUPNAME = 1040
RPMTAG_SOURCERPM = 1044
RPMTAG_PROVIDENAME = 1047
RPMTAG_REQUIREFLAGS = 1048
RPMTAG_REQUIRENAME = 1049
RPMTAG_REQUIREVERSION = 1050
RPMTAG_RPMVERSION = 1064
RPMTAG_POSTINPROG = 1085
RPMTAG_POSTUNPROG = 1086
RPMTAG_PROVIDEFLAGS = 1112
RPMTAG_PROVIDEVERSION = 1113
RPMTAG_DIRINDEXES = 1116
RPMTAG_BASENAMES = 1117
RPMTAG_DIRNAMES = 1118
RPMTAG_PAYLOADFORMAT = 1124
RPMTAG_PAYLOADCOMPRESSOR = 1125
RPMTAG_PAYLOADFLAGS = 1126
RPMTAG_PLATFORM = 1132
RPMTAG_FILECOLORS = 1140
RPMTAG_FILECLASS = 1141
RPMTAG_CLASSDICT = 1142
RPMTAG_FILEDEPENDSX = 1143
RPMTAG_FILEDEPENDSN = 1144
RPMTAG_DEPENDSDICT = 1145
RPMTAG_FILEDEVICES = 1095
RPMTAG_FILEINODES = 1096
RPMTAG_FILELANGS = 1097
RPMTAG_FILEDIGESTALGO = 5011
RPMTAG_PAYLOADDIGEST = 5092
RPMTAG_PAYLOADDIGESTALGO = 5093
RPMTAG_PAYLOADDIGESTALT = 5097

RPMSENSE_EQUAL = 0x08
RPMSENSE_RPMLIB = 0x1000000


def _align(buf: bytearray, alignment: int) -> None:
    rem = len(buf) % alignment
    if rem:
        buf.extend(b"\x00" * (alignment - rem))


def _encode_header(entries: list[tuple[int, int, object]], region_tag: int) -> bytes:
    """Encode an RPM header block with an immutable region tag."""
    sorted_entries = sorted(entries, key=lambda e: e[0])
    store = bytearray()
    index = bytearray()

    for tag, typ, val in sorted_entries:
        if typ == RPM_TYPE_INT16:
            _align(store, 2)
            offset = len(store)
            items = val if isinstance(val, list) else [val]
            for v in items:
                store.extend(struct.pack(">H", int(v)))
            count = len(items)
        elif typ == RPM_TYPE_INT32:
            _align(store, 4)
            offset = len(store)
            items = val if isinstance(val, list) else [val]
            for v in items:
                store.extend(struct.pack(">I", int(v)))
            count = len(items)
        elif typ == RPM_TYPE_INT64:
            _align(store, 8)
            offset = len(store)
            items = val if isinstance(val, list) else [val]
            for v in items:
                store.extend(struct.pack(">Q", int(v)))
            count = len(items)
        elif typ in (RPM_TYPE_STRING, RPM_TYPE_I18NSTRING):
            offset = len(store)
            items = val if isinstance(val, list) else [val]
            for s in items:
                store.extend(str(s).encode("utf-8") + b"\x00")
            count = len(items) if typ == RPM_TYPE_I18NSTRING else 1
        elif typ == RPM_TYPE_STRING_ARRAY:
            offset = len(store)
            items = list(val)
            for s in items:
                store.extend(str(s).encode("utf-8") + b"\x00")
            count = len(items)
        elif typ == RPM_TYPE_BIN:
            offset = len(store)
            data = bytes(val)
            store.extend(data)
            count = len(data)
        else:
            raise ValueError(f"Unsupported RPM type: {typ}")

        index.extend(struct.pack(">IIII", tag, typ, offset, count))

    # Append immutable region trailer (region entry sits at index slot 0).
    nindex = len(sorted_entries) + 1
    trailer_offset = len(store)
    region_trailer = struct.pack(">IIiI", region_tag, RPM_TYPE_BIN, -(nindex * 16), 16)
    store.extend(region_trailer)
    region_entry = struct.pack(">IIII", region_tag, RPM_TYPE_BIN, trailer_offset, 16)

    header_magic = b"\x8e\xad\xe8\x01\x00\x00\x00\x00"
    return header_magic + struct.pack(">II", nindex, len(store)) + region_entry + index + store


def _cpio_newc(entries: list[tuple[str, bytes, int, int, int]]) -> bytes:
    """Create a SVR4 portable CPIO archive with CRC=0 (newc)."""
    out = bytearray()
    for ino, (path, data, mode, mtime, nlink) in enumerate(entries, start=1):
        name_bytes = path.encode("utf-8") + b"\x00"
        hdr = (
            f"070701"
            f"{ino:08x}"
            f"{mode:08x}"
            f"{0:08x}"       # uid
            f"{0:08x}"       # gid
            f"{nlink:08x}"
            f"{mtime:08x}"
            f"{len(data):08x}"
            f"{0:08x}"       # devmajor
            f"{0:08x}"       # devminor
            f"{0:08x}"       # rdevmajor
            f"{0:08x}"       # rdevminor
            f"{len(name_bytes):08x}"
            f"{0:08x}"       # check
        ).encode("ascii")
        out.extend(hdr)
        out.extend(name_bytes)
        _align(out, 4)
        out.extend(data)
        _align(out, 4)

    # Trailer
    trailer_name = b"TRAILER!!!\x00"
    trailer_hdr = (
        f"070701"
        f"{0:08x}{0:08x}{0:08x}{0:08x}{1:08x}{0:08x}{0:08x}"
        f"{0:08x}{0:08x}{0:08x}{0:08x}{len(trailer_name):08x}{0:08x}"
    ).encode("ascii")
    out.extend(trailer_hdr)
    out.extend(trailer_name)
    _align(out, 4)
    return bytes(out)


def build_rpm() -> Path:
    out_path = DIST / f"{PKG_NAME}-{VERSION}-{RELEASE}.x86_64.rpm"
    now = int(time.time())

    # Prepare file lists
    dirnames: list[str] = []
    dir_index_map: dict[str, int] = {}
    dirindexes: list[int] = []
    basenames: list[str] = []
    filesizes: list[int] = []
    filemodes: list[int] = []
    filemtimes: list[int] = []
    filedigests: list[str] = []
    filelinktos: list[str] = []
    fileflags: list[int] = []
    fileusers: list[str] = []
    filegroups: list[str] = []
    filecolors: list[int] = []
    filerdevs: list[int] = []
    filedevices: list[int] = []
    fileinodes: list[int] = []
    filelangs: list[str] = []

    cpio_entries: list[tuple[str, bytes, int, int, int]] = []
    total_size = 0

    for idx, (src, dest, mode) in enumerate(FILES, start=1):
        raw = src.read_bytes()
        total_size += len(raw)
        dname = os.path.dirname(dest) + "/"
        bname = os.path.basename(dest)
        if dname not in dir_index_map:
            dir_index_map[dname] = len(dirnames)
            dirnames.append(dname)

        dirindexes.append(dir_index_map[dname])
        basenames.append(bname)
        filesizes.append(len(raw))
        filemodes.append(mode)
        filemtimes.append(now)
        filedigests.append(hashlib.sha256(raw).hexdigest())
        filelinktos.append("")
        fileflags.append(0)
        fileusers.append("root")
        filegroups.append("root")
        filecolors.append(2 if dest.endswith("/icharust") else 0)
        filerdevs.append(0)
        filedevices.append(1)
        fileinodes.append(idx)
        filelangs.append("")

        cpio_entries.append((f".{dest}", raw, mode, now, 1))

    cpio_raw = _cpio_newc(cpio_entries)
    payload_gz = gzip.compress(cpio_raw, compresslevel=9, mtime=0)

    requires = [
        ("gtk3", "", 0),
        ("webkit2gtk4.1", "", 0),
        ("javascriptcoregtk4.1", "", 0),
        ("libsoup3", "", 0),
        ("cairo", "", 0),
        ("glib2", "", 0),
        ("glibc", "", 0),
        ("rpmlib(CompressedFileNames)", "3.0.4-1", RPMSENSE_RPMLIB | RPMSENSE_EQUAL),
        ("rpmlib(FileDigests)", "4.6.0-1", RPMSENSE_RPMLIB | RPMSENSE_EQUAL),
        ("rpmlib(PayloadFilesHavePrefix)", "4.0-1", RPMSENSE_RPMLIB | RPMSENSE_EQUAL),
    ]
    provides = [
        (PKG_NAME, f"{VERSION}-{RELEASE}", RPMSENSE_EQUAL),
        (f"{PKG_NAME}(x86-64)", f"{VERSION}-{RELEASE}", RPMSENSE_EQUAL),
    ]

    main_entries: list[tuple[int, int, object]] = [
        (RPMTAG_HEADERI18NTABLE, RPM_TYPE_STRING_ARRAY, ["C"]),
        (RPMTAG_NAME, RPM_TYPE_STRING, PKG_NAME),
        (RPMTAG_VERSION, RPM_TYPE_STRING, VERSION),
        (RPMTAG_RELEASE, RPM_TYPE_STRING, RELEASE),
        (RPMTAG_SUMMARY, RPM_TYPE_I18NSTRING, [SUMMARY]),
        (RPMTAG_DESCRIPTION, RPM_TYPE_I18NSTRING, [DESCRIPTION]),
        (RPMTAG_BUILDTIME, RPM_TYPE_INT32, now),
        (RPMTAG_SIZE, RPM_TYPE_INT32, total_size),
        (RPMTAG_DISTRIBUTION, RPM_TYPE_STRING, "Linux"),
        (RPMTAG_VENDOR, RPM_TYPE_STRING, "ICharust"),
        (RPMTAG_LICENSE, RPM_TYPE_STRING, LICENSE),
        (RPMTAG_PACKAGER, RPM_TYPE_STRING, MAINTAINER),
        (RPMTAG_GROUP, RPM_TYPE_I18NSTRING, ["Applications/Internet"]),
        (RPMTAG_URL, RPM_TYPE_STRING, URL),
        (RPMTAG_OS, RPM_TYPE_STRING, "linux"),
        (RPMTAG_ARCH, RPM_TYPE_STRING, "x86_64"),
        (RPMTAG_PLATFORM, RPM_TYPE_STRING, "x86_64-linux"),
        (RPMTAG_SOURCERPM, RPM_TYPE_STRING, f"{PKG_NAME}-{VERSION}-{RELEASE}.src.rpm"),
        (RPMTAG_RPMVERSION, RPM_TYPE_STRING, "4.18.0"),
        (RPMTAG_POSTIN, RPM_TYPE_STRING, POST_SCRIPT),
        (RPMTAG_POSTINPROG, RPM_TYPE_STRING, "/bin/sh"),
        (RPMTAG_POSTUN, RPM_TYPE_STRING, POST_SCRIPT),
        (RPMTAG_POSTUNPROG, RPM_TYPE_STRING, "/bin/sh"),
        (RPMTAG_FILESIZES, RPM_TYPE_INT32, filesizes),
        (RPMTAG_FILEMODES, RPM_TYPE_INT16, filemodes),
        (RPMTAG_FILERDEVS, RPM_TYPE_INT16, filerdevs),
        (RPMTAG_FILEMTIMES, RPM_TYPE_INT32, filemtimes),
        (RPMTAG_FILEDIGESTS, RPM_TYPE_STRING_ARRAY, filedigests),
        (RPMTAG_FILEDIGESTALGO, RPM_TYPE_INT32, 8),  # SHA256
        (RPMTAG_FILELINKTOS, RPM_TYPE_STRING_ARRAY, filelinktos),
        (RPMTAG_FILEFLAGS, RPM_TYPE_INT32, fileflags),
        (RPMTAG_FILEUSERNAME, RPM_TYPE_STRING_ARRAY, fileusers),
        (RPMTAG_FILEGROUPNAME, RPM_TYPE_STRING_ARRAY, filegroups),
        (RPMTAG_FILEDEVICES, RPM_TYPE_INT32, filedevices),
        (RPMTAG_FILEINODES, RPM_TYPE_INT32, fileinodes),
        (RPMTAG_FILELANGS, RPM_TYPE_STRING_ARRAY, filelangs),
        (RPMTAG_FILECOLORS, RPM_TYPE_INT32, filecolors),
        (RPMTAG_DIRINDEXES, RPM_TYPE_INT32, dirindexes),
        (RPMTAG_BASENAMES, RPM_TYPE_STRING_ARRAY, basenames),
        (RPMTAG_DIRNAMES, RPM_TYPE_STRING_ARRAY, dirnames),
        (RPMTAG_PROVIDENAME, RPM_TYPE_STRING_ARRAY, [p[0] for p in provides]),
        (RPMTAG_PROVIDEVERSION, RPM_TYPE_STRING_ARRAY, [p[1] for p in provides]),
        (RPMTAG_PROVIDEFLAGS, RPM_TYPE_INT32, [p[2] for p in provides]),
        (RPMTAG_REQUIRENAME, RPM_TYPE_STRING_ARRAY, [r[0] for r in requires]),
        (RPMTAG_REQUIREVERSION, RPM_TYPE_STRING_ARRAY, [r[1] for r in requires]),
        (RPMTAG_REQUIREFLAGS, RPM_TYPE_INT32, [r[2] for r in requires]),
        (RPMTAG_PAYLOADFORMAT, RPM_TYPE_STRING, "cpio"),
        (RPMTAG_PAYLOADCOMPRESSOR, RPM_TYPE_STRING, "gzip"),
        (RPMTAG_PAYLOADFLAGS, RPM_TYPE_STRING, "9"),
        (RPMTAG_PAYLOADDIGEST, RPM_TYPE_STRING_ARRAY, [hashlib.sha256(payload_gz).hexdigest()]),
        (RPMTAG_PAYLOADDIGESTALGO, RPM_TYPE_INT32, 8),
        (RPMTAG_PAYLOADDIGESTALT, RPM_TYPE_STRING_ARRAY, [hashlib.sha256(cpio_raw).hexdigest()]),
    ]
    main_header = _encode_header(main_entries, region_tag=63)

    sig_entries: list[tuple[int, int, object]] = [
        (RPMSIGTAG_SHA1, RPM_TYPE_STRING, hashlib.sha1(main_header).hexdigest()),
        (RPMSIGTAG_SHA256, RPM_TYPE_STRING, hashlib.sha256(main_header).hexdigest()),
        (RPMSIGTAG_SIZE, RPM_TYPE_INT32, len(main_header) + len(payload_gz)),
        (RPMSIGTAG_PAYLOADSIZE, RPM_TYPE_INT32, len(cpio_raw)),
        (RPMSIGTAG_MD5, RPM_TYPE_BIN, hashlib.md5(main_header + payload_gz).digest()),
    ]
    sig_header = bytearray(_encode_header(sig_entries, region_tag=62))
    _align(sig_header, 8)

    # 96-byte RPM lead
    lead_name = f"{PKG_NAME}-{VERSION}-{RELEASE}.x86_64".encode("ascii")[:65]
    lead = struct.pack(
        ">4sBBHH66sHH16s",
        b"\xed\xab\xee\xdb",
        3,  # major
        0,  # minor
        0,  # type (binary)
        1,  # archnum (x86 / x86_64)
        lead_name,
        1,  # osnum (Linux)
        5,  # signature_type (RPMHEADER)
        b"\x00" * 16,
    )
    assert len(lead) == 96

    if out_path.exists():
        out_path.unlink()
    out_path.write_bytes(lead + bytes(sig_header) + main_header + payload_gz)
    return out_path


def main() -> None:
    check_inputs()
    DIST.mkdir(parents=True, exist_ok=True)
    deb = build_deb()
    rpm = build_rpm()
    print(f"Built DEB: {deb} ({deb.stat().st_size:,} bytes)")
    print(f"Built RPM: {rpm} ({rpm.stat().st_size:,} bytes)")


if __name__ == "__main__":
    main()
