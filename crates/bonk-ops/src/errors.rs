// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::EnumerateError;

pub const EXIT_RUNTIME_ERROR: u8 = 1;
pub const EXIT_USAGE: u8 = 2;
pub const EXIT_TARGET_REFUSED: u8 = 3;
pub const EXIT_VERIFY_FAILED: u8 = 4;
pub const EXIT_CANCELLED: u8 = 5;
pub const EXIT_SOURCE: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidArgument,
    EnumerationFailed,
    EnumerationUnsupported,
    DiskNotFound,
    RawDiskUnavailable,
    TargetRefused,
    IdentityChanged,
    UnmountFailed,
    ConfirmationRequired,
    InternalConfirmationRequired,
    DiscRefused,
    SourceUnreadable,
    SourceFormatUnsupported,
    SourceTooLarge,
    DecompressionFailed,
    SourceHashMismatch,
    ImageNotBootable,
    ImageTruncated,
    DownloadFailed,
    CatalogRefused,
    NetworkUnreachable,
    WriteFailed,
    VerifyMismatch,
    Cancelled,
    DeviceOpenDenied,
    GptRepairFailed,
    ReadFailed,
    FormatFailed,
    FilesystemUnavailable,
    NotAVault,
    IsoNotForVault,
    VaultNoRoom,
    VaultEntry,
    LogSettingInvalid,
    ConfigInvalid,
    WindowUnavailable,
    OutputFailed,
    FixtureInvalid,
    LogUnusable,
    ProtocolError,
}

pub struct Entry {
    pub code: Code,
    pub id: &'static str,
    pub exit: u8,
    pub title: &'static str,
    pub title_fr: &'static str,
    pub causes: &'static [&'static str],
    pub remedy: &'static str,
}

