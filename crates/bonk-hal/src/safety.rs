use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::disk::{Bus, Disk, DiskKind, Partition};

/// The mount must be under one of these: `/media` itself does not count.
const USER_MOUNT_PREFIXES: [&str; 3] = ["/media/", "/run/media/", "/Volumes/"];

/// RAID, LVM, ZFS and Storage Spaces member signatures, lower case. OS adapters map their names to `blkid`'s;
/// Storage Spaces has none, hence `storage_spaces_member`.
const AGGREGATE_SIGNATURES: [&str; 8] = [
    "ldm_member",
    "linux_raid_member",
    "ddf_raid_member",
    "isw_raid_member",
    "lvm2_member",
    "lvm1_member",
    "zfs_member",
    "storage_spaces_member",
];

const SWAP_SIGNATURES: [&str; 2] = ["swap", "swsuspend"];

/// Explicit user settings; everything is refused by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct FilterOptions {
    /// Show internal non-system disks too, with a stronger warning.
    pub show_internal: bool,
    /// Explicit test mode: allow virtual disks (loop, zram, VM disk).
    pub allow_virtual: bool,
}

/// Warning attached to an offered disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Warning {
    None,
    /// Internal non-system disk, shown on request: stronger confirmation.
    InternalDisk,
    /// Virtual disk, allowed by test mode.
    VirtualDisk,
}

/// Why a non-forbidden disk is hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HiddenReason {
    /// Non-removable (or unknown) bus, and the option to show internal disks is off.
    InternalBus,
    /// The device reports 0 bytes: card reader without a card, detached loop device.
    NoMedium,
}

/// Exclusion reason: the disk is never offered or writable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Exclusion {
    /// Host system volume (root, `%SystemDrive%`, boot volume).
    SystemVolume { partition: String },
    /// EFI partition the host booted from.
    ActiveEsp { partition: String },
    /// Swap or resume-from-sleep space.
    Swap { partition: String },
    /// Mounted by the system outside user mount points.
    MountedOutsideUserPaths { partition: String, mount: String },
    /// Member of a RAID, LVM, ZFS or Storage Spaces.
    AggregateMember { device: String, signature: String },
    /// Another device is stacked on it (active RAID, LVM, unlocked encrypted volume).
    Stacked {
        device: String,
        holders: Vec<String>,
    },
    /// Host virtual disk, outside test mode.
    VirtualDisk { kind: DiskKind },
}

/// Filter verdict for a disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Eligibility {
    /// Offered to the user and writable.
    Offered { warning: Warning },
    /// Not forbidden, but hidden with the current settings.
    Hidden { reason: HiddenReason },
    /// Never offered, never writable. All reasons are listed, so they can be explained.
    Excluded { reasons: Vec<Exclusion> },
}

impl Eligibility {
    /// The guard to call before any write.
    #[must_use]
    pub fn is_writable(&self) -> bool {
        matches!(self, Self::Offered { .. })
    }

    /// Writable only once the user confirms erasing a disk inside the machine.
    #[must_use]
    pub fn is_internal(&self) -> bool {
        matches!(
            self,
            Self::Offered {
                warning: Warning::InternalDisk
            }
        )
    }
}

#[must_use]
pub fn evaluate(disk: &Disk, options: FilterOptions) -> Eligibility {
    decide(disk, options, &mut Tracer(None))
}

/// Also returns the check of each rule, fired or not, with the facts read, as `bonk debug filter` shows. Same
/// code as [`evaluate`], so the same verdict; a test checks it too.
#[must_use]
pub fn evaluate_traced(disk: &Disk, options: FilterOptions) -> (Eligibility, Vec<RuleTrace>) {
    let mut trace = Vec::new();
    let verdict = decide(disk, options, &mut Tracer(Some(&mut trace)));
    (verdict, trace)
}

/// Examination of a filter rule on a disk or partition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleTrace {
    /// Stable identifier of the rule (the same as the exclusion reason it produces).
    pub rule: &'static str,
    /// What is examined: path of the disk or partition.
    pub subject: String,
    /// The facts read by the rule.
    pub facts: String,
    /// The rule produced an exclusion (for `bus`, it decided whether the disk is offered).
    pub fired: bool,
}

struct Tracer<'t>(Option<&'t mut Vec<RuleTrace>>);

