#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
"""Usage: manifests.py <SHA256SUMS> <tag vX.Y.Z> <output directory>"""
import json
import re
import sys
from pathlib import Path

REPO = "FantasmaGlad/Bonk"
DESCRIPTION = "Writes bootable images to USB drives and external disks, with a graphical and a command-line interface."
HOMEBREW_DESCRIPTION = "Writes bootable images to USB drives and burns them to CD, DVD and BD on Linux"
LINUX_DESCRIPTION = "Writes bootable images to USB drives and external disks and burns them to CD, DVD and BD"
DESCRIPTION_FR = "Écrit des images amorçables sur clés USB et disques externes, avec une interface graphique et une ligne de commande."
LICENSE = "MIT"


def read_sums(path: Path) -> dict[str, str]:
    """Archive name to SHA-256."""
    sums = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.fullmatch(r"([0-9a-f]{64}) [ *](\S+)", line.strip())
        if m:
            sums[m.group(2)] = m.group(1)
    return sums


class Release:
    def __init__(self, sums: dict[str, str], tag: str):
        self.tag = tag
        self.version = tag.removeprefix("v")
        self.sums = sums

    def archive(self, name: str, package: str = "bonk") -> str:
        ext = "zip" if name.startswith("windows") else "tar.gz"
        return f"{package}-{self.version}-{name}.{ext}"

    def url(self, name: str, package: str = "bonk", channel: str | None = None) -> str:
        if channel:
            return f"https://packages.bonk-os.app/dl/{channel}/{self.tag}/{self.archive(name, package)}"
        return f"https://github.com/{REPO}/releases/download/{self.tag}/{self.archive(name, package)}"

    def sha(self, name: str, package: str = "bonk") -> str:
        archive = self.archive(name, package)
        if archive not in self.sums:
            raise SystemExit(f"archive missing from SHA256SUMS: {archive}")
        return self.sums[archive]


def scoop(r: Release) -> str:
    def entry(name: str) -> dict:
        return {"url": r.url(name, channel="scoop"), "hash": r.sha(name), "extract_dir": f"bonk-{r.version}-{name}"}

    manifest = {
        "version": r.version,
        "description": DESCRIPTION,
        "homepage": "https://bonk-os.app",
        "license": LICENSE,
        "architecture": {
            "64bit": entry("windows-x86_64"),
            "arm64": entry("windows-aarch64"),
            "32bit": entry("windows-i686"),
        },
        "bin": "bonk.exe",
        "checkver": "github",
    }
    return json.dumps(manifest, indent=2) + "\n"


HOMEBREW_CLI_DESCRIPTION = "Writes bootable images to USB drives and burns discs on Linux, command line only"


def homebrew(r: Release, package: str = "bonk") -> str:
    """`package`: `bonk` (window and command line) or `bonk-cli` (command line only)."""
    cli = package == "bonk-cli"

    def block(name: str) -> str:
        return f'      url "{r.url(name, package, "homebrew")}"\n      sha256 "{r.sha(name, package)}"\n'

    return f'''class {"BonkCli" if cli else "Bonk"} < Formula
  desc "{HOMEBREW_CLI_DESCRIPTION if cli else HOMEBREW_DESCRIPTION}"
  homepage "https://bonk-os.app"
  version "{r.version}"
  license "{LICENSE}"

  conflicts_with "{"bonk" if cli else "bonk-cli"}", because: "both install the bonk command"

  on_macos do
    depends_on macos: :monterey
    on_arm do
{block("macos-aarch64")}    end
    on_intel do
{block("macos-x86_64")}    end
  end

  on_linux do
    on_arm do
{block("linux-aarch64")}    end
    on_intel do
{block("linux-x86_64")}    end
  end

  def install
    bin.install "bonk"
    doc.install "LICENSE", "THIRD-PARTY-NOTICES.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/bonk --version")
  end
end
'''


