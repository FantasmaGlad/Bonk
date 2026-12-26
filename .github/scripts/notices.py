#!/usr/bin/env python3
"""Usage: notices.py <package> <output> --target <triple>... [--maven <list>]

Writes the licenses of the third-party code that a package of the workspace ships: its crates, the Rust standard
library, and the Maven components of a list, one "<component> <license file>" per line. Fails when a component comes
without its text. .github/notices holds the texts that their packages lack: <name>-<version>/ for a crate, and
rust-standard-library/<name>/ for a crate that the standard library links without naming it in its notices.
"""
import argparse
import html
import json
import re
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SUPPLIED = ROOT / ".github/notices"
LICENSE_FILE = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)([-_.].*)?", re.IGNORECASE)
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


def shipped(metadata: dict, package: str) -> list[dict]:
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
    return [packages[identity] for identity in seen if packages[identity]["source"]]


def crate_notices(crates: list[dict]) -> Iterator[Notice]:
    for crate in crates:
        texts = license_texts(Path(crate["manifest_path"]).parent)
        texts = texts or license_texts(SUPPLIED / f"{crate['name']}-{crate['version']}")
        if not texts:
            raise ValueError(f"{crate['name']} {crate['version']} ({crate['license']}): no license text")
        yield from ((f"{crate['name']} {crate['version']}", text) for text in texts)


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
    parts = ["Bonk includes the following third-party software, under the licenses reproduced below."]
    for key in sorted(texts, key=lambda key: (sorted(owners[key]), key)):
        parts.append("=" * 32 + "\n" + "\n".join(sorted(owners[key])) + "\n\n" + texts[key])
    return "\n\n".join(parts) + "\n"


def output_of(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("package")
    parser.add_argument("output", type=Path)
    parser.add_argument("--target", action="append", required=True)
    parser.add_argument("--maven", type=Path)
    options = parser.parse_args(arguments)
    notices: list[Notice] = []
    sysroot = Path(output_of("rustc", "--print", "sysroot").strip())
    library = sysroot / "share/doc/rust"
    try:
        for target in options.target:
            metadata = json.loads(output_of("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target))
            notices += crate_notices(shipped(metadata, options.package))
        page = (library / "COPYRIGHT-library.html").read_text(encoding="utf-8")
        notices += library_notices(page, library / "licenses", linked_crates(sysroot, options.target))
        notices += maven_notices(options.maven) if options.maven else []
        text = document(notices)
    except (ValueError, OSError) as error:
        print(f"ERROR {error}", file=sys.stderr)
        return 1
    options.output.parent.mkdir(parents=True, exist_ok=True)
    options.output.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
