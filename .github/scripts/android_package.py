#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: android_package.py <file.apk|file.aab> <abi>... [--certificate <SHA-256>]

Fails unless the package holds these ABIs and no other, with the library of Bonk in each, every native library is
built for its ABI and for 16 KiB memory pages, the notices of the third-party code are there, and an APK declares the
identity, the version and the permissions of Bonk.
"""
import argparse
import os
import re
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PAGE = 16384
LIBRARY = "libbonk_android.so"
PACKAGE = "app.bonkos.bonk"
PERMISSIONS = {
    "android.permission.INTERNET",
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_CONNECTED_DEVICE",
    "android.permission.FOREGROUND_SERVICE_DATA_SYNC",
    "android.permission.POST_NOTIFICATIONS",
    "android.permission.WAKE_LOCK",
    f"{PACKAGE}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
}
PT_LOAD = 1
PT_GNU_RELRO = 0x6474E552
MACHINES = {"arm64-v8a": 183, "x86_64": 62}
FOLDERS = {".apk": "lib/", ".aab": "base/lib/"}
NOTICES = {".apk": "assets/THIRD-PARTY-NOTICES.txt", ".aab": "base/assets/THIRD-PARTY-NOTICES.txt"}


def segments(elf: bytes) -> list[tuple[int, int, int, int]]:
    """Type, address, size in memory and alignment of each program header of a 64-bit little-endian ELF file."""
    if elf[:6] != b"\x7fELF\x02\x01":
        raise ValueError("not a 64-bit little-endian ELF file")
    offset = struct.unpack_from("<Q", elf, 32)[0]
    size, count = struct.unpack_from("<HH", elf, 54)
    found = []
    for index in range(count):
        kind, _, _, address, _, _, memory, alignment = struct.unpack_from("<IIQQQQQQ", elf, offset + index * size)
        found.append((kind, address, memory, alignment))
    return found


def elf_problems(elf: bytes, abi: str) -> list[str]:
    try:
        headers = segments(elf)
    except (ValueError, struct.error) as error:
        return [str(error)]
    machine = struct.unpack_from("<H", elf, 18)[0]
    loads = [(address, address + memory, alignment) for kind, address, memory, alignment in headers if kind == PT_LOAD]
    problems = [f"segment at {start:#x} aligned on {alignment} bytes" for start, _, alignment in loads if not alignment or alignment % PAGE]
    if machine != MACHINES.get(abi):
        problems.append(f"built for machine {machine}, not for {abi}")
    if not loads:
        problems.append("no loadable segment")
    for kind, address, memory, _ in headers:
        end = address + memory
        page_end = -(-end // PAGE) * PAGE
        shared = any(max(start, end) < min(stop, page_end) for start, stop, _ in loads)
        if kind == PT_GNU_RELRO and shared:
            problems.append(f"read-only relocations end at {end:#x}, inside a page that stays writable")
    return problems


def data_offset(package: Path, entry: zipfile.ZipInfo) -> int:
    with package.open("rb") as file:
        file.seek(entry.header_offset + 26)
        name, extra = struct.unpack("<HH", file.read(4))
    return entry.header_offset + 30 + name + extra


def native_problems(package: Path, abis: set[str]) -> list[str]:
    problems = []
    folder = FOLDERS[package.suffix]
    libraries: dict[str, set[str]] = {}
    with zipfile.ZipFile(package) as archive:
        for entry in archive.infolist():
            if not entry.filename.endswith(".so"):
                continue
            abi, _, name = entry.filename.removeprefix(folder).partition("/")
            if not entry.filename.startswith(folder) or not name or "/" in name:
                problems.append(f"{entry.filename}: a library outside {folder}<abi>/")
                continue
            libraries.setdefault(abi, set()).add(name)
            problems += [f"{entry.filename}: {problem}" for problem in elf_problems(archive.read(entry), abi)]
            stored = package.suffix == ".apk" and entry.compress_type == zipfile.ZIP_STORED
            if stored and data_offset(package, entry) % PAGE:
                problems.append(f"{entry.filename}: not on a 16 KiB boundary of the package")
    if set(libraries) != abis:
        problems.append(f"ABIs {sorted(libraries)} instead of {sorted(abis)}")
    problems += [f"{abi}: {LIBRARY} missing" for abi, names in sorted(libraries.items()) if LIBRARY not in names]
    return problems


def notices_problems(package: Path) -> list[str]:
    name = NOTICES[package.suffix]
    with zipfile.ZipFile(package) as archive:
        filled = any(entry.filename == name and entry.file_size for entry in archive.infolist())
    return [] if filled else [f"{name} missing or empty"]


def workspace_version(manifest: str) -> tuple[str, int]:
    match = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"', manifest, re.M)
    if match is None:
        raise ValueError("no version in Cargo.toml")
    major, minor, patch = map(int, match.groups())
    if minor > 99 or patch > 99:
        raise ValueError("a minor or patch number above 99 breaks the order of the version codes")
    return ".".join(match.groups()), major * 10000 + minor * 100 + patch


def identity_problems(badging: str, manifest: str) -> list[str]:
    name, code = workspace_version(manifest)
    problems = []
    for key, expected in (("name", PACKAGE), ("versionCode", str(code)), ("versionName", name)):
        match = re.search(rf"^package:.*? {key}='([^']*)'", badging, re.M)
        found = match[1] if match else "nothing"
        if found != expected:
            problems.append(f"{key} is {found} instead of {expected}")
    permissions = set(re.findall(r"^uses-permission[^:]*: name='([^']*)'", badging, re.M))
    problems += [f"unexpected permission {permission}" for permission in sorted(permissions - PERMISSIONS)]
    problems += [f"missing permission {permission}" for permission in sorted(PERMISSIONS - permissions)]
    problems += re.findall(r"^(application-debuggable|testOnly='-1')", badging, re.M)
    return problems


def certificate_problems(report: str, expected: str) -> list[str]:
    found = set(re.findall(r"certificate SHA-256 digest: ([0-9a-f]{64})", report))
    return [] if found == {expected} else [f"signed by {sorted(found)} instead of {expected}"]


def tool(name: str, *arguments: str) -> str:
    folders = Path(os.environ["ANDROID_HOME"], "build-tools").iterdir()
    released = [folder for folder in folders if re.fullmatch(r"\d+(\.\d+)+", folder.name)]
    latest = max(released, key=lambda folder: [int(number) for number in folder.name.split(".")])
    return subprocess.run([latest / name, *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("abis", nargs="+")
    parser.add_argument("--certificate")
    options = parser.parse_args(arguments)
    if options.package.suffix not in FOLDERS:
        parser.error("neither an .apk nor an .aab file")
    problems = native_problems(options.package, set(options.abis)) + notices_problems(options.package)
    if options.package.suffix == ".apk":
        badging = tool("aapt2", "dump", "badging", str(options.package))
        problems += identity_problems(badging, (ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    if options.certificate:
        report = tool("apksigner", "verify", "--print-certs", str(options.package))
        problems += certificate_problems(report, options.certificate)
    for problem in problems:
        print(f"ERROR {options.package.name}: {problem}", file=sys.stderr)
    if not problems:
        print(f"OK {options.package.name}: {' '.join(sorted(options.abis))}, 16 KiB pages")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
