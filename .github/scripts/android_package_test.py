#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: android_package_test.py"""
import contextlib
import io
import os
import struct
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

import android_package as package

MANIFEST = '[workspace.package]\nversion = "0.1.18"\n'
CERTIFICATE = "ab" * 32
LOAD, RELRO = 1, 0x6474E552
LIBRARY = "lib/arm64-v8a/libbonk_android.so"
PERMISSIONS = [
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_CONNECTED_DEVICE",
    "android.permission.FOREGROUND_SERVICE_DATA_SYNC",
    "android.permission.INTERNET",
    "android.permission.POST_NOTIFICATIONS",
    "android.permission.WAKE_LOCK",
    "app.bonkos.bonk.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
]


def elf(*headers: tuple[int, int, int, int], machine: int = 183, order: bytes = b"\x02\x01") -> bytes:
    head = b"\x7fELF" + order + b"\x01" + bytes(9)
    head += struct.pack("<HHIQQQIHHHHHH", 3, machine, 1, 0, 64, 0, 0, 64, 56, len(headers), 0, 0, 0)
    body = b"".join(
        struct.pack("<IIQQQQQQ", kind, 4, 0, address, address, memory, memory, alignment)
        for kind, address, memory, alignment in headers
    )
    return head + body


ALIGNED = elf((LOAD, 0, 0x9000, 16384))


def write_package(path: Path, files: dict[str, bytes], shift: int = 0, method: int = zipfile.ZIP_STORED) -> Path:
    with zipfile.ZipFile(path, "w") as archive:
        for name, content in files.items():
            entry = zipfile.ZipInfo(name)
            entry.compress_type = method
            entry.extra = bytes(-(archive.fp.tell() + 30 + len(name)) % 16384 + shift)
            archive.writestr(entry, content)
    return path


def badging(name: str = "app.bonkos.bonk", code: str = "118", version: str = "0.1.18", permissions=PERMISSIONS, tail: str = "") -> str:
    lines = [f"package: name='{name}' versionCode='{code}' versionName='{version}' compileSdkVersion='37'"]
    return "\n".join([*lines, *(f"uses-permission: name='{permission}'" for permission in permissions), tail])


class NativeLibraries(unittest.TestCase):
    def problems(self, files: dict[str, bytes], suffix: str = ".apk", **options) -> list[str]:
        with tempfile.TemporaryDirectory() as folder:
            return package.native_problems(write_package(Path(folder, f"bonk{suffix}"), files, **options), {"arm64-v8a"})

    def test_an_aligned_library_passes(self):
        self.assertEqual(self.problems({LIBRARY: ALIGNED}), [])
        self.assertEqual(self.problems({f"base/{LIBRARY}": ALIGNED}, ".aab"), [])

    def test_a_library_off_the_boundary_is_refused_when_android_maps_it_from_the_apk(self):
        for shift in (4, 4096, 8192):
            self.assertEqual(self.problems({LIBRARY: ALIGNED}, shift=shift), [f"{LIBRARY}: not on a 16 KiB boundary of the package"])
        self.assertEqual(self.problems({LIBRARY: ALIGNED}, shift=4, method=zipfile.ZIP_DEFLATED), [])
        self.assertEqual(self.problems({f"base/{LIBRARY}": ALIGNED}, ".aab", shift=4), [])

    def test_another_set_of_abis_is_refused(self):
        found = self.problems({LIBRARY: ALIGNED, "lib/x86_64/libother.so": elf((LOAD, 0, 1, 16384), machine=62)})
        self.assertEqual(found, ["ABIs ['arm64-v8a', 'x86_64'] instead of ['arm64-v8a']", "x86_64: libbonk_android.so missing"])
        self.assertEqual(self.problems({"classes.dex": b""}), ["ABIs [] instead of ['arm64-v8a']"])

    def test_a_library_outside_its_folder_is_refused(self):
        for name in ("assets/libother.so", "lib/libother.so", f"base/{LIBRARY}", "lib/arm64-v8a/more/libother.so"):
            self.assertEqual(self.problems({LIBRARY: ALIGNED, name: ALIGNED}), [f"{name}: a library outside lib/<abi>/"])


class Elf(unittest.TestCase):
    def test_every_segment_is_read(self):
        for alignment in (0, 4096, 8192, 0x5000):
            found = package.elf_problems(elf((LOAD, 0, 1, 16384), (LOAD, 0x9000, 1, alignment)), "arm64-v8a")
            self.assertEqual(found, [f"segment at 0x9000 aligned on {alignment} bytes"])
        self.assertEqual(package.elf_problems(elf((LOAD, 0, 1, 65536)), "arm64-v8a"), [])
        self.assertEqual(package.elf_problems(elf(), "arm64-v8a"), ["no loadable segment"])

    def test_a_library_of_another_processor_is_refused(self):
        self.assertEqual(package.elf_problems(ALIGNED, "x86_64"), ["built for machine 183, not for x86_64"])
        self.assertEqual(package.elf_problems(ALIGNED, "x86"), ["built for machine 183, not for x86"])

    def test_a_page_shared_with_writable_data_is_refused(self):
        same = elf((LOAD, 0xDFAF0, 0x4510, 16384), (RELRO, 0xDFAF0, 0x1510, 1))
        following = elf((LOAD, 0x4680, 0x980, 16384), (LOAD, 0x6000, 0x100, 16384), (RELRO, 0x4680, 0x980, 1))
        for content in (same, following):
            self.assertEqual(len(package.elf_problems(content, "arm64-v8a")), 1)

    def test_relocations_with_pages_of_their_own_pass(self):
        alone = elf((LOAD, 0x4680, 0x980, 16384), (LOAD, 0x8000, 0x100, 16384), (RELRO, 0x4680, 0x980, 1))
        on_the_boundary = elf((LOAD, 0xDFAF0, 0x3510, 16384), (RELRO, 0xDFAF0, 0x510, 1))
        for content in (alone, on_the_boundary):
            self.assertEqual(package.elf_problems(content, "arm64-v8a"), [])

    def test_another_file_is_refused(self):
        for content in (b"text", elf((LOAD, 0, 1, 16384), order=b"\x01\x01"), elf((LOAD, 0, 1, 16384), order=b"\x02\x02")):
            self.assertEqual(package.elf_problems(content, "arm64-v8a"), ["not a 64-bit little-endian ELF file"])
        self.assertEqual(len(package.elf_problems(ALIGNED[:70], "arm64-v8a")), 1)


