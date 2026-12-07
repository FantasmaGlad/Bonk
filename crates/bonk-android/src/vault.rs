use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use bonk_catalog::manifest::{self, FetchSized, Grub, GrubFile};
use bonk_core::format::table::TableKind;
use bonk_core::vault::{self as core_vault, GrubInfo, VaultBoot};
use bonk_core::{BlockDevice, BlockError, partition};
use bonk_hal::{Disk, Elevation, FilterOptions};
use bonk_ops::errors::Code;
use bonk_ops::job::{
    self, Deps, JobError, Target, VaultAddJob, VaultInitJob, VaultListJob, VaultUpdateJob,
};
use bonk_ui::event::{Event, Outcome};

use crate::screen::{self, MODEL, lock};
use crate::writer::{android_io, finished, push, report, same_drive};

#[derive(Clone)]
struct Offered {
    base: String,
    dir: PathBuf,
    grub: Grub,
}

static GRUB: Mutex<Option<Offered>> = Mutex::new(None);
static VAULT_FAMILIES: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

pub(crate) fn set_grub(
    base: &str,
    dir: &Path,
    grub: Option<Grub>,
    vault_families: Vec<serde_json::Value>,
) {
    *lock(&GRUB) = grub.map(|grub| Offered {
        base: base.to_owned(),
        dir: dir.to_owned(),
        grub,
    });
    *lock(&VAULT_FAMILIES) = vault_families;
}

pub(crate) fn families() -> Vec<core_vault::VaultFamily> {
    core_vault::families_from(&lock(&VAULT_FAMILIES))
}

/// Through the route installed for the whole process, bounded by the size the catalog gives.
fn network(address: &str, size: u64) -> Result<Vec<u8>, String> {
    bonk_catalog::fetch_limited(address, size).map_err(|error| error.to_string())
}

fn refused(message: impl std::fmt::Display) -> JobError {
    JobError {
        code: Code::CatalogRefused,
        message: message.to_string(),
    }
}

/// Kept from an earlier vault when its hash still matches, fetched otherwise; accepted only with the hash
/// the signed catalog gives.
fn boot(
    offered: Option<&Offered>,
    fetch: &FetchSized<'_>,
) -> Result<(VaultBoot, GrubInfo), JobError> {
    let offered =
        offered.ok_or_else(|| refused("the catalog does not offer GRUB yet: try again later"))?;
    let entry = &offered.grub;
    let read = |_: GrubFile<'_>, asset: &manifest::Asset| {
        manifest::asset_path(&offered.base, &offered.dir, "grub", asset, fetch)
            .and_then(|path| std::fs::read(path).map_err(|error| error.to_string()))
            .map_err(|error| format!("GRUB {}: {error}", entry.version))
    };
    entry
        .vault_boot(entry.bios.as_ref(), &families(), &read)
        .map_err(refused)
}

/// Android says nothing of a new table: the chosen disk's partitions are read on the drive itself, as the
/// probe does, so the engine sees the vault it just wrote.
fn as_on_drive(
    disks: &[Disk],
    id: &str,
    open: &dyn Fn() -> Result<Box<dyn BlockDevice>, BlockError>,
) -> Vec<Disk> {
    let mut disks = disks.to_vec();
    if let Some(disk) = disks.iter_mut().find(|disk| disk.id == id)
        && let Ok(device) = open()
        && let Ok(layout) = partition::inspect(&*device)
    {
        disk.partitions = screen::partitions(&layout);
    }
    disks
}

pub(crate) struct Request<'a> {
    pub(crate) action: &'a str,
    pub(crate) disk_id: &'a str,
    /// What the app really opened: USB device name and its serial (empty without one).
    pub(crate) device: &'a str,
    pub(crate) serial: &'a str,
    /// `add`: the ISO and the name it gets on the vault.
    pub(crate) iso: &'a str,
    pub(crate) name: &'a str,
}

/// Runs a vault action end to end, blocking: the app calls it off the UI thread and reads progress elsewhere.
pub(crate) fn run(
    request: &Request<'_>,
    open: impl Fn() -> Result<Box<dyn BlockDevice>, BlockError> + 'static,
) {
    let disks: Vec<Disk> = lock(&MODEL).disks.clone();
    let offered = lock(&GRUB).clone();
    push(outcome(disks, offered.as_ref(), &network, request, open));
}