AUR_CONFLICTS = "'bonk' 'bonk-bin' 'bonk-cli-bin'"


def aur(r: Release, package: str) -> str:
    """`package`: `bonk` (window and command line) or `bonk-cli` (command line only, static)."""
    cli = package == "bonk-cli"
    name = "bonkos-cli-bin" if cli else "bonkos-bin"
    other = "bonkos-bin" if cli else "bonkos-cli-bin"
    interfaces = "command line only" if cli else "with a graphical and a command-line interface"
    description = f"{LINUX_DESCRIPTION}, {interfaces}."

    def source(arch: str, archive: str) -> str:
        return f'source_{arch}=("{r.url(archive, package)}")\nsha256sums_{arch}=("{r.sha(archive, package)}")\n'

    return f'''# Maintainer: FantasmaGlad
pkgname={name}
pkgver={r.version}
pkgrel=1
pkgdesc="{description}"
arch=('x86_64' 'aarch64')
url="https://bonk-os.app"
license=('{LICENSE}')
# Built and stripped by the release: no debug package to split off.
options=('!debug')
provides=('bonkos')
conflicts=({AUR_CONFLICTS} '{other}')
{source("x86_64", "linux-x86_64")}{source("aarch64", "linux-aarch64")}
package() {{
  install -Dm755 "$srcdir/{package}-$pkgver-linux-$CARCH/bonk" "$pkgdir/usr/bin/bonk"
  cd "$srcdir/{package}-$pkgver-linux-$CARCH"
  install -Dm644 -t "$pkgdir/usr/share/licenses/$pkgname" LICENSE THIRD-PARTY-NOTICES.txt
}}
'''


GENTOO_ARCHES = {"amd64": "amd64", "arm64": "arm64", "riscv": "riscv64", "x86": "i386"}


def ebuild_install(cli: bool) -> str:
    desktop = "" if cli else "\tinsinto /usr/share\n\tdoins -r usr/share/applications usr/share/icons usr/share/metainfo\n"
    package = "bonk-cli" if cli else "bonk"
    return f"""src_install() {{
	dobin usr/bin/bonk
	dodoc usr/share/doc/{package}/THIRD-PARTY-NOTICES.txt
{desktop}	gunzip usr/share/man/man1/*.gz || die
	doman usr/share/man/man1/*.1
	dobashcomp usr/share/bash-completion/completions/bonk
	dozshcomp usr/share/zsh/vendor-completions/_bonk
	dofishcomp usr/share/fish/vendor_completions.d/bonk.fish
}}
"""


def ebuild(package: str) -> str:
    """`package`: `bonk` or `bonk-cli`; the version comes from the file name, as Portage reads it."""
    cli = package == "bonk-cli"
    sources = "".join(
        f"\t{arch}? ( ${{RELEASE}}/{package}_${{PV}}-1_{deb}.deb )\n" for arch, deb in GENTOO_ARCHES.items()
    )
    keywords = " ".join(f"~{arch}" for arch in GENTOO_ARCHES)
    summary = "command line only" if cli else "window and command line"
    eclasses = "optfeature shell-completion unpacker" if cli else "optfeature shell-completion unpacker xdg"
    depend = "\t!sys-apps/bonk\n\t!sys-apps/bonk-bin\n" if cli else "\tsys-libs/glibc\n\t!sys-apps/bonk\n\t!sys-apps/bonk-cli-bin\n"
    refresh = "" if cli else "\txdg_pkg_postinst\n"
    return f"""# Copyright 2026 FantasmaGlad
# Distributed under the terms of the Bonk View-Only License

EAPI=8

inherit {eclasses}

DESCRIPTION="Writes bootable images to USB drives and burns discs, {summary}"
HOMEPAGE="https://bonk-os.app"
RELEASE="https://packages.bonk-os.app/dl/gentoo/v${{PV}}"
SRC_URI="
{sources}"
S="${{WORKDIR}}"

LICENSE="{LICENSE}"
SLOT="0"
KEYWORDS="-* {keywords}"
IUSE="cpu_flags_x86_sse2"
REQUIRED_USE="x86? ( cpu_flags_x86_sse2 )"
RESTRICT="strip"

RDEPEND="
{depend}"

QA_PREBUILT="usr/bin/bonk"

{ebuild_install(cli)}
pkg_postinst() {{
{refresh}	optfeature "writing without root" "sys-fs/udisks sys-auth/polkit"
}}
"""


