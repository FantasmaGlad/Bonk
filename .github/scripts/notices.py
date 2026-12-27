#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: notices.py <package> <output> --target <triple>... [--no-default-features] [--library <triple>]
                  [--also <name> <license file>]... [--maven <list>]
       notices.py --check

Writes the licenses of the third-party code that a package of the workspace ships: its crates, the files of others kept
in the workspace, the Rust standard library, the runtimes named by --also, and the Maven components of a list, one
"<component> <license file>" per line. --library reads the standard library of another target, for a target whose own is
built from source. Fails when a component comes without its text. --check looks for the texts of the crates of every
target of .github/targets.json, and writes nothing.

.github/notices holds the texts that packages lack: a folder for a project, whose file "crates" lists the versions that
it covers, and rust-standard-library/<name>/ for a crate that the standard library links without naming it in its notices, and
fonts/<file>/ for a font that a crate puts in the executable, with the hash of the font that was read.
"""
import argparse
import hashlib
import html
import json
import re
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SUPPLIED = ROOT / ".github/notices"
LICENSE_FILE = re.compile(r"(?!.*\.rs$)(licen[sc]e|copying|copyright|notice|unlicense|ofl)([-_.].*)?", re.IGNORECASE)
PREFIXED_LICENSE = re.compile(r".+[-_.](licen[sc]e|copying|notice)(\.(txt|md))?", re.IGNORECASE)
EMBEDDED_FONT = re.compile(r'include_bytes!\(\s*"([^"]+\.(?:ttf|otf|ttc|woff2?))"', re.IGNORECASE)
OUT_OF_TREE = '<h2 id="out-of-tree-dependencies">'
FIELDS = re.compile(r"<b>(File/Directory|License|Copyright):</b>\s*(.*?)\s*</p>", re.DOTALL)
IN_TREE = re.compile(
    "alloc|core|std|std_detect|proc_macro|test|sysroot|unwind|panic_(abort|unwind)|compiler_builtins|profiler_builtins"
    "|rustc_std_workspace_(alloc|core|std)"
)
LIBRARY = "Rust standard library"
Notice = tuple[str, str]


def license_texts(folder: Path) -> list[str]:
    files = sorted(path for path in folder.rglob("*") if path.is_file() and LICENSE_FILE.fullmatch(path.name))
    return [path.read_text(encoding="utf-8") for path in files]


def shipped(metadata: dict, package: str) -> tuple[list[dict], list[dict]]:
    packages = {entry["id"]: entry for entry in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    pending = [identity for identity, entry in packages.items() if entry["name"] == package and entry["source"] is None]
    if not pending:
        raise ValueError(f"{package}: not a package of the workspace")
    seen: set[str] = set()
    while pending:
        identity = pending.pop()
        macro = any("proc-macro" in target["kind"] for target in packages[identity]["targets"])
        if identity in seen or macro:
            continue
        seen.add(identity)
        pending += [dep["pkg"] for dep in nodes[identity]["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])]
    entries = [packages[identity] for identity in seen]
    return [entry for entry in entries if entry["source"]], [entry for entry in entries if not entry["source"]]


def supplied_folders() -> dict[str, Path]:
    folders: dict[str, Path] = {}
    for listing in sorted(SUPPLIED.glob("*/crates")):
        for crate in listing.read_text(encoding="utf-8").splitlines():
            if folders.setdefault(crate, listing.parent) != listing.parent:
                raise ValueError(f"{crate}: supplied twice")
    return folders


def font_notices(name: str, folder: Path) -> Iterator[Notice]:
    fonts: set[Path] = set()
    for path in (folder / "src").rglob("*.rs"):
        lines = path.read_text(encoding="utf-8").splitlines()
        source = "\n".join(line for line in lines if not line.lstrip().startswith("//"))
        fonts |= {(path.parent / found).resolve() for found in EMBEDDED_FONT.findall(source)}
    for font in sorted(fonts):
        supplied = SUPPLIED / "fonts" / font.name
        texts = license_texts(supplied)
        if not texts:
            raise ValueError(f"{font.name}, a font in {name}: no license text")
        if hashlib.sha256(font.read_bytes()).hexdigest() != (supplied / "sha256").read_text(encoding="utf-8").strip():
            raise ValueError(f"{font.name}, a font in {name}: another file than the one whose license was read")
        yield from ((font.name, text) for text in texts)


def crate_notices(crates: list[dict]) -> Iterator[Notice]:
    supplied = supplied_folders()
    for crate in crates:
        name = f"{crate['name']} {crate['version']}"
        folder = Path(crate["manifest_path"]).parent
        own = any(path.is_file() and LICENSE_FILE.fullmatch(path.name) for path in folder.iterdir())
        if not own and name not in supplied:
            raise ValueError(f"{name} ({crate['license']}): no license text")
        texts = license_texts(folder) + (license_texts(supplied[name]) if name in supplied else [])
        texts += [path.read_text(encoding="utf-8") for path in sorted((folder / "src").rglob("*")) if PREFIXED_LICENSE.fullmatch(path.name)]
        if not texts:
            raise ValueError(f"{name} ({crate['license']}): no license text")
        yield from ((name, text) for text in texts)
        yield from font_notices(name, folder)


def kept_notices(crates: list[dict]) -> Iterator[Notice]:
    for crate in crates:
        folder = Path(crate["manifest_path"]).parent
        for path in sorted(folder.rglob("*")):
            if not LICENSE_FILE.fullmatch(path.name) or not path.is_file():
                continue
            covered = sorted(file.name for file in path.parent.iterdir() if file.is_file() and file != path)
            yield from ((name, path.read_text(encoding="utf-8")) for name in covered)


def plain(fragment: str) -> str:
    return html.unescape(re.sub(r"<[^>]+>", "", fragment))


def linked_crates(sysroot: Path, targets: list[str]) -> set[str]:
    files = [file for target in targets for file in (sysroot / "lib/rustlib" / target / "lib").glob("lib*.rlib")]
    if not files:
        raise ValueError("no standard library for these targets")
    return {file.stem.removeprefix("lib").rpartition("-")[0] for file in files}


def own_notices(page: str, licenses: Path) -> Iterator[Notice]:
    fields = [(name, plain(value)) for name, value in FIELDS.findall(page)]
    names = {word for name, value in fields if name == "License" for word in re.findall(r"[^\s()]+", value)} - {"AND", "OR", "WITH"}
    if not names:
        raise ValueError("no license in the notices of the Rust standard library")
    yield LIBRARY, "\n".join(("\n" if name == "File/Directory" else "") + f"{name}: {value}" for name, value in fields)
    for name in sorted(names):
        text = (licenses / f"{name}.txt").read_text(encoding="utf-8")
        yield LIBRARY, re.sub(r"(?m)^.*<year>.*\n", "", text)


def library_notices(page: str, licenses: Path, linked: set[str]) -> Iterator[Notice]:
    own, found, others = page.partition(OUT_OF_TREE)
    if not found:
        raise ValueError("unknown layout of the notices of the Rust standard library")
    yield from own_notices(own, licenses)
    missing = {crate for crate in linked if not IN_TREE.fullmatch(crate)}
    for section in others.split("<h3>")[1:]:
        title, _, body = section.partition("</h3>")
        name = re.fullmatch(r"\W*(.+)-(\d+\.\S+)\s*", plain(title))
        if not name:
            raise ValueError(f"unknown crate of the Rust standard library: {plain(title)}")
        if name[1].replace("-", "_") not in linked:
            continue
        blocks = re.findall(r"<pre>(.*?)</pre>", body, re.DOTALL)
        if not blocks:
            raise ValueError(f"{name[1]} {name[2]}, in the {LIBRARY}: no license text")
        missing.discard(name[1].replace("-", "_"))
        yield from ((f"{name[1]} {name[2]}", plain(block)) for block in blocks)
    for crate in sorted(missing):
        texts = license_texts(SUPPLIED / "rust-standard-library" / crate)
        if not texts:
            raise ValueError(f"{crate}, in the {LIBRARY}: no license text")
        yield from ((f"{crate} ({LIBRARY})", text) for text in texts)


def maven_notices(listing: Path) -> Iterator[Notice]:
    for line in listing.read_text(encoding="utf-8").splitlines():
        component, _, file = line.partition(" ")
        yield component, Path(file).read_text(encoding="utf-8")


def document(notices: list[Notice]) -> str:
    owners: dict[str, set[str]] = {}
    texts: dict[str, str] = {}
    for owner, text in sorted(notices):
        key = " ".join(text.split())
        if not key:
            raise ValueError(f"{owner}: empty license text")
        texts.setdefault(key, text.strip("\n").replace("\r\n", "\n"))
        owners.setdefault(key, set()).add(owner)
    names = sorted({owner for named in owners.values() for owner in named})
    parts = ["Bonk includes the following third-party software, under the licenses reproduced below.", "\n".join(names)]
    for key in sorted(texts, key=lambda key: (sorted(owners[key]), key)):
        parts.append("=" * 32 + "\n" + "\n".join(sorted(owners[key])) + "\n\n" + texts[key])
    return "\n\n".join(parts) + "\n"


def output_of(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout


def metadata_of(package: str, target: str, features: list[str]) -> dict:
    manifest = f"crates/{package}/Cargo.toml"
    command = ("cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", manifest, "--filter-platform", target)
    return json.loads(output_of(*command, *features))


def check_targets() -> None:
    for entry in json.loads((ROOT / ".github/targets.json").read_text(encoding="utf-8")):
        others, _ = shipped(metadata_of("bonk", entry["target"], entry.get("options", "").split()), "bonk")
        list(crate_notices(others))
        print(f"OK {entry['name']}: {len(others)} crates")


def package_notices(options: argparse.Namespace) -> list[Notice]:
    features = ["--no-default-features"] if options.no_default_features else []
    notices: list[Notice] = []
    for target in options.target:
        others, own = shipped(metadata_of(options.package, target, features), options.package)
        notices += [*crate_notices(others), *kept_notices(own)]
    sysroot = Path(output_of("rustc", "--print", "sysroot").strip())
    library = sysroot / "share/doc/rust"
    page = (library / "COPYRIGHT-library.html").read_text(encoding="utf-8")
    notices += library_notices(page, library / "licenses", linked_crates(sysroot, options.library or options.target))
    notices += [(name, Path(file).read_text(encoding="utf-8")) for name, file in options.also]
    return notices + list(maven_notices(options.maven) if options.maven else [])


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("package", nargs="?")
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--target", action="append", default=[])
    parser.add_argument("--no-default-features", action="store_true")
    parser.add_argument("--library", action="append")
    parser.add_argument("--also", nargs=2, action="append", default=[])
    parser.add_argument("--maven", type=Path)
    options = parser.parse_args(arguments)
    if not options.check and not (options.output and options.target):
        parser.error("a package, an output and a target are needed")
    try:
        if options.check:
            check_targets()
            return 0
        text = document(package_notices(options))
    except (ValueError, OSError) as error:
        print(f"ERROR {error}", file=sys.stderr)
        return 1
    options.output.parent.mkdir(parents=True, exist_ok=True)
    options.output.write_text(text, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