fn outcome(
    disks: Vec<Disk>,
    offered: Option<&Offered>,
    fetch: &FetchSized<'_>,
    request: &Request<'_>,
    open: impl Fn() -> Result<Box<dyn BlockDevice>, BlockError> + 'static,
) -> Event {
    if let Err(message) = same_drive(&disks, request.disk_id, request.device, request.serial) {
        return Event::Finished(Outcome::Failed {
            code: Some(Code::IdentityChanged.id().to_owned()),
            message,
        });
    }
    let open = Rc::new(open);
    let id = request.disk_id.to_owned();
    let described = Rc::new({
        let open = Rc::clone(&open);
        move || as_on_drive(&disks, &id, &*open)
    });
    let io = android_io(
        {
            let described = Rc::clone(&described);
            move || described()
        },
        move || open(),
    );
    let enumerate = move || Ok(described());
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    act(request, || boot(offered, fetch), &deps)
}

fn act(
    request: &Request<'_>,
    with_boot: impl Fn() -> Result<(VaultBoot, GrubInfo), JobError>,
    deps: &Deps<'_>,
) -> Event {
    let target = Target::Disk(request.disk_id.to_owned());
    let options = FilterOptions::default();
    let elevation = Elevation::Never;
    match request.action {
        "list" => finished(job::vault_list(
            &VaultListJob {
                target,
                options,
                trace_io: None,
                elevation,
            },
            deps,
        )),
        "init" => finished(with_boot().and_then(|(boot, grub)| {
            job::vault_init(
                &VaultInitJob {
                    target,
                    boot,
                    grub: Some(grub),
                    table: TableKind::VAULT_DEFAULT,
                    options,
                    trace_io: None,
                    dry_run: false,
                    yes: true,
                    force: false,
                    elevation,
                },
                deps,
            )
        })),
        "add" => finished(job::vault_add(&add_job(target, request), deps, &mut report)),
        "update" => finished(
            with_boot()
                .and_then(|(boot, grub)| job::vault_update(&update_job(target, boot, grub), deps)),
        ),
        other => Event::Finished(Outcome::Failed {
            code: Some(Code::InvalidArgument.id().to_owned()),
            message: format!("unknown vault action: {other}"),
        }),
    }
}

fn add_job(target: Target, request: &Request<'_>) -> VaultAddJob {
    VaultAddJob {
        target,
        source: request.iso.into(),
        name: (!request.name.is_empty()).then(|| request.name.to_owned()),
        options: FilterOptions::default(),
        trace_io: None,
        yes: true,
        elevation: Elevation::Never,
        families: families(),
    }
}

