#!/usr/bin/env python3
"""Usage: store_listing_test.py"""
import struct
import tempfile
import unittest
from pathlib import Path

import store_listing


def png(width: int, height: int, color: int = 2) -> bytes:
    return b"\x89PNG\r\n\x1a\n" + struct.pack(">I4sIIBB", 13, b"IHDR", width, height, 8, color)


class Listing(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for language, page in (("en-US", ""), ("fr-FR", "fr/")):
            self.write(f"{language}/title.txt", "t" * 30)
            self.write(f"{language}/short_description.txt", "s" * 80)
            self.write(f"{language}/full_description.txt", f"One.\n\nTwo: https://bonk-os.app/{page}privacy/\n")
            self.write(f"{language}/images/icon.png", png(512, 512, 6))
            self.write(f"{language}/images/featureGraphic.png", png(1024, 500))
            for index in (1, 2):
                self.write(f"{language}/images/phoneScreenshots/{index}.png", png(1080, 2400))

    def write(self, name: str, content: str | bytes) -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content if isinstance(content, bytes) else content.encode())

    def test_a_whole_listing_passes(self):
        self.assertEqual(store_listing.listing_problems(self.root), [])
        self.assertEqual(store_listing.main([str(self.root)]), 0)

    def test_each_fault_is_refused(self):
        faults = {
            "fr-FR/title.txt": "t" * 31,
            "en-US/short_description.txt": "s" * 81,
            "en-US/full_description.txt": "d" * 4001,
            "fr-FR/short_description.txt": "\n",
            "en-US/images/icon.png": png(256, 512, 6),
            "fr-FR/images/featureGraphic.png": png(1024, 512),
            "en-US/images/phoneScreenshots/1.png": png(720, 1280),
            "en-US/images/phoneScreenshots/2.png": png(1080, 2500),
            "fr-FR/images/phoneScreenshots/1.png": png(1080, 2400, 6),
            "fr-FR/full_description.txt": "Un.\n\nDeux : https://bonk-os.app/fr/docs/\n",
            "fr-FR/changelogs/118.txt": "x",
        }
        for name, content in faults.items():
            path = self.root / name
            before = path.read_bytes() if path.is_file() else None
            self.write(name, content)
            with self.subTest(name):
                self.assertEqual(len(store_listing.listing_problems(self.root)), 1)
            path.unlink() if before is None else path.write_bytes(before)

    def test_too_few_screenshots_are_refused(self):
        (self.root / "fr-FR/images/phoneScreenshots/2.png").unlink()
        self.assertEqual(store_listing.main([str(self.root)]), 1)


if __name__ == "__main__":
    unittest.main()