WINGET_SCHEMA = "1.12.0"


def schema(kind: str) -> str:
    """winget-pkgs validation rejects a manifest without this header."""
    url = f"https://aka.ms/winget-manifest.{kind}.{WINGET_SCHEMA}.schema.json"
    return f"# yaml-language-server: $schema={url}\n\n"


def winget(r: Release) -> dict[str, str]:
    ident = "FantasmaGlad.Bonk"
    header = f"PackageIdentifier: {ident}\nPackageVersion: {r.version}\n"
    footer = f"ManifestVersion: {WINGET_SCHEMA}\n"
    details = (
        "PublisherUrl: https://github.com/FantasmaGlad\nPackageName: Bonk\nPackageUrl: https://bonk-os.app\n"
        f"License: {LICENSE}\nLicenseUrl: https://github.com/{REPO}/blob/main/LICENSE\n"
    )

    def installer(arch: str, name: str) -> str:
        return (
            f"  - Architecture: {arch}\n"
            f"    InstallerUrl: {r.url(name)}\n"
            f"    InstallerSha256: {r.sha(name).upper()}\n"
            "    NestedInstallerFiles:\n"
            f"      - RelativeFilePath: bonk-{r.version}-{name}\\bonk.exe\n"
            "        PortableCommandAlias: bonk\n"
        )

    return {
        f"{ident}.yaml": schema("version") + header + "DefaultLocale: en-US\nManifestType: version\n" + footer,
        f"{ident}.installer.yaml": schema("installer")
        + header
        + "InstallerType: zip\nNestedInstallerType: portable\nInstallers:\n"
        + installer("x64", "windows-x86_64")
        + installer("arm64", "windows-aarch64")
        + installer("x86", "windows-i686")
        + "ManifestType: installer\n"
        + footer,
        f"{ident}.locale.en-US.yaml": schema("defaultLocale")
        + header
        + "PackageLocale: en-US\nPublisher: FantasmaGlad\n"
        + details
        + f"ShortDescription: {DESCRIPTION}\n"
        + "ManifestType: defaultLocale\n"
        + footer,
        f"{ident}.locale.fr-FR.yaml": schema("locale")
        + header
        + "PackageLocale: fr-FR\nPublisher: FantasmaGlad\n"
        + details
        + f"ShortDescription: {DESCRIPTION_FR}\n"
        + "ManifestType: locale\n"
        + footer,
    }


def main() -> None:
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    sums, tag, output = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise SystemExit(f"unexpected tag: {tag}")
    r = Release(read_sums(sums), tag)
    output.mkdir(parents=True, exist_ok=True)
    (output / "bonk.json").write_text(scoop(r), encoding="utf-8")
    (output / "bonk.rb").write_text(homebrew(r), encoding="utf-8")
    (output / "bonk-cli.rb").write_text(homebrew(r, "bonk-cli"), encoding="utf-8")
    (output / "bonkos-bin.PKGBUILD").write_text(aur(r, "bonk"), encoding="utf-8")
    (output / "bonkos-cli-bin.PKGBUILD").write_text(aur(r, "bonk-cli"), encoding="utf-8")
    for package in ("bonk", "bonk-cli"):
        (output / f"{package}-bin-{r.version}.ebuild").write_text(ebuild(package), encoding="utf-8")
    for name, content in winget(r).items():
        (output / name).write_text(content, encoding="utf-8")
    print(f"manifests written to {output}")


if __name__ == "__main__":
    main()
