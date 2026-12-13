/// Declares each method once: the enum, `ALL`, names and descriptions cannot drift apart.
macro_rules! methods {
    ($($variant:ident => $name:literal, $about:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) enum Method {
            $($variant,)*
        }

        impl Method {
            pub(super) const ALL: [Self; [$(Method::$variant),*].len()] = [$(Self::$variant),*];

            pub(super) fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            pub(super) fn about(self) -> &'static str {
                match self {
                    $(Self::$variant => $about,)*
                }
            }
        }
    };
}

methods! {
    Ping => "ping", "answers pong";
    Version => "version", "Bonk version, system, protocol";
    Methods => "methods", "list of methods";
    DiskList => "disk.list", "bonk disk list: disks and verdicts";
    DiskInfo => "disk.info", "bonk disk info: detail of a disk";
    Diagnose => "diagnose", "bonk diagnose: support report";
    Explain => "explain", "bonk explain: meaning of an error code";
    Schema => "schema", "bonk schema: JSON Schema of an output";
    ConfigList => "config.list", "bonk config list";
    ConfigGet => "config.get", "bonk config get";
    ConfigSet => "config.set", "bonk config set";
    ConfigReset => "config.reset", "bonk config reset";
    DebugFilter => "debug.filter", "bonk debug filter: filter rules";
    WatchStart => "watch.start", "disks_changed events on each list change";
    WatchStop => "watch.stop", "stops watching";
    Cancel => "cancel", "cancels the running write operation";
    DiskWrite => "disk.write", "bonk disk write: writes an image (long operation)";
    DiskVerify => "disk.verify", "bonk disk verify: compares without writing (long operation)";
    DiskRepairGpt => "disk.repair_gpt", "bonk disk repair-gpt (long operation)";
    DiskFormat => "disk.format", "bonk format: table and filesystem (long operation)";
    DiscBurn => "disc.burn", "bonk burn: burns an image to a blank disc, reads it back (long operation)";
    DiscVerify => "disc.verify", "bonk verify of a disc: compares the disc in a drive with an image, writes nothing (long operation)";
    DiscBackup => "disc.backup", "bonk backup of a disc: copies the disc in a drive to a new image file (long operation)";
    Capabilities => "capabilities", "bonk capabilities: what this host allows";
    CatalogList => "catalog.list", "bonk catalog list: images of the signed catalog";
    VaultList => "vault.list", "bonk vault list: ISO images on a vault";
    VaultInit => "vault.init", "bonk vault init: prepares a vault, erases the disk (long operation)";
    VaultAdd => "vault.add", "bonk vault add: copies an ISO to a vault (long operation)";
    VaultRemove => "vault.remove", "bonk vault remove: removes an ISO from a vault";
    VaultUpdate => "vault.update", "bonk vault update: GRUB and menu of the catalog (long operation)";
}

impl Method {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}
