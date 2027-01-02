// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};

use bonk_catalog::manifest::Channel;
use bonk_catalog::search;
use bonk_ops::job;

use crate::errors::{Code, report};

mod access;
mod args;
mod check;
pub(crate) mod download;
mod query;
mod report;

pub(crate) use access::*;
pub(crate) use args::*;
pub(crate) use query::*;
pub(crate) use report::*;

pub(crate) fn run(
    action: &CatalogAction,
    notices: &crate::notices::Opener,
    optical: &job::Optical,
    deps: &job::Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match action {
        CatalogAction::List(args) => run_list(args, optical, deps, out, err),
        CatalogAction::Download(args) => {
            download::run(args, &Access::default(), notices, deps, quiet, out, err)
        }
        CatalogAction::Check(args) => check::run(args, out, err),
    }
}

fn run_list(
    args: &ListArgs,
    optical: &job::Optical,
    deps: &job::Deps<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let url = args.catalog_url.as_deref();
    let cache = args.cache_dir.as_deref();
    let written = list_query(args, optical, deps).and_then(|query| {
        if args.json {
            report_value(&Access::default(), url, cache, &query).map(|value| {
                serde_json::to_writer_pretty(&mut *out, &value)
                    .map_err(io::Error::from)
                    .and_then(|()| writeln!(out))
            })
        } else {
            load(url, cache).map(|(loaded, _)| write_table(&loaded.catalog, &query, out))
        }
    });
    match written {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => report(err, Code::OutputFailed, error),
        Err(error) => report(err, error.code, error.message),
    }
}

fn list_query(
    args: &ListArgs,
    optical: &job::Optical,
    deps: &job::Deps<'_>,
) -> Result<Query, job::JobError> {
    let support = args
        .target
        .as_deref()
        .map(|target| support_for(target, optical, deps.enumerate))
        .transpose()?;
    Ok(Query {
        family: args.family.clone(),
        filter: search::Query {
            text: args.search.clone().unwrap_or_default(),
            uses: args.uses.clone(),
            base: args.category.clone(),
            desktop: args.desktop.clone(),
            media: args.media.clone(),
            arch: args.arch.clone(),
            support,
        },
        channel: args.channel.map(|channel| match channel {
            ChannelArg::Lts => Channel::Lts,
            ChannelArg::Stable => Channel::Stable,
            ChannelArg::EndOfLife => Channel::EndOfLife,
            ChannelArg::Archive => Channel::Archive,
        }),
        sort: args.sort,
    })
}

#[cfg(test)]
mod tests {
    use bonk_catalog::manifest::{self, Catalog, Family, Image, ImageSource};
    use bonk_ops::job::JobError;

    use super::*;

    fn image(id: &str, family: &str, released: &str, source: ImageSource) -> Image {
        Image {
            id: id.to_owned(),
            family: family.to_owned(),
            name: family.to_owned(),
            version: "1".to_owned(),
            channel: Channel::Lts,
            released: released.to_owned(),
            edition: None,
            arch: "x86_64".to_owned(),
            homepage: "https://h/".to_owned(),
            note: None,
            usb_boot: true,
            mirrors: Vec::new(),
            desktop: None,
            kind: None,
            media: None,
            ram_mb: None,
            ram_source: None,
            vault: false,
            hybrid: false,
            file_name: None,
            boot: None,
            source,
        }
    }

    fn download() -> ImageSource {
        ImageSource::Download {
            url: "https://h/x.iso".to_owned(),
            sha256: "a".repeat(64),
            size_bytes: 2_000_000_000,
        }
    }

    fn catalog() -> Catalog {
        let family = |id: &str| Family {
            id: id.to_owned(),
            name: id.to_owned(),
            category: None,
            icon: format!("icons/{id}.svg"),
            icon_sha256: "b".repeat(64),
            parent: None,
            homepage: None,
            icon_source: None,
            uses: Vec::new(),
            ram_mb: None,
            ram_source: None,
            not_affiliated_with: None,
        };
        Catalog {
            schema_version: 1,
            sequence: 1,
            expires_unix: 2,
            families: vec![family("ubuntu"), family("windows")],
            images: vec![
                image(
                    "w",
                    "windows",
                    "2021-10-05",
                    ImageSource::OfficialPage {
                        official_page: "https://p/".to_owned(),
                    },
                ),
                image("u22", "ubuntu", "2024-09-11", download()),
                image("u26", "ubuntu", "2026-08-26", download()),
            ],
            grub: None,
            vault_families: Vec::new(),
            taxonomy: None,
        }
    }

    fn of_family(id: &str) -> Query {
        Query {
            family: Some(id.to_owned()),
            ..Query::default()
        }
    }

