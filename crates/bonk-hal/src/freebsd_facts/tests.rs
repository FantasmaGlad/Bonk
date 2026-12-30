// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::disk::{Bus, DiskKind};
use crate::image::Access;
use crate::safety::{Eligibility, Exclusion, FilterOptions, evaluate};
use crate::target::{OpenTargetError, TargetIdentity, reverify};

const CONFXML_15_1_AMD64: &str =
    include_str!("../../tests/fixtures/freebsd/15.1-amd64-confxml.xml");

const MSGBUF: &str = "kbd1 at kbdmux0\n\
    cd0 at ahcich2 bus 0 scbus2 target 0 lun 0\n\
    umass0:6:0: Attached to scbus6\n\
    da0 at umass-sim0 bus 0 scbus6 target 0 lun 0\n\
    da1 at umass-sim1 bus 1 scbus7 target 0 lun 0\n";

fn mount(from: &str, on: &str, fs: &str) -> RawMount {
    RawMount {
        from: from.to_owned(),
        on: on.to_owned(),
        fs: fs.to_owned(),
    }
}

fn mounts() -> Vec<RawMount> {
    vec![
        mount("/dev/gpt/rootfs", "/", "ufs"),
        mount("devfs", "/dev", "devfs"),
        mount("/dev/gpt/efiboot0", "/boot/efi", "msdosfs"),
        mount("/dev/da0p1", "/media/KEYDATA", "msdosfs"),
        mount("tank", "/tank", "zfs"),
        mount("/dev/md1p1.eli", "/srv/secret", "ufs"),
    ]
}

fn facts() -> Result<RawFacts, EnumerateError> {
    Ok(RawFacts {
        geoms: geoms_from_confxml(CONFXML_15_1_AMD64)?,
        attachments: attachments_from_msgbuf(MSGBUF),
        mounts: mounts(),
    })
}

fn find<'a>(disks: &'a [Disk], path: &str) -> &'a Disk {
    disks
        .iter()
        .find(|disk| disk.path == path)
        .unwrap_or_else(|| panic!("{path} is not listed"))
}

fn excluded(disk: &Disk) -> Vec<Exclusion> {
    match evaluate(disk, FilterOptions::default()) {
        Eligibility::Excluded { reasons } => reasons,
        other => panic!("{} is not excluded: {other:?}", disk.path),
    }
}

fn as_vnode(facts: &mut RawFacts, names: &[&str]) {
    for provider in facts.geoms.iter_mut().flat_map(|g| &mut g.providers) {
        if names.contains(&provider.name.as_str()) {
            provider.kind = Some("vnode".to_owned());
        }
    }
}

#[test]
fn whole_disks_are_the_disk_and_file_backed_memory_disks() -> Result<(), EnumerateError> {
    let disks = normalize(&facts()?)?;
    let mut paths: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "/dev/da0",
            "/dev/da1",
            "/dev/md0",
            "/dev/md4",
            "/dev/vtbd0",
            "/dev/vtbd1"
        ]
    );
    Ok(())
}

#[test]
fn mounted_usb_key_under_media_is_offered() -> Result<(), EnumerateError> {
    let disks = normalize(&facts()?)?;
    let key = find(&disks, "/dev/da0");
    assert_eq!((key.bus, key.kind), (Bus::Usb, DiskKind::Physical));
    assert_eq!(key.model, "QEMU QEMU HARDDISK");
    assert_eq!(key.serial.as_deref(), Some("1-0000:00:02.0-1"));
    assert_eq!(key.id, "usb-1-0000:00:02.0-1");
    assert_eq!(key.location, None);
    assert_eq!(
        (key.size_bytes, key.logical_block_size),
        (67_108_864, Some(512))
    );
    let [partition] = key.partitions.as_slice() else {
        panic!("one partition expected: {:?}", key.partitions);
    };
    assert_eq!(partition.path, "/dev/da0p1");
    assert_eq!(partition.label.as_deref(), Some("KEYDATA"));
    assert_eq!(partition.mount_points, ["/media/KEYDATA"]);
    assert!(matches!(
        evaluate(key, FilterOptions::default()),
        Eligibility::Offered { .. }
    ));
    assert!(matches!(
        evaluate(find(&disks, "/dev/da1"), FilterOptions::default()),
        Eligibility::Offered { .. }
    ));
    Ok(())
}