class Identity(unittest.TestCase):
    def test_the_package_of_bonk_passes(self):
        self.assertEqual(package.identity_problems(badging(), MANIFEST), [])

    def test_another_identity_is_refused(self):
        cases = {
            "name is app.other instead of app.bonkos.bonk": badging(name="app.other"),
            "versionCode is 117 instead of 118": badging(code="117"),
            "versionName is 0.1.17 instead of 0.1.18": badging(version="0.1.17"),
            "application-debuggable": badging(tail="application-debuggable"),
            "testOnly='-1'": badging(tail="testOnly='-1'"),
            "unexpected permission android.permission.CAMERA": badging(tail="uses-permission-sdk-23: name='android.permission.CAMERA'"),
            "missing permission android.permission.FOREGROUND_SERVICE": badging(permissions=PERMISSIONS[1:]),
        }
        for problem, text in cases.items():
            self.assertEqual(package.identity_problems(text, MANIFEST), [problem])
        self.assertEqual(len(package.identity_problems("", MANIFEST)), 3 + len(PERMISSIONS))

    def test_the_version_code_follows_the_version(self):
        self.assertEqual(package.workspace_version('version = "2.3.4"'), ("2.3.4", 20304))
        for version in ("0.1.100", "0.100.1", "1.2"):
            with self.assertRaises(ValueError):
                package.workspace_version(f'version = "{version}"')

    def test_another_certificate_is_refused(self):
        line = "V3.0 Signer: certificate SHA-256 digest: {}\n"
        self.assertEqual(package.certificate_problems(line.format(CERTIFICATE) * 2, CERTIFICATE), [])
        for report in ("", line.format("cd" * 32), line.format(CERTIFICATE) + line.format("cd" * 32)):
            self.assertEqual(len(package.certificate_problems(report, CERTIFICATE)), 1)


class Notices(unittest.TestCase):
    def test_a_package_without_its_notices_is_refused(self):
        for suffix, name in (("apk", "assets/THIRD-PARTY-NOTICES.txt"), ("aab", "base/assets/THIRD-PARTY-NOTICES.txt")):
            for files, problems in (({name: b"MIT"}, []), ({name: b""}, [f"{name} missing or empty"]), ({"other": b"MIT"}, [f"{name} missing or empty"])):
                with tempfile.TemporaryDirectory() as folder:
                    self.assertEqual(package.notices_problems(write_package(Path(folder, f"bonk.{suffix}"), files)), problems)


class Command(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)
        environment = mock.patch.dict(os.environ, {"ANDROID_HOME": str(self.folder)})
        environment.start()
        self.addCleanup(environment.stop)
        self.identity = badging(code=str(self.version()[1]), version=self.version()[0])
        for version in ("9.0.0", "37.0.0-rc2"):
            self.install(version, "exit 3", "exit 3")
        self.install("37.0.0", f'cat "{self.folder}/badging"', f"echo 'certificate SHA-256 digest: {CERTIFICATE}'")

    def version(self) -> tuple[str, int]:
        return package.workspace_version((package.ROOT / "Cargo.toml").read_text(encoding="utf-8"))

    def install(self, version: str, aapt2: str, apksigner: str) -> None:
        tools = self.folder / "build-tools" / version
        tools.mkdir(parents=True, exist_ok=True)
        for name, command in (("aapt2", aapt2), ("apksigner", apksigner)):
            (tools / name).write_text(f"#!/bin/sh\n{command}\n")
            (tools / name).chmod(0o755)

    def run_main(self, content: bytes = ALIGNED, identity: str = "", *arguments: str, notices: bytes = b"MIT") -> int:
        (self.folder / "badging").write_text(identity or self.identity)
        path = write_package(self.folder / "bonk.apk", {LIBRARY: content, package.NOTICES[".apk"]: notices})
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return package.main([str(path), "arm64-v8a", *arguments])

    def test_each_check_decides_the_exit_code(self):
        self.assertEqual(self.run_main(), 0)
        self.assertEqual(self.run_main(ALIGNED, "", "--certificate", CERTIFICATE), 0)
        self.assertEqual(self.run_main(b"text"), 1)
        self.assertEqual(self.run_main(notices=b""), 1)
        self.assertEqual(self.run_main(ALIGNED, badging(name="app.other")), 1)
        self.assertEqual(self.run_main(ALIGNED, "", "--certificate", "cd" * 32), 1)

    def test_a_tool_that_fails_stops_the_check(self):
        self.install("37.0.0", f'cat "{self.folder}/badging"; exit 1', "exit 1")
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_main()

    def test_another_kind_of_file_is_refused(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            package.main(["bonk.zip", "arm64-v8a"])


if __name__ == "__main__":
    unittest.main()
