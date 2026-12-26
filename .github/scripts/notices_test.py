#!/usr/bin/env python3
import tempfile
import unittest
from pathlib import Path

import notices

PAGE = """
<h2>In-tree files</h2><p><b>License:</b> Apache-2.0 OR MIT</p>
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
        self.assertEqual({entry["name"] for entry in notices.shipped(metadata, "app")}, {"used", "deep"})
        with self.assertRaisesRegex(ValueError, "used: not a package of the workspace"):
            notices.shipped(metadata, "used")

    def test_every_license_file_of_a_crate_is_taken(self):
        for name in ("LICENSE-MIT", "LICENCE.txt", "COPYING", "NOTICE", "UNLICENSE", "licenses.rs", "README.md"):
            self.write(f"used/{name}", name)
        found = list(notices.crate_notices([crate("used", self.root)]))
        self.assertEqual(found, [("used 1.0.0", name) for name in ("COPYING", "LICENCE.txt", "LICENSE-MIT", "NOTICE", "UNLICENSE")])

    def test_a_crate_without_a_text_needs_a_supplied_one(self):
        self.write("jni/README.md", "")
        self.assertEqual(len(list(notices.crate_notices([crate("jni", self.root)]))), 2)
        self.write("used/README.md", "")
        with self.assertRaisesRegex(ValueError, r"used 1\.0\.0 \(MIT\): no license text"):
            list(notices.crate_notices([crate("used", self.root)]))

    def test_the_standard_library_gives_its_texts_and_those_it_links(self):
        for name in ("MIT", "Apache-2.0", "GPL-2.0-only"):
            self.write(f"licenses/{name}.txt", name)
        found = list(notices.library_notices(PAGE, self.root / "licenses", {"std", "lib_c"}))
        own = [("Rust standard library", "Apache-2.0"), ("Rust standard library", "MIT")]
        self.assertEqual(found, [*own, ("lib-c 0.2.1+wasi", '\nMIT "AS IS"\n'), ("lib-c 0.2.1+wasi", "APACHE")])
        with self.assertRaisesRegex(ValueError, r"other 1\.0\.0, in the Rust standard library: no license text"):
            list(notices.library_notices(PAGE, self.root / "licenses", {"other"}))
        with self.assertRaisesRegex(ValueError, "unknown layout"):
            list(notices.library_notices(PAGE.replace("<h2 id", "<h2 name"), self.root / "licenses", {"std"}))

    def test_the_linked_crates_come_from_the_toolchain(self):
        self.write("lib/rustlib/here/lib/libaddr2line-0a1b.rlib", "")
        self.write("lib/rustlib/here/lib/libstd-0a1b.so", "")
        self.write("lib/rustlib/there/lib/libmemchr-0a1b.rlib", "")
        self.assertEqual(notices.linked_crates(self.root, ["here"]), {"addr2line"})
        with self.assertRaisesRegex(ValueError, "no standard library"):
            notices.linked_crates(self.root, ["elsewhere"])

    def test_maven_components_name_their_file(self):
        text = self.write("a b.txt", "APACHE")
        listing = self.write("list", f"group:name:1.0 {text}\n")
        self.assertEqual(list(notices.maven_notices(listing)), [("group:name:1.0", "APACHE")])

    def test_a_text_is_written_once_with_all_its_owners(self):
        text = notices.document([("b 1", "One\ntwo\n"), ("a 1", "One  two"), ("c 1", "Three")])
        self.assertEqual(text.count("One"), 1)
        self.assertIn("\na 1\nb 1\n", text)
        self.assertLess(text.index("a 1"), text.index("c 1"))
        with self.assertRaisesRegex(ValueError, "c 1: empty license text"):
            notices.document([("c 1", " \n")])


if __name__ == "__main__":
    unittest.main()