pub const CATALOG: &[Entry] = &[
    Entry {
        code: Code::InvalidArgument,
        id: "E0001",
        exit: EXIT_USAGE,
        title: "Invalid argument value",
        title_fr: "Valeur d'argument invalide",
        causes: &["a number, offset or length outside the accepted limits"],
        remedy: "Read the command help (`bonk <command> --help`) and correct the value.",
    },
    Entry {
        code: Code::EnumerationFailed,
        id: "E1001",
        exit: EXIT_RUNTIME_ERROR,
        title: "Disk detection failed",
        title_fr: "Échec de la détection des disques",
        causes: &[
            "a system source is unreadable (mount points, udev database, disk list)",
            "udev database missing (minimal container, system without udev)",
        ],
        remedy: "Run `bonk debug sources` to see which read fails, then `bonk diagnose` for a full report. Bonk offers nothing rather than guess.",
    },
    Entry {
        code: Code::EnumerationUnsupported,
        id: "E1002",
        exit: EXIT_RUNTIME_ERROR,
        title: "Disk detection is not available on this system",
        title_fr: "Détection des disques indisponible sur ce système",
        causes: &["enumeration does not exist on this system in this version"],
        remedy: "Use a Linux, FreeBSD, Windows or macOS host, or replay a capture with `--fixture`; on Android, \
                 run Bonk through termux-usb.",
    },
    Entry {
        code: Code::DiskNotFound,
        id: "E1003",
        exit: EXIT_RUNTIME_ERROR,
        title: "Disk not found",
        title_fr: "Disque introuvable",
        causes: &[
            "the identifier or path matches no detected disk",
            "the disk was unplugged, or its identifier changed",
        ],
        remedy: "List the identifiers with `bonk list --all` and try again.",
    },
    Entry {
        code: Code::RawDiskUnavailable,
        id: "E1004",
        exit: EXIT_RUNTIME_ERROR,
        title: "Raw disk read failed",
        title_fr: "Échec de la lecture brute du disque",
        causes: &[
            "the path is neither an image nor a disk",
            "permission denied, or a system without raw access",
        ],
        remedy: "Check the target with `bonk list --all`, accept the system authorization, or copy the start of the disk into an image.",
    },
    Entry {
        code: Code::TargetRefused,
        id: "E2001",
        exit: EXIT_TARGET_REFUSED,
        title: "Target refused by the safety filter",
        title_fr: "Cible refusée par le filtre de sécurité",
        causes: &[
            "the disk holds the system, the active ESP, a swap space or a mount outside user paths",
            "the disk is a RAID, LVM or ZFS member, or holds a stacked volume",
            "the disk is internal or virtual and the matching option is not set",
            "another connected disk has the same size and the same serial number, or neither has one, and the system does not give each a port of its own",
        ],
        remedy: "See the reasons with `bonk debug filter <disk>`. A forbidden disk can never be written; unmount a manual mount or choose another disk. When two disks look the same, unplug the other one, then run `bonk list` again.",
    },
    Entry {
        code: Code::IdentityChanged,
        id: "E2002",
        exit: EXIT_TARGET_REFUSED,
        title: "The disk identity changed before writing",
        title_fr: "L'identité du disque a changé avant l'écriture",
        causes: &[
            "the disk was unplugged and another plugged in at the same location",
            "the serial number or the size no longer match",
            "the disk changed port while another one with the same size and serial number is connected",
        ],
        remedy: "List the disks again with `bonk list`, check the target and run again.",
    },
    Entry {
        code: Code::UnmountFailed,
        id: "E2003",
        exit: EXIT_RUNTIME_ERROR,
        title: "Could not unmount the target partitions",
        title_fr: "Impossible de démonter les partitions de la cible",
        causes: &[
            "a program is still using the volume",
            "insufficient rights to unmount",
        ],
        remedy: "Close the programs using the drive, unmount it by hand, then run again.",
    },
    Entry {
        code: Code::ConfirmationRequired,
        id: "E2004",
        exit: EXIT_USAGE,
        title: "Confirmation required",
        title_fr: "Confirmation requise",
        causes: &["a write without `--yes` or `--force`: Bonk never asks a question"],
        remedy: "First describe the operation with `--dry-run`, then run again with `--yes` or `--force`.",
    },
    Entry {
        code: Code::InternalConfirmationRequired,
        id: "E2005",
        exit: EXIT_USAGE,
        title: "Confirmation required for an internal disk",
        title_fr: "Confirmation requise pour un disque interne",
        causes: &["a write to an internal disk without `--force`: `--yes` is not enough"],
        remedy: "Check the target with `bonk info <disk>`: a write, a format or `bonk vault init` erases all its data. Run again with `--force` to confirm.",
    },
    Entry {
        code: Code::DiscRefused,
        id: "E2006",
        exit: EXIT_TARGET_REFUSED,
        title: "The disc cannot be burned",
        title_fr: "Le disque ne peut pas être gravé",
        causes: &[
            "no disc in the drive",
            "a pressed disc, or a kind of disc Bonk does not burn",
            "the disc is already written",
            "a rewritable disc holds data and `--erase` is not given",
            "the drive failed a command while its disc was read, before any write",
        ],
        remedy: "Insert a blank disc of a kind the drive records, or add `--erase` for a rewritable disc that holds data, then run again.",
    },
    Entry {
        code: Code::SourceUnreadable,
        id: "E3001",
        exit: EXIT_SOURCE,
        title: "Image unreadable",
        title_fr: "Image illisible",
        causes: &["file missing, insufficient rights, or not a regular file"],
        remedy: "Check the path and the file permissions.",
    },
    Entry {
        code: Code::SourceFormatUnsupported,
        id: "E3002",
        exit: EXIT_SOURCE,
        title: "Image format not supported",
        title_fr: "Format d'image non pris en charge",
        causes: &[
            "differencing VHD, which holds only the changes to another disk",
            "VHDX that was not closed, or that holds only the changes to another disk",
            "vmdk disk split over several files or backed by another disk, or the text descriptor of one",
            "qcow2 disk that is encrypted, backed by another disk, or keeps its data in another file",
            "zip archive that is encrypted, split, packed by another method than deflate, or holds several images",
            "7z archive that is encrypted, or packed by another method than LZMA, LZMA2 or copy",
            "Windows install.esd with solid resources over 4 GiB",
        ],
        remedy: "Decompress the image with a system tool, or provide it as .img, .iso, .gz, .xz, .zst, .bz2, .zip, .7z, .vhd, .vhdx, .qcow2 or .vmdk; for a zip or 7z archive of several files, name the image with --entry. For a Windows install.esd over 4 GiB: Microsoft's ISO of the same Windows.",
    },
    Entry {
        code: Code::SourceTooLarge,
        id: "E3003",
        exit: EXIT_SOURCE,
        title: "The image is larger than the target",
        title_fr: "L'image est plus grande que la cible",
        causes: &["the decompressed image exceeds the size of the target disk or image"],
        remedy: "Choose a larger drive. Nothing is written past the end of the drive.",
    },
    Entry {
        code: Code::DecompressionFailed,
        id: "E3004",
        exit: EXIT_SOURCE,
        title: "Decompression failed",
        title_fr: "Échec de la décompression",
        causes: &["truncated or corrupt compressed file"],
        remedy: "Download the image again and check its hash before retrying.",
    },
    Entry {
        code: Code::SourceHashMismatch,
        id: "E3005",
        exit: EXIT_SOURCE,
        title: "The image hash does not match",
        title_fr: "L'empreinte de l'image ne correspond pas",
        causes: &[
            "corrupt or incomplete download",
            "modified image, or a hash from another version",
        ],
        remedy: "Download the image again from the publisher's site and take its official hash again. Nothing was written.",
    },
    Entry {
        code: Code::ImageNotBootable,
        id: "E3006",
        exit: EXIT_SOURCE,
        title: "The image would not boot if written as is",
        title_fr: "L'image ne démarrerait pas écrite telle quelle",
        causes: &[
            "ISO without disk boot, like Windows installation ISOs",
            "the file is not a disk image",
        ],
        remedy: "Use an image intended for a USB drive. To write these bytes anyway: --mode raw. Nothing was written.",
    },
    Entry {
        code: Code::ImageTruncated,
        id: "E3007",
        exit: EXIT_SOURCE,
        title: "The image is shorter than it declares",
        title_fr: "L'image est plus courte qu'elle ne le déclare",
        causes: &["interrupted download"],
        remedy: "Download the image again and check its hash (--sha256). To write these bytes anyway: --mode raw. Nothing was written.",
    },
    Entry {
        code: Code::DownloadFailed,
        id: "E3008",
        exit: EXIT_SOURCE,
        title: "The image download failed",
        title_fr: "Échec du téléchargement de l'image",
        causes: &[
            "network down or server unavailable",
            "proxy or Tor not answering, or network closed: nothing goes out around them",
            "wrong address, or not https://",
            "cache directory full or not writable",
        ],
        remedy: "Check the route with `bonk network check`, then run the same command again: the download resumes where it stopped. Nothing was written to the drive.",
    },
    Entry {
        code: Code::CatalogRefused,
        id: "E3009",
        exit: EXIT_SOURCE,
        title: "The image catalog is unavailable or refused",
        title_fr: "Catalogue d'images indisponible ou refusé",
        causes: &[
            "network down, and no saved copy",
            "proxy or Tor not answering, and no saved copy: the catalog is never fetched around them",
            "signature that does not match: altered file, or wrong address",
            "expired catalog: publishing has stopped",
            "catalog older than the one already seen, or format newer than this version of Bonk",
        ],
        remedy: "Check the route with `bonk network check`, try again later, or update Bonk. A local file or an address with --sha256 still works without the catalog.",
    },
    Entry {
        code: Code::NetworkUnreachable,
        id: "E3010",
        exit: EXIT_SOURCE,
        title: "The catalog server was not reached through the chosen route",
        title_fr: "Serveur du catalogue injoignable par la route choisie",
        causes: &[
            "proxy stopped, unreachable, or refusing its login",
            "https:// proxy that does not answer in TLS, or whose certificate is not trusted: use http:// if it only takes plain CONNECT",
            "network closed: configuration unreadable, so its proxy is unknown",
            "network down or server unavailable",
        ],
        remedy: "Check the route `bonk network check` shows, the proxy address and login (`bonk config get proxy`), and that the proxy runs.",
    },
    Entry {
        code: Code::WriteFailed,
        id: "E4001",
        exit: EXIT_RUNTIME_ERROR,
        title: "Write failed",
        title_fr: "Échec de l'écriture",
        causes: &["drive I/O error (faulty drive, unplugged during the write)"],
        remedy: "The drive is in an undetermined state: write it again entirely, on another drive if the error returns.",
    },
    Entry {
        code: Code::VerifyMismatch,
        id: "E4002",
        exit: EXIT_VERIFY_FAILED,
        title: "Verification after writing failed",
        title_fr: "Échec de la vérification après écriture",
        causes: &[
            "the bytes read back do not match the image: faulty drive or partial write",
            "a card reader, hub or USB link that misplaces or alters data, sometimes only once",
            "the image file changed while it was being written",
        ],
        remedy: "Write the image again; if the error returns, use another card reader or USB port, then another drive.",
    },
    Entry {
        code: Code::Cancelled,
        id: "E4003",
        exit: EXIT_CANCELLED,
        title: "Operation cancelled",
        title_fr: "Opération annulée",
        causes: &["cancellation requested (Ctrl+C or a cancel request)"],
        remedy: "The message says what the drive holds. A write stopped midway leaves it not bootable: run the full write again.",
    },
    Entry {
        code: Code::DeviceOpenDenied,
        id: "E4004",
        exit: EXIT_RUNTIME_ERROR,
        title: "Opening the disk was refused",
        title_fr: "Ouverture du disque refusée",
        causes: &[
            "system authorization refused or cancelled",
            "no polkit agent in the session, or UDisks2 service missing",
        ],
        remedy: "Accept the system authorization when it appears. Without a polkit agent (SSH) or without UDisks2: run the command again with `sudo`.",
    },
    Entry {
        code: Code::GptRepairFailed,
        id: "E4005",
        exit: EXIT_RUNTIME_ERROR,
        title: "GPT repair failed",
        title_fr: "Échec de la réparation de la GPT",
        causes: &[
            "no valid GPT header can serve as a model",
            "the drive is too small for the table",
            "an MBR partition or another volume now uses the sectors of the table",
            "the repaired table did not read back: the drive does not keep what is written at its end (failing or counterfeit drive)",
        ],
        remedy: "Inspect the drive with `bonk debug layout` and write the image again if needed.",
    },
    Entry {
        code: Code::ReadFailed,
        id: "E4006",
        exit: EXIT_RUNTIME_ERROR,
        title: "Reading the drive failed",
        title_fr: "Échec de la lecture du disque",
        causes: &["drive I/O error (faulty drive or reader, unplugged during the read)"],
        remedy: "Nothing was written to the drive and the partial image file was removed: plug the drive into another port or reader and run the backup again.",
    },
    Entry {
        code: Code::LogSettingInvalid,
        id: "E5001",
        exit: EXIT_USAGE,
        title: "Invalid log setting",
        title_fr: "Réglage de journal invalide",
        causes: &["malformed `BONK_LOG` value (unknown component or level)"],
        remedy: "Use `component=level` with a component among cli, gui, hal, io, write, net, render and a level among off, error, warn, info, debug, trace.",
    },
    Entry {
        code: Code::ConfigInvalid,
        id: "E5002",
        exit: EXIT_USAGE,
        title: "Invalid configuration",
        title_fr: "Configuration invalide",
        causes: &["unknown key, refused value, or unreadable configuration file"],
        remedy: "List the keys with `bonk config list`; `bonk config reset` restores the defaults.",
    },
    Entry {
        code: Code::WindowUnavailable,
        id: "E5003",
        exit: EXIT_RUNTIME_ERROR,
        title: "The window could not be opened",
        title_fr: "La fenêtre n'a pas pu s'ouvrir",
        causes: &[
            "no graphical display (SSH, server)",
            "no usable renderer, not even software",
        ],
        remedy: "Use the command line or the service (`bonk serve`), which need no display.",
    },
    Entry {
        code: Code::OutputFailed,
        id: "E5004",
        exit: EXIT_RUNTIME_ERROR,
        title: "Could not write the output",
        title_fr: "Impossible d'écrire la sortie",
        causes: &[
            "output closed (broken pipe), disk full, output file already exists",
            "configuration file or its folder not writable",
        ],
        remedy: "Check the output destination; `--output` never overwrites an existing file.",
    },
    Entry {
        code: Code::FixtureInvalid,
        id: "E5005",
        exit: EXIT_USAGE,
        title: "Invalid enumeration capture",
        title_fr: "Capture d'énumération invalide",
        causes: &[
            "the file given to `--fixture` is not a capture produced by `diagnose --capture`",
        ],
        remedy: "Produce the capture with `bonk diagnose --capture` on the machine to analyze.",
    },
    Entry {
        code: Code::LogUnusable,
        id: "E5006",
        exit: EXIT_RUNTIME_ERROR,
        title: "Log file unusable",
        title_fr: "Fichier de journal inutilisable",
        causes: &["`--log-file` names a path that cannot be written"],
        remedy: "Choose a path in a writable directory.",
    },
    Entry {
        code: Code::ProtocolError,
        id: "E6001",
        exit: EXIT_RUNTIME_ERROR,
        title: "Invalid service request",
        title_fr: "Requête de service invalide",
        causes: &["a line that is not JSON, an unknown method or invalid parameters"],
        remedy: "See `bonk schema serve` for the request and response format.",
    },
    Entry {
        code: Code::FormatFailed,
        id: "E7001",
        exit: EXIT_RUNTIME_ERROR,
        title: "Format failed",
        title_fr: "Échec du formatage",
        causes: &[
            "drive too small or too large for the requested table or filesystem",
            "write error, or read-back different from what was written",
            "system tool failure",
        ],
        remedy: "See `bonk format --dry-run`: it says what would be done, writing nothing. Another `--fs` or `--table` may fit.",
    },
    Entry {
        code: Code::FilesystemUnavailable,
        id: "E7002",
        exit: EXIT_RUNTIME_ERROR,
        title: "Filesystem unavailable on this host",
        title_fr: "Système de fichiers indisponible sur cet hôte",
        causes: &[
            "NTFS and ext4 go through system tools: the tool or service is missing",
            "`--simulate`: only FAT32 and exFAT can be written to an image file",
        ],
        remedy: "See `bonk capabilities`. Install the named tool, or choose `--fs fat32` or `--fs exfat`, written by Bonk itself.",
    },
    Entry {
        code: Code::NotAVault,
        id: "E7003",
        exit: EXIT_RUNTIME_ERROR,
        title: "No readable Bonk vault on this disk",
        title_fr: "Aucun Bonk Vault lisible sur ce disque",
        causes: &[
            "the disk was not prepared by `bonk vault init`",
            "the first partition is not exFAT labelled BonkVault, or the second is not an EFI system partition",
            "the exFAT volume is damaged",
        ],
        remedy: "Prepare the disk with `bonk vault init`, which erases it. A damaged volume can be checked by the system's exFAT tool first.",
    },
    Entry {
        code: Code::IsoNotForVault,
        id: "E7004",
        exit: EXIT_USAGE,
        title: "This ISO cannot start from the vault",
        title_fr: "Cette ISO ne peut pas démarrer depuis le coffre",
        causes: &[
            "not an ISO 9660 image",
            "not a family the vault starts (`bonk info <iso>` names the family of an ISO)",
            "a name not ending in .iso: the vault menu would not list it",
        ],
        remedy: "Write the image on its own drive with `bonk write`.",
    },
    Entry {
        code: Code::VaultNoRoom,
        id: "E7005",
        exit: EXIT_RUNTIME_ERROR,
        title: "Not enough room on the vault",
        title_fr: "Pas assez de place sur le coffre",
        causes: &[
            "no free contiguous space as large as the ISO: a live system needs it in one piece",
            "the vault's root directory is full",
        ],
        remedy: "Remove an ISO with `bonk vault remove`, or prepare a larger drive.",
    },
    Entry {
        code: Code::VaultEntry,
        id: "E7006",
        exit: EXIT_USAGE,
        title: "ISO name already on the vault, or not on it",
        title_fr: "Nom d'ISO déjà présent sur le coffre, ou absent",
        causes: &[
            "`bonk vault add`: an ISO of the same name, case aside, is already there",
            "`bonk vault remove`: no ISO of that name at the root of the vault",
        ],
        remedy: "List the vault with `bonk vault list`.",
    },
];

impl Code {
    pub fn entry(self) -> &'static Entry {
        CATALOG
            .iter()
            .find(|entry| entry.code == self)
            .unwrap_or(&CATALOG[0])
    }

    pub fn id(self) -> &'static str {
        self.entry().id
    }

    pub fn exit(self) -> u8 {
        self.entry().exit
    }

    pub fn of_enumeration(error: &EnumerateError) -> Self {
        match error {
            EnumerateError::Unsupported { .. } | EnumerateError::ThroughTermuxUsb => {
                Self::EnumerationUnsupported
            }
            _ => Self::EnumerationFailed,
        }
    }
}

pub fn lookup(text: &str) -> Option<&'static Entry> {
    CATALOG
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(text.trim()))
}
