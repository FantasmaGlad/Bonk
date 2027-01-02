<p align="center">
  <img src="../crates/bonk/assets/icons/256x256/bonk.png" width="160" height="160" alt="Bonk">
</p>

<h1 align="center">Bonk</h1>

<p align="center">
  <b>Écrit des images amorçables sur clé USB, et les grave sur CD, DVD et BD sous Linux et Android. Un seul binaire, ligne de commande et fenêtre, aucune télémétrie.</b>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><b>Téléchargements</b></a>,
  <a href="https://bonk-os.app/fr/"><b>Site</b></a>,
  <a href="https://bonk-os.app/commands/"><b>Commandes</b></a>,
  <a href="../README.md"><b>English</b></a>
</p>

<p align="center">
  <img src="icons/gitlab.svg" width="16" height="16" valign="middle" alt="GitLab">&nbsp;Copie de secours : <a href="https://gitlab.com/FantasmaGlad/Bonk">GitLab</a>, <a href="https://gitlab.com/FantasmaGlad/Bonk/-/releases">versions publiées</a>
</p>

<p align="center">
  <a href="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml"><img src="https://github.com/FantasmaGlad/Bonk/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases/latest"><img src="https://img.shields.io/github/v/release/FantasmaGlad/Bonk?label=Version&color=brightgreen" alt="Version"></a>
  <a href="https://github.com/FantasmaGlad/Bonk/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FFantasmaGlad%2Fbonk-packages%2Fcounters%2Freleases.json&label=T%C3%A9l%C3%A9chargements" alt="Téléchargements"></a>
  <a href="https://www.bestpractices.dev/projects/17225"><img src="https://www.bestpractices.dev/projects/17225/badge" alt="OpenSSF Best Practices"></a>
  <img src="https://img.shields.io/badge/CLI-GUI-lightgrey" alt="CLI et interface graphique">
  <img src="https://img.shields.io/badge/Plateformes-Linux%20%7C%20FreeBSD%20%7C%20Windows%20%7C%20macOS%20%7C%20Android-success" alt="Plateformes : Linux, FreeBSD, Windows, macOS, Android">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://bonk-os.app/screenshots/drive-dark.png">
    <img src="https://bonk-os.app/screenshots/drive-light.png" width="720" alt="La fenêtre de Bonk : une clé USB est sélectionnée, une image Ubuntu est choisie, prête à écrire">
  </picture>
</p>

## Ce que fait Bonk

Bonk contrôle une image, l'écrit sur le disque, puis relit le disque et compare. Le disque système de l'ordinateur n'est jamais proposé ni écrit, et l'identité du disque est revérifiée juste avant l'écriture.

