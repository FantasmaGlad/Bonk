use super::*;

#[test]
fn disk_list_same_content_as_the_cli() {
    let out = quick_session(&[
        r#"{"id":1,"method":"disk.list"}"#,
        r#"{"id":2,"method":"disk.list","params":{"all":true}}"#,
    ]);
    let default = &response(&out, 1)["result"];
    assert_eq!(default["schema_version"], 1);
    assert_eq!(default["disks"].as_array().unwrap().len(), 1);
    assert_eq!(default["disks"][0]["id"], "usb-a");
    let all = &response(&out, 2)["result"];
    assert_eq!(all["disks"].as_array().unwrap().len(), 2);
    assert_eq!(all["disks"][1]["eligibility"]["verdict"], "excluded");
    assert_eq!(all["optical_drives"][0]["id"], DRIVE_ID);
    let drives = list::optical_drives(&burner(blank), &crate::catalog::Access::default());
    let disks = [usb("usb-a"), system()];
    let expected = list::report_value(FilterOptions::default(), true, &disks, &drives).unwrap();
    assert_eq!(*all, expected);
}

#[test]
fn info_and_debug_filter() {
    let out = quick_session(&[
        r#"{"id":1,"method":"disk.info","params":{"target":"usb-a"}}"#,
        r#"{"id":2,"method":"disk.info","params":{"target":"absent"}}"#,
        r#"{"id":3,"method":"debug.filter","params":{"target":"nvme-sys"}}"#,
    ]);
    assert_eq!(response(&out, 1)["result"]["disk"]["id"], "usb-a");
    assert_eq!(response(&out, 2)["error"]["code"], "E1003");
    let rules = response(&out, 3)["result"]["rules"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        rules
            .iter()
            .any(|r| r["rule"] == "system_volume" && r["fired"] == true)
    );
}

#[test]
fn disk_watching() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let enumerate: EnumerateFn = Arc::new(move || {
        if counter.fetch_add(1, Ordering::SeqCst) >= 2 {
            Ok(vec![usb("usb-a"), usb("usb-b")])
        } else {
            Ok(vec![usb("usb-a")])
        }
    });
    let f = fake(false, enumerate);
    // Wait for the second event instead of a fixed delay: on a loaded runner (macOS in CI) the 100 ms interval
    // can stretch.
    let out = session_until(
        &[r#"{"id":1,"method":"watch.start","params":{"interval_ms":100}}"#],
        &f.cfg,
        r#""initial":false"#,
    );
    assert_eq!(response(&out, 1)["result"]["watching"], true);
    let events: Vec<&Value> = out
        .iter()
        .filter(|m| m["event"] == "disks_changed")
        .collect();
    assert_eq!(
        events.len(),
        2,
        "an initial event then a change: {events:?}"
    );
    assert_eq!(events[0]["initial"], true);
    assert_eq!(events[0]["report"]["disks"].as_array().unwrap().len(), 1);
    assert_eq!(events[1]["initial"], false);
    assert_eq!(events[1]["report"]["disks"].as_array().unwrap().len(), 2);
    let f = fake(false, fixed());
    let out = session(
        &[
            r#"{"id":1,"method":"watch.start","params":{"interval_ms":100}}"#,
            r#"{"id":2,"method":"watch.stop"}"#,
        ],
        &f.cfg,
        Duration::from_millis(300),
    );
    assert_eq!(response(&out, 2)["result"]["was_watching"], true);
    assert!(out.iter().filter(|m| m["event"] == "disks_changed").count() <= 1);
}

#[test]
fn enumeration_failure_reported_with_its_code() {
    let broken: EnumerateFn = Arc::new(|| Err(EnumerateError::Unsupported { os: "test" }));
    let out = session(
        &[
            r#"{"id":1,"method":"disk.list"}"#,
            r#"{"id":2,"method":"diagnose"}"#,
        ],
        &fake(false, broken).cfg,
        Duration::ZERO,
    );
    assert_eq!(response(&out, 1)["error"]["code"], "E1002");
    assert_eq!(response(&out, 2)["result"]["enumeration"]["ok"], false);
}
