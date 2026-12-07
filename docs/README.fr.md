# Bonk

<p align="center">
  <img src="../crates/bonk/assets/icons/256x256/bonk.png" width="160" height="160" alt="Bonk">
</p>

<p align="center">
  <b>Écrit des images amorçables sur clé USB. Un seul binaire, ligne de commande et fenêtre, aucune télémétrie.</b>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><b>Téléchargements</b></a>,
  <a href="https://bonk-os.app"><b>Site</b></a>,
  <a href="https://bonk-os.app/commands/"><b>Commandes</b></a>,
  <a href="../README.md"><b>English</b></a>
</p>

<p align="center">
  <img src="icons/gitlab.svg" width="16" height="16" valign="middle" alt="GitLab">&nbsp;Copie de secours : <a href="https://gitlab.com/FantasmaGlad/Bonk">GitLab</a>, <a href="https://gitlab.com/FantasmaGlad/Bonk/-/releases">releases</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><img src="https://img.shields.io/github/v/release/FantasmaGlad/Bonk?label=Version&color=brightgreen" alt="Version"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FFantasmaGlad%2Fbonk-packages%2Fcounters%2Freleases.json&label=T%C3%A9l%C3%A9chargements" alt="Téléchargements"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-blue.svg" alt="Licence: MIT"></a>
  <img src="https://img.shields.io/badge/CLI-GUI-lightgrey" alt="CLI et interface graphique">
  <img src="https://img.shields.io/badge/Rust-1.89%2B-orange?logo=rust&logoColor=white" alt="Rust 1.89+">
  <img src="https://img.shields.io/badge/Plateformes-Linux%20%7C%20Windows%20%7C%20macOS%20%7C%20Android-success" alt="Plateformes : Linux, Windows, macOS, Android">
</p>

## Télécharger

Bonk avec sa fenêtre et la commande `bonk` ; sur Android, l'application. Sous macOS, le `.dmg` contient l'application avec sa fenêtre, la ligne de commande vient de Homebrew ou du script ; autoriser Bonk à accéder aux volumes amovibles quand le système le demande.

| Plateforme | x86 | x86_64 | ARM64 | RISC-V | Prérequis |
| :--- | :--- | :--- | :--- | :--- | :--- |
| <img src="icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**Debian,&nbsp;Ubuntu** |  | [`.deb`](https://packages.bonk-os.app/download/bonk_amd64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_arm64.deb) | À venir | glibc 2.17+ |
| <img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**Fedora,&nbsp;RHEL** |  | [`.rpm`](https://packages.bonk-os.app/download/bonk.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.aarch64.rpm) | À venir | glibc 2.17+ |
| <img src="icons/opensuse.svg" width="20" height="20" valign="middle" alt="opensuse">&nbsp;**openSUSE,&nbsp;SLES** |  | [`.rpm`](https://packages.bonk-os.app/download/bonk.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.aarch64.rpm) | À venir | glibc 2.17+ |
| <img src="icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**Arch&nbsp;Linux** |  | [`.pkg.tar.zst`](https://packages.bonk-os.app/download/bonk-x86_64.pkg.tar.zst) |  | À venir | glibc 2.17+ |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Tout&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-aarch64.tar.gz) | À venir | glibc 2.17+ |
| <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-i686-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-x86_64-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-aarch64-setup.exe) |  | Windows 10+ |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**macOS** |  | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-universal.dmg) | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-universal.dmg) |  | macOS 12+, universel |
| <img src="icons/android.svg" width="20" height="20" valign="middle" alt="android">&nbsp;**Android** |  | [`.apk`](https://packages.bonk-os.app/download/bonk-android-x86_64.apk) | [`.apk`](https://packages.bonk-os.app/download/bonk-android-arm64.apk) |  | Android 8+ |

Chaque plateforme publiée est essayée et validée sur du matériel réel. RISC-V n'est essayé que sous émulation.

## Ligne de commande seule

Sans fenêtre ni bibliothèque graphique, pour les serveurs et les scripts. S'installe sans droits d'administrateur ; écrire sur une clé demande l'autorisation du système.

| Plateforme | x86 | x86_64 | ARM64 | RISC-V | Prérequis |
| :--- | :--- | :--- | :--- | :--- | :--- |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Tout&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-aarch64.tar.gz) | À venir | glibc 2.17+ |
| <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-i686.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-x86_64.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-aarch64.zip) |  | Windows 10+ |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**macOS** |  | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-aarch64.tar.gz) |  | macOS 12+ |
| <img src="icons/android.svg" width="20" height="20" valign="middle" alt="android">&nbsp;**Termux** |  | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-aarch64.tar.gz) |  | Termux |

