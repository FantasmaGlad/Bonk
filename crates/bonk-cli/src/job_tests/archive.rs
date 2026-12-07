use super::*;

fn zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let mut fields = [20u16, 0, 0, 0, 0].map(u16::to_le_bytes).concat();
        fields.extend(bonk_core::partition::crc32(data).to_le_bytes());
        fields.extend((data.len() as u32).to_le_bytes());
        fields.extend((data.len() as u32).to_le_bytes());
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend(0u16.to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&fields);
        out.extend(name.as_bytes());
        out.extend(*data);
        central.extend(b"PK\x01\x02\x14\x00");
        central.extend(&fields);
        central.extend([0u8; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&central);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn image(seed: usize) -> Vec<u8> {
    (0..1usize << 20)
        .map(|i| ((i + seed) % 251) as u8)
        .collect()
}

fn write_raw(scenario: &Scenario, source: &TempSource, more: &[&str]) -> (u8, String) {
    let path = source.arg();
    let mut args = vec!["write", "usb-a", &path, "--yes", "--mode", "raw"];
    args.extend(["--progress", "none"]);
    args.extend(more);
    let (code, _, err) = scenario.run(&args);
    (code, err)
}

#[test]
fn image_of_an_archive_is_written_and_verified() {
    let plain = TempSource::from_bytes("zip-plain", &image(0));
    let archive = TempSource::from_bytes(
        "zip-one",
        &zip_stored(&[("README.txt", b"read me"), ("disk.img", &image(0))]),
    );
    let scenario = Scenario::new();
    let (code, err) = write_raw(&scenario, &archive, &[]);
    assert_eq!(code, 0, "{err}");
    for source in [&plain, &archive] {
        let (code, _, err) = scenario.run(&["verify", "usb-a", &source.arg()]);
        assert_eq!(code, 0, "{err}");
    }
}

#[test]
fn archive_of_several_images_asks_which_and_touches_nothing() {
    let archive = TempSource::from_bytes(
        "zip-two",
        &zip_stored(&[("a.img", &image(0)), ("b.img", &image(7))]),
    );
    let second = TempSource::from_bytes("zip-second", &image(7));
    let scenario = Scenario::new();
    let (code, err) = write_raw(&scenario, &archive, &[]);
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("among a.img, b.img [E3002]"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    let (code, err) = write_raw(&scenario, &archive, &["--entry", "b.img"]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = scenario.run(&["verify", "usb-a", &second.arg()]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = scenario.run(&["verify", "usb-a", &archive.arg(), "--entry", "a.img"]);
    assert_eq!(code, EXIT_VERIFY_FAILED, "{err}");
}

#[test]
fn entry_named_for_a_plain_image_is_a_usage_error() {
    let plain = TempSource::from_bytes("zip-none", &image(0));
    let scenario = Scenario::new();
    let (code, err) = write_raw(&scenario, &plain, &["--entry", "a.img"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("is not an archive"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

fn vhd_fixed(image: &[u8]) -> Vec<u8> {
    let mut footer = vec![0u8; 512];
    footer[..8].copy_from_slice(b"conectix");
    footer[16..24].fill(0xFF);
    footer[48..56].copy_from_slice(&(image.len() as u64).to_be_bytes());
    footer[60..64].copy_from_slice(&2u32.to_be_bytes());
    let sum: u32 = footer.iter().map(|byte| u32::from(*byte)).sum();
    footer[64..68].copy_from_slice(&(!sum).to_be_bytes());
    [image, &footer].concat()
}

/// 64 KiB clusters: header, first-level table, one second-level table, then the image.
fn qcow2_plain(image: &[u8]) -> Vec<u8> {
    const CLUSTER: usize = 1 << 16;
    let mut out = vec![0u8; 3 * CLUSTER];
    out[..8].copy_from_slice(b"QFI\xFB\0\0\0\x02");
    out[20..24].copy_from_slice(&16u32.to_be_bytes());
    out[24..32].copy_from_slice(&(image.len() as u64).to_be_bytes());
    out[36..40].copy_from_slice(&1u32.to_be_bytes());
    out[40..48].copy_from_slice(&(CLUSTER as u64).to_be_bytes());
    out[CLUSTER..CLUSTER + 8].copy_from_slice(&(2 * CLUSTER as u64).to_be_bytes());
    for index in 0..image.len().div_ceil(CLUSTER) {
        let at = ((3 + index) * CLUSTER) as u64;
        out[2 * CLUSTER + index * 8..][..8].copy_from_slice(&at.to_be_bytes());
    }
    out.extend(image);
    out
}

/// Sectors: header, descriptor, grain directory, one grain table of 512 entries, then 64 KiB grains.
fn vmdk_sparse(image: &[u8]) -> Vec<u8> {
    const GRAIN: usize = 128 * 512;
    let mut out = vec![0u8; 7 * 512];
    out[..8].copy_from_slice(b"KDMV\x01\0\0\0");
    out[12..20].copy_from_slice(&((image.len() / 512) as u64).to_le_bytes());
    out[20..28].copy_from_slice(&128u64.to_le_bytes());
    out[28..36].copy_from_slice(&1u64.to_le_bytes());
    out[36..44].copy_from_slice(&1u64.to_le_bytes());
    out[44..48].copy_from_slice(&512u32.to_le_bytes());
    out[56..64].copy_from_slice(&2u64.to_le_bytes());
    let text = b"# Disk DescriptorFile\nparentCID=ffffffff\nRW 2048 SPARSE \"disk.vmdk\"\n";
    out[512..512 + text.len()].copy_from_slice(text);
    out[1024..1028].copy_from_slice(&3u32.to_le_bytes());
    for index in 0..image.len().div_ceil(GRAIN) {
        let sector = (7 + index * 128) as u32;
        out[3 * 512 + index * 4..][..4].copy_from_slice(&sector.to_le_bytes());
    }
    out.extend(image);
    out
}

#[test]
fn disk_of_a_virtual_machine_is_written_as_its_sectors() {
    let plain = TempSource::from_bytes("vm-plain", &image(0));
    for (name, bytes) in [
        ("vm-vhd", vhd_fixed(&image(0))),
        ("vm-qcow2", qcow2_plain(&image(0))),
        ("vm-vmdk", vmdk_sparse(&image(0))),
    ] {
        let disk = TempSource::from_bytes(name, &bytes);
        let scenario = Scenario::new();
        let (code, err) = write_raw(&scenario, &disk, &[]);
        assert_eq!(code, 0, "{name}: {err}");
        for source in [&plain, &disk] {
            let (code, _, err) = scenario.run(&["verify", "usb-a", &source.arg()]);
            assert_eq!(code, 0, "{name}: {err}");
        }
    }
}
