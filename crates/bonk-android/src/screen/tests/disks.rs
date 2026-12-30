// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Access, FilterOptions, OpenTargetError, TargetIdentity, reverify};

use super::*;

#[test]
fn key_passes_the_same_filter_as_on_pc_and_is_selected() {
    let model = loaded();
    assert_eq!(model.selected.as_deref(), Some("usb-S1-001-002"));
    let state = state(&model);
    assert_eq!(state["disks"][0]["model"], "UDisk");
    assert_eq!(state["panel"]["kind"], "draft");
}

#[test]
fn periodic_detection_does_not_change_the_shown_state() {
    let mut model = Model {
        auto_select: true,
        ..Model::default()
    };
    let _ = model.update(Message::Loaded(Ok(Vec::new())));
    let before = state(&model);
    let _ = model.update(Message::Tick);
    assert!(model.loading);
    assert_eq!(state(&model), before);
    let _ = model.update(Message::Loaded(Ok(Vec::new())));
    assert_eq!(state(&model), before);
}

#[test]
fn two_keys_of_the_same_serial_stay_distinct() {
    let mut model = Model {
        auto_select: false,
        ..Model::default()
    };
    let mut b = usb();
    b["device"] = json!("/dev/bus/usb/001/003");
    let disks: Vec<Disk> = [usb(), b].iter().filter_map(disk_of).collect();
    let _ = model.update(Message::Loaded(Ok(disks)));
    let shown = disks_state(&model);
    assert_eq!(shown.len(), 2);
    assert_ne!(shown[0]["id"], shown[1]["id"]);
    let second = shown
        .iter()
        .find(|disk| disk["device"] == "/dev/bus/usb/001/003")
        .and_then(|disk| disk["id"].as_str())
        .map(str::to_owned)
        .unwrap_or_default();
    let _ = model.update(Message::Select(second));
    let selected: Vec<Value> = disks_state(&model)
        .into_iter()
        .filter(|disk| disk["selected"] == true)
        .map(|disk| disk["device"].clone())
        .collect();
    assert_eq!(selected, vec![json!("/dev/bus/usb/001/003")]);
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    assert_eq!(
        draft_of(&model).map(|draft| draft["device"].clone()),
        Some(json!("/dev/bus/usb/001/003"))
    );
}

#[test]
fn a_bus_address_is_not_a_port_and_twins_are_not_written() {
    let mut other = usb();
    other["device"] = json!("/dev/bus/usb/001/003");
    let disks: Vec<Disk> = [usb(), other].iter().filter_map(disk_of).collect();
    for disk in &disks {
        assert_eq!(disk.location, None);
        assert!(matches!(
            reverify(
                &TargetIdentity::from(disk),
                &disks,
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::Indistinct(_))
        ));
    }
}

#[test]
fn partitions_read_on_the_key_reach_the_screen() -> Result<(), Box<dyn std::error::Error>> {
    use bonk_core::MemoryDevice;
    use bonk_core::format::table::{TableKind, write_table};
    use bonk_core::format::{Filesystem, Ids};

    let mut dev = MemoryDevice::new(64 << 20, 512)?;
    write_table(
        &mut dev,
        TableKind::Gpt,
        Filesystem::Fat32,
        Some("DATA"),
        &Ids::from_seed(b"key"),
        false,
    )?;
    let partitions = partitions_of(&bonk_core::partition::inspect(&dev)?);
    assert_eq!(partitions.len(), 1);
    let mut value = usb();
    value["partitions"] = json!(partitions);
    let mut model = Model {
        auto_select: true,
        ..Model::default()
    };
    let _ = model.update(Message::Loaded(Ok(disk_of(&value).into_iter().collect())));
    let facts = state(&model)["disks"][0]["facts"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(facts.contains("DATA"), "{facts}");
    let blank = MemoryDevice::new(64 << 20, 512)?;
    assert!(partitions_of(&bonk_core::partition::inspect(&blank)?).is_empty());
    Ok(())
}

#[test]
fn key_of_unknown_size_is_not_a_disk() {
    assert!(disk_of(&json!({"device": "d", "model": "m"})).is_none());
}