Le [catalogue](https://bonk-os.app/fr/images/) est signé. Une image que Bonk télécharge vient de l'adresse donnée par son éditeur et son empreinte est contrôlée ; pour les autres, comme Windows, le catalogue renvoie à la page de l'éditeur. Bonk écrit aussi un fichier local, brut, compressé, ou un disque de machine virtuelle.

Une ISO de Windows devient une clé USB qui démarre en UEFI, et en BIOS pour x86 et x86_64. Un [coffre](https://bonk-os.app/fr/docs/#vault) porte plusieurs images ISO sur un seul disque et les propose dans un menu.

`bonk verify` compare une clé, un disque ou un CD, DVD ou BD à l'image écrite telle quelle, `bonk backup` en fait un fichier, et `bonk format` remet une clé ou un disque en état de stocker des fichiers. Les commandes qui lisent ou écrivent un disque ont une sortie JSON pour les scripts.

Le réseau sert au catalogue et aux téléchargements demandés, en direct, par un proxy ou par Tor. Un proxy ou un Tor injoignable arrête le téléchargement, sans jamais passer en connexion directe.

Le [guide](https://bonk-os.app/fr/docs/) explique l'usage de Bonk ; la page des [commandes](https://bonk-os.app/commands/) donne toutes les options.

## Télécharger

Bonk avec sa fenêtre et la commande `bonk` ; sur Android, l'application. Sous macOS, le `.dmg` contient l'application avec sa fenêtre, la ligne de commande vient de Homebrew ou du script ; autoriser Bonk à accéder aux volumes amovibles quand le système le demande.

| Plateforme | x86 | x86_64 | ARM64 | RISC-V |
| :--- | :--- | :--- | :--- | :--- |
| <img src="icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**Debian,&nbsp;Ubuntu,&nbsp;Mint** | [`.deb`](https://packages.bonk-os.app/download/bonk_i386.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_amd64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_arm64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk_riscv64.deb) |
| <img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**Fedora,&nbsp;RHEL,&nbsp;openSUSE** | [`.rpm`](https://packages.bonk-os.app/download/bonk.i686.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.aarch64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk.riscv64.rpm) |
| <img src="icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**Arch,&nbsp;Manjaro** | [`.pkg`](https://packages.bonk-os.app/download/bonk-pentium4.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-x86_64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-aarch64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-riscv64.pkg.tar.zst) |
| <img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Gentoo](https://packages.bonk-os.app/#portage)** | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Tout&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-aarch64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-linux-riscv64.tar.gz) |
| <img src="icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**FreeBSD** | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-i686.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-x86_64.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-aarch64.pkg) | [`.pkg`](https://packages.bonk-os.app/download/bonk-freebsd-riscv64.pkg) |
| <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-i686-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-x86_64-setup.exe) | [`.exe`](https://packages.bonk-os.app/download/bonk-windows-aarch64-setup.exe) |  |

Le `.rpm` x86 est construit pour openSUSE et le `.pkg` x86 pour Arch Linux 32. Linux demande glibc&nbsp;2.17+, 2.27+ sur RISC-V ; FreeBSD demande FreeBSD&nbsp;14 ou plus, FreeBSD&nbsp;14 en x86 ; Windows demande Windows&nbsp;10 ou plus. Les versions x86 demandent un processeur avec SSE2.

| macOS | Processeur | Fichier | Prérequis |
| :--- | :--- | :--- | :--- |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Intel** | x86_64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-x86_64.dmg) | macOS&nbsp;12 à 26 |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Apple&nbsp;silicon** | ARM64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-aarch64.dmg) | macOS&nbsp;12 ou plus |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Universel** | x86_64 et ARM64 | [`.dmg`](https://packages.bonk-os.app/download/bonk-macos-universal.dmg) | macOS&nbsp;12 ou plus |

Sous macOS, Bonk est en 64 bits : un Mac Intel est un x86_64, il n'existe pas de version x86 32 bits. Les Mac Intel l'exécutent de macOS&nbsp;12 Monterey à macOS&nbsp;26 Tahoe, le dernier macOS qui leur est destiné ; les Mac Apple silicon à partir de macOS&nbsp;12 Monterey. Le fichier universel réunit les deux versions.

| Plateforme | x86_64 | ARM64 | Prérequis |
| :--- | :--- | :--- | :--- |
| <img src="icons/android.svg" width="20" height="20" valign="middle" alt="android">&nbsp;**Android** | [`.apk`](https://packages.bonk-os.app/download/bonk-android-x86_64.apk) | [`.apk`](https://packages.bonk-os.app/download/bonk-android-arm64.apk) | Android&nbsp;8+ |

## Ligne de commande seule

<p align="center">
  <img src="https://bonk-os.app/screenshots/cli.png" width="720" alt="La commande bonk : une recherche dans le catalogue, une écriture vers un fichier image avec sa vérification, et l'explication d'un code d'erreur">
</p>

Sans fenêtre ni bibliothèque graphique, pour les serveurs et les scripts. Les archives `.tar.gz` et `.zip` s'installent sans droits d'administrateur ; écrire sur une clé demande l'autorisation du système. Sous FreeBSD, l'écriture se lance en root, par doas ou sudo.

| Plateforme | x86 | x86_64 | ARM64 | RISC-V |
| :--- | :--- | :--- | :--- | :--- |
| <img src="icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**Debian,&nbsp;Ubuntu,&nbsp;Mint** | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_i386.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_amd64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_arm64.deb) | [`.deb`](https://packages.bonk-os.app/download/bonk-cli_riscv64.deb) |
| <img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**Fedora,&nbsp;RHEL,&nbsp;openSUSE** | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.i686.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.x86_64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.aarch64.rpm) | [`.rpm`](https://packages.bonk-os.app/download/bonk-cli.riscv64.rpm) |
| <img src="icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**Arch,&nbsp;Manjaro** | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-pentium4.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-x86_64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-aarch64.pkg.tar.zst) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-riscv64.pkg.tar.zst) |
| <img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Gentoo](https://packages.bonk-os.app/#portage)** | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) | [overlay](https://github.com/FantasmaGlad/bonk-overlay) |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="linux">&nbsp;**Tout&nbsp;Linux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-i686.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-aarch64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-linux-riscv64.tar.gz) |
| <img src="icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**FreeBSD** | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-i686.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-i686.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-x86_64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-x86_64.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-aarch64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-aarch64.tar.gz) | [`.pkg`](https://packages.bonk-os.app/download/bonk-cli-freebsd-riscv64.pkg), [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-freebsd-riscv64.tar.gz) |
| <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="windows">&nbsp;**Windows** | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-i686.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-x86_64.zip) | [`.zip`](https://packages.bonk-os.app/download/bonk-cli-windows-aarch64.zip) |  |

| macOS | Processeur | Fichier | Prérequis |
| :--- | :--- | :--- | :--- |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Intel** | x86_64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-x86_64.tar.gz) | macOS&nbsp;12 à 26 |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Apple&nbsp;silicon** | ARM64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-aarch64.tar.gz) | macOS&nbsp;12 ou plus |
| <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="apple">&nbsp;**Universel** | x86_64 et ARM64 | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-macos-universal.tar.gz) | macOS&nbsp;12 ou plus |

| Plateforme | x86_64 | ARM64 | Prérequis |
| :--- | :--- | :--- | :--- |
| <img src="icons/termux.png" width="20" height="20" valign="middle" alt="termux">&nbsp;**Termux** | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-x86_64.tar.gz) | [`.tar.gz`](https://packages.bonk-os.app/download/bonk-cli-android-aarch64.tar.gz) | Termux:API |

## Gestionnaires de paquets

Ajouter d'abord le dépôt signé de Bonk, comme indiqué sur [bonk-os.app/install](https://bonk-os.app/fr/install/) ; sous Gentoo, le dépôt [bonk-overlay](https://github.com/FantasmaGlad/bonk-overlay). Sous FreeBSD, `pkg` se lance en root.

| Gestionnaire | Bonk | Ligne de commande seule |
| :--- | :--- | :--- |
| <img src="icons/debian.svg" width="20" height="20" valign="middle" alt="debian">&nbsp;**[APT](https://packages.bonk-os.app/#apt)** | `sudo apt install bonk` | `sudo apt install bonk-cli` |
| <img src="icons/fedora.svg" width="20" height="20" valign="middle" alt="fedora">&nbsp;**[DNF](https://packages.bonk-os.app/#dnf)** | `sudo dnf install bonk` | `sudo dnf install --allowerasing bonk-cli` |
| <img src="icons/opensuse.svg" width="20" height="20" valign="middle" alt="opensuse">&nbsp;**[Zypper](https://packages.bonk-os.app/#zypper)** | `sudo zypper install bonk` | `sudo zypper install bonk-cli` |
| <img src="icons/arch.svg" width="20" height="20" valign="middle" alt="arch">&nbsp;**[pacman](https://packages.bonk-os.app/#pacman)** | `sudo pacman -Syu bonk` | `sudo pacman -Syu bonk-cli` |
| <img src="icons/freebsd.png" width="20" height="20" valign="middle" alt="freebsd">&nbsp;**[pkg](https://packages.bonk-os.app/#freebsd)** | `pkg install bonk` | `pkg install bonk-cli` |
| <img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="gentoo">&nbsp;**[Portage](https://packages.bonk-os.app/#portage)** | `sudo emerge --autounmask sys-apps/bonk-bin` | `sudo emerge --autounmask sys-apps/bonk-cli-bin` |
| <img src="icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew">&nbsp;**[Homebrew](https://packages.bonk-os.app/#homebrew)** | `brew install fantasmaglad/bonk/bonk` | `brew install fantasmaglad/bonk/bonk-cli` |

[Scoop](https://packages.bonk-os.app/#scoop), avec `bonk-cli.json` pour la ligne de commande seule :

```powershell
scoop install https://packages.bonk-os.app/scoop/bonk.json
```

<img src="icons/winget.png" width="20" height="20" valign="middle" alt="winget">&nbsp;[winget](https://bonk-os.app/fr/install/#winget), fenêtre et ligne de commande dans un seul paquet :

```powershell
winget install --id FantasmaGlad.Bonk -e
```

Avec APT, DNF (`--allowerasing`), Zypper, pacman et pkg, installer `bonk-cli` remplace `bonk` (Zypper et pacman demandent d'abord) ; avec Portage, Homebrew et Scoop, retirer `bonk` d'abord. Pour revenir, retirer `bonk-cli`, puis installer `bonk`.

## Installer

### <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="Linux"> <img src="icons/apple.svg" width="20" height="20" valign="middle" alt="macOS"> <img src="icons/termux.png" width="20" height="20" valign="middle" alt="Termux"> Linux, macOS et Termux

La ligne de commande seule, dans `~/.local/bin`, ajoutée au `PATH` du shell ; son empreinte, puis sa signature ou sa provenance de construction (gpg, gh ou cosign), sont contrôlées contre la version publiée. Dans Termux, sous Android sans root, le script ajoute plutôt le dépôt de Bonk à `pkg` et `pkg upgrade` le tient à jour ; il demande l'application Termux:API de la même source que Termux (F-Droid ou GitHub).

```bash
curl -fsSL https://packages.bonk-os.app/install.sh | sh
```

Hors de Termux, relancer le script met à jour. Pour désinstaller, supprimer `~/.local/bin/bonk` et la ligne `PATH` que le script a ajoutée à `~/.zshrc`, `~/.bashrc`, `~/.bash_profile` ou `~/.profile`. Dans Termux, pour désinstaller : `pkg uninstall bonk`, puis supprimer `$PREFIX/etc/apt/sources.list.d/bonk.list` et `$PREFIX/etc/apt/trusted.gpg.d/bonk.asc`.

### <img src="icons/freebsd.png" width="20" height="20" valign="middle" alt="FreeBSD"> FreeBSD

En root : le script ajoute le dépôt `pkg` signé de Bonk, puis installe Bonk ; `pkg upgrade` le tient à jour.

```sh
fetch -o - https://packages.bonk-os.app/install.sh | sh
```

Pour désinstaller, en root : `pkg delete bonk`, puis supprimer `/usr/local/etc/pkg/repos/bonk.conf` et `/usr/local/etc/pkg/keys/bonk.pub`.

### <img src="icons/windows.svg" width="20" height="20" valign="middle" alt="Windows"> Windows

La ligne de commande seule, pour cet utilisateur, dans `%LOCALAPPDATA%\Programs\Bonk`, ajoutée au `Path` de l'utilisateur.

```powershell
irm https://packages.bonk-os.app/install.ps1 | iex
```

Relancer le script met à jour. Pour désinstaller, supprimer ce dossier et le retirer du `Path` de l'utilisateur.

## Vérifier un téléchargement

Chaque [version publiée](https://github.com/FantasmaGlad/Bonk/releases/latest) porte `SHA256SUMS`, sa signature `SHA256SUMS.asc` et la clé `bonk-release-key.asc`. Sous Linux, dans le dossier des fichiers téléchargés :

```bash
gpg --import bonk-release-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

La signature doit afficher l'empreinte `9F67 B758 03CE 7526 0FB0  D895 2F20 472E 7865 EDF1`. La même clé est dans [docs/security](security/bonk-release-key.asc). La provenance de la construction se contrôle avec la ligne de commande de GitHub, connectée :

```bash
gh attestation verify FICHIER --repo FantasmaGlad/Bonk
```

## Licence

MIT, fichiers du logo compris : [LICENSE](../LICENSE). L'usage du nom et du logo de Bonk comme marque est réservé : [TRADEMARK.md](TRADEMARK.md). Licences des fichiers et des logiciels tiers : [LICENSING.md](LICENSING.md).

Signaler une faille comme indiqué dans [SECURITY.fr.md](SECURITY.fr.md). Contributions : [CONTRIBUTING.md](CONTRIBUTING.md). Conduite : [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## Discord

Le [robot](https://discord.bonk-os.app) joue des commandes Bonk sur des machines simulées, trouve des images du catalogue et annonce ses changements : [l'ajouter à un serveur ou à un compte](https://discord.com/oauth2/authorize?client_id=1586737515727949866), ou [rejoindre le serveur](https://discord.bonk-os.app/join).

## Liens

| Dépôt | Site | Contenu |
| :--- | :--- | :--- |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="Bonk">&nbsp;**[Bonk](https://github.com/FantasmaGlad/Bonk)** |  | application |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="BonkWeb">&nbsp;**[BonkWeb](https://github.com/FantasmaGlad/BonkWeb)** | [bonk-os.app](https://bonk-os.app/fr/) | site |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-catalog">&nbsp;**[bonk-catalog](https://github.com/FantasmaGlad/bonk-catalog)** | [catalog.bonk-os.app](https://catalog.bonk-os.app) | catalogue des images |
| <img src="icons/linux.svg" width="20" height="20" valign="middle" alt="bonk-packages">&nbsp;**[bonk-packages](https://github.com/FantasmaGlad/bonk-packages)** | [packages.bonk-os.app](https://packages.bonk-os.app) | dépôts de paquets |
| <img src="icons/homebrew.svg" width="20" height="20" valign="middle" alt="homebrew-bonk">&nbsp;**[homebrew-bonk](https://github.com/FantasmaGlad/homebrew-bonk)** | [packages.bonk-os.app](https://packages.bonk-os.app/#homebrew) | dépôt Homebrew |
| <img src="icons/gentoo.svg" width="20" height="20" valign="middle" alt="bonk-overlay">&nbsp;**[bonk-overlay](https://github.com/FantasmaGlad/bonk-overlay)** | [packages.bonk-os.app](https://packages.bonk-os.app/#portage) | dépôt Gentoo |
| <img src="../crates/bonk/assets/icons/32x32/bonk.png" width="20" height="20" valign="middle" alt="bonk-security">&nbsp;**[bonk-security](https://github.com/FantasmaGlad/bonk-security)** | [security.bonk-os.app](https://security.bonk-os.app) | site de sécurité |
| <img src="icons/bonk-collaboration.png" width="20" height="20" valign="middle" alt="bonk-collaboration">&nbsp;**[bonk-collaboration](https://github.com/FantasmaGlad/bonk-collaboration)** | [docs.bonk-os.app](https://docs.bonk-os.app) | documentation du projet |
| <img src="icons/discord.svg" width="20" height="20" valign="middle" alt="BonkDiscord">&nbsp;**[BonkDiscord](https://github.com/FantasmaGlad/BonkDiscord)** | [discord.bonk-os.app](https://discord.bonk-os.app) | robot Discord |
