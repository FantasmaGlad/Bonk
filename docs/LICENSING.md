# Licensing

Bonk is under the [MIT license](../LICENSE), the files of its logo included; the use of its name and its logo as a mark is reserved, as [TRADEMARK.md](TRADEMARK.md) says. This page says how the project declares it, and how it treats the software of others.

## Source files

Each source file opens with its SPDX license identifier and its copyright. `REUSE.toml` names every other file, and the texts of the licenses are in `LICENSES/`. The repository follows version 3.3 of the [REUSE specification](https://reuse.software/spec-3.3/): the check of each pull request refuses a file whose license is not stated.

Some files come from elsewhere:

| File | License |
|---|---|
| Gradle wrapper | Apache-2.0 |
| Fira Mono font, and the texts of the other fonts | OFL-1.1 |
| Code of conduct, adapted from the Contributor Covenant 2.1 | CC-BY-4.0 |
| Logos of other projects, also seen in the screenshots | the terms of their owners |
| Up-case table of exFAT, public key of Arch Linux ARM | the terms of their owners |

## Third-party software

| Place | Content |
|---|---|
| `THIRD-PARTY-NOTICES.txt`, in every archive and package | the list of what the program includes, then each license, in full |
| `bonk licenses`, and the settings of the Android application | the same text |
| `bonk.cdx.zip`, in each release | one CycloneDX SBOM for each build, with the license of every component |

The document is written by the build that makes the program. The build stops when a component has no license text, or when the text on file was read for another version.

## Accepted licenses

`.cargo/deny.toml` lists them: MIT, Apache-2.0 (also with the LLVM exception), BSD, ISC, Zlib, Unicode, MPL-2.0, CC0-1.0, 0BSD and BSL-1.0. A dependency under another license fails the check of its pull request. It is replaced, or the license is discussed in that pull request before the list changes. A license that would extend its terms to the code of Bonk is refused.

GRUB, which a vault installs, is under the GPL. It is a separate program: the catalog serves it with its sources, and no package of Bonk holds it.

## Reports

A missing or wrong attribution is a defect. Report it in an [issue](https://github.com/FantasmaGlad/Bonk/issues) or to `support@bonk-os.app`. It is corrected before the next release.
