use std::path::PathBuf;

use bonk_core::format::Filesystem;
use bonk_core::format::table::TableKind;
use bonk_hal::{Elevation, FilterOptions};
use serde::Deserialize;

use crate::config::ViewDefaults;
use crate::errors::Code;
use bonk_ops::job::{Target, TraceIo, WriteMode};

use super::protocol::{Failure, failure};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct ViewParams {
    pub(super) all: bool,
    pub(super) show_internal: bool,
    pub(super) allow_virtual: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TargetParams {
    pub(super) target: String,
    #[serde(default)]
    pub(super) show_internal: bool,
    #[serde(default)]
    pub(super) allow_virtual: bool,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct DiagnoseParams {
    pub(super) include_serials: bool,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct NameParams {
    pub(super) code: Option<String>,
    pub(super) name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct ConfigParams {
    pub(super) key: Option<String>,
    pub(super) value: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct WatchParams {
    pub(super) interval_ms: Option<u64>,
    pub(super) all: bool,
    pub(super) show_internal: bool,
    pub(super) allow_virtual: bool,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct CatalogParams {
    pub(super) family: Option<String>,
    pub(super) search: Option<String>,
    #[serde(rename = "use")]
    pub(super) uses: Option<String>,
    pub(super) category: Option<String>,
    pub(super) desktop: Option<String>,
    pub(super) media: Option<String>,
    pub(super) arch: Option<String>,
    #[serde(rename = "for")]
    pub(super) target: Option<String>,
    pub(super) channel: Option<bonk_catalog::manifest::Channel>,
    pub(super) sort: crate::catalog::SortBy,
    pub(super) catalog_url: Option<String>,
    pub(super) cache_dir: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct TransferParams {
    pub(super) target: String,
    pub(super) source: Option<PathBuf>,
    /// `disk.write`, `disk.verify`: the image inside a zip archive that holds several files.
    pub(super) entry: Option<String>,
    pub(super) image: Option<String>,
    /// Its signature is checked wherever it comes from.
    pub(super) catalog_url: Option<String>,
    pub(super) anyway: bool,
    pub(super) simulate: bool,
    pub(super) size: Option<u64>,
    pub(super) yes: bool,
    pub(super) dry_run: bool,
    pub(super) no_verify: bool,
    pub(super) erase: bool,
    pub(super) test: bool,
    pub(super) speed: Option<u16>,
    pub(super) copies: Option<u16>,
    pub(super) no_repair_gpt: bool,
    pub(super) show_internal: bool,
    pub(super) allow_virtual: bool,
    pub(super) trace_io: Option<String>,
    pub(super) sha256: Option<String>,
    pub(super) sha256_file: Option<String>,
    pub(super) cache_dir: Option<PathBuf>,
    pub(super) file_name: Option<String>,
    /// `auto` (default), `raw`, `extract` or `hybrid`.
    pub(super) mode: Option<String>,
    /// `never` (default: nobody at the screen) or `auto`.
    pub(super) elevate: Option<String>,
    pub(super) force: bool,
    pub(super) fs: Option<String>,
    /// `disk.format` table: `gpt` (default) or `mbr`.
    pub(super) table: Option<String>,
    pub(super) label: Option<String>,
    /// `vault.add`: ISO image to copy.
    pub(super) iso: Option<PathBuf>,
    /// `vault.remove`: name of the ISO on the vault.
    pub(super) name: Option<String>,
    /// `vault.init`, `vault.update`: folder holding the GRUB images (BOOTX64.EFI, BOOTAA64.EFI, bios/boot.img,
    /// bios/core.img), checked against the catalog.
    pub(super) grub_dir: Option<PathBuf>,
    pub(super) destination: Option<PathBuf>,
}

impl TransferParams {
    pub(super) fn options(&self, view: &ViewDefaults) -> FilterOptions {
        view.widen(self.write_options())
    }

    /// To write, only the request counts: a setting never allows erasing one more disk.
    pub(super) fn write_options(&self) -> FilterOptions {
        FilterOptions {
            show_internal: self.show_internal,
            allow_virtual: self.allow_virtual,
        }
    }

    pub(super) fn target(&self) -> Result<Target, Failure> {
        let target = self.drive()?;
        Ok(if self.simulate {
            Target::Image {
                path: PathBuf::from(target),
                size: self.size,
            }
        } else {
            Target::Disk(target)
        })
    }

    pub(super) fn drive(&self) -> Result<String, Failure> {
        if self.target.is_empty() {
            return Err(failure(Code::ProtocolError, "parameter 'target' required"));
        }
        Ok(self.target.clone())
    }

    pub(super) fn trace(&self) -> Result<Option<TraceIo>, Failure> {
        match self.trace_io.as_deref() {
            None => Ok(None),
            Some("metadata") => Ok(Some(TraceIo::Metadata)),
            Some("data") => Ok(Some(TraceIo::Data)),
            Some(other) => Err(failure(
                Code::ProtocolError,
                format!("unknown trace_io: '{other}' (metadata or data)"),
            )),
        }
    }

    pub(super) fn mode(&self) -> Result<WriteMode, Failure> {
        match self.mode.as_deref() {
            None | Some("auto") => Ok(WriteMode::Auto),
            Some("raw") => Ok(WriteMode::Raw),
            Some("extract") => Ok(WriteMode::Extract),
            Some("hybrid") => Ok(WriteMode::Hybrid),
            Some(other) => Err(failure(
                Code::ProtocolError,
                format!("unknown mode: '{other}' (auto, raw, extract or hybrid)"),
            )),
        }
    }

    pub(super) fn elevation(&self) -> Result<Elevation, Failure> {
        match self.elevate.as_deref() {
            None | Some("never") => Ok(Elevation::Never),
            Some("auto") => Ok(Elevation::Auto),
            Some(other) => Err(failure(
                Code::ProtocolError,
                format!("unknown elevate: '{other}' (auto or never)"),
            )),
        }
    }

    pub(super) fn filesystem(&self) -> Result<Option<Filesystem>, Failure> {
        match self.fs.as_deref() {
            None => Ok(None),
            Some(name) => Filesystem::ALL
                .into_iter()
                .find(|fs| fs.name() == name)
                .map(Some)
                .ok_or_else(|| {
                    failure(
                        Code::ProtocolError,
                        format!(
                            "unknown fs: '{name}' ({})",
                            one_of(Filesystem::ALL.map(Filesystem::name))
                        ),
                    )
                }),
        }
    }

    /// `default` when the request gives none: MBR for a Windows drive, GPT for a format.
    pub(super) fn table(&self, default: TableKind) -> Result<TableKind, Failure> {
        match self.table.as_deref() {
            None => Ok(default),
            Some(name) => TableKind::ALL
                .into_iter()
                .find(|table| table.name() == name)
                .ok_or_else(|| {
                    failure(
                        Code::ProtocolError,
                        format!(
                            "unknown table: '{name}' ({})",
                            one_of(TableKind::ALL.map(TableKind::name))
                        ),
                    )
                }),
        }
    }

    pub(super) fn destination(&self) -> Result<PathBuf, Failure> {
        self.destination
            .clone()
            .ok_or_else(|| failure(Code::ProtocolError, "parameter 'destination' required"))
    }

    pub(super) fn source(&self) -> Result<PathBuf, Failure> {
        self.source
            .clone()
            .ok_or_else(|| failure(Code::ProtocolError, "parameter 'source' required"))
    }
}

fn one_of<const N: usize>(names: [&str; N]) -> String {
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_read_as_a_list() {
        assert_eq!(
            one_of(Filesystem::ALL.map(Filesystem::name)),
            "fat32, exfat, ntfs or ext4"
        );
        assert_eq!(one_of(TableKind::ALL.map(TableKind::name)), "gpt or mbr");
        assert_eq!(one_of(["auto"]), "auto");
    }
}
