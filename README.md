<p align="center">
  <img src="crates/bonk/assets/icons/256x256/bonk.png" width="160" height="160" alt="Bonk">
</p>

<h1 align="center">Bonk</h1>

<p align="center">
  <b>Write bootable images to USB drives, and burn them to CD, DVD and BD on Linux and Android. One binary, command line and window, zero telemetry.</b>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><b>Downloads</b></a>,
  <a href="https://bonk-os.app"><b>Website</b></a>,
  <a href="https://bonk-os.app/commands/"><b>Commands</b></a>,
  <a href="docs/README.fr.md"><b>Français</b></a>
</p>

<p align="center">
  <img src="docs/icons/gitlab.svg" width="16" height="16" valign="middle" alt="GitLab">&nbsp;Backup copy: <a href="https://gitlab.com/FantasmaGlad/Bonk">GitLab</a>, <a href="https://gitlab.com/FantasmaGlad/Bonk/-/releases">releases</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><img src="https://img.shields.io/github/v/release/FantasmaGlad/Bonk?label=Release&color=brightgreen" alt="Release"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FFantasmaGlad%2Fbonk-packages%2Fcounters%2Freleases.json" alt="Downloads"></a>
  <a href="https://www.bestpractices.dev/projects/17225"><img src="https://www.bestpractices.dev/projects/17225/badge" alt="OpenSSF Best Practices"></a>
  <img src="https://img.shields.io/badge/CLI-GUI-lightgrey" alt="CLI and GUI">
  <img src="https://img.shields.io/badge/Platforms-Linux%20%7C%20FreeBSD%20%7C%20Windows%20%7C%20macOS%20%7C%20Android-success" alt="Platforms: Linux, FreeBSD, Windows, macOS, Android">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://bonk-os.app/screenshots/drive-dark.png">
    <img src="https://bonk-os.app/screenshots/drive-light.png" width="720" alt="The Bonk window: a USB drive is selected, an Ubuntu image is chosen, ready to write">
  </picture>
</p>

## What it does

Bonk checks an image, writes it to the drive, then reads the drive back and compares. The system disk of the computer is never offered or written, and the identity of the drive is checked again right before the write.

The [catalog](https://bonk-os.app/images/) is signed. An image Bonk downloads comes from the address its publisher gives and is checked against its hash; for the others, such as Windows, the catalog links the page of the publisher. Bonk also writes a local file, raw, compressed, or a virtual machine disk.

A Windows ISO becomes a drive that starts in UEFI, and in BIOS for x86 and x86_64. A [vault](https://bonk-os.app/docs/#vault) holds several ISO images on one drive and offers them in a menu.

`bonk verify` compares a drive or a disc with the image written to it as is, `bonk backup` copies a drive or a disc to a file, and `bonk format` returns a drive to storage. The commands that read or write a drive have a JSON output for scripts.

The network serves the catalog and the downloads asked for, directly, through a proxy or through Tor. An unreachable proxy or Tor stops the download and never falls back to a direct connection.

The [guide](https://bonk-os.app/docs/) shows how to use Bonk; the [commands](https://bonk-os.app/commands/) page lists every option.

## Download

Bonk with its window and the `bonk` command; on Android, the app. On macOS, the `.dmg` holds the window app, the command line comes from Homebrew or the script; allow Bonk to access removable volumes when the system asks.

| Platform | x86 | x86_64 | ARM64 | RISC-V |
| :--- | :--- | :--- | :--- | :--- |
| <img src="docs/icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**Debian,&nbsp;Ubuntu,&nbsp;Mint** | [`.deb`](https://packages.bonk-os.app/download/bonk_i386.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_amd64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_arm64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_riscv64.deb) |
| <img src="docs/icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**Fedora,&nbsp;RHEL,&nbsp;openSUSE** | [`.rpm`](https://packages.bonk-os.app/download/bonk.i686.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.aarch64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.riscv64.rpm) |
| <img src="docs/icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**Arch,&nbsp;Manjaro** | [`.pkg`](https://packages.bonk-os.app/download/bonk-pentium4.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-x86_64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-aarch64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-riscv64.pkg.tar.zst) |
| <img src="docs/icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Gentoo](https://packages.bonk-os.app/#portage)** | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) |
| <img src="docs/icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Any&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-aarch64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-riscv64.tar.gz) |
| <img src="docs/icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**FreeBSD** | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-i686.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-x86_64.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-aarch64.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-riscv64.pkg) |
| <img src="docs/icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-i686-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-x86_64-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-aarch64-setup.exe) |  |

The x86 `.rpm` is built for openSUSE and the x86 `.pkg` for Arch Linux 32. Linux needs glibc&nbsp;2.17+, 2.27+ on RISC-V; FreeBSD needs FreeBSD&nbsp;14 or later, FreeBSD&nbsp;14 on x86; Windows needs Windows&nbsp;10 or later. The x86 builds need a processor with SSE2.

| macOS | Processor | File | Requires |
| :--- | :--- | :--- | :--- |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Intel** | x86_64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-x86_64.dmg) | macOS&nbsp;12 to 26 |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Apple&nbsp;silicon** | ARM64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-aarch64.dmg) | macOS&nbsp;12 or later |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Universal** | x86_64 and ARM64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-universal.dmg) | macOS&nbsp;12 or later |

