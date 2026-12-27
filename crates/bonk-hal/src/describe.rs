// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::disk::{Bus, DiskKind};
use crate::lang::Lang;
use crate::safety::{Eligibility, Exclusion, HiddenReason, Warning};

#[must_use]
pub fn bus_label(bus: Bus, lang: Lang) -> &'static str {
    match bus {
        Bus::Usb => "usb",
        Bus::Sd => "sd",
        Bus::Thunderbolt => "thunderbolt",
        Bus::Sata => "sata",
        Bus::Nvme => "nvme",
        Bus::Scsi => "scsi",
        Bus::Virtual => lang.pick("virtual", "virtuel"),
        Bus::Unknown => lang.pick("unknown", "inconnu"),
    }
}

#[must_use]
pub fn kind_label(kind: DiskKind, lang: Lang) -> &'static str {
    match kind {
        DiskKind::Physical => lang.pick("physical", "physique"),
        DiskKind::Loop => "loop",
        DiskKind::Zram => "zram",
        DiskKind::HostVirtual => lang.pick("virtual machine", "machine virtuelle"),
    }
}

#[must_use]
pub fn state_label(eligibility: &Eligibility, lang: Lang) -> String {
    match eligibility {
        Eligibility::Offered { warning } => match warning {
            Warning::None => lang.pick("offered", "proposé").to_owned(),
            Warning::InternalDisk => lang
                .pick(
                    "offered (internal disk: stronger confirmation)",
                    "proposé (disque interne : confirmation renforcée)",
                )
                .to_owned(),
            Warning::VirtualDisk => lang
                .pick(
                    "offered (virtual disk, test mode)",
                    "proposé (disque virtuel, mode test)",
                )
                .to_owned(),
        },
        Eligibility::Hidden { reason } => match reason {
            HiddenReason::InternalBus => lang
                .pick(
                    "hidden (internal bus; --show-internal to show it)",
                    "non affiché (bus interne ; --show-internal pour l'afficher)",
                )
                .to_owned(),
            HiddenReason::NoMedium => lang
                .pick(
                    "hidden (no medium: 0 bytes)",
                    "non affiché (aucun support : 0 octet)",
                )
                .to_owned(),
        },
        Eligibility::Excluded { reasons } => {
            let texts: Vec<String> = reasons.iter().map(|r| exclusion_label(r, lang)).collect();
            match lang {
                Lang::En => format!("forbidden: {}", texts.join("; ")),
                Lang::Fr => format!("interdit : {}", texts.join(" ; ")),
            }
        }
    }
}

#[must_use]
pub fn verdict_badge(eligibility: &Eligibility, lang: Lang) -> &'static str {
    match eligibility {
        Eligibility::Offered {
            warning: Warning::None,
        } => lang.pick("OFFERED", "PROPOSÉ"),
        Eligibility::Offered { .. } => lang.pick("OFFERED - WARNING", "PROPOSÉ - ATTENTION"),
        Eligibility::Hidden { .. } => lang.pick("HIDDEN", "NON AFFICHÉ"),
        Eligibility::Excluded { .. } => lang.pick("FORBIDDEN", "INTERDIT"),
    }
}

#[must_use]
pub(crate) fn exclusion_label(reason: &Exclusion, lang: Lang) -> String {
    match (reason, lang) {
        (Exclusion::SystemVolume { partition }, Lang::En) => format!("system volume ({partition})"),
        (Exclusion::SystemVolume { partition }, Lang::Fr) => {
            format!("volume système ({partition})")
        }
        (Exclusion::ActiveEsp { partition }, Lang::En) => {
            format!("active EFI partition ({partition})")
        }
        (Exclusion::ActiveEsp { partition }, Lang::Fr) => {
            format!("partition EFI active ({partition})")
        }
        (Exclusion::Swap { partition }, Lang::En) => format!("swap space ({partition})"),
        (Exclusion::Swap { partition }, Lang::Fr) => format!("espace d'échange ({partition})"),
        (Exclusion::MountedOutsideUserPaths { partition, mount }, Lang::En) => {
            format!("{partition} mounted on {mount}")
        }
        (Exclusion::MountedOutsideUserPaths { partition, mount }, Lang::Fr) => {
            format!("{partition} monté sur {mount}")
        }
        (Exclusion::AggregateMember { device, signature }, Lang::En) => {
            format!("{device} is an aggregate member ({signature})")
        }
        (Exclusion::AggregateMember { device, signature }, Lang::Fr) => {
            format!("{device} membre d'un agrégat ({signature})")
        }
        (Exclusion::Stacked { device, holders }, Lang::En) => {
            format!("{device} used by {}", holders.join(", "))
        }
        (Exclusion::Stacked { device, holders }, Lang::Fr) => {
            format!("{device} utilisé par {}", holders.join(", "))
        }
        (Exclusion::VirtualDisk { kind }, Lang::En) => {
            format!("virtual disk ({})", kind_label(*kind, lang))
        }
        (Exclusion::VirtualDisk { kind }, Lang::Fr) => {
            format!("disque virtuel ({})", kind_label(*kind, lang))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbidden_disk_state_lists_every_reason() {
        let verdict = Eligibility::Excluded {
            reasons: vec![
                Exclusion::SystemVolume {
                    partition: "/dev/sda1".to_owned(),
                },
                Exclusion::Swap {
                    partition: "/dev/sda2".to_owned(),
                },
            ],
        };
        assert_eq!(
            state_label(&verdict, Lang::En),
            "forbidden: system volume (/dev/sda1); swap space (/dev/sda2)"
        );
        assert_eq!(
            state_label(&verdict, Lang::Fr),
            "interdit : volume système (/dev/sda1) ; espace d'échange (/dev/sda2)"
        );
    }
}
