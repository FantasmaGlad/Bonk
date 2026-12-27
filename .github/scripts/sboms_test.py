#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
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

DOCUMENT = notices.document([
    ("serde 1.0.0", "MIT"), ("Sans.ttf", "OFL"), ("androidx.core:core:1.2", "APACHE"), ("musl", "MUSL"), (notices.LIBRARY, "RUST"),
    ("libc 0.2.1", "LIBC"), ("libc 0.2.2", "LIBC"), (f"object ({notices.LIBRARY})", "OBJECT"), ("windows-link 0.2.1", "LINK"),
])
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
LOCK = {"package": [
    {"name": "libc", "version": "0.2.3", "source": REGISTRY, "checksum": "aa"},
    {"name": "object", "version": "0.39.1", "source": REGISTRY, "checksum": "bb"},
    {"name": "windows-link", "version": "0.0.0"},
]}
LIBRARY = sboms.library_of(LOCK, "1.100.1")


def crate(name: str, version: str = "1.0.0", source: str = REGISTRY) -> dict:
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
            self.assertEqual(found, set(DOCUMENT.split("\n\n")[1].splitlines()))
            self.assertIn("Sans.ttf", found)

    def test_what_is_not_a_crate_is_added_and_the_compiler_only_is_excluded(self):
        own = crate("bonk-core", source="path+file:///bonk")
        bom = {"components": [crate("serde"), crate("serde_derive"), own]}
        parts = sboms.completed(bom, {"serde 1.0.0"}, {"Sans.ttf"}, sboms.owners(DOCUMENT), LIBRARY)["components"]
        self.assertEqual([part.get("scope") for part in parts[:3]], ["required", "excluded", "required"])
        self.assertTrue(all("licenses" in part and "scope" not in part for part in parts[3:]))
        self.assertEqual(
            {part["name"]: (part.get("version"), part.get("purl")) for part in parts[3:]},
            {
                "Sans.ttf": (None, None),
                "core": ("1.2", "pkg:maven/androidx.core/core@1.2"),
                "musl": (None, None),
                notices.LIBRARY: ("1.100.1", None),
                "libc": ("0.2.3", "pkg:cargo/libc@0.2.3"),
                "object": ("0.39.1", "pkg:cargo/object@0.39.1"),
            },
        )
        self.assertEqual(len({part["bom-ref"] for part in parts}), len(parts))

    def test_a_name_that_the_build_does_not_ship_is_refused(self):
        for foreign in ("iced 0.14.0", "Other.ttf", "zlib"):
            named = sboms.owners(DOCUMENT) | {foreign}
            with self.assertRaisesRegex(ValueError, f"not in the build: {foreign}"):
                sboms.completed({"components": [crate("serde")]}, {"serde 1.0.0"}, {"Sans.ttf"}, named, LIBRARY)

    def test_two_versions_of_a_crate_of_the_standard_library_are_refused(self):
        with self.assertRaisesRegex(ValueError, "libc: several versions"):
            sboms.library_of({"package": [LOCK["package"][0]] * 2}, "1.100.1")

    def test_the_tool_is_given_the_package_the_target_and_the_features(self):
        command = sboms.cyclonedx("bonk-android", "musl", ["--no-default-features"])
        self.assertEqual(command[command.index("--manifest-path") + 1], str(notices.ROOT / "crates/bonk-android/Cargo.toml"))
        self.assertEqual(command[command.index("--target") + 1], "musl")
        self.assertEqual(command[command.index("--spec-version") + 1], "1.6")
        self.assertIn("--no-build-deps", command)
        self.assertEqual(command[-1], "--no-default-features")

    def test_a_crate_absent_from_a_document_or_from_the_notices_is_refused(self):
        named = sboms.owners(DOCUMENT)
        for listed, absent in (([], "serde 1.0.0"), *(([crate("serde")], name) for name in ("serde 1.0.0", "Sans.ttf", notices.LIBRARY))):
            with self.assertRaisesRegex(ValueError, f"not in its document or its notices: {absent}"):
                sboms.completed({"components": listed}, {"serde 1.0.0"}, {"Sans.ttf"}, named - {absent} if listed else named, LIBRARY)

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
        answers = mock.patch.object(sboms, "crates", lambda *_: ({"components": [crate("serde")]}, {"serde 1.0.0"}, {"Sans.ttf"}))
        silent = contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO())
        library = mock.patch.object(sboms, "standard_library", lambda: LIBRARY)
        with answers, library, mock.patch.object(notices, "ROOT", self.root), silent[0], silent[1]:
            self.assertEqual(sboms.main([str(self.root), str(output)]), 1)
            self.assertFalse(output.exists())
            self.pack("bonk-1.0-android-universal.apk")
            self.assertEqual(sboms.main([str(self.root), str(output)]), 0)
        with zipfile.ZipFile(output) as archive:
            self.assertEqual(archive.namelist(), ["bonk-android.cdx.json", "bonk-linux-x86_64.cdx.json"])
            self.assertEqual(len(json.loads(archive.read("bonk-android.cdx.json"))["components"]), 7)


if __name__ == "__main__":
    unittest.main()