On macOS, Bonk is 64-bit: an Intel Mac is x86_64, there is no 32-bit x86 build. Intel Macs run it from macOS&nbsp;12 Monterey to macOS&nbsp;26 Tahoe, the last macOS made for them; Apple silicon Macs from macOS&nbsp;12 Monterey onward. The universal file holds both builds.

| Platform | x86_64 | ARM64 | Requires |
| :--- | :--- | :--- | :--- |
| <img src="docs/icons/android.svg" width="20" height="20" valign="middle" alt="android">&nbsp;**Android** | [`.apk`](https://packages.bonk-os.app/download/bonk-android-x86_64.apk) | [`.apk`](https://packages.bonk-os.app/download/bonk-android-arm64.apk) | Android&nbsp;8+ |

## Command line only

<p align="center">
  <img src="https://bonk-os.app/screenshots/cli.png" width="720" alt="The bonk command: a catalog search, a write to an image file with its verification, and the explanation of an error code">
</p>

No window and no graphics libraries, for servers and scripts. The `.tar.gz` and `.zip` archives install without administrator rights; writing to a drive asks the system for authorization. On FreeBSD, writing runs as root, through doas or sudo.

| Platform | x86 | x86_64 | ARM64 | RISC-V |
| :--- | :--- | :--- | :--- | :--- |
| <img src="docs/icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**Debian,&nbsp;Ubuntu,&nbsp;Mint** | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_i386.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_amd64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_arm64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_riscv64.deb) |
| <img src="docs/icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**Fedora,&nbsp;RHEL,&nbsp;openSUSE** | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.i686.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.aarch64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.riscv64.rpm) |
| <img src="docs/icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**Arch,&nbsp;Manjaro** | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-pentium4.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-x86_64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-aarch64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-riscv64.pkg.tar.zst) |
| <img src="docs/icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Gentoo](https://packages.bonk-os.app/#portage)** | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) |
| <img src="docs/icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Any&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-aarch64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-riscv64.tar.gz) |
| <img src="docs/icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**FreeBSD** | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-i686.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-i686.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-x86_64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-x86_64.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-aarch64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-aarch64.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-riscv64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-riscv64.tar.gz) |
| <img src="docs/icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-i686.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-x86_64.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-aarch64.zip) |  |

| macOS | Processor | File | Requires |
| :--- | :--- | :--- | :--- |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Intel** | x86_64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-x86_64.tar.gz) | macOS&nbsp;12 to 26 |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Apple&nbsp;silicon** | ARM64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-aarch64.tar.gz) | macOS&nbsp;12 or later |
| <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Universal** | x86_64 and ARM64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-universal.tar.gz) | macOS&nbsp;12 or later |

| Platform | x86_64 | ARM64 | Requires |
| :--- | :--- | :--- | :--- |
| <img src="docs/icons/termux.png" width="20" height="20" valign="middle" alt="termux">&nbsp;**Termux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-aarch64.tar.gz) | Termux:API |