impl Tracer<'_> {
    fn note(
        &mut self,
        rule: &'static str,
        subject: &str,
        fired: bool,
        facts: impl FnOnce() -> String,
    ) {
        if let Some(trace) = self.0.as_mut() {
            trace.push(RuleTrace {
                rule,
                subject: subject.to_owned(),
                facts: facts(),
                fired,
            });
        }
    }
}

fn decide(disk: &Disk, options: FilterOptions, tracer: &mut Tracer<'_>) -> Eligibility {
    let reasons = exclusions(disk, options, tracer);
    let no_medium = disk.size_bytes == 0;
    tracer.note(
        "no_medium",
        &disk.path,
        no_medium && reasons.is_empty(),
        || format!("size_bytes={}", disk.size_bytes),
    );
    let verdict = if reasons.is_empty() {
        bus_verdict(disk, options, no_medium)
    } else {
        Eligibility::Excluded { reasons }
    };
    // The bus rule only applies to a disk no exclusion removed.
    let excluded = matches!(verdict, Eligibility::Excluded { .. });
    tracer.note("bus", &disk.path, !excluded, || {
        format!(
            "bus={:?} removable_bus={} show_internal={} allow_virtual={} -> {}",
            disk.bus,
            disk.bus.is_removable(),
            options.show_internal,
            options.allow_virtual,
            if excluded {
                "not reached (excluded above)"
            } else {
                crate::describe::verdict_badge(&verdict, crate::describe::Lang::En)
            }
        )
    });
    verdict
}

fn exclusions(disk: &Disk, options: FilterOptions, tracer: &mut Tracer<'_>) -> Vec<Exclusion> {
    let mut reasons = Vec::new();
    let virtual_disk = disk.kind != DiskKind::Physical && !options.allow_virtual;
    tracer.note("virtual_disk", &disk.path, virtual_disk, || {
        format!(
            "kind={:?} allow_virtual={}",
            disk.kind, options.allow_virtual
        )
    });
    if virtual_disk {
        reasons.push(Exclusion::VirtualDisk { kind: disk.kind });
    }
    // Swap on the whole disk, without a partition: the partition rule does not see it.
    let swap = disk
        .fs_type
        .as_deref()
        .is_some_and(|signature| is_one_of(signature, &SWAP_SIGNATURES));
    tracer.note("swap", &disk.path, swap, || {
        format!("whole-disk signature={:?}", disk.fs_type)
    });
    if swap {
        reasons.push(Exclusion::Swap {
            partition: disk.path.clone(),
        });
    }
    push_device_exclusions(
        &mut reasons,
        tracer,
        &disk.path,
        disk.fs_type.as_deref(),
        &disk.holders,
    );
    for partition in &disk.partitions {
        push_partition_exclusions(&mut reasons, tracer, disk.bus, partition);
    }
    reasons
}

fn bus_verdict(disk: &Disk, options: FilterOptions, no_medium: bool) -> Eligibility {
    if no_medium {
        Eligibility::Hidden {
            reason: HiddenReason::NoMedium,
        }
    } else if disk.bus.is_removable() {
        Eligibility::Offered {
            warning: Warning::None,
        }
    } else if options.allow_virtual && disk.bus == Bus::Virtual {
        Eligibility::Offered {
            warning: Warning::VirtualDisk,
        }
    } else if options.show_internal {
        Eligibility::Offered {
            warning: Warning::InternalDisk,
        }
    } else {
        Eligibility::Hidden {
            reason: HiddenReason::InternalBus,
        }
    }
}

fn push_device_exclusions(
    reasons: &mut Vec<Exclusion>,
    tracer: &mut Tracer<'_>,
    device: &str,
    fs_type: Option<&str>,
    holders: &[String],
) {
    let aggregate = fs_type.is_some_and(|signature| is_one_of(signature, &AGGREGATE_SIGNATURES));
    tracer.note("aggregate_member", device, aggregate, || {
        format!("signature={fs_type:?}")
    });
    if let (true, Some(signature)) = (aggregate, fs_type) {
        reasons.push(Exclusion::AggregateMember {
            device: device.to_owned(),
            signature: signature.to_owned(),
        });
    }
    tracer.note("stacked", device, !holders.is_empty(), || {
        format!("holders={holders:?}")
    });
    if !holders.is_empty() {
        reasons.push(Exclusion::Stacked {
            device: device.to_owned(),
            holders: holders.to_vec(),
        });
    }
}

