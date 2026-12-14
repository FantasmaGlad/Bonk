use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bonk_catalog::manifest::{self, Catalog, Image, ImageSource, Loaded, TRUSTED_KEYS};
use bonk_catalog::search::{Routes, Support};
use bonk_core::vault::{VaultFamily, default_families, families_from, family_errors};
use bonk_hal::{Disk, EnumerateError};
use bonk_ops::job::{self, JobError, Optical, WriteMode};

use crate::errors::Code;

pub(crate) fn base_url(given: Option<&str>, variable: Option<String>) -> String {
    let url = given
        .map(str::to_owned)
        .or(variable)
        .unwrap_or_else(|| manifest::DEFAULT_BASE.to_owned());
    if url.ends_with('/') {
        url
    } else {
        format!("{url}/")
    }
}

pub(crate) fn refused(message: impl std::fmt::Display) -> JobError {
    JobError {
        code: Code::CatalogRefused,
        message: message.to_string(),
    }
}

pub(crate) type FetchFn = Box<dyn Fn(&str) -> Result<Vec<u8>, String>>;
pub(crate) type FetchFileFn = Box<dyn Fn(&str, u64) -> Result<Vec<u8>, String>>;
pub(crate) type SavedFn = Box<dyn Fn(Option<&Path>) -> Option<Catalog>>;

pub(crate) struct Access {
    pub(crate) keys: Vec<[u8; 32]>,
    pub(crate) fetch: FetchFn,
    pub(crate) fetch_file: FetchFileFn,
    pub(crate) saved: SavedFn,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            keys: TRUSTED_KEYS.to_vec(),
            fetch: Box::new(|address| {
                bonk_catalog::fetch_bytes(address).map_err(|e| e.to_string())
            }),
            fetch_file: Box::new(|address, size| {
                bonk_catalog::fetch_limited(address, size).map_err(|e| e.to_string())
            }),
            saved: Box::new(|cache_dir| saved_catalog(cache_dir, &TRUSTED_KEYS)),
        }
    }
}

pub(crate) fn load_from(
    access: &Access,
    url: Option<&str>,
    cache_dir: Option<&Path>,
) -> Result<(Loaded, PathBuf, String), JobError> {
    let base = base_url(url, std::env::var("BONK_CATALOG_URL").ok());
    let dir = crate::cache::directory(cache_dir)
        .ok_or_else(|| refused("no known cache directory: give it with --cache-dir"))?
        .join("catalog");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let loaded = manifest::load(&base, &dir, now, &access.keys, &*access.fetch).map_err(refused)?;
    if loaded.saved_copy {
        log::warn!(target: "bonk::catalog", "catalog not reachable: using the saved copy");
    }
    Ok((loaded, dir, base))
}

// No network: a command on a local file stays offline. No copy, or one refused, gives the families this
// Bonk knows.
pub(crate) fn saved_families(access: &Access, cache_dir: Option<&Path>) -> Vec<VaultFamily> {
    (access.saved)(cache_dir).map_or_else(default_families, |catalog| {
        families_from(&catalog.vault_families)
    })
}

