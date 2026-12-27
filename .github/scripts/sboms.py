#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: sboms.py <folder of the archives and of the universal APK> <output archive>

Writes a CycloneDX document for each build of .github/targets.json and for the Android application, and puts them in one
archive. The crates come from cargo-cyclonedx; those of the Rust standard library, from the lock file of the rust-src
component, since its notices list versions that it does not ship; the fonts, runtimes and Maven components, from the names
that the THIRD-PARTY-NOTICES.txt of the same build gives. Fails when an archive is missing, when something that a build
ships is absent from its document or from its notices, or when its notices name something that it does not ship.
"""
import argparse
import json
import re
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

import notices

DOCUMENT = "THIRD-PARTY-NOTICES.txt"
FORMAT = ("--format", "json", "--spec-version", "1.6", "--no-build-deps", "--override-filename", "sbom")
MAVEN = re.compile(r"([\w.-]+):([\w.-]+):(\S+)")
RUNTIMES = {"Android NDK", "FreeBSD startup files", "Zig runtime", "musl"}
Library = dict[str, dict | None]


def notices_of(archive: Path) -> str:
    if archive.name.endswith(".tar.gz"):
        with tarfile.open(archive) as content:
            name = next(name for name in content.getnames() if name.endswith(f"/{DOCUMENT}"))
            return content.extractfile(name).read().decode()
    with zipfile.ZipFile(archive) as content:
        name = next(name for name in content.namelist() if name.endswith(f"/{DOCUMENT}"))
        return content.read(name).decode()


def owners(document: str) -> set[str]:
    return set(document.split("\n\n")[1].splitlines())


def library_of(lock: dict, rust: str) -> Library:
    """The components of the Rust standard library: itself, and its crates by name, None for those kept in its own tree."""
    parts: Library = {notices.LIBRARY: component(notices.LIBRARY, version=rust)}
    for crate in lock["package"]:
        name, version = crate["name"], crate["version"]
        if "source" not in crate:
            parts[name] = None
            continue
        if parts.get(name):
            raise ValueError(f"{name}: several versions in the {notices.LIBRARY}")
        purl = f"pkg:cargo/{name}@{version}"
        parts[name] = component(name, purl, version=version, purl=purl, hashes=[{"alg": "SHA-256", "content": crate["checksum"]}])
    return parts


def component(name: str, reference: str = "", **fields: object) -> dict:
    licenses = [{"license": {"name": f"text in {DOCUMENT}"}}]
    return {"type": "library", "bom-ref": f"{notices.LIBRARY}#{reference}" if reference else name, "name": name, "licenses": licenses, **fields}


def other_component(owner: str, files: set[str], library: Library) -> dict | None:
    if owner in files | RUNTIMES:
        return component(owner)
    maven = MAVEN.fullmatch(owner)
    if maven:
        group, name, version = maven.groups()
        purl = f"pkg:maven/{group}/{name}@{version}"
        return component(name, version=version, group=group, purl=purl) | {"bom-ref": purl, "licenses": [{"license": {"id": "Apache-2.0"}}]}
    name = owner if owner == notices.LIBRARY else owner.partition(" ")[0]
    if name not in library:
        raise ValueError(f"in the notices, but not in the build: {owner}")
    return library[name]


def completed(bom: dict, shipped: set[str], files: set[str], named: set[str], library: Library) -> dict:
    """The document of a build, with what is not a crate, and the crates that only serve the compiler marked as excluded."""
    listed = {f"{part['name']} {part['version']}": part for part in bom["components"] if part.get("purl", "").startswith("pkg:cargo/")}
    absent = sorted(shipped - set(listed)) + sorted((shipped | files | {notices.LIBRARY}) - named)
    if absent:
        raise ValueError(f"in the build, but not in its document or its notices: {', '.join(absent)}")
    for name, part in listed.items():
        if name not in shipped and "registry" not in part.get("bom-ref", ""):
            continue
        part["scope"] = "required" if name in shipped else "excluded"
    others = [other_component(owner, files, library) for owner in sorted(named - shipped)]
    bom["components"] += {part["bom-ref"]: part for part in others if part}.values()
    return bom


def cyclonedx(package: str, target: str, features: list[str]) -> list[str]:
    manifest = notices.ROOT / f"crates/{package}/Cargo.toml"
    return ["cargo", "cyclonedx", "--quiet", "--manifest-path", str(manifest), "--target", target, *FORMAT, *features]


def crates(package: str, target: str, features: list[str]) -> tuple[dict, set[str], set[str]]:
    """The document of cargo-cyclonedx, then the crates and the files of others that the build ships."""
    subprocess.run(cyclonedx(package, target, features), cwd=notices.ROOT, check=True)
    bom = json.loads((notices.ROOT / f"crates/{package}/sbom.json").read_text(encoding="utf-8"))
    for written in (notices.ROOT / "crates").glob("*/sbom.json"):
        written.unlink()
    others, own = notices.shipped(notices.metadata_of(package, target, features), package)
    names = {f"{crate['name']} {crate['version']}": Path(crate["manifest_path"]).parent for crate in others}
    fonts = {font for name, folder in names.items() for font, _ in notices.font_notices(name, folder)}
    return bom, set(names), fonts | {name for name, _ in notices.kept_notices(own)}


def standard_library() -> Library:
    sysroot = Path(notices.output_of("rustc", "--print", "sysroot").strip())
    lock = tomllib.loads((sysroot / "lib/rustlib/src/rust/library/Cargo.lock").read_text(encoding="utf-8"))
    return library_of(lock, notices.output_of("rustc", "--version").split()[1])


def builds(targets: list[dict]) -> list[tuple[str, str, str, list[str]]]:
    """Product, name of the system, target and features of each archive."""
    found = []
    for entry in targets:
        features = entry.get("options", "").split()
        found.append(("bonk-cli" if features else "bonk", entry["name"].removesuffix("-musl"), entry["target"], features))
        if entry.get("cli"):
            found.append(("bonk-cli", entry["name"], entry["target"], ["--no-default-features"]))
    return found


def only(folder: Path, pattern: str) -> Path:
    found = [path for path in folder.glob(pattern) if path.name.endswith((".tar.gz", ".zip", ".apk"))]
    if len(found) != 1:
        raise ValueError(f"{pattern}: {len(found)} files, one expected")
    return found[0]


def documents(folder: Path) -> dict[str, dict]:
    written = {}
    library = standard_library()
    targets = json.loads((notices.ROOT / ".github/targets.json").read_text(encoding="utf-8"))
    for product, system, target, features in builds(targets):
        archive = only(folder, f"{product}-[0-9]*-{system}.*")
        written[f"{product}-{system}"] = completed(*crates("bonk", target, features), owners(notices_of(archive)), library)
    named = owners(notices_of(only(folder, "bonk-[0-9]*-android-universal.apk")))
    written["bonk-android"] = completed(*crates("bonk-android", "aarch64-linux-android", []), named, library)
    return written


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    parser.add_argument("output", type=Path)
    options = parser.parse_args(arguments)
    try:
        written = documents(options.folder)
    except (ValueError, OSError, StopIteration, subprocess.CalledProcessError) as error:
        print(f"ERROR {error!r}", file=sys.stderr)
        return 1
    options.output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(options.output, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, bom in sorted(written.items()):
            archive.writestr(zipfile.ZipInfo(f"{name}.cdx.json"), json.dumps(bom, indent=2, sort_keys=True), zipfile.ZIP_DEFLATED)
            print(f"OK {name}: {len(bom['components'])} components")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
