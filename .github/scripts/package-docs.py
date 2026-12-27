#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
import argparse
import gzip
import textwrap
import tomllib
from datetime import datetime, timezone
from email.utils import format_datetime
from itertools import pairwise
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[2]
METAINFO = ROOT / "crates/bonk/assets/app.bonk_os.bonk.metainfo.xml"
LANGUAGE = "{http://www.w3.org/XML/1998/namespace}lang"
COPYRIGHT_FORMAT = "https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"


def releases() -> list[ElementTree.Element]:
    found = ElementTree.parse(METAINFO).findall("releases/release")
    if not found:
        raise SystemExit(f"no release in {METAINFO}")
    for newer, older in pairwise(found):
        if published(newer) <= published(older):
            raise SystemExit(f"release {newer.attrib['version']} is not later than {older.attrib['version']}")
    return found


def published(release: ElementTree.Element) -> datetime:
    moment = datetime.fromisoformat(release.attrib["date"])
    return moment if moment.tzinfo else moment.replace(tzinfo=timezone.utc)


def changes(release: ElementTree.Element) -> list[str]:
    paragraphs = [p for p in release.findall("description/p") if LANGUAGE not in p.attrib]
    return [" ".join("".join(p.itertext()).split()) for p in paragraphs]


def changelog_entry(package: str, maintainer: str, release: ElementTree.Element) -> str:
    items = "\n".join(
        textwrap.fill(
            change,
            width=78,
            initial_indent="  * ",
            subsequent_indent="    ",
            break_long_words=False,
            break_on_hyphens=False,
        )
        for change in changes(release)
    )
    version = release.attrib["version"]
    return (
        f"{package} ({version}-1) stable; urgency=medium\n\n{items}\n\n"
        f" -- {maintainer}  {format_datetime(published(release))}\n"
    )


def copyright_file(license_text: str, source: str) -> str:
    _, holder, terms = license_text.split("\n\n", 2)
    body = "\n".join(f" {line}" if line else " ." for line in terms.rstrip().split("\n"))
    return (
        f"Format: {COPYRIGHT_FORMAT}\nUpstream-Name: Bonk\nSource: {source}\n\n"
        f"Files: *\nCopyright: {holder.removeprefix('Copyright (c) ')}\nLicense: Expat\n{body}\n"
    )


def write_debian(package: str, folder: Path) -> None:
    manifest = tomllib.loads((ROOT / "crates/bonk/Cargo.toml").read_text(encoding="utf-8"))
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    maintainer = manifest["package"]["metadata"]["deb"]["maintainer"]
    source = workspace["workspace"]["package"]["repository"]
    changelog = "\n".join(changelog_entry(package, maintainer, r) for r in releases())
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "changelog.Debian.gz").write_bytes(gzip.compress(changelog.encode(), compresslevel=9, mtime=0))
    license_text = (ROOT / "LICENSE").read_text(encoding="utf-8")
    (folder / "copyright").write_text(copyright_file(license_text, source), encoding="utf-8")


def check_tag(tag: str) -> None:
    latest = releases()[0].attrib["version"]
    if tag != f"v{latest}":
        raise SystemExit(f"{METAINFO.name} opens with release {latest}, not with {tag}")
    print(f"{METAINFO.name} opens with release {latest}")


def main() -> None:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check-tag", help="fail unless the metainfo opens with the release of this tag")
    check.add_argument("tag")
    commands.add_parser("epoch", help="date of the latest release, in seconds, for SOURCE_DATE_EPOCH")
    debian = commands.add_parser("debian", help="write changelog.Debian.gz and copyright")
    debian.add_argument("package", choices=["bonk", "bonk-cli"])
    debian.add_argument("folder", type=Path)
    args = parser.parse_args()
    if args.command == "check-tag":
        check_tag(args.tag)
    elif args.command == "epoch":
        print(int(published(releases()[0]).timestamp()))
    else:
        write_debian(args.package, args.folder)


if __name__ == "__main__":
    main()
