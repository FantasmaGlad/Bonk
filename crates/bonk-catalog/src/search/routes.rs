// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::file_name::download_name;
use crate::manifest::{Image, ImageSource};

use super::media_of;

const DISC_IMAGE: &str = ".iso";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Routes {
    pub drive: bool,
    pub vault: bool,
    pub disc: bool,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Drive,
    Disc { free_bytes: Option<u64> },
}

impl Routes {
    #[must_use]
    pub fn of(image: &Image) -> Self {
        let drive = image.usb_boot || image.hybrid;
        let (file, size_bytes) = match &image.source {
            ImageSource::Download {
                url, size_bytes, ..
            } => (
                download_name(url, image.file_name.as_deref()),
                Some(*size_bytes),
            ),
            ImageSource::OfficialPage { .. } => (None, None),
        };
        Self {
            drive,
            vault: drive || image.vault,
            disc: media_of(image.media.as_deref(), image.usb_boot) == "optical"
                || file.is_some_and(is_disc_image),
            size_bytes,
        }
    }

    #[must_use]
    pub fn reach(self, support: Support) -> bool {
        match support {
            Support::Drive => self.drive || self.vault,
            Support::Disc { free_bytes } => {
                self.disc
                    && self
                        .size_bytes
                        .zip(free_bytes)
                        .is_none_or(|(size, free)| size <= free)
            }
        }
    }
}

#[must_use]
pub fn disc_image_of_size(images: &[Image], bytes: u64) -> Option<&Image> {
    let mut same = images.iter().filter(|image| {
        image.is_published_as_disc_image() && Routes::of(image).size_bytes == Some(bytes)
    });
    let image = same.next()?;
    same.next().is_none().then_some(image)
}

pub(crate) fn is_disc_image(name: &str) -> bool {
    name.len()
        .checked_sub(DISC_IMAGE.len())
        .is_some_and(|at| name.as_bytes()[at..].eq_ignore_ascii_case(DISC_IMAGE.as_bytes()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const CD: u64 = 700 << 20;

    fn image(fields: Value) -> Image {
        let mut image = json!({
            "id": "i", "family": "f", "name": "N", "version": "1", "channel": "stable",
            "released": "2026-01-01", "arch": "x86_64", "homepage": "https://e.org",
        });
        if let (Some(image), Some(fields)) = (image.as_object_mut(), fields.as_object()) {
            image.extend(fields.clone());
        }
        serde_json::from_value(image).unwrap_or_else(|error| panic!("{error}"))
    }

    fn file(name: &str, size_bytes: u64) -> Value {
        json!({"url": format!("https://e.org/{name}"), "sha256": "0".repeat(64), "size_bytes": size_bytes})
    }

    fn with(mut source: Value, fields: Value) -> Image {
        if let (Some(source), Some(fields)) = (source.as_object_mut(), fields.as_object()) {
            source.extend(fields.clone());
        }
        image(source)
    }

    fn routes(drive: bool, vault: bool, disc: bool, size_bytes: Option<u64>) -> Routes {
        Routes {
            drive,
            vault,
            disc,
            size_bytes,
        }
    }

    #[test]
    fn only_an_iso_is_burned_as_published() {
        let optical = json!({"media": "optical", "usb_boot": false});
        assert!(with(file("A.ISO", 9), optical.clone()).is_published_as_disc_image());
        assert!(!with(file("a.iso.xz", 9), optical.clone()).is_published_as_disc_image());
        let named = with(file("download?id=7", 9), json!({"file_name": "a.iso"}));
        assert!(named.is_published_as_disc_image());
        let page = with(json!({"official_page": "https://e.org/get"}), optical);
        assert!(!page.is_published_as_disc_image());
    }

    #[test]
    fn a_disc_matches_the_only_disc_image_of_its_size() {
        let published = |id: &str, name: &str, size_bytes| {
            let mut image = with(file(name, size_bytes), json!({}));
            image.id = id.to_owned();
            image
        };
        let images = [
            published("a", "a.iso", 9),
            published("b", "b.img", 7),
            published("c", "c.iso", 5),
            published("d", "d.ISO", 5),
        ];
        let matched = |bytes| disc_image_of_size(&images, bytes).map(|image| image.id.as_str());
        assert_eq!(matched(9), Some("a"));
        assert_eq!(matched(7), None, "not a disc image");
        assert_eq!(matched(5), None, "two disc images of that size");
        assert_eq!(matched(4), None);
    }

    #[test]
    fn each_kind_of_image_has_its_routes() {
        let page = json!({"official_page": "https://e.org/get"});
        let cases = [
            (
                "hybrid iso",
                with(file("a.iso", 9), json!({"media": "usb"})),
                routes(true, true, true, Some(9)),
            ),
            (
                "iso in upper case, no medium named",
                image(file("A.ISO", 9)),
                routes(true, true, true, Some(9)),
            ),
            (
                "raw image",
                with(file("a.img.xz", 9), json!({"media": "sd"})),
                routes(true, true, false, Some(9)),
            ),
            (
                "disc only",
                with(
                    file("a.iso", 9),
                    json!({"media": "optical", "usb_boot": false}),
                ),
                routes(false, false, true, Some(9)),
            ),
            (
                "disc or vault",
                with(
                    file("a.iso", 9),
                    json!({"media": "optical", "usb_boot": false, "vault": true}),
                ),
                routes(false, true, true, Some(9)),
            ),
            (
                "disc or hybrid write",
                with(
                    file("a.iso", 9),
                    json!({"media": "optical", "usb_boot": false, "hybrid": true}),
                ),
                routes(true, true, true, Some(9)),
            ),
            (
                "no medium named, not for a drive",
                with(file("a.bin", 9), json!({"usb_boot": false})),
                routes(false, false, true, Some(9)),
            ),
            (
                "share link named by the catalog",
                with(
                    file("download", 9),
                    json!({"media": "usb", "file_name": "a.iso"}),
                ),
                routes(true, true, true, Some(9)),
            ),
            (
                "official page",
                image(page.clone()),
                routes(true, true, false, None),
            ),
            (
                "official page, disc only",
                with(page, json!({"usb_boot": false})),
                routes(false, false, true, None),
            ),
        ];
        for (name, image, expected) in cases {
            assert_eq!(Routes::of(&image), expected, "{name}");
        }
    }

    #[test]
    fn a_support_takes_what_starts_from_it_and_fits() {
        let disc = |free_bytes| Support::Disc { free_bytes };
        let cases = [
            (
                "drive image on a drive",
                routes(true, true, false, Some(9)),
                Support::Drive,
                true,
            ),
            (
                "vault image on a drive",
                routes(false, true, true, Some(9)),
                Support::Drive,
                true,
            ),
            (
                "disc image on a drive",
                routes(false, false, true, Some(9)),
                Support::Drive,
                false,
            ),
            (
                "raw image on a disc",
                routes(true, true, false, Some(9)),
                disc(Some(CD)),
                false,
            ),
            (
                "disc image that fits",
                routes(true, true, true, Some(CD)),
                disc(Some(CD)),
                true,
            ),
            (
                "disc image one byte too large",
                routes(true, true, true, Some(CD + 1)),
                disc(Some(CD)),
                false,
            ),
            (
                "disc of unknown room",
                routes(false, false, true, Some(CD + 1)),
                disc(None),
                true,
            ),
            (
                "image of unknown size",
                routes(false, false, true, None),
                disc(Some(CD)),
                true,
            ),
        ];
        for (name, routes, support, expected) in cases {
            assert_eq!(routes.reach(support), expected, "{name}");
        }
    }
}
