# Licensing

Bonk is under the [MIT license](../LICENSE). This page says how the project declares it, and how it treats the software of others.

## Source files

Each source file opens with its SPDX license identifier and its copyright. `REUSE.toml` covers the files that cannot hold a comment, and the few that come from elsewhere: the Gradle wrapper (Apache-2.0) and the Fira Mono font (OFL-1.1). The logos of `docs/icons`, which name other projects, stay under the terms of their owners. The texts are in `LICENSES/`. The repository follows version 3.3 of the [REUSE specification](https://reuse.software/spec-3.3/), and a pull request that breaks it is refused.

## Third-party software

| Place | Content |
|---|---|
| `THIRD-PARTY-NOTICES.txt`, in every archive and package | the list of what the program includes, then each license, in full |
| `bonk licenses`, and the settings of the Android application | the same text |
| `bonk.cdx.zip`, in each release | one CycloneDX SBOM for each build, with the license of every component |

The document is written by the build that makes the program. The build stops when a component has no license text, or when the text on file was read for another version.

## Accepted licenses

`.cargo/deny.toml` lists them: MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, MPL-2.0, CC0-1.0, 0BSD and BSL-1.0. A dependency under another license fails the check of its pull request. It is replaced, or the license is discussed in that pull request before the list changes. A license that would extend its terms to the code of Bonk is refused.

GRUB, which a vault installs, is under the GPL. It is a separate program: the catalog serves it with its sources, and no package of Bonk holds it.

## Reports

A missing or wrong attribution is a defect. Report it in an [issue](https://github.com/FantasmaGlad/Bonk/issues) or to `support@bonk-os.app`. It is corrected before the next release.
