#!/usr/bin/env python3
"""Usage: sboms.py <folder of the archives and of the universal APK> <output archive>

Writes a CycloneDX document for each build of .github/targets.json and for the Android application, and puts them in one
archive. The crates come from cargo-cyclonedx; the rest, fonts, runtimes and Maven components, from the names that the
THIRD-PARTY-NOTICES.txt of the same build gives. Fails when an archive is missing, or when a crate that a build ships is
absent from its document or from its notices.
"""
import argparse
import json
import re
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

import notices

DOCUMENT = "THIRD-PARTY-NOTICES.txt"
FORMAT = ("--format", "json", "--spec-version", "1.6", "--no-build-deps", "--override-filename", "sbom")
MAVEN = re.compile(r"([\w.-]+):([\w.-]+):(\S+)")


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


def other_component(owner: str) -> dict:
    maven = MAVEN.fullmatch(owner)
    if maven:
        group, name, version = maven.groups()
        purl = f"pkg:maven/{group}/{name}@{version}"
        return {"type": "library", "bom-ref": purl, "group": group, "name": name, "version": version, "purl": purl,
                "licenses": [{"license": {"id": "Apache-2.0"}}]}
    return {"type": "library", "bom-ref": owner, "name": owner, "licenses": [{"license": {"name": f"text in {DOCUMENT}"}}]}


def completed(bom: dict, shipped: set[str], named: set[str]) -> dict:
    """The document of a build, with what is not a crate, and the crates that only serve the compiler marked as excluded."""
    listed = {f"{part['name']} {part['version']}": part for part in bom["components"] if part.get("purl", "").startswith("pkg:cargo/")}
    absent = sorted(shipped - set(listed)) + sorted(shipped - named)
    if absent:
        raise ValueError(f"in the build, but not in its document or its notices: {', '.join(absent)}")
    for name, part in listed.items():
        if name not in shipped and "registry" not in part.get("bom-ref", ""):
            continue
        part["scope"] = "required" if name in shipped else "excluded"
    bom["components"] += [other_component(owner) for owner in sorted(named - shipped)]
    return bom


def crates(package: str, target: str, features: list[str]) -> tuple[dict, set[str]]:
    manifest = notices.ROOT / f"crates/{package}/Cargo.toml"
    command = ["cargo", "cyclonedx", "--quiet", "--manifest-path", str(manifest), "--target", target, *FORMAT, *features]
    subprocess.run(command, cwd=notices.ROOT, check=True)
    bom = json.loads((manifest.parent / "sbom.json").read_text(encoding="utf-8"))
    for written in (notices.ROOT / "crates").glob("*/sbom.json"):
        written.unlink()
    others, _ = notices.shipped(notices.metadata_of(package, target, features), package)
    return bom, {f"{crate['name']} {crate['version']}" for crate in others}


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
    targets = json.loads((notices.ROOT / ".github/targets.json").read_text(encoding="utf-8"))
    for product, system, target, features in builds(targets):
        archive = only(folder, f"{product}-[0-9]*-{system}.*")
        written[f"{product}-{system}"] = completed(*crates("bonk", target, features), owners(notices_of(archive)))
    named = owners(notices_of(only(folder, "bonk-[0-9]*-android-universal.apk")))
    written["bonk-android"] = completed(*crates("bonk-android", "aarch64-linux-android", []), named)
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