#[test]
fn a_mount_of_the_whole_disk_counts_beside_its_partitions() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    facts.mounts.push(mount("/dev/da0", "/mnt/live", "cd9660"));
    let disks = normalize(&facts)?;
    let key = find(&disks, "/dev/da0");
    assert!(crate::target::mount_points(key).contains(&"/mnt/live".to_owned()));
    assert!(matches!(
        excluded(key).as_slice(),
        [Exclusion::MountedOutsideUserPaths { mount, .. }] if mount == "/mnt/live"
    ));
    Ok(())
}

#[test]
fn system_disk_is_virtual_and_holds_root_swap_and_the_active_esp() -> Result<(), EnumerateError> {
    let disks = normalize(&facts()?)?;
    let system = find(&disks, "/dev/vtbd0");
    assert_eq!(
        (system.bus, system.kind),
        (Bus::Virtual, DiskKind::HostVirtual)
    );
    let part = |path: &str| {
        system
            .partitions
            .iter()
            .find(|p| p.path == path)
            .unwrap_or_else(|| panic!("{path} missing"))
    };
    assert!(part("/dev/vtbd0p4").is_system_volume);
    assert_eq!(part("/dev/vtbd0p4").mount_points, ["/"]);
    assert_eq!(part("/dev/vtbd0p3").fs_type.as_deref(), Some("swap"));
    assert!(part("/dev/vtbd0p2").is_active_esp);
    assert_eq!(part("/dev/vtbd0p2").mount_points, ["/boot/efi"]);
    assert!(!part("/dev/vtbd0p1").is_active_esp);
    let reasons = excluded(system);
    assert!(
        reasons
            .iter()
            .any(|r| matches!(r, Exclusion::SystemVolume { .. }))
    );
    assert!(reasons.iter().any(|r| matches!(r, Exclusion::Swap { .. })));
    assert!(
        reasons
            .iter()
            .any(|r| matches!(r, Exclusion::ActiveEsp { .. }))
    );
    Ok(())
}

#[test]
fn zfs_pool_member_is_an_aggregate_member() -> Result<(), EnumerateError> {
    let disks = normalize(&facts()?)?;
    let pool = find(&disks, "/dev/md0");
    assert_eq!((pool.bus, pool.kind), (Bus::Virtual, DiskKind::Loop));
    assert_eq!(pool.fs_type.as_deref(), Some("zfs_member"));
    let options = FilterOptions {
        allow_virtual: true,
        ..FilterOptions::default()
    };
    assert!(matches!(
        evaluate(pool, options),
        Eligibility::Excluded { reasons }
            if matches!(reasons.as_slice(), [Exclusion::AggregateMember { .. }])
    ));
    Ok(())
}

#[test]
fn encrypted_and_mirrored_devices_are_holders() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    as_vnode(&mut facts, &["md1", "md2", "md3"]);
    let disks = normalize(&facts)?;
    let secret = &find(&disks, "/dev/md1").partitions[0];
    assert_eq!(secret.path, "/dev/md1p1");
    assert_eq!(secret.holders, ["md1p1.eli"]);
    assert_eq!(secret.mount_points, ["/srv/secret"]);
    for member in ["/dev/md2", "/dev/md3"] {
        assert_eq!(find(&disks, member).holders, ["mirror/gm0"]);
    }
    Ok(())
}

#[test]
fn without_a_root_mount_the_enumeration_fails() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    facts.mounts.retain(|m| m.on != "/");
    assert!(matches!(
        normalize(&facts),
        Err(EnumerateError::Malformed { .. })
    ));
    facts.mounts.push(mount("/dev/nonexistent0", "/", "ufs"));
    assert!(normalize(&facts).is_err());
    Ok(())
}

#[test]
fn zfs_root_needs_a_pool_member() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    facts.mounts.retain(|m| m.on != "/");
    facts.mounts.push(mount("zroot/ROOT/default", "/", "zfs"));
    assert!(normalize(&facts).is_ok());
    facts.geoms.retain(|g| g.class != "ZFS::VDEV");
    assert!(normalize(&facts).is_err());
    Ok(())
}

#[test]
fn whole_disk_file_system_is_seen_as_a_volume() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    facts.mounts.push(mount("/dev/da1", "/mnt", "msdosfs"));
    let disks = normalize(&facts)?;
    let key = find(&disks, "/dev/da1");
    assert_eq!(key.partitions[0].path, "/dev/da1");
    assert!(
        excluded(key)
            .iter()
            .any(|r| matches!(r, Exclusion::MountedOutsideUserPaths { .. }))
    );
    Ok(())
}