pub(crate) fn saved_catalog(cache_dir: Option<&Path>, keys: &[[u8; 32]]) -> Option<Catalog> {
    let Some(dir) = crate::cache::directory(cache_dir) else {
        log::info!(target: "bonk::catalog", "no known cache directory: no saved catalog");
        return None;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    manifest::saved(&dir.join("catalog"), now, keys)
        .inspect_err(|error| {
            log::info!(target: "bonk::catalog", error = error.to_string().as_str(); "no saved catalog");
        })
        .ok()
}

/// # Errors
/// Unreadable file, not a list of families, an empty list, or a family the menu would refuse.
pub(crate) fn families_file(path: &Path) -> Result<Vec<VaultFamily>, JobError> {
    let invalid = |message: String| JobError {
        code: Code::InvalidArgument,
        message: format!("{}: {message}", path.display()),
    };
    let text = std::fs::read_to_string(path).map_err(|e| invalid(e.to_string()))?;
    let families: Vec<VaultFamily> =
        serde_json::from_str(&text).map_err(|e| invalid(e.to_string()))?;
    if families.is_empty() {
        return Err(invalid("no vault family".to_owned()));
    }
    let errors: Vec<String> = families.iter().flat_map(family_errors).collect();
    if errors.is_empty() {
        Ok(families)
    } else {
        Err(invalid(errors.join("; ")))
    }
}

pub(crate) fn load(
    url: Option<&str>,
    cache_dir: Option<&Path>,
) -> Result<(Loaded, PathBuf), JobError> {
    load_from(&Access::default(), url, cache_dir).map(|(loaded, dir, _)| (loaded, dir))
}

#[derive(Debug)]
pub(crate) struct CatalogSource {
    pub(crate) url: PathBuf,
    pub(crate) sha256: String,
    /// Set only when the address does not end with the file's name.
    pub(crate) file_name: Option<String>,
    pub(crate) size_bytes: u64,
    /// Starts from a drive only written with `--mode hybrid`.
    pub(crate) hybrid: bool,
    pub(crate) disc_image: bool,
}

pub(crate) fn mode_for(requested: WriteMode, hybrid: bool, anyway: bool) -> WriteMode {
    match requested {
        WriteMode::Auto if anyway => WriteMode::Raw,
        WriteMode::Auto if hybrid => WriteMode::Hybrid,
        _ => requested,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    Drive,
    Vault,
    Disc,
    Cache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Route {
    pub(crate) to: Destination,
    pub(crate) anyway: bool,
}

impl From<Destination> for Route {
    fn from(to: Destination) -> Self {
        Self { to, anyway: false }
    }
}

fn refusal(image: &Image, destination: Destination) -> Option<String> {
    let routes = Routes::of(image);
    let (starts, problem) = match destination {
        Destination::Drive => (routes.drive, "does not boot written to a USB drive"),
        Destination::Vault => (routes.vault, "does not boot from a Bonk vault"),
        Destination::Disc => (routes.disc, "is not a disc image"),
        Destination::Cache => (true, ""),
    };
    if starts {
        return None;
    }
    let ways: Vec<String> = [
        (routes.drive, "written to a drive", "bonk write <disk>"),
        (
            routes.vault && !routes.drive,
            "from a Bonk vault",
            "bonk vault add <disk>",
        ),
        (routes.disc, "from a disc", "bonk burn <drive>"),
    ]
    .into_iter()
    .filter(|(open, ..)| *open)
    .map(|(_, way, command)| format!("{way} ({command} --image {})", image.id))
    .collect();
    let subject = format!("{} {}", image.name, image.version);
    Some(if ways.is_empty() {
        let why = image.note.as_deref().unwrap_or("see its publisher");
        format!("{subject} {problem}: {why}")
    } else {
        format!("{subject} {problem}, but boots {}", ways.join(" or "))
    })
}

pub(crate) fn support_for(
    target: &str,
    optical: &Optical,
    enumerate: &dyn Fn() -> Result<Vec<Disk>, EnumerateError>,
) -> Result<Support, JobError> {
    if job::optical_drives(optical)?
        .iter()
        .any(|drive| drive.id == target)
    {
        let free_bytes = job::disc_room(target, optical)?;
        return Ok(Support::Disc { free_bytes });
    }
    let disks = enumerate().map_err(|error| JobError {
        code: Code::of_enumeration(&error),
        message: error.to_string(),
    })?;
    if disks.iter().any(|disk| disk.id == target) {
        Ok(Support::Drive)
    } else {
        Err(JobError {
            code: Code::DiskNotFound,
            message: format!("no disk or optical drive '{target}' (identifiers: bonk list)"),
        })
    }
}

pub(crate) fn resolve_image(
    catalog: &Catalog,
    id: &str,
    route: impl Into<Route>,
) -> Result<CatalogSource, JobError> {
    let route = route.into();
    let image = catalog
        .images
        .iter()
        .find(|image| image.id == id)
        .ok_or_else(|| JobError {
            code: Code::InvalidArgument,
            message: format!("unknown image: '{id}' (images: bonk catalog list)"),
        })?;
    if let Some(message) = refusal(image, route.to) {
        if !route.anyway {
            return Err(JobError {
                code: Code::InvalidArgument,
                message,
            });
        }
        log::warn!(target: "bonk::catalog", "{message}; --anyway: its bytes are copied as they are and may not start");
    }
    match &image.source {
        ImageSource::Download {
            url,
            sha256,
            size_bytes,
        } => Ok(CatalogSource {
            url: PathBuf::from(url),
            sha256: sha256.clone(),
            file_name: image.file_name.clone(),
            size_bytes: *size_bytes,
            hybrid: image.hybrid,
            disc_image: image.is_published_as_disc_image(),
        }),
        ImageSource::OfficialPage { official_page } => Err(JobError {
            code: Code::InvalidArgument,
            message: format!(
                "{} {} has no direct link: download it from {official_page}, then give the file",
                image.name, image.version
            ),
        }),
    }
}

pub(crate) fn image_source(
    id: &str,
    url: Option<&str>,
    cache_dir: Option<&Path>,
    route: impl Into<Route>,
) -> Result<CatalogSource, JobError> {
    let (loaded, _) = load(url, cache_dir)?;
    resolve_image(&loaded.catalog, id, route)
}