fn push_partition_exclusions(
    reasons: &mut Vec<Exclusion>,
    tracer: &mut Tracer<'_>,
    bus: Bus,
    partition: &Partition,
) {
    let path = partition.path.as_str();
    tracer.note("system_volume", path, partition.is_system_volume, || {
        format!("is_system_volume={}", partition.is_system_volume)
    });
    if partition.is_system_volume {
        reasons.push(Exclusion::SystemVolume {
            partition: partition.path.clone(),
        });
    }
    tracer.note("active_esp", path, partition.is_active_esp, || {
        format!("is_active_esp={}", partition.is_active_esp)
    });
    if partition.is_active_esp {
        reasons.push(Exclusion::ActiveEsp {
            partition: partition.path.clone(),
        });
    }
    let swap = partition
        .fs_type
        .as_deref()
        .is_some_and(|signature| is_one_of(signature, &SWAP_SIGNATURES));
    tracer.note("swap", path, swap, || {
        format!("signature={:?}", partition.fs_type)
    });
    if swap {
        reasons.push(Exclusion::Swap {
            partition: partition.path.clone(),
        });
    }
    push_device_exclusions(
        reasons,
        tracer,
        &partition.path,
        partition.fs_type.as_deref(),
        &partition.holders,
    );
    push_mount_exclusions(reasons, tracer, bus, partition);
}

fn push_mount_exclusions(
    reasons: &mut Vec<Exclusion>,
    tracer: &mut Tracer<'_>,
    bus: Bus,
    partition: &Partition,
) {
    let path = partition.path.as_str();
    if partition.mount_points.is_empty() {
        tracer.note("mounted_outside_user_paths", path, false, || {
            "not mounted".to_owned()
        });
    }
    for mount in &partition.mount_points {
        let outside = !is_user_mount(mount, bus);
        tracer.note("mounted_outside_user_paths", path, outside, || {
            format!("mount={mount:?} bus={bus:?} user_mount={}", !outside)
        });
        if outside {
            reasons.push(Exclusion::MountedOutsideUserPaths {
                partition: partition.path.clone(),
                mount: mount.clone(),
            });
        }
    }
}

fn is_one_of(signature: &str, list: &[&str]) -> bool {
    list.iter()
        .any(|known| signature.eq_ignore_ascii_case(known))
}

/// Under `/media`, `/run/media` or `/Volumes`, or the root of a drive letter on a removable bus. A letter on
/// an internal bus is a system mount: a letter alone does not tell data from system.
fn is_user_mount(mount: &str, bus: Bus) -> bool {
    // A real mount point is canonical; `..` can only be an escape attempt or corrupt data: refuse both.
    if mount.split(['/', '\\']).any(|part| part == "..") {
        return false;
    }
    for prefix in USER_MOUNT_PREFIXES {
        if let Some(rest) = mount.strip_prefix(prefix) {
            return !rest.is_empty();
        }
    }
    is_drive_letter_root(mount) && bus.is_removable()
}