#[test]
fn bus_comes_from_the_latest_attachment_or_stays_unknown() -> Result<(), EnumerateError> {
    let found = attachments_from_msgbuf(
        "da0 at umass-sim0 bus 0 scbus6 target 0 lun 0\n\
         da0: <QEMU> detached\n\
         da0 at mps0 bus 0 scbus8 target 1 lun 0\n\
         ada0 at ahcich1 bus 0 scbus1 target 0 lun 0\n\
         kbd0 at atkbd0\n\
         Da0 at umass-sim0 bus 0\n",
    );
    assert_eq!(
        found,
        [
            Attachment {
                device: "da0".to_owned(),
                controller: "mps0".to_owned()
            },
            Attachment {
                device: "ada0".to_owned(),
                controller: "ahcich1".to_owned()
            },
        ]
    );
    let mut facts = facts()?;
    facts.attachments = found;
    let disks = normalize(&facts)?;
    assert_eq!(find(&disks, "/dev/da0").bus, Bus::Scsi);
    assert_eq!(find(&disks, "/dev/da1").bus, Bus::Unknown);
    Ok(())
}

#[test]
fn twin_keys_are_listed_apart_and_not_written() -> Result<(), EnumerateError> {
    let mut facts = facts()?;
    let keys = facts.geoms.iter_mut().filter(|geom| geom.class == "DISK");
    for key in keys.flat_map(|geom| &mut geom.providers) {
        if ["da0", "da1"].contains(&key.name.as_str()) {
            key.ident = Some("S1".to_owned());
            key.size_bytes = 67_108_864;
        }
    }
    let disks = normalize(&facts)?;
    for (path, id) in [("/dev/da0", "usb-S1-da0"), ("/dev/da1", "usb-S1-da1")] {
        let key = find(&disks, path);
        assert_eq!(key.id, id);
        assert!(matches!(
            reverify(
                &TargetIdentity::from(key),
                &disks,
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::Indistinct(_))
        ));
    }
    Ok(())
}

#[test]
fn optical_drives_and_ram_disks_are_not_listed() -> Result<(), EnumerateError> {
    let disks = normalize(&facts()?)?;
    for path in ["/dev/cd0", "/dev/md1", "/dev/md2", "/dev/md3"] {
        assert!(disks.iter().all(|d| d.path != path), "{path} listed");
    }
    Ok(())
}

#[test]
fn capture_replays_and_sanitizing_keeps_the_verdicts() -> Result<(), EnumerateError> {
    let content = serde_json::to_string(&facts()?).unwrap_or_default();
    let read = |content: String| SourceRead {
        path: SOURCE.to_owned(),
        kind: "file".to_owned(),
        ok: true,
        bytes: Some(content.len()),
        error: None,
        micros: 0,
        content: Some(content),
    };
    let replayed = from_capture(&[read(content.clone())]).unwrap_or_else(|| panic!("no facts"))?;
    assert_eq!(replayed, normalize(&facts()?)?);
    let sanitized = sanitize(&content);
    for detail in ["KEYDATA", "1-0000:00:02.0-1", "gpt/rootfs", "\"secret\""] {
        assert!(!sanitized.contains(detail), "{detail} left in the capture");
    }
    let masked = from_capture(&[read(sanitized)]).unwrap_or_else(|| panic!("no facts"))?;
    let verdicts = |disks: &[Disk]| {
        disks
            .iter()
            .map(|d| (d.path.clone(), evaluate(d, FilterOptions::default())))
            .collect::<Vec<_>>()
    };
    assert_eq!(verdicts(&masked), verdicts(&replayed));
    Ok(())
}

#[test]
fn malformed_configuration_is_refused() {
    for text in [
        "",
        "<mesh>",
        "<mesh></class>",
        "<other></other>",
        "<mesh><class><name>DISK</name><geom><provider id=\"1\"><name>da0</name></provider></geom></class></mesh>",
        "<mesh><class><name>PART</name><geom><consumer><provider ref=\"9\"/></consumer></geom></class></mesh>",
        "<mesh><class><name>A&bogus;</name></class></mesh>",
    ] {
        assert!(geoms_from_confxml(text).is_err(), "{text:?} accepted");
    }
}

#[test]
fn entities_are_decoded() -> Result<(), EnumerateError> {
    let geoms = geoms_from_confxml(
        "<mesh>\n<class id=\"1\"><name>DISK</name><geom id=\"2\"><class ref=\"1\"/><name>da0</name>\
         <provider id=\"3\"><geom ref=\"2\"/><name>da0</name><mediasize>512</mediasize>\
         <sectorsize>512</sectorsize><config><descr>A &amp; B &lt;C&gt; &#x41;&#66;</descr>\
         </config></provider></geom></class></mesh>\0",
    )?;
    assert_eq!(geoms[0].providers[0].descr.as_deref(), Some("A & B <C> AB"));
    Ok(())
}
