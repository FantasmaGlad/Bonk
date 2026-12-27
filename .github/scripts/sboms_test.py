#!/usr/bin/env python3
import contextlib
import io
import json
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

import notices
import sboms

DOCUMENT = notices.document([("serde 1.0.0", "MIT"), ("Sans.ttf", "OFL"), ("androidx.core:core:1.2", "APACHE")])


def crate(name: str, version: str = "1.0.0", source: str = "registry+https://github.com/rust-lang/crates.io-index") -> dict:
    return {"name": name, "version": version, "bom-ref": f"{source}#{name}@{version}", "purl": f"pkg:cargo/{name}@{version}", "scope": "required"}


class Sboms(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def pack(self, name: str, document: str = DOCUMENT) -> Path:
        path = self.root / name
        if name.endswith(".tar.gz"):
            with tarfile.open(path, "w:gz") as archive:
                entry = tarfile.TarInfo("bonk/THIRD-PARTY-NOTICES.txt")
                entry.size = len(document.encode())
                archive.addfile(entry, io.BytesIO(document.encode()))
        else:
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("assets/THIRD-PARTY-NOTICES.txt", document)
        return path

    def test_the_names_come_from_the_list_at_the_top_of_the_notices(self):
        for name in ("bonk.tar.gz", "bonk.zip", "bonk.apk"):
            found = sboms.owners(sboms.notices_of(self.pack(name)))
            self.assertEqual(found, {"serde 1.0.0", "Sans.ttf", "androidx.core:core:1.2"})

    def test_what_is_not_a_crate_is_added_and_the_compiler_only_is_excluded(self):
        own = crate("bonk-core", source="path+file:///bonk")
        bom = {"components": [crate("serde"), crate("serde_derive"), own]}
        parts = sboms.completed(bom, {"serde 1.0.0"}, sboms.owners(DOCUMENT))["components"]
        self.assertEqual([part.get("scope") for part in parts], ["required", "excluded", "required", None, None])
        self.assertEqual([part["name"] for part in parts[3:]], ["Sans.ttf", "core"])
        self.assertEqual(parts[4]["purl"], "pkg:maven/androidx.core/core@1.2")
        self.assertTrue(all("licenses" in part for part in parts[3:]))

    def test_a_crate_absent_from_a_document_or_from_the_notices_is_refused(self):
        for listed, named in (([], {"serde 1.0.0"}), ([crate("serde")], {"Sans.ttf"})):
            with self.assertRaisesRegex(ValueError, "not in its document or its notices: serde 1.0.0"):
                sboms.completed({"components": listed}, {"serde 1.0.0"}, named)

    def test_each_archive_has_its_target_and_its_features(self):
        windowless = "--no-default-features"
        targets = [
            {"name": "linux-x86_64", "target": "gnu"},
            {"name": "linux-x86_64-musl", "target": "musl", "options": windowless},
            {"name": "windows-x86_64", "target": "msvc", "cli": True},
        ]
        self.assertEqual(
            sboms.builds(targets),
            [
                ("bonk", "linux-x86_64", "gnu", []),
                ("bonk-cli", "linux-x86_64", "musl", [windowless]),
                ("bonk", "windows-x86_64", "msvc", []),
                ("bonk-cli", "windows-x86_64", "msvc", [windowless]),
            ],
        )

    def test_a_missing_archive_is_refused(self):
        for name in ("bonk-1.0-linux-x86_64.tar.gz.sha256", "bonk-cli-1.0-linux-x86_64.tar.gz"):
            (self.root / name).write_text("")
        with self.assertRaisesRegex(ValueError, "0 files, one expected"):
            sboms.only(self.root, "bonk-[0-9]*-linux-x86_64.*")

    def test_the_command_writes_one_document_for_each_build_or_fails(self):
        targets = [{"name": "linux-x86_64", "target": "gnu"}]
        (self.root / ".github").mkdir()
        (self.root / ".github/targets.json").write_text(json.dumps(targets))
        self.pack("bonk-1.0-linux-x86_64.tar.gz")
        output = self.root / "bonk.cdx.zip"
        answers = mock.patch.object(sboms, "crates", lambda *_: ({"components": [crate("serde")]}, {"serde 1.0.0"}))
        silent = contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO())
        with answers, mock.patch.object(notices, "ROOT", self.root), silent[0], silent[1]:
            self.assertEqual(sboms.main([str(self.root), str(output)]), 1)
            self.assertFalse(output.exists())
            self.pack("bonk-1.0-android-universal.apk")
            self.assertEqual(sboms.main([str(self.root), str(output)]), 0)
        with zipfile.ZipFile(output) as archive:
            self.assertEqual(archive.namelist(), ["bonk-android.cdx.json", "bonk-linux-x86_64.cdx.json"])
            self.assertEqual(len(json.loads(archive.read("bonk-android.cdx.json"))["components"]), 3)


if __name__ == "__main__":
    unittest.main()
