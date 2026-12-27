#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: store_listing.py [<folder of the languages>]

Checks the listing of the application against the limits of Google Play, whose layout F-Droid reads too, and gives its
screenshots a shape that every store takes. Fails when a language or a file is missing, unknown, out of these limits
or damaged, and when a description has other paragraphs or links than the English one.

changelogs/<version code>.txt says what a release brings to the application: one paragraph of its entry in the metainfo
a line, copied as it is, the same ones in each language. The latest release must have it.
"""
import re
import struct
import sys
import zlib
from pathlib import Path
from xml.etree import ElementTree

from android_package import workspace_version

METAINFO = Path(__file__).resolve().parents[2] / "crates/bonk/assets/app.bonk_os.bonk.metainfo.xml"
XML_LANGUAGE = "{http://www.w3.org/XML/1998/namespace}lang"
LISTING = Path(__file__).resolve().parents[2] / "fastlane/metadata/android"
LANGUAGES = {"en-US": "https://bonk-os.app/", "fr-FR": "https://bonk-os.app/fr/"}
METAINFO_LANGUAGES = {"en-US": None, "fr-FR": "fr"}
CHANGELOG = re.compile(r"changelogs/(\d+)\.txt")
CHANGELOG_LIMIT = 500
LIMITS = {"title.txt": 30, "short_description.txt": 80, "full_description.txt": 4000}
RGB, RGBA = 2, 6
IMAGES = {"images/icon.png": (512, 512, RGBA), "images/featureGraphic.png": (1024, 500, RGB)}
SCREENSHOT = re.compile(r"images/phoneScreenshots/\d_[a-z]+\.png")
SCREENSHOTS = range(4, 9)
SHORT_SIDE, LONG_SIDE, RATIO = 1080, 3840, 2


Changes = dict[str, dict[str, list[str]]]


def release_changes(metainfo: Path) -> Changes:
    """The paragraphs of each release, by version code then language, the latest release first."""
    changes: Changes = {}
    for release in ElementTree.parse(metainfo).findall("releases/release"):
        code = workspace_version(f'version = "{release.attrib["version"]}"')[1]
        paragraphs = [(p.get(XML_LANGUAGE), " ".join("".join(p.itertext()).split())) for p in release.findall("description/p")]
        changes[str(code)] = {
            language: [text for tag, text in paragraphs if tag == METAINFO_LANGUAGES[language]] for language in LANGUAGES
        }
    return changes


def png_chunks(content: bytes) -> dict[bytes, bytes]:
    if content[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG file")
    chunks: dict[bytes, bytes] = {}
    offset = 8
    while b"IEND" not in chunks:
        head = content[offset : offset + 8]
        if len(head) < 8:
            raise ValueError("cut before its end")
        size, kind = struct.unpack(">I4s", head)
        body = content[offset + 8 : offset + 8 + size]
        if content[offset + 8 + size : offset + 12 + size] != struct.pack(">I", zlib.crc32(kind + body)):
            raise ValueError(f"damaged {kind.decode('latin-1')} chunk")
        chunks[kind] = body
        offset += 12 + size
    return chunks


def png_format(path: Path) -> tuple[int, int, int]:
    chunks = png_chunks(path.read_bytes())
    width, height, _, color = struct.unpack(">IIBB", chunks[b"IHDR"][:10])
    if color == RGB and b"tRNS" in chunks:
        raise ValueError("a transparent color")
    return width, height, color


def text_problem(path: Path, limit: int) -> str | None:
    length = len(path.read_text(encoding="utf-8").strip())
    return None if 0 < length <= limit else f"{length} characters, from 1 to {limit} expected"


def image_problem(path: Path, expected: tuple[int, int, int] | None) -> str | None:
    try:
        found = png_format(path)
    except ValueError as error:
        return str(error)
    if expected:
        return None if found == expected else f"{found} instead of {expected}"
    short, long = sorted(found[:2])
    fits = short >= SHORT_SIDE and long <= LONG_SIDE and long <= RATIO * short and found[2] == RGB
    return None if fits else f"{found}: an opaque image from {SHORT_SIDE} to {LONG_SIDE}, {RATIO}:1 at most, expected"


def file_problem(path: Path, name: str) -> str | None:
    if name in LIMITS:
        return text_problem(path, LIMITS[name])
    if CHANGELOG.fullmatch(name):
        return text_problem(path, CHANGELOG_LIMIT)
    if name in IMAGES or SCREENSHOT.fullmatch(name):
        return image_problem(path, IMAGES.get(name))
    return "unknown file"


def language_problems(folder: Path) -> list[str]:
    names = sorted(path.relative_to(folder).as_posix() for path in folder.rglob("*") if path.is_file())
    problems = [f"{folder.name}/{name}: missing" for name in [*LIMITS, *IMAGES] if name not in names]
    for name in names:
        problem = file_problem(folder / name, name)
        if problem:
            problems.append(f"{folder.name}/{name}: {problem}")
    shots = sum(1 for name in names if SCREENSHOT.fullmatch(name))
    if shots not in SCREENSHOTS:
        problems.append(f"{folder.name}: {shots} screenshots, from {SCREENSHOTS[0]} to {SCREENSHOTS[-1]} expected")
    return problems


def outline(folder: Path) -> tuple[int, list[str]]:
    text = (folder / "full_description.txt").read_text(encoding="utf-8")
    links = re.findall(r"https://[^\s/]+/\S+", text)
    return text.count("\n\n"), [link.replace(LANGUAGES[folder.name], "site:", 1) for link in links]


def changelog_problems(listing: Path, changes: Changes) -> list[str]:
    latest = f"changelogs/{next(iter(changes))}.txt"
    problems = [f"{language}/{latest}: missing" for language in LANGUAGES if not (listing / language / latest).is_file()]
    chosen: dict[str, list[list[int]]] = {}
    for language in LANGUAGES:
        for path in sorted((listing / language).glob("changelogs/*.txt")):
            known = changes.get(path.stem, {}).get(language, [])
            lines = path.read_text(encoding="utf-8").splitlines()
            problems += [f"{language}/changelogs/{path.name}: not in the metainfo: {line}" for line in lines if line not in known]
            chosen.setdefault(path.name, []).append([known.index(line) for line in lines if line in known])
    uneven = [name for name, picked in chosen.items() if len(picked) != len(LANGUAGES) or picked != picked[:1] * len(picked)]
    return problems or [f"changelogs/{name}: other changes from one language to another" for name in uneven]


def listing_problems(listing: Path, changes: Changes) -> list[str]:
    found = {path.name for path in listing.iterdir()}
    if found != set(LANGUAGES):
        return [f"languages {sorted(found)} instead of {sorted(LANGUAGES)}"]
    problems = [problem for language in LANGUAGES for problem in language_problems(listing / language)]
    problems += changelog_problems(listing, changes)
    if problems:
        return problems
    english = outline(listing / "en-US")
    return [f"{language}: other paragraphs or links than en-US" for language in LANGUAGES if outline(listing / language) != english]


def main(arguments: list[str]) -> int:
    problems = listing_problems(Path(arguments[0]) if arguments else LISTING, release_changes(METAINFO))
    for problem in problems:
        print(f"ERROR {problem}", file=sys.stderr)
    if not problems:
        print("OK store listing")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
