#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: store_listing_test.py"""
import contextlib
import io
import struct
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest import mock

import store_listing

SHOT = "images/phoneScreenshots/{}_shot.png"
CHANGES = {
    "118": {"en-US": ["One.", "Two."], "fr-FR": ["Un.", "Deux."]},
    "117": {"en-US": ["Old."], "fr-FR": ["Ancien."]},
}
METAINFO = """<component><releases>
<release version="0.1.18"><description><p>One
  <code>bonk</code>.</p><p xml:lang="fr">Un.</p></description></release>
<release version="0.1.2"><description><p>Old.</p><p xml:lang="fr">Ancien.</p></description></release>
</releases></component>"""


def chunk(kind: bytes, body: bytes) -> bytes:
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))


def png(width: int, height: int, color: int = 2, more: bytes = b"") -> bytes:
    header = struct.pack(">IIBBBBB", width, height, 8, color, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + more + chunk(b"IDAT", b"pixels") + chunk(b"IEND", b"")


def description(page: str = "", middle: str = "Two.") -> str:
    return f"One.\n\n{middle}\n\nThree: https://bonk-os.app/{page}privacy/\nhttps://github.com/FantasmaGlad/Bonk\n"


class Listing(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for language, page in (("en-US", ""), ("fr-FR", "fr/")):
            self.write(f"{language}/title.txt", "t" * 30 + "\n")
            self.write(f"{language}/short_description.txt", "é" * 80 + "\n")
            self.write(f"{language}/full_description.txt", description(page, "d" * (4000 - len(description(page).strip()) + 4)))
            self.write(f"{language}/images/icon.png", png(512, 512, 6))
            self.write(f"{language}/images/featureGraphic.png", png(1024, 500))
            self.write(f"{language}/changelogs/118.txt", CHANGES["118"][language][1] + "\n")
            for index in range(1, 5):
                self.write(f"{language}/{SHOT.format(index)}", png(1080, 2160))

    def write(self, name: str, content: str | bytes) -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content if isinstance(content, bytes) else content.encode())

    def problems_with(self, name: str, content: str | bytes | None) -> list[str]:
        path = self.root / name
        before = path.read_bytes() if path.is_file() else None
        path.unlink() if content is None else self.write(name, content)
        found = store_listing.listing_problems(self.root, CHANGES)
        path.unlink(missing_ok=True) if before is None else path.write_bytes(before)
        return found

    def test_a_listing_at_the_limits_passes(self):
        self.assertEqual(store_listing.listing_problems(self.root, CHANGES), [])
        self.assertEqual(self.problems_with(f"en-US/{SHOT.format(1)}", png(3840, 1920)), [])
        for index in range(5, 9):
            self.write(f"en-US/{SHOT.format(index)}", png(1080, 1920))
        self.assertEqual(store_listing.listing_problems(self.root, CHANGES), [])

    def test_a_text_out_of_its_limit_is_refused(self):
        long = (self.root / "en-US/full_description.txt").read_text().replace("d", "dd", 1)
        for name, content, count in (("title", "t" * 31, 31), ("short_description", "s" * 81, 81), ("full_description", long, 4001), ("title", " \n", 0)):
            limit = store_listing.LIMITS[f"{name}.txt"]
            expected = f"en-US/{name}.txt: {count} characters, from 1 to {limit} expected"
            self.assertEqual(self.problems_with(f"en-US/{name}.txt", content), [expected])
        self.assertEqual(store_listing.LIMITS, {"title.txt": 30, "short_description.txt": 80, "full_description.txt": 4000})

    def test_an_image_of_another_format_is_refused(self):
        cases = {
            "images/icon.png": [png(256, 512, 6), png(512, 512, 2)],
            "images/featureGraphic.png": [png(1024, 512), png(1024, 500, 6), png(1024, 500, 2, chunk(b"tRNS", bytes(6)))],
            SHOT.format(1): [png(1079, 1920), png(1080, 2161), png(3841, 1921), png(1080, 2160, 6)],
        }
        for name, contents in cases.items():
            for content in contents:
                found = self.problems_with(f"fr-FR/{name}", content)
                self.assertEqual([problem.split(": ")[0] for problem in found], [f"fr-FR/{name}"])

    def test_a_damaged_image_is_refused(self):
        whole = png(1080, 2160)
        for content, problem in (
            (whole[:26], "damaged IHDR chunk"),
            (whole[:-12], "cut before its end"),
            (whole.replace(b"pixels", b"pixel5"), "damaged IDAT chunk"),
            (b"", "not a PNG file"),
            (b"\xff\xd8" + whole, "not a PNG file"),
        ):
            self.assertEqual(self.problems_with(f"en-US/{SHOT.format(2)}", content), [f"en-US/{SHOT.format(2)}: {problem}"])

    def test_a_missing_or_unknown_file_is_refused(self):
        for name in ("title.txt", "images/icon.png"):
            self.assertEqual(self.problems_with(f"fr-FR/{name}", None), [f"fr-FR/{name}: missing"])
        for name in ("notes.txt", "images/phoneScreenshots/1_shot.jpg", "images/phoneScreenshots/1_shot.png.bak", "images/tenInchScreenshots/1_shot.png"):
            self.assertEqual(self.problems_with(f"fr-FR/{name}", png(1080, 2160)), [f"fr-FR/{name}: unknown file"])

    def test_the_number_of_screenshots_is_bounded(self):
        self.assertEqual(self.problems_with(f"en-US/{SHOT.format(4)}", None), ["en-US: 3 screenshots, from 4 to 8 expected"])
        for index in range(5, 10):
            self.write(f"en-US/{SHOT.format(index)}", png(1080, 2160))
        self.assertEqual(store_listing.listing_problems(self.root, CHANGES), ["en-US: 9 screenshots, from 4 to 8 expected"])

    def test_a_changelog_repeats_the_metainfo(self):
        name = "fr-FR/changelogs/118.txt"
        self.assertEqual(self.problems_with(name, None), [f"{name}: missing"])
        self.assertEqual(self.problems_with(name, "Deux !\n"), [f"{name}: not in the metainfo: Deux !"])
        for content in ("Un.\n", "Un.\nDeux.\n"):
            self.assertEqual(self.problems_with(name, content), ["changelogs/118.txt: other changes from one language to another"])
        self.assertEqual(self.problems_with("en-US/changelogs/117.txt", "Old.\n"), ["changelogs/117.txt: other changes from one language to another"])
        self.assertEqual(self.problems_with("en-US/changelogs/116.txt", "Old.\n"), ["en-US/changelogs/116.txt: not in the metainfo: Old."])
        long = "x" * 501
        with mock.patch.dict(CHANGES["118"], {"fr-FR": ["Un.", long]}):
            self.assertEqual(self.problems_with(name, long), [f"{name}: 501 characters, from 1 to 500 expected"])

    def test_the_changes_come_from_the_metainfo(self):
        self.write("metainfo.xml", METAINFO)
        changes = store_listing.release_changes(self.root / "metainfo.xml")
        self.assertEqual(changes, {"118": {"en-US": ["One bonk."], "fr-FR": ["Un."]}, "102": {"en-US": ["Old."], "fr-FR": ["Ancien."]}})
        self.assertEqual(next(iter(changes)), "118")

    def test_descriptions_out_of_step_are_refused(self):
        refused = ["fr-FR: other paragraphs or links than en-US"]
        for content in (description("fr/", "Deux.\n\nEncore."), description(), description("fr/").replace("privacy", "docs")):
            self.assertEqual(self.problems_with("fr-FR/full_description.txt", content), refused)

    def test_each_language_is_required_and_no_other(self):
        self.write("de-DE/title.txt", "t")
        self.assertEqual(len(store_listing.listing_problems(self.root, CHANGES)), 1)
        (self.root / "de-DE/title.txt").unlink()
        (self.root / "de-DE").rmdir()
        (self.root / "fr-FR").rename(self.root / "es-ES")
        self.assertEqual(store_listing.listing_problems(self.root, CHANGES), ["languages ['en-US', 'es-ES'] instead of ['en-US', 'fr-FR']"])

    @mock.patch.object(store_listing, "release_changes", lambda _: CHANGES)
    def test_one_problem_or_several_give_the_same_exit_code(self):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(store_listing.main([str(self.root)]), 0)
            self.write("en-US/title.txt", "")
            self.assertEqual(store_listing.main([str(self.root)]), 1)
            self.write("fr-FR/title.txt", "")
            self.assertEqual(store_listing.main([str(self.root)]), 1)


if __name__ == "__main__":
    unittest.main()
