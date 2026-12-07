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

#[test]
fn disk_of_a_vhd_is_written_without_its_footer() {
    let plain = TempSource::from_bytes("vhd-plain", &image(0));
    let disk = TempSource::from_bytes("vhd-fixed", &vhd_fixed(&image(0)));
    let scenario = Scenario::new();
    let (code, err) = write_raw(&scenario, &disk, &[]);
    assert_eq!(code, 0, "{err}");
    for source in [&plain, &disk] {
        let (code, _, err) = scenario.run(&["verify", "usb-a", &source.arg()]);
        assert_eq!(code, 0, "{err}");
    }
}