/// `E:`, `E:\` or `E:/`, not a folder mounted under a letter.
fn is_drive_letter_root(mount: &str) -> bool {
    let bytes = mount.as_bytes();
    matches!(bytes, [letter, b':'] | [letter, b':', b'\\' | b'/'] if letter.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(path: &str) -> Partition {
        Partition {
            path: path.to_owned(),
            label: None,
            fs_type: None,
            size_bytes: 1 << 30,
            mount_points: vec![],
            holders: vec![],
            is_system_volume: false,
            is_active_esp: false,
        }
    }

    fn disk(bus: Bus, partitions: Vec<Partition>) -> Disk {
        Disk {
            id: "test-disk".to_owned(),
            path: "/dev/sdx".to_owned(),
            model: "Test".to_owned(),
            serial: None,
            size_bytes: 8 << 30,
            bus,
            kind: DiskKind::Physical,
            removable_flag: false,
            logical_block_size: None,
            location: None,
            fs_type: None,
            holders: vec![],
            partitions,
        }
    }

    fn excluded(verdict: &Eligibility) -> &[Exclusion] {
        match verdict {
            Eligibility::Excluded { reasons } => reasons,
            other => panic!("expected Excluded, got {other:?}"),
        }
    }

    #[test]
    fn only_an_offered_internal_disk_is_internal() {
        let offered = |warning| Eligibility::Offered { warning };
        assert!(offered(Warning::InternalDisk).is_internal());
        assert!(!offered(Warning::None).is_internal());
        assert!(!offered(Warning::VirtualDisk).is_internal());
        let hidden = Eligibility::Hidden {
            reason: HiddenReason::InternalBus,
        };
        assert!(!hidden.is_internal());
        assert!(!Eligibility::Excluded { reasons: vec![] }.is_internal());
    }

    #[test]
    fn user_mount_points() {
        for mount in [
            "/media/alice/KEY",
            "/run/media/alice/KEY",
            "/Volumes/KEY",
            "/media/x",
        ] {
            assert!(is_user_mount(mount, Bus::Usb), "{mount}");
        }
    }

    #[test]
    fn system_mount_points() {
        for mount in [
            "/",
            "/boot",
            "/boot/efi",
            "/mnt/key",
            "/media",
            "/media/",
            "/run/media",
            "/Volumes",
            "/mediafoo/x",
            "/home/alice/media/x",
            "/Media/x",
            "/media/../etc",
            "/media/alice/../../boot",
            "",
        ] {
            assert!(!is_user_mount(mount, Bus::Usb), "{mount:?}");
        }
    }

    #[test]
    fn drive_letters() {
        for mount in ["E:", "E:\\", "e:/"] {
            assert!(is_user_mount(mount, Bus::Usb), "{mount}");
            assert!(is_user_mount(mount, Bus::Sd), "{mount}");
            assert!(!is_user_mount(mount, Bus::Sata), "{mount} on internal bus");
            assert!(
                !is_user_mount(mount, Bus::Unknown),
                "{mount} on unknown bus"
            );
        }
        for mount in [
            "E:\\folder",
            "E:\\..\\Windows",
            "EE:\\",
            "1:\\",
            "\\\\server\\share",
        ] {
            assert!(!is_user_mount(mount, Bus::Usb), "{mount}");
        }
    }

    #[test]
    fn unmounted_usb_key_is_offered() {
        let verdict = evaluate(
            &disk(Bus::Usb, vec![part("/dev/sdx1")]),
            FilterOptions::default(),
        );
        assert_eq!(
            verdict,
            Eligibility::Offered {
                warning: Warning::None
            }
        );
        assert!(verdict.is_writable());
    }

    #[test]
    fn removable_flag_does_not_decide() {
        let mut usb = disk(Bus::Usb, vec![]);
        usb.removable_flag = false;
        assert!(evaluate(&usb, FilterOptions::default()).is_writable());

        let mut internal = disk(Bus::Sata, vec![]);
        internal.removable_flag = true;
        assert_eq!(
            evaluate(&internal, FilterOptions::default()),
            Eligibility::Hidden {
                reason: HiddenReason::InternalBus
            }
        );
    }

    #[test]
    fn unknown_bus_is_treated_as_internal() {
        let verdict = evaluate(&disk(Bus::Unknown, vec![]), FilterOptions::default());
        assert!(!verdict.is_writable());
        let verdict = evaluate(
            &disk(Bus::Unknown, vec![]),
            FilterOptions {
                show_internal: true,
                ..FilterOptions::default()
            },
        );
        assert_eq!(
            verdict,
            Eligibility::Offered {
                warning: Warning::InternalDisk
            }
        );
    }

    #[test]
    fn every_reason_is_listed() {
        let mut system = part("/dev/sdx1");
        system.is_system_volume = true;
        system.mount_points = vec!["/".to_owned()];
        let mut swap = part("/dev/sdx2");
        swap.fs_type = Some("swap".to_owned());
        let verdict = evaluate(
            &disk(Bus::Usb, vec![system, swap]),
            FilterOptions::default(),
        );
        assert_eq!(
            excluded(&verdict),
            [
                Exclusion::SystemVolume {
                    partition: "/dev/sdx1".to_owned()
                },
                Exclusion::MountedOutsideUserPaths {
                    partition: "/dev/sdx1".to_owned(),
                    mount: "/".to_owned()
                },
                Exclusion::Swap {
                    partition: "/dev/sdx2".to_owned()
                },
            ]
        );
    }

    #[test]
    fn exclusion_wins_over_options() {
        let mut system = part("/dev/sdx1");
        system.is_system_volume = true;
        let options = FilterOptions {
            show_internal: true,
            allow_virtual: true,
        };
        assert!(!evaluate(&disk(Bus::Usb, vec![system.clone()]), options).is_writable());
        assert!(!evaluate(&disk(Bus::Sata, vec![system]), options).is_writable());
    }

    #[test]
    fn array_signature_ignores_case() {
        let mut member = part("/dev/sdx1");
        member.fs_type = Some("LVM2_member".to_owned());
        let verdict = evaluate(&disk(Bus::Usb, vec![member]), FilterOptions::default());
        assert!(matches!(
            excluded(&verdict),
            [Exclusion::AggregateMember { .. }]
        ));
    }

    #[test]
    fn whole_disk_member_of_an_array_or_stacked() {
        let mut nu = disk(Bus::Usb, vec![]);
        nu.fs_type = Some("zfs_member".to_owned());
        assert!(!evaluate(&nu, FilterOptions::default()).is_writable());

        let mut stacked = disk(Bus::Usb, vec![]);
        stacked.holders = vec!["md0".to_owned()];
        assert!(!evaluate(&stacked, FilterOptions::default()).is_writable());
    }

    #[test]
    fn virtual_disk_excluded_except_in_test_mode() {
        let mut lo = disk(Bus::Virtual, vec![]);
        lo.kind = DiskKind::Loop;
        let verdict = evaluate(&lo, FilterOptions::default());
        assert_eq!(
            excluded(&verdict),
            [Exclusion::VirtualDisk {
                kind: DiskKind::Loop
            }]
        );
        let verdict = evaluate(
            &lo,
            FilterOptions {
                allow_virtual: true,
                ..FilterOptions::default()
            },
        );
        assert_eq!(
            verdict,
            Eligibility::Offered {
                warning: Warning::VirtualDisk
            }
        );
    }

    fn fired(trace: &[RuleTrace]) -> Vec<(&'static str, &str)> {
        trace
            .iter()
            .filter(|t| t.fired && t.rule != "bus")
            .map(|t| (t.rule, t.subject.as_str()))
            .collect()
    }

    #[test]
    fn trace_gives_the_same_verdict_and_lists_the_applied_rules() {
        let mut system = part("/dev/sdx1");
        system.is_system_volume = true;
        system.mount_points = vec!["/".to_owned()];
        let usb = disk(Bus::Usb, vec![system]);
        let options = FilterOptions::default();
        let (verdict, trace) = evaluate_traced(&usb, options);
        assert_eq!(verdict, evaluate(&usb, options));
        assert_eq!(
            fired(&trace),
            [
                ("system_volume", "/dev/sdx1"),
                ("mounted_outside_user_paths", "/dev/sdx1")
            ]
        );
        let esp = trace.iter().find(|t| t.rule == "active_esp");
        assert!(esp.is_some_and(|t| !t.fired && t.facts == "is_active_esp=false"));
        let mount = trace
            .iter()
            .find(|t| t.rule == "mounted_outside_user_paths");
        assert!(mount.is_some_and(
            |t| t.facts.contains("mount=\"/\"") && t.facts.contains("user_mount=false")
        ));
        let bus = trace.iter().find(|t| t.rule == "bus");
        assert!(bus.is_some_and(|t| !t.fired && t.facts.contains("not reached")));
    }

    #[test]
    fn offered_disk_trace_stops_at_the_bus_rule() {
        let usb = disk(Bus::Usb, vec![part("/dev/sdx1")]);
        let (verdict, trace) = evaluate_traced(&usb, FilterOptions::default());
        assert!(verdict.is_writable());
        assert!(fired(&trace).is_empty());
        let bus = trace.last();
        assert!(bus.is_some_and(|t| t.rule == "bus" && t.fired && t.facts.contains("OFFERED")));
        assert!(
            trace
                .iter()
                .any(|t| t.rule == "mounted_outside_user_paths" && t.facts == "not mounted")
        );
    }

    #[test]
    fn rules_have_stable_ids_and_match_the_reasons() {
        let known = [
            "virtual_disk",
            "swap",
            "aggregate_member",
            "stacked",
            "system_volume",
            "active_esp",
            "mounted_outside_user_paths",
            "no_medium",
            "bus",
        ];
        let mut lvm = part("/dev/sdx1");
        lvm.fs_type = Some("LVM2_member".to_owned());
        lvm.holders = vec!["dm-0".to_owned()];
        let (_, trace) = evaluate_traced(&disk(Bus::Usb, vec![lvm]), FilterOptions::default());
        assert!(trace.iter().all(|t| known.contains(&t.rule)), "{trace:?}");
        assert_eq!(
            fired(&trace),
            [("aggregate_member", "/dev/sdx1"), ("stacked", "/dev/sdx1")]
        );
    }

    #[test]
    fn test_mode_does_not_open_internal_disks() {
        let verdict = evaluate(
            &disk(Bus::Sata, vec![]),
            FilterOptions {
                allow_virtual: true,
                ..FilterOptions::default()
            },
        );
        assert!(!verdict.is_writable());
    }
}
