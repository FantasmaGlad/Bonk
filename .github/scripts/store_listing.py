#!/usr/bin/env python3
"""Usage: store_listing.py [<folder of the languages>]

Fails when a text of the store listing is missing, too long or out of step with the other languages, or when an image
has another size or color type than the stores ask for.
"""
import re
import struct
import sys
from pathlib import Path

LISTING = Path(__file__).resolve().parents[2] / "fastlane/metadata/android"
LIMITS = {"title.txt": 30, "short_description.txt": 80, "full_description.txt": 4000}
IMAGES = {"icon.png": (512, 512, 6), "featureGraphic.png": (1024, 500, 2)}
SCREENSHOTS = range(2, 9)
OPAQUE = 2
SITE = re.compile(r"https://bonk-os\.app/(?:[a-z]{2}/)?")


def png_header(path: Path) -> tuple[int, int, int]:
    header = path.read_bytes()[:26]
    if header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG file")
    width, height, _, color = struct.unpack(">IIBB", header[16:26])
    return width, height, color


def text_problems(language: Path) -> list[str]:
    problems = []
    for name, limit in LIMITS.items():
        file = language / name
        length = len(file.read_text(encoding="utf-8").strip()) if file.is_file() else 0
        if not 0 < length <= limit:
            problems.append(f"{language.name}/{name}: {length} characters, from 1 to {limit} expected")
    return problems


def image_problems(language: Path) -> list[str]:
    problems = []
    folder = language / "images"
    for name, expected in IMAGES.items():
        found = png_header(folder / name) if (folder / name).is_file() else None
        if found != expected:
            problems.append(f"{language.name}/{name}: {found} instead of {expected}")
    shots = sorted((folder / "phoneScreenshots").glob("*.png"))
    if len(shots) not in SCREENSHOTS:
        problems.append(f"{language.name}: {len(shots)} phone screenshots, from 2 to 8 expected")
    for shot in shots:
        width, height, color = png_header(shot)
        short, long = sorted((width, height))
        if short < 1080 or long > 3840 or long * 9 > short * 20 or color != OPAQUE:
            problems.append(f"{language.name}/{shot.name}: {width} by {height}, color type {color}, is refused by the stores")
    return problems


def outline(language: Path) -> tuple[int, list[str], list[str]]:
    text = (language / "full_description.txt").read_text(encoding="utf-8")
    links = [SITE.sub("https://bonk-os.app/", link) for link in re.findall(r"https://\S+/\S+", text)]
    return text.count("\n\n"), links, sorted(path.name for path in language.rglob("*") if path.is_file())


def listing_problems(listing: Path) -> list[str]:
    languages = sorted(path for path in listing.iterdir() if path.is_dir())
    problems = [problem for language in languages for problem in text_problems(language) + image_problems(language)]
    if problems:
        return problems
    first = outline(languages[0])
    return [f"{other.name}: other paragraphs, links or files than {languages[0].name}" for other in languages[1:] if outline(other) != first]


def main(arguments: list[str]) -> int:
    problems = listing_problems(Path(arguments[0]) if arguments else LISTING)
    for problem in problems:
        print(f"ERROR {problem}", file=sys.stderr)
    if not problems:
        print("OK store listing")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