## Package managers

Add Bonk's signed repository first, as shown on [bonk-os.app/install](https://bonk-os.app/install/); on Gentoo, the [bonk-overlay](https://github.com/FantasmaGlad/bonk-overlay) repository. On FreeBSD, `pkg` runs as root.

| Package&nbsp;manager | Bonk | Command line only |
| :--- | :--- | :--- |
| <img src="docs/icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**[APT](https://packages.bonk-os.app/#apt)** | `sudo apt install bonk` | `sudo apt install bonk-cli` |
| <img src="docs/icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**[DNF](https://packages.bonk-os.app/#dnf)** | `sudo dnf install bonk` | `sudo dnf install --allowerasing bonk-cli` |
| <img src="docs/icons/opensuse.svg" width="20" height="20" valign="middle" alt="opensuse">&nbsp;**[Zypper](https://packages.bonk-os.app/#zypper)** | `sudo zypper install bonk` | `sudo zypper install bonk-cli` |
| <img src="docs/icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**[pacman](https://packages.bonk-os.app/#pacman)** | `sudo pacman -Syu bonk` | `sudo pacman -Syu bonk-cli` |
| <img src="docs/icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**[pkg](https://packages.bonk-os.app/#freebsd)** | `pkg install bonk` | `pkg install bonk-cli` |
| <img src="docs/icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Portage](https://packages.bonk-os.app/#portage)** | `sudo emerge --autounmask sys-apps/bonk-bin` | `sudo emerge --autounmask sys-apps/bonk-cli-bin` |
| <img src="docs/icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew">&nbsp;**[Homebrew](https://packages.bonk-os.app/#homebrew)** | `brew install fantasmaglad/bonk/bonk` | `brew install fantasmaglad/bonk/bonk-cli` |

[Scoop](https://packages.bonk-os.app/#scoop), with `bonk-cli.json` for the command line only:

```powershell
scoop install https://packages.bonk-os.app/scoop/bonk.json
```

<img src="docs/icons/winget.png" width="20" height="20" valign="middle" alt="winget">&nbsp;[winget](https://bonk-os.app/install/#winget), window and command line in one package:

```powershell
winget install --id FantasmaGlad.Bonk -e
```

With APT, DNF (`--allowerasing`), Zypper, pacman and pkg, installing `bonk-cli` replaces `bonk` (Zypper and pacman ask first); with Portage, Homebrew and Scoop, remove `bonk` first. To go back, remove `bonk-cli`, then install `bonk`.

## Install

### <img src="docs/icons/linux.svg" width="20" height="20" valign="middle" alt="Linux"> <img src="docs/icons/apple.svg" width="20" height="20" valign="middle" alt="macOS"> <img src="docs/icons/termux.png" width="20" height="20" valign="middle" alt="Termux"> Linux, macOS and Termux

The command line only, in `~/.local/bin`, added to the shell's `PATH`; its checksum, and its signature or build provenance (gpg, gh or cosign), are checked against the release. In Termux, on Android without root, the script adds Bonk's repository to `pkg` instead and `pkg upgrade` keeps it current; it needs the Termux:API app from the same source as Termux (F-Droid or GitHub).

```bash
curl -fsSL https://packages.bonk-os.app/install.sh | sh
```

Outside Termux, run the script again to update. To uninstall, delete `~/.local/bin/bonk` and the `PATH` line the script added to `~/.zshrc`, `~/.bashrc`, `~/.bash_profile` or `~/.profile`. In Termux, to uninstall: `pkg uninstall bonk`, then delete `$PREFIX/etc/apt/sources.list.d/bonk.list` and `$PREFIX/etc/apt/trusted.gpg.d/bonk.asc`.

### <img src="docs/icons/freebsd.png" width="20" height="20" valign="middle" alt="FreeBSD"> FreeBSD

As root: the script adds Bonk's signed `pkg` repository, then installs Bonk; `pkg upgrade` keeps it current.

```sh
fetch -o - https://packages.bonk-os.app/install.sh | sh
```

To uninstall, as root: `pkg delete bonk`, then delete `/usr/local/etc/pkg/repos/bonk.conf` and `/usr/local/etc/pkg/keys/bonk.pub`.

### <img src="docs/icons/windows.svg" width="20" height="20" valign="middle" alt="Windows"> Windows

The command line only, for this user, in `%LOCALAPPDATA%\Programs\Bonk`, added to the user `Path`.

```powershell
irm https://packages.bonk-os.app/install.ps1 | iex
```

Run the script again to update. To uninstall, delete that folder and remove it from the user `Path`.

## Verify a download

Each [release](https://github.com/FantasmaGlad/Bonk/releases/latest) holds `SHA256SUMS`, its signature `SHA256SUMS.asc` and the key `bonk-release-key.asc`. On Linux, in the folder of the downloaded files:

```bash
gpg --import bonk-release-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

The signature must show the fingerprint `9F67 B758 03CE 7526 0FB0  D895 2F20 472E 7865 EDF1`. The same key is in [docs/security](docs/security/bonk-release-key.asc). The build provenance is checked with the GitHub command line, signed in:

```bash
gh attestation verify FILE --repo FantasmaGlad/Bonk
```

## License

MIT, the files of the logo included: [LICENSE](LICENSE). The use of the name and the logo of Bonk as a mark is reserved: [TRADEMARK.md](docs/TRADEMARK.md). Licenses of the files and of the third-party software: [LICENSING.md](docs/LICENSING.md).

Report a vulnerability as described in [SECURITY.md](docs/SECURITY.md). Contributions: [CONTRIBUTING.md](docs/CONTRIBUTING.md). Conduct: [CODE_OF_CONDUCT.md](docs/CODE_OF_CONDUCT.md).

## Discord

The [bot](https://discord.bonk-os.app) runs Bonk commands on simulated machines, finds images of the catalog and announces its changes: [add it to a server or to an account](https://discord.com/oauth2/authorize?client_id=1586737515727949866), or [join the server](https://discord.bonk-os.app/join).

## Related

| Repository | Website | Content |
| :--- | :--- | :--- |
| <img src="crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="Bonk">&nbsp;**[Bonk](https://github.com/FantasmaGlad/Bonk)** |  | application |
| <img src="crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="BonkWeb">&nbsp;**[BonkWeb](https://github.com/FantasmaGlad/BonkWeb)** | [bonk-os.app](https://bonk-os.app) | website |
| <img src="crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-catalog">&nbsp;**[bonk-catalog](https://github.com/FantasmaGlad/bonk-catalog)** | [catalog.bonk-os.app](https://catalog.bonk-os.app) | image catalog |
| <img src="docs/icons/linux.svg" width="20" height="20" valign="middle" alt="bonk-packages">&nbsp;**[bonk-packages](https://github.com/FantasmaGlad/bonk-packages)** | [packages.bonk-os.app](https://packages.bonk-os.app) | package repositories |
| <img src="docs/icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew-bonk">&nbsp;**[homebrew-bonk](https://github.com/FantasmaGlad/homebrew-bonk)** | [packages.bonk-os.app](https://packages.bonk-os.app/#homebrew) | Homebrew tap |
| <img src="docs/icons/gentoo.svg" width="20" height="20" valign="middle" alt="bonk-overlay">&nbsp;**[bonk-overlay](https://github.com/FantasmaGlad/bonk-overlay)** | [packages.bonk-os.app](https://packages.bonk-os.app/#portage) | Gentoo overlay |
| <img src="crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-security">&nbsp;**[bonk-security](https://github.com/FantasmaGlad/bonk-security)** | [security.bonk-os.app](https://security.bonk-os.app) | security site |
| <img src="docs/icons/bonk-collaboration.png" width="20" height="20" valign="middle" alt="bonk-collaboration">&nbsp;**[bonk-collaboration](https://github.com/FantasmaGlad/bonk-collaboration)** | [docs.bonk-os.app](https://docs.bonk-os.app) | project documentation |
| <img src="docs/icons/discord.svg" width="20" height="20" valign="middle" alt="BonkDiscord">&nbsp;**[BonkDiscord](https://github.com/FantasmaGlad/BonkDiscord)** | [discord.bonk-os.app](https://discord.bonk-os.app) | Discord bot |