    fn ids<'a>(catalog: &'a Catalog, query: &Query) -> Vec<&'a str> {
        sorted(catalog, query)
            .iter()
            .map(|i| i.id.as_str())
            .collect()
    }

    #[test]
    fn filters_by_category_architecture_and_lifecycle() {
        let mut catalog = catalog();
        catalog.families[0].category = Some("Debian derivatives".to_owned());
        catalog.images[1].arch = "aarch64".to_owned();
        catalog.images[2].channel = Channel::EndOfLife;
        let query = |change: fn(&mut Query)| {
            let mut query = Query::default();
            change(&mut query);
            query
        };
        assert_eq!(
            ids(
                &catalog,
                &query(|q| q.filter.base = Some("Debian derivatives".to_owned()))
            ),
            ["u22", "u26"]
        );
        assert_eq!(
            ids(
                &catalog,
                &query(|q| q.filter.arch = Some("aarch64".to_owned()))
            ),
            ["u22"]
        );
        assert_eq!(
            ids(&catalog, &query(|q| q.channel = Some(Channel::EndOfLife))),
            ["u26"]
        );
    }

    #[test]
    fn search_by_words_use_desktop_and_media_like_the_window() {
        let mut catalog = catalog();
        catalog.families[0].uses = vec!["office".to_owned()];
        catalog.images[1].name = "Kubuntu".to_owned();
        catalog.images[1].desktop = Some("kde".to_owned());
        catalog.images[2].usb_boot = false;
        let query = |filter: search::Query| Query {
            filter,
            ..Query::default()
        };
        let text = |text: &str| search::Query {
            text: text.to_owned(),
            ..search::Query::default()
        };
        assert_eq!(ids(&catalog, &query(text(" KUBU "))), ["u22"]);
        assert_eq!(ids(&catalog, &query(text("ubuntu"))), ["u22", "u26"]);
        catalog.images[1].version = "22.04.9".to_owned();
        assert_eq!(ids(&catalog, &query(text("ubuntu 22.04.9"))), ["u22"]);
        let office = search::Query {
            uses: Some("office".to_owned()),
            ..search::Query::default()
        };
        assert_eq!(ids(&catalog, &query(office)), ["u22", "u26"]);
        let kde = search::Query {
            desktop: Some("kde".to_owned()),
            ..search::Query::default()
        };
        assert_eq!(ids(&catalog, &query(kde)), ["u22"]);
        let optical = search::Query {
            media: Some("optical".to_owned()),
            ..search::Query::default()
        };
        assert_eq!(ids(&catalog, &query(optical)), ["u26"]);
    }

    #[test]
    fn a_support_keeps_the_images_that_start_from_it_and_fit() {
        let mut catalog = catalog();
        catalog.images[2].usb_boot = false;
        let on = |support| Query {
            filter: search::Query {
                support: Some(support),
                ..search::Query::default()
            },
            ..Query::default()
        };
        let disc = |free_bytes| search::Support::Disc { free_bytes };
        assert_eq!(ids(&catalog, &on(search::Support::Drive)), ["u22", "w"]);
        assert_eq!(ids(&catalog, &on(disc(None))), ["u22", "u26"]);
        assert_eq!(
            ids(&catalog, &on(disc(Some(2_000_000_000)))),
            ["u22", "u26"]
        );
        assert!(ids(&catalog, &on(disc(Some(1_999_999_999)))).is_empty());
    }

    #[test]
    fn sorting_by_date_name_and_size() {
        let catalog = catalog();
        let by = |sort| Query {
            sort,
            ..Query::default()
        };
        assert_eq!(ids(&catalog, &by(SortBy::Released)), ["u26", "u22", "w"]);
        assert_eq!(ids(&catalog, &by(SortBy::Name)), ["u22", "u26", "w"]);
        assert_eq!(
            ids(&catalog, &by(SortBy::Size)),
            ["u22", "u26", "w"],
            "without size: last"
        );
    }

    #[test]
    fn each_use_accepts_what_boots_it() {
        use Destination::{Cache, Disc, Drive, Vault};
        let burn = "from a disc (bonk burn <drive> --image u22)";
        let vault_or_burn =
            format!("from a Bonk vault (bonk vault add <disk> --image u22) or {burn}");
        let cases = [
            (true, false, Drive, None),
            (
                false,
                false,
                Drive,
                Some(format!(
                    "u22 1 does not boot written to a USB drive, but boots {burn}"
                )),
            ),
            (false, true, Drive, Some(vault_or_burn)),
            (false, true, Vault, None),
            (
                false,
                false,
                Vault,
                Some(format!(
                    "u22 1 does not boot from a Bonk vault, but boots {burn}"
                )),
            ),
            (true, false, Vault, None),
            (true, false, Disc, None),
            (false, false, Disc, None),
            (false, false, Cache, None),
        ];
        for (usb, vault, destination, refusal) in cases {
            let mut catalog = catalog();
            catalog.images[1].name = "u22".to_owned();
            catalog.images[1].usb_boot = usb;
            catalog.images[1].vault = vault;
            let found = resolve_image(&catalog, "u22", destination).map_err(|e| e.message);
            match refusal {
                None => assert!(found.is_ok(), "{usb} {vault} {destination:?}: {found:?}"),
                Some(text) => assert!(
                    found.as_ref().is_err_and(|m| m.ends_with(&text)),
                    "{usb} {vault} {destination:?}: {found:?}"
                ),
            }
        }
    }

    #[test]
    fn a_raw_image_is_refused_for_a_disc_and_names_its_other_routes() {
        let raw = ImageSource::Download {
            url: "https://h/x.img.xz".to_owned(),
            sha256: "a".repeat(64),
            size_bytes: 9,
        };
        let mut catalog = catalog();
        catalog.images[1].source = raw;
        let refused = |catalog: &Catalog, destination: Destination| {
            resolve_image(catalog, "u22", destination)
                .err()
                .map(|e| (e.code, e.message))
        };
        assert_eq!(
            refused(&catalog, Destination::Disc),
            Some((
                Code::InvalidArgument,
                "ubuntu 1 is not a disc image, but boots written to a drive (bonk write <disk> --image u22)"
                    .to_owned()
            ))
        );
        catalog.images[1].usb_boot = false;
        catalog.images[1].media = Some("sd".to_owned());
        catalog.images[1].note = Some("board only".to_owned());
        assert_eq!(
            refused(&catalog, Destination::Drive).map(|(_, message)| message),
            Some("ubuntu 1 does not boot written to a USB drive: board only".to_owned())
        );
        for to in [Destination::Drive, Destination::Disc] {
            let found = resolve_image(&catalog, "u22", Route { to, anyway: true });
            assert!(found.is_ok(), "{to:?} anyway: {:?}", found.err());
        }
    }

    #[test]
    fn hybrid_image_is_written_to_a_key_in_its_mode() -> Result<(), JobError> {
        use bonk_ops::job::WriteMode::{Auto, Hybrid, Raw};
        let mut catalog = catalog();
        catalog.images[1].usb_boot = false;
        catalog.images[1].hybrid = true;
        let found = resolve_image(&catalog, "u22", Destination::Drive)?;
        assert!(found.hybrid);
        assert_eq!(mode_for(Auto, true, false), Hybrid);
        assert_eq!(mode_for(Raw, true, false), Raw, "the requested mode wins");
        assert_eq!(mode_for(Auto, false, false), Auto);
        assert_eq!(mode_for(Auto, true, true), Raw, "anyway writes the bytes");
        Ok(())
    }

    #[test]
    fn systems_in_order_and_newest_versions_first() {
        let catalog = catalog();
        let ids: Vec<&str> = sorted(&catalog, &Query::default())
            .iter()
            .map(|i| i.id.as_str())
            .collect();
        assert_eq!(ids, ["u22", "u26", "w"]);
        assert_eq!(sorted(&catalog, &of_family("windows")).len(), 1);
        let mut late = catalog.clone();
        late.images[1].version = "24.04.5".to_owned();
        late.images[1].released = "2027-01-01".to_owned();
        late.images[2].version = "26.04.1".to_owned();
        let ids: Vec<&str> = sorted(&late, &of_family("ubuntu"))
            .iter()
            .map(|i| i.id.as_str())
            .collect();
        assert_eq!(ids, ["u26", "u22"]);
    }

    #[test]
    fn image_resolves_or_is_refused_saying_why() -> Result<(), JobError> {
        let catalog = catalog();
        let source = resolve_image(&catalog, "u26", Destination::Drive)?;
        assert_eq!(
            (source.url.to_str(), source.sha256.len(), source.size_bytes),
            (Some("https://h/x.iso"), 64, 2_000_000_000)
        );
        let unknown = resolve_image(&catalog, "missing", Destination::Drive)
            .err()
            .map(|e| e.code);
        assert_eq!(unknown, Some(Code::InvalidArgument));
        let page = resolve_image(&catalog, "w", Destination::Drive)
            .err()
            .map(|e| e.message)
            .unwrap_or_default();
        assert!(page.contains("https://p/"), "{page}");
        Ok(())
    }

    #[test]
    fn given_url_then_variable_then_default() {
        assert_eq!(
            base_url(Some("https://a/b"), Some("https://c/".into())),
            "https://a/b/"
        );
        assert_eq!(base_url(None, Some("https://c".into())), "https://c/");
        assert_eq!(base_url(None, None), manifest::DEFAULT_BASE);
    }

    #[test]
    fn readable_english_table() -> io::Result<()> {
        let mut out = Vec::new();
        write_table(&catalog(), &Query::default(), &mut out)?;
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("ID "), "{text}");
        assert!(text.contains("LTS") && text.contains("2.0 GB"), "{text}");
        assert!(text.contains("official page"), "{text}");
        Ok(())
    }
}
