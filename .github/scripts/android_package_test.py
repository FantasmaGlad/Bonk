#!/usr/bin/env python3
"""Usage: android_package_test.py"""
import struct
import tempfile
import unittest
import zipfile
from pathlib import Path

import android_package as package

MANIFEST = '[workspace.package]\nversion = "0.1.18"\n'
CERTIFICATE = "ab" * 32


def elf(*headers: tuple[int, int, int, int]) -> bytes:
    head = b"\x7fELF\x02\x01\x01" + bytes(9) + struct.pack("<HHIQQQIHHHHHH", 3, 183, 1, 0, 64, 0, 0, 64, 56, len(headers), 0, 0, 0)
    body = b"".join(
        struct.pack("<IIQQQQQQ", kind, 4, 0, address, address, memory, memory, alignment)
        for kind, address, memory, alignment in headers
    )
    return head + body


ALIGNED = elf((package.PT_LOAD, 0, 0x9000, 0x4000))


def badging(code: str = "118", permissions: set[str] = package.PERMISSIONS, tail: str = "") -> str:
    lines = [f"package: name='{package.PACKAGE}' versionCode='{code}' versionName='0.1.18' compileSdkVersion='37'"]
    lines += [f"uses-permission: name='{permission}'" for permission in sorted(permissions)]
    return "\n".join([*lines, tail])


class NativeLibraries(unittest.TestCase):
    def problems(self, files: dict[str, bytes], shift: int = 0, suffix: str = ".apk") -> list[str]:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, f"bonk{suffix}")
            with zipfile.ZipFile(path, "w") as archive:
                for name, content in files.items():
                    entry = zipfile.ZipInfo(name)
                    position = archive.fp.tell() + 30 + len(name)
                    entry.extra = bytes(-position % package.PAGE + shift)
                    archive.writestr(entry, content)
            return package.native_problems(path, {"arm64-v8a"})

    def test_an_aligned_library_passes(self):
        self.assertEqual(self.problems({"lib/arm64-v8a/libbonk_android.so": ALIGNED}), [])

    def test_a_segment_on_4_kib_is_refused(self):
        found = self.problems({"lib/arm64-v8a/libbonk_android.so": elf((package.PT_LOAD, 0, 0x9000, 0x1000))})
        self.assertEqual(found, ["lib/arm64-v8a/libbonk_android.so: segment at 0x0 aligned on 4096 bytes"])

    def test_a_library_off_the_boundary_is_refused_in_an_apk_only(self):
        files = {"lib/arm64-v8a/libbonk_android.so": ALIGNED}
        self.assertEqual(len(self.problems(files, shift=4)), 1)
        self.assertEqual(self.problems({f"base/{name}": content for name, content in files.items()}, 4, ".aab"), [])

    def test_an_abi_without_the_library_of_bonk_is_refused(self):
        found = self.problems({"lib/arm64-v8a/libbonk_android.so": ALIGNED, "lib/x86/libother.so": ALIGNED})
        self.assertEqual(found, ["ABIs ['arm64-v8a', 'x86'] instead of ['arm64-v8a']", "x86: libbonk_android.so missing"])

    def test_a_package_without_library_is_refused(self):
        self.assertEqual(self.problems({"classes.dex": b""}), ["ABIs [] instead of ['arm64-v8a']"])


class Relocations(unittest.TestCase):
    def test_a_page_shared_with_writable_data_is_refused(self):
        load, relro = (package.PT_LOAD, 0xDFAF0, 0x4510, 0x4000), (package.PT_GNU_RELRO, 0xDFAF0, 0x1510, 1)
        self.assertEqual(len(package.elf_problems(elf(load, relro))), 1)

    def test_a_segment_of_their_own_passes(self):
        load, relro = (package.PT_LOAD, 0x4680, 0x980, 0x4000), (package.PT_GNU_RELRO, 0x4680, 0x980, 1)
        self.assertEqual(package.elf_problems(elf(load, relro)), [])

    def test_a_file_that_is_no_library_is_refused(self):
        self.assertEqual(package.elf_problems(b"text"), ["not a 64-bit little-endian ELF file"])
        self.assertEqual(len(package.elf_problems(ALIGNED[:70])), 1)


class Identity(unittest.TestCase):
    def test_the_package_of_bonk_passes(self):
        self.assertEqual(package.identity_problems(badging(), MANIFEST), [])

    def test_another_version_is_refused(self):
        self.assertEqual(package.identity_problems(badging("117"), MANIFEST), ["versionCode is 117 instead of 118"])

    def test_a_permission_more_or_less_is_refused(self):
        more = badging(permissions=package.PERMISSIONS | {"android.permission.CAMERA"})
        less = badging(permissions=package.PERMISSIONS - {"android.permission.INTERNET"})
        self.assertEqual(package.identity_problems(more, MANIFEST), ["unexpected permission android.permission.CAMERA"])
        self.assertEqual(package.identity_problems(less, MANIFEST), ["missing permission android.permission.INTERNET"])

    def test_a_debuggable_package_is_refused(self):
        self.assertEqual(package.identity_problems(badging(tail="application-debuggable"), MANIFEST), ["debuggable"])

    def test_a_version_that_would_break_the_order_is_refused(self):
        with self.assertRaises(ValueError):
            package.workspace_version('version = "0.1.100"')

    def test_another_certificate_is_refused(self):
        report = f"V3.0 Signer: certificate SHA-256 digest: {CERTIFICATE}\n"
        self.assertEqual(package.certificate_problems(report, CERTIFICATE), [])
        self.assertEqual(len(package.certificate_problems(report, "cd" * 32)), 1)
        self.assertEqual(len(package.certificate_problems("", CERTIFICATE)), 1)


if __name__ == "__main__":
    unittest.main()
