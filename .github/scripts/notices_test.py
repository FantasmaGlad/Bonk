#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
import argparse
import contextlib
import hashlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import notices

PAGE = """
<h2>In-tree files</h2>
<p><b>File/Directory:</b> <code>.</code></p>
<p><b>License:</b> Apache-2.0 OR MIT</p>
<p><b>Copyright:</b> The Rust Project</p>
<h2 id="out-of-tree-dependencies">Out-of-tree dependencies</h2>
<h3>\N{PACKAGE} lib-c-0.2.1+wasi</h3><pre>\nMIT &#34;AS IS&#34;\n</pre><pre>APACHE</pre>
<h3>\N{PACKAGE} other-1.0.0</h3>
"""


def crate(name: str, folder: Path, source: str | None = "registry", kind: str = "lib") -> dict:
    return {
        "id": name,
        "name": name,
        "version": "1.0.0",
        "license": "MIT",
        "source": source,
        "manifest_path": str(folder / name / "Cargo.toml"),
        "targets": [{"kind": [kind]}],
    }


def node(name: str, **dependencies: str | None) -> dict:
    return {"id": name, "deps": [{"pkg": dep, "dep_kinds": [{"kind": kind}]} for dep, kind in dependencies.items()]}


class NoticesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.supplied = self.root / "supplied"
        replaced = mock.patch.object(notices, "SUPPLIED", self.supplied)
        replaced.start()
        self.addCleanup(replaced.stop)

    def write(self, name: str, content: str) -> Path:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        return path

    def test_only_the_crates_that_are_shipped_are_named(self):
        packages = [crate("app", self.root, None), crate("inner", self.root, None), crate("derive", self.root, kind="proc-macro")]
        packages += [crate(name, self.root) for name in ("used", "deep", "built", "tested", "quoted")]
        nodes = [node("app", inner=None, derive=None, built="build", tested="dev"), node("inner", used=None), node("used", deep=None)]
        nodes += [node("derive", quoted=None), node("deep"), node("built"), node("tested"), node("quoted")]
        metadata = {"packages": packages, "resolve": {"nodes": nodes}}
        others, own = notices.shipped(metadata, "app")
        self.assertEqual({entry["name"] for entry in others}, {"used", "deep"})
        self.assertEqual({entry["name"] for entry in own}, {"app", "inner"})
        with self.assertRaisesRegex(ValueError, "used: not a package of the workspace"):
            notices.shipped(metadata, "used")

    def test_every_license_file_of_a_crate_is_taken(self):
        for name in ("LICENSE-MIT", "LICENCE.txt", "COPYING", "NOTICE", "UNLICENSE", "licenses.rs", "copying.rs", "README.md"):
            self.write(f"used/{name}", name)
        found = list(notices.crate_notices([crate("used", self.root)]))
        self.assertEqual(found, [("used 1.0.0", name) for name in ("COPYING", "LICENCE.txt", "LICENSE-MIT", "NOTICE", "UNLICENSE")])
        self.write("used/third_party/fiat/LICENSE", "FIAT")
        self.assertIn(("used 1.0.0", "FIAT"), notices.crate_notices([crate("used", self.root)]))

    def test_a_crate_without_a_text_needs_a_supplied_one(self):
        self.write("used/README.md", "")
        self.write("supplied/project/LICENSE", "MIT")
        self.write("supplied/project/crates", "used 0.9.0\n")
        with self.assertRaisesRegex(ValueError, r"used 1\.0\.0 \(MIT\): no license text"):
            list(notices.crate_notices([crate("used", self.root)]))
        self.write("supplied/project/crates", "used 0.9.0\nused 1.0.0\n")
        self.assertEqual(list(notices.crate_notices([crate("used", self.root)])), [("used 1.0.0", "MIT")])
        self.write("supplied/twin/crates", "used 1.0.0\n")
        with self.assertRaisesRegex(ValueError, r"used 1\.0\.0: supplied twice"):
            list(notices.crate_notices([crate("used", self.root)]))

    def test_a_text_in_a_subfolder_does_not_stand_for_that_of_the_crate(self):
        self.write("used/src/layout/DRUID_LICENSE", "DRUID")
        self.write("used/src/new_license.rs", "CODE")
        with self.assertRaisesRegex(ValueError, "used 1.0.0"):
            list(notices.crate_notices([crate("used", self.root)]))
        self.write("supplied/project/LICENSE", "MIT")
        self.write("supplied/project/crates", "used 1.0.0\n")
        self.assertEqual(list(notices.crate_notices([crate("used", self.root)])), [("used 1.0.0", "MIT"), ("used 1.0.0", "DRUID")])

    def test_a_font_that_a_crate_puts_in_the_executable_needs_its_text(self):
        self.write("used/LICENSE", "MIT")
        self.write("used/examples/demo.rs", 'include_bytes!("Other.ttf")')
        self.write("used/src/text.rs", 'const FONT: &[u8] = include_bytes!(\n    "../fonts/Sans.ttf"\n);\n/// include_bytes!("Example.ttf")\n')
        with self.assertRaisesRegex(ValueError, "Sans.ttf, a font in used 1.0.0: no license text"):
            list(notices.crate_notices([crate("used", self.root)]))
        self.write("used/fonts/Sans.ttf", "FONT")
        self.write("supplied/fonts/Sans.ttf/OFL.txt", "OFL")
        self.write("supplied/fonts/Sans.ttf/sha256", hashlib.sha256(b"OLD").hexdigest() + "\n")
        with self.assertRaisesRegex(ValueError, "Sans.ttf, a font in used 1.0.0: another file"):
            list(notices.crate_notices([crate("used", self.root)]))
        self.write("supplied/fonts/Sans.ttf/sha256", hashlib.sha256(b"FONT").hexdigest() + "\n")
        self.assertEqual(list(notices.crate_notices([crate("used", self.root)])), [("used 1.0.0", "MIT"), ("Sans.ttf", "OFL")])

    def test_a_file_of_others_kept_in_the_workspace_is_named(self):
        self.write("app/src/main.rs", "")
        self.write("app/assets/fonts/OFL.txt", "FONT")
        self.write("app/assets/fonts/Mono.ttf", "")
        self.assertEqual(list(notices.kept_notices([crate("app", self.root, None)])), [("Mono.ttf", "FONT")])

    def library(self, page: str, *linked: str) -> list[tuple[str, str]]:
        return list(notices.library_notices(page, self.root / "licenses", set(linked)))

    def test_the_standard_library_gives_its_texts_and_those_it_links(self):
        for name in ("MIT", "Apache-2.0", "GPL-2.0-only"):
            self.write(f"licenses/{name}.txt", f"{name}\nCopyright (c) <year> <owner>\nEnd")
        owned = "\nFile/Directory: .\nLicense: Apache-2.0 OR MIT\nCopyright: The Rust Project"
        own = [("Rust standard library", text) for text in (owned, "Apache-2.0\nEnd", "MIT\nEnd")]
        found = self.library(PAGE, "std", "panic_unwind", "lib_c")
        self.assertEqual(found, [*own, ("lib-c 0.2.1+wasi", '\nMIT "AS IS"\n'), ("lib-c 0.2.1+wasi", "APACHE")])

    def test_a_linked_crate_that_the_page_forgets_is_refused(self):
        self.write("licenses/MIT.txt", "MIT")
        self.write("licenses/Apache-2.0.txt", "APACHE")
        for forgotten in ("addr2line", "core_maths"):
            with self.assertRaisesRegex(ValueError, f"{forgotten}, in the Rust standard library: no license text"):
                self.library(PAGE, "std", forgotten)
        self.write("supplied/rust-standard-library/addr2line/LICENSE", "LINE")
        self.assertIn(("addr2line (Rust standard library)", "LINE"), self.library(PAGE, "std", "addr2line"))

    def test_a_page_that_cannot_be_read_is_refused(self):
        self.write("licenses/MIT.txt", "MIT")
        self.write("licenses/Apache-2.0.txt", "APACHE")
        with self.assertRaisesRegex(FileNotFoundError, "ISC.txt"):
            self.library(PAGE.replace("OR MIT", "OR (MIT AND ISC)"), "std")
        for page, problem in (
            (PAGE.replace("<h2 id", "<h2 name"), "unknown layout"),
            (PAGE.replace("<b>License:</b>", "<b>Terms:</b>"), "no license in the notices"),
            (PAGE.replace("other-1.0.0", "other"), "unknown crate of the Rust standard library: .*other"),
            (PAGE, r"other 1\.0\.0, in the Rust standard library: no license text"),
        ):
            with self.assertRaisesRegex(ValueError, problem):
                self.library(page, "other")

    def test_the_linked_crates_come_from_the_toolchain(self):
        self.write("lib/rustlib/here/lib/libaddr2line-0a1b.rlib", "")
        self.write("lib/rustlib/here/lib/libstd-0a1b.so", "")
        self.write("lib/rustlib/there/lib/libmemchr-0a1b.rlib", "")
        self.assertEqual(notices.linked_crates(self.root, ["here"]), {"addr2line"})
        self.assertEqual(notices.linked_crates(self.root, ["here", "there"]), {"addr2line", "memchr"})
        with self.assertRaisesRegex(ValueError, "no standard library"):
            notices.linked_crates(self.root, ["elsewhere"])

    def test_maven_components_name_their_file(self):
        text = self.write("a b.txt", "APACHE")
        listing = self.write("list", f"group:name:1.0 {text}\n")
        self.assertEqual(list(notices.maven_notices(listing)), [("group:name:1.0", "APACHE")])

    def test_a_text_is_written_once_with_all_its_owners(self):
        text = notices.document([("b 1", "One\ntwo\n"), ("a 1", "One  two"), ("c 1", "Three")])
        self.assertEqual(text.count("One"), 1)
        self.assertEqual(text.split("\n\n")[1], "a 1\nb 1\nc 1")
        self.assertIn("=\na 1\nb 1\n\nOne  two\n", text)
        with self.assertRaisesRegex(ValueError, "c 1: empty license text"):
            notices.document([("c 1", " \n")])

    def test_the_document_does_not_depend_on_the_order_of_its_sources(self):
        found = [("b 1", "One\r\ntwo"), ("a 1", "One  two"), ("a 1", "One two"), ("c 1", "Three")]
        text = notices.document(found)
        self.assertEqual(notices.document(found[::-1]), text)
        self.assertNotIn("\r", notices.document(found[:1]))

    def run_main(self, *arguments: str) -> tuple[int, str]:
        metadata = {"packages": [crate("app", self.root, None), crate("used", self.root)], "resolve": {"nodes": [node("app", used=None), node("used")]}}
        alone = {"packages": [crate("app", self.root, None)], "resolve": {"nodes": [node("app")]}}
        answers = {"--print": str(self.root), "here": json.dumps(metadata), "there": json.dumps(alone)}
        errors = io.StringIO()
        with mock.patch.object(notices, "output_of", lambda *command: next(answers[word] for word in command if word in answers)), contextlib.redirect_stderr(errors):
            return notices.main(["app", str(self.root / "out/notices.txt"), "--target", "here", "--target", "there", *arguments]), errors.getvalue()

    def test_the_command_writes_every_source_or_fails(self):
        self.write("used/LICENSE", "USED")
        self.write("app/assets/OFL.txt", "FONT")
        self.write("app/assets/Mono.ttf", "")
        self.write("lib/rustlib/here/lib/libstd-0a1b.rlib", "")
        self.write("share/doc/rust/COPYRIGHT-library.html", PAGE)
        self.write("share/doc/rust/licenses/MIT.txt", "MIT")
        self.write("share/doc/rust/licenses/Apache-2.0.txt", "APACHE")
        listing = self.write("list", f"group:name:1.0 {self.write('maven.txt', 'MAVEN')}\n")
        self.assertEqual(self.run_main("--maven", str(listing), "--also", "zig", str(self.write("zig.txt", "ZIG"))), (0, ""))
        text = (self.root / "out/notices.txt").read_text(encoding="utf-8")
        for expected in ("used 1.0.0\n\nUSED", "Rust standard library\n\nMIT", "group:name:1.0\n\nMAVEN", "zig\n\nZIG", "Mono.ttf\n\nFONT"):
            self.assertIn(expected, text)
        self.assertEqual(self.run_main("--library", "elsewhere"), (1, "ERROR no standard library for these targets\n"))
        (self.root / "used/LICENSE").unlink()
        self.assertEqual(self.run_main(), (1, "ERROR used 1.0.0 (MIT): no license text\n"))

    def test_the_crates_are_asked_for_the_package_and_its_features(self):
        with mock.patch.object(notices, "output_of", return_value="{}") as asked:
            notices.metadata_of("bonk", "here", ["--no-default-features"])
        command = asked.call_args.args
        self.assertEqual(command[command.index("--manifest-path") + 1], "crates/bonk/Cargo.toml")
        self.assertEqual(command[-3:], ("--filter-platform", "here", "--no-default-features"))
        options = {"package": "bonk", "target": ["here"], "library": None, "also": [], "maven": None}
        for windowless, features in ((True, ["--no-default-features"]), (False, [])):
            with mock.patch.object(notices, "metadata_of", side_effect=ValueError) as asked, self.assertRaises(ValueError):
                notices.package_notices(argparse.Namespace(no_default_features=windowless, **options))
            asked.assert_called_once_with("bonk", "here", features)

    def test_the_check_reads_every_target_with_its_options(self):
        asked = []

        def answer(*command: str) -> str:
            asked.append(command[-2:])
            return json.dumps({"packages": [crate("bonk", self.root, None), crate("used", self.root)], "resolve": {"nodes": [node("bonk", used=None), node("used")]}})

        self.write(".github/targets.json", json.dumps([{"name": "a", "target": "here"}, {"name": "b", "target": "there", "options": "--no-default-features"}]))
        self.write("used/LICENSE", "USED")
        output = io.StringIO()
        with mock.patch.object(notices, "output_of", answer), mock.patch.object(notices, "ROOT", self.root), contextlib.redirect_stdout(output):
            self.assertEqual(notices.main(["--check"]), 0)
            (self.root / "used/LICENSE").unlink()
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(notices.main(["--check"]), 1)
        self.assertEqual(asked[:2], [("--filter-platform", "here"), ("there", "--no-default-features")])
        self.assertEqual(output.getvalue(), "OK a: 1 crates\nOK b: 1 crates\n")


if __name__ == "__main__":
    unittest.main()