## Gestionnaires de paquets

Ajouter d'abord le dépôt signé de Bonk, comme indiqué sur [bonk-os.app/install](https://bonk-os.app/install/).

| Gestionnaire | Bonk | Ligne de commande seule |
| :--- | :--- | :--- |
| <img src="icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**APT** | `sudo apt install bonk` | `sudo apt install bonk-cli` |
| <img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**DNF** | `sudo dnf install bonk` | `sudo dnf install --allowerasing bonk-cli` |
| <img src="icons/opensuse.svg" width="20" height="20" valign="middle" alt="opensuse">&nbsp;**Zypper** | `sudo zypper install bonk` | `sudo zypper install bonk-cli` |
| <img src="icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**pacman** | `sudo pacman -S bonk` | `sudo pacman -S bonk-cli` |
| <img src="icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew">&nbsp;**Homebrew** | `brew install fantasmaglad/bonk/bonk` | `brew install fantasmaglad/bonk/bonk-cli` |

Scoop, avec `bonk-cli.json` pour la ligne de commande seule :

```powershell
scoop install https://packages.bonk-os.app/scoop/bonk.json
```

Avec APT, DNF (`--allowerasing`), Zypper et pacman, installer `bonk-cli` remplace `bonk` (Zypper et pacman demandent d'abord) ; avec Homebrew et Scoop, retirer `bonk` d'abord. Pour revenir, retirer `bonk-cli`, puis installer `bonk`.

## Installer

### <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="Linux"> <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="macOS"> Script Linux et macOS

La ligne de commande seule, dans `~/.local/bin`, ajoutée au `PATH` du shell ; son empreinte est contrôlée contre la version publiée.

```bash
curl -fsSL https://packages.bonk-os.app/install.sh | sh
```

### <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="Windows"> Windows

La ligne de commande seule, pour cet utilisateur. Scoop installe l'un ou l'autre paquet depuis son manifeste.

```powershell
irm https://packages.bonk-os.app/install.ps1 | iex
```

### <img src="icons/android.svg" width="20" height="20" valign="middle" alt="Android"> Termux

Sous Android, sans root : l'application Termux:API de la même source que Termux (F-Droid ou GitHub). Le script ajoute le dépôt de Bonk à `pkg`, puis `pkg upgrade` le tient à jour.

```bash
curl -fsSL https://packages.bonk-os.app/install.sh | sh
```

## Dépôts liés

| Dépôt | Contenu |
| :--- | :--- |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="BonkWeb">&nbsp;**[BonkWeb](https://github.com/FantasmaGlad/BonkWeb)** | site |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-catalog">&nbsp;**[bonk-catalog](https://github.com/FantasmaGlad/bonk-catalog)** | catalogue des images |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="bonk-packages">&nbsp;**[bonk-packages](https://github.com/FantasmaGlad/bonk-packages)** | dépôts de paquets |
| <img src="icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew-bonk">&nbsp;**[homebrew-bonk](https://github.com/FantasmaGlad/homebrew-bonk)** | dépôt Homebrew |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-security">&nbsp;**[bonk-security](https://github.com/FantasmaGlad/bonk-security)** | site de sécurité |
| <img src="icons/bonk-collaboration.png" width="20" height="20" valign="middle" alt="bonk-collaboration">&nbsp;**[bonk-collaboration](https://github.com/FantasmaGlad/bonk-collaboration)** | documentation du projet |

## Sites liés

| Site | Contenu |
| :--- | :--- |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-os.app">&nbsp;**[bonk-os.app](https://bonk-os.app)** | site, téléchargements et guide |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="catalog.bonk-os.app">&nbsp;**[catalog.bonk-os.app](https://catalog.bonk-os.app)** | catalogue des images |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="packages.bonk-os.app">&nbsp;**[packages.bonk-os.app](https://packages.bonk-os.app)** | dépôts de paquets |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="security.bonk-os.app">&nbsp;**[security.bonk-os.app](https://security.bonk-os.app)** | signalement des failles |
| <img src="icons/bonk-collaboration.png" width="20" height="20" valign="middle" alt="docs.bonk-os.app">&nbsp;**[docs.bonk-os.app](https://docs.bonk-os.app)** | documentation du projet |