fn update_job(target: Target, boot: VaultBoot, grub: GrubInfo) -> VaultUpdateJob {
    VaultUpdateJob {
        target,
        boot,
        grub: Some(grub),
        options: FilterOptions::default(),
        trace_io: None,
        dry_run: false,
        yes: true,
        elevation: Elevation::Never,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::panic)]

    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use bonk_catalog::manifest::{Asset, GrubBios};
    use bonk_core::MemoryDevice;
    use bonk_hal::{Bus, DiskKind};
    use bonk_ui::event::VaultDone;

    use super::*;

    const GRUB_BYTES: &[u8] = b"MZ grub de test";
    const ARM_BYTES: &[u8] = b"MZ grub arm64 de test";

    struct Shared(Rc<RefCell<MemoryDevice>>);

    impl BlockDevice for Shared {
        fn size(&self) -> u64 {
            self.0.borrow().size()
        }
        fn block_size(&self) -> u32 {
            self.0.borrow().block_size()
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
            self.0.borrow().read_at(offset, buf)
        }
        fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
            self.0.borrow_mut().write_at(offset, data)
        }
        fn flush(&mut self) -> Result<(), BlockError> {
            Ok(())
        }
    }

    fn asset(path: &str, bytes: &[u8]) -> Asset {
        Asset {
            path: path.to_owned(),
            sha256: bonk_core::write::hex(&sha256(bytes)),
            size_bytes: bytes.len() as u64,
        }
    }

    fn sha256(bytes: &[u8]) -> Vec<u8> {
        use sha2::Digest;
        sha2::Sha256::digest(bytes).to_vec()
    }

    fn key(size: u64) -> Disk {
        Disk {
            id: "usb-S1-001-002".to_owned(),
            path: "/dev/bus/usb/001/002".to_owned(),
            model: "UDisk".to_owned(),
            serial: Some("S1".to_owned()),
            size_bytes: size,
            bus: Bus::Usb,
            kind: DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: Some("001-002".to_owned()),
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        }
    }

    fn request<'a>(action: &'a str, iso: &'a str, name: &'a str) -> Request<'a> {
        Request {
            action,
            disk_id: "usb-S1-001-002",
            device: "/dev/bus/usb/001/002",
            serial: "S1",
            iso,
            name,
        }
    }

    fn failed_code(event: &Event) -> Option<&str> {
        match event {
            Event::Finished(Outcome::Failed { code, .. }) => code.as_deref(),
            _ => None,
        }
    }

    type Served = BTreeMap<String, Vec<u8>>;

    /// What the catalog server holds, `arm` standing for the aarch64 GRUB it hands out.
    fn served(arm: &[u8]) -> Served {
        let (boot, core) = bios_bytes();
        [
            ("BOOTX64.EFI", GRUB_BYTES.to_vec()),
            ("BOOTAA64.EFI", arm.to_vec()),
            ("bios/boot.img", boot),
            ("bios/core.img", core),
        ]
        .into_iter()
        .map(|(name, bytes)| (format!("https://catalog.test/v1/grub/2.14/{name}"), bytes))
        .collect()
    }

    fn arch_iso(dir: &std::path::Path) -> (String, Vec<u8>) {
        let iso = dir.join("42");
        let image = bonk_core::iso9660::testing::image(
            "ARCH_202611",
            &[
                ("arch/boot/x86_64/vmlinuz-linux", 1),
                ("arch/boot/x86_64/initramfs-linux.img", 1),
            ],
        );
        std::fs::write(&iso, &image).expect("ISO");
        (iso.display().to_string(), image)
    }

    fn bios_bytes() -> (Vec<u8>, Vec<u8>) {
        let mut boot = vec![0xEB; 512];
        boot[510..].copy_from_slice(&[0x55, 0xAA]);
        let mut core = vec![0xC0; 1024];
        core[400..512].fill(0);
        (boot, core)
    }

    fn offered_grub(dir: &std::path::Path) -> Offered {
        let fake = asset("grub/x.tar.xz", b"x");
        let mut efi = BTreeMap::new();
        efi.insert(
            "x86_64".to_owned(),
            asset("grub/2.14/BOOTX64.EFI", GRUB_BYTES),
        );
        efi.insert(
            "aarch64".to_owned(),
            asset("grub/2.14/BOOTAA64.EFI", ARM_BYTES),
        );
        efi.insert("mips64".to_owned(), asset("grub/2.14/X.EFI", b"x"));
        let (boot, core) = bios_bytes();
        let grub = Grub {
            version: "2.14".to_owned(),
            released: "2026-01-14".to_owned(),
            build: "6e330c761ee82877".to_owned(),
            efi,
            bios: Some(GrubBios {
                boot: asset("grub/2.14/bios/boot.img", &boot),
                core: asset("grub/2.14/bios/core.img", &core),
            }),
            source: fake.clone(),
            source_signature: fake,
        };
        Offered {
            base: "https://catalog.test/v1/".to_owned(),
            dir: dir.join("catalog"),
            grub,
        }
    }

    type Drive = Rc<RefCell<MemoryDevice>>;

    fn drive() -> Drive {
        Rc::new(RefCell::new(
            MemoryDevice::new(256 << 20, 512).expect("disk"),
        ))
    }

    fn run(
        drive: &Drive,
        offered: Option<&Offered>,
        fetch: &FetchSized<'_>,
        request: &Request<'_>,
    ) -> Event {
        let drive = Rc::clone(drive);
        let disks = vec![key(256 << 20)];
        outcome(disks, offered, fetch, request, move || {
            Ok(Box::new(Shared(Rc::clone(&drive))) as Box<dyn BlockDevice>)
        })
    }

    fn scratch(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bonk-android-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        dir
    }

    fn fetch_from(files: Served) -> impl Fn(&str, u64) -> Result<Vec<u8>, String> {
        move |address, _| {
            files
                .get(address)
                .cloned()
                .ok_or_else(|| format!("{address}: 404"))
        }
    }

    fn unreachable(address: &str, _: u64) -> Result<Vec<u8>, String> {
        Err(format!("{address}: no network"))
    }

    #[test]
    fn vault_is_prepared_only_with_the_catalog_grub() {
        let (key, dir) = (drive(), scratch("refused"));
        let refused = |code: Code| Some(code.id());
        let genuine = fetch_from(served(ARM_BYTES));
        assert_eq!(
            failed_code(&run(&key, None, &genuine, &request("init", "", ""))),
            refused(Code::CatalogRefused)
        );
        let offered = offered_grub(&dir);
        assert_eq!(
            failed_code(&run(
                &key,
                Some(&offered),
                &genuine,
                &request("list", "", "")
            )),
            refused(Code::NotAVault)
        );
        let forged = fetch_from(served(b"MZ other GRUB"));
        assert_eq!(
            failed_code(&run(
                &key,
                Some(&offered),
                &forged,
                &request("init", "", "")
            )),
            refused(Code::CatalogRefused)
        );
        assert_eq!(
            failed_code(&run(
                &key,
                Some(&offered),
                &unreachable,
                &request("init", "", "")
            )),
            refused(Code::CatalogRefused)
        );
        assert!(key.borrow().as_bytes().iter().all(|&byte| byte == 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grub_is_asked_per_known_processor_within_its_signed_size() {
        let (key, dir) = (drive(), scratch("asked"));
        let files = served(ARM_BYTES);
        let asked = RefCell::new(Vec::new());
        let fetch = |address: &str, size: u64| {
            asked.borrow_mut().push((address.to_owned(), size));
            files
                .get(address)
                .cloned()
                .ok_or_else(|| format!("{address}: 404"))
        };
        let offered = offered_grub(&dir);
        assert_eq!(
            run(&key, Some(&offered), &fetch, &request("init", "", "")),
            Event::Finished(Outcome::Vault(VaultDone::Prepared))
        );
        let mut asked = asked.take();
        asked.sort();
        let expected: Vec<(String, u64)> = files
            .iter()
            .map(|(address, bytes)| (address.clone(), bytes.len() as u64))
            .collect();
        assert_eq!(asked, expected, "mips64 is never asked");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_prepares_fills_and_updates_a_vault() {
        let (key, dir) = (drive(), scratch("vault"));
        let (iso, image) = arch_iso(&dir);
        let offered = offered_grub(&dir);
        let genuine = fetch_from(served(ARM_BYTES));
        let started = Instant::now();
        assert_eq!(
            run(&key, Some(&offered), &genuine, &request("init", "", "")),
            Event::Finished(Outcome::Vault(VaultDone::Prepared))
        );
        assert_eq!(key.borrow().as_bytes()[..3], [0xEB; 3], "GRUB for BIOS");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        let (name, bytes) = ("archlinux-x86_64.iso".to_owned(), image.len() as u64);
        assert_eq!(
            run(
                &key,
                Some(&offered),
                &unreachable,
                &request("add", &iso, &name)
            ),
            Event::Finished(Outcome::Vault(VaultDone::Added {
                name: name.clone(),
                bytes
            }))
        );
        assert_eq!(
            run(&key, Some(&offered), &unreachable, &request("list", "", "")),
            Event::Finished(Outcome::Vault(VaultDone::Listed(vec![(name, bytes)])))
        );
        assert_eq!(
            run(
                &key,
                Some(&offered),
                &unreachable,
                &request("update", "", "")
            ),
            Event::Finished(Outcome::Vault(VaultDone::Updated { changed: false })),
            "GRUB kept from the first download"
        );
        let mut other = request("list", "", "");
        other.serial = "S2";
        assert_eq!(
            failed_code(&run(&key, Some(&offered), &unreachable, &other)),
            Some(Code::IdentityChanged.id())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
