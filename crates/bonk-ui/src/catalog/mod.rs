use std::path::PathBuf;

use bonk_catalog::manifest::{Boot, CatalogReport, Channel, Image, ImageSource};
use bonk_catalog::search::{self, FamilyFacts, ImageFacts, Routes, Support};
use bonk_hal::Lang;

mod menu;
pub use menu::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    /// May differ from the system: Kubuntu is filed under Ubuntu.
    pub name: String,
    pub edition: Option<String>,
    pub label: String,
    pub end_of_life: bool,
    pub note: Option<String>,
    pub source: ChoiceSource,
    pub desktop: Option<String>,
    pub media: String,
    pub arch: String,
    pub boot: Option<Boot>,
    pub routes: Routes,
}

impl Choice {
    #[must_use]
    pub fn proof(&self, lang: Lang) -> Option<String> {
        let boot = self.boot.as_ref()?;
        let proved = boot.proved.as_ref()?;
        let firmware: Vec<&str> = boot
            .firmware
            .iter()
            .map(|firmware| match firmware.as_str() {
                "bios" => "BIOS",
                "uefi" => "UEFI",
                "secureboot" => "Secure Boot",
                other => other,
            })
            .collect();
        Some(format!(
            "{} {}{}",
            lang.pick("boot proved on", "démarrage prouvé le"),
            proved.date,
            if firmware.is_empty() {
                String::new()
            } else {
                format!("{}{}", lang.pick(": ", " : "), firmware.join(", "))
            }
        ))
    }

    #[must_use]
    pub fn signer(&self) -> Option<bonk_core::pe::Signer> {
        let value = self.boot.as_ref()?.secure_boot.clone()?;
        serde_json::from_value(value).ok()
    }

    #[must_use]
    pub fn facts(&self) -> ImageFacts<'_> {
        ImageFacts {
            name: &self.name,
            edition: self.edition.as_deref(),
            desktop: self.desktop.as_deref(),
            media: &self.media,
            arch: &self.arch,
            routes: self.routes,
        }
    }

    #[must_use]
    pub fn downloads(&self) -> bool {
        matches!(self.source, ChoiceSource::Download { .. })
    }

    #[must_use]
    pub fn goes_to(&self, support: Option<Support>) -> bool {
        self.downloads()
            && match support {
                Some(disc @ Support::Disc { .. }) => self.routes.reach(disc),
                _ => self.reaches(support),
            }
    }

    #[must_use]
    pub fn goes_anyway(&self, support: Option<Support>) -> bool {
        support.is_some() && self.downloads() && !self.reaches(support)
    }

    fn reaches(&self, support: Option<Support>) -> bool {
        match support {
            Some(Support::Drive) => self.routes.drive,
            Some(Support::Disc { .. }) => self.routes.disc,
            None => self.routes.drive || self.routes.disc,
        }
    }

    fn rank(&self) -> u8 {
        match (self.goes_to(Some(Support::Drive)), self.routes.vault) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        }
    }

    /// The label comes from the catalog; what Bonk adds follows the window language.
    pub fn title(&self, lang: Lang) -> String {
        if self.end_of_life {
            format!(
                "{} {}",
                self.label,
                lang.pick("(end of life)", "(fin de vie)")
            )
        } else {
            self.label.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceSource {
    Download {
        url: String,
        sha256: String,
        size_bytes: u64,
        /// Set only when the address does not end with the file's name.
        file_name: Option<String>,
        /// Starts only written with `--mode hybrid`.
        hybrid: bool,
    },
    /// No stable link at the publisher: the address of its page, to open oneself.
    OfficialPage(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub id: String,
    pub name: String,
    pub uses: Vec<String>,
    pub base: Option<String>,
    pub icon: Option<PathBuf>,
    pub choices: Vec<Choice>,
    /// The publisher of the original system, for a third-party version.
    pub not_affiliated_with: Option<String>,
}

impl System {
    #[must_use]
    pub fn facts(&self) -> FamilyFacts<'_> {
        FamilyFacts {
            id: &self.id,
            name: &self.name,
            uses: &self.uses,
            base: self.base.as_deref(),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Shelf {
    pub systems: Vec<System>,
    pub terms: crate::terms::Terms,
    pub saved_copy: bool,
}

#[must_use]
pub fn affiliation_note(owner: &str, lang: Lang) -> String {
    match lang {
        Lang::En => format!("Not affiliated with {owner}"),
        Lang::Fr => format!("Sans lien avec {owner}"),
    }
}

#[must_use]
pub fn vault_note(lang: Lang) -> &'static str {
    lang.pick(
        "Starts from a Bonk vault: download it, then Add an ISO in the vault panel",
        "Démarre depuis un coffre Bonk : téléchargez-la, puis Ajouter une ISO dans le panneau du coffre",
    )
}

#[must_use]
pub fn official_page_note(page: &str, lang: Lang) -> String {
    match lang {
        Lang::En => format!("download from {page}, then Other image"),
        Lang::Fr => format!("à télécharger sur {page}, puis Autre image"),
    }
}

/// What a variant that Bonk cannot write shows in place of its write button.
#[must_use]
pub fn source_note(choice: &Choice, support: Option<Support>, lang: Lang) -> Option<String> {
    if choice.goes_to(support) {
        return None;
    }
    Some(match (&choice.source, choice.reaches(support)) {
        (ChoiceSource::OfficialPage(page), true) => official_page_note(page, lang),
        (ChoiceSource::Download { .. }, true) => lang
            .pick(
                "Larger than the disc this drive takes",
                "Plus grande que le disque de ce graveur",
            )
            .to_owned(),
        (_, false) => other_route_note(choice.routes, support, lang).to_owned(),
    })
}

fn other_route_note(routes: Routes, support: Option<Support>, lang: Lang) -> &'static str {
    match support {
        Some(Support::Disc { .. }) if routes.drive => lang.pick(
            "Not a disc image: write it to a drive",
            "Pas une image de disque : écrivez-la sur une clé",
        ),
        Some(Support::Disc { .. }) => lang.pick("Not a disc image", "Pas une image de disque"),
        _ if routes.vault => vault_note(lang),
        _ if routes.disc => lang.pick(
            "Does not start from a drive: burn it to a disc",
            "Ne démarre pas depuis une clé : gravez-la sur un disque",
        ),
        _ => lang.pick(
            "Does not start from a drive",
            "Ne démarre pas depuis une clé",
        ),
    }
}

#[derive(Debug, Default)]
pub enum CatalogState {
    #[default]
    NotLoaded,
    Loading,
    Ready(Vec<System>),
    Failed(String),
}

impl CatalogState {
    #[must_use]
    pub fn file_name_of(&self, address: &str) -> Option<&str> {
        let Self::Ready(systems) = self else {
            return None;
        };
        match &find_url(systems, address)?.1.source {
            ChoiceSource::Download { file_name, .. } => file_name.as_deref(),
            _ => None,
        }
    }

    #[must_use]
    pub fn hybrid_of(&self, address: &str) -> bool {
        let Self::Ready(systems) = self else {
            return false;
        };
        find_url(systems, address).is_some_and(|(_, choice)| {
            matches!(choice.source, ChoiceSource::Download { hybrid: true, .. })
        })
    }

    #[must_use]
    pub fn image_id(&self, address: &str, hash: &str) -> Option<&str> {
        let Self::Ready(systems) = self else {
            return None;
        };
        let (_, choice) = find_url(systems, address)?;
        let ChoiceSource::Download { sha256, .. } = &choice.source else {
            return None;
        };
        let hash = hash.trim();
        (hash.is_empty() || hash.eq_ignore_ascii_case(sha256)).then_some(choice.id.as_str())
    }

    #[must_use]
    pub fn signed_size(&self, address: &str) -> Option<u64> {
        let Self::Ready(systems) = self else {
            return None;
        };
        match find_url(systems, address)?.1.source {
            ChoiceSource::Download { size_bytes, .. } => Some(size_bytes),
            _ => None,
        }
    }
}

fn label_of(image: &Image) -> String {
    let mut label = image.version.clone();
    if let Some(edition) = &image.edition {
        label.push(' ');
        label.push_str(edition);
    }
    if image.arch != "x86_64" {
        label.push(' ');
        label.push_str(&image.arch);
    }
    if image.channel == Channel::Lts {
        label.push_str(" LTS");
    }
    label
}

fn choice(image: &Image) -> Choice {
    let source = match &image.source {
        ImageSource::Download {
            url,
            sha256,
            size_bytes,
        } => ChoiceSource::Download {
            url: url.clone(),
            sha256: sha256.clone(),
            size_bytes: *size_bytes,
            file_name: image.file_name.clone(),
            hybrid: image.hybrid,
        },
        ImageSource::OfficialPage { official_page } => {
            ChoiceSource::OfficialPage(official_page.clone())
        }
    };
    Choice {
        id: image.id.clone(),
        name: image.name.clone(),
        edition: image.edition.clone(),
        label: label_of(image),
        // An archived version is no longer maintained either: the interface says so the same way.
        end_of_life: matches!(image.channel, Channel::EndOfLife | Channel::Archive),
        note: image.note.clone(),
        source,
        desktop: image.desktop.clone(),
        media: search::media_of(image.media.as_deref(), image.usb_boot).to_owned(),
        arch: image.arch.clone(),
        boot: image.boot.clone(),
        routes: Routes::of(image),
    }
}

/// The report already sorts each system's images newest first.
#[must_use]
pub fn systems(report: &CatalogReport) -> Vec<System> {
    report
        .families
        .iter()
        .filter_map(|family| {
            let mut choices: Vec<Choice> = report
                .images
                .iter()
                .filter(|image| image.family == family.id)
                .map(choice)
                .collect();
            // What Bonk can write comes first, then what starts from a vault: a CD-only file is listed last.
            choices.sort_by_key(Choice::rank);
            (!choices.is_empty()).then(|| System {
                id: family.id.clone(),
                name: family.name.clone(),
                uses: family.uses.clone(),
                base: family.category.clone(),
                icon: family.icon_path.clone(),
                choices,
                not_affiliated_with: family.not_affiliated_with.clone(),
            })
        })
        .collect()
}

#[must_use]
pub fn shelf(report: &CatalogReport) -> Shelf {
    Shelf {
        systems: systems(report),
        terms: crate::terms::Terms::from_catalog(report.taxonomy.as_ref()),
        saved_copy: report.saved_copy,
    }
}

pub fn find_url<'a>(systems: &'a [System], url: &str) -> Option<(&'a System, &'a Choice)> {
    systems.iter().find_map(|system| {
        system
            .choices
            .iter()
            .find(|choice| {
                matches!(&choice.source, ChoiceSource::Download { url: u, .. } if u == url)
            })
            .map(|choice| (system, choice))
    })
}

pub fn find_sha256<'a>(systems: &'a [System], sha256: &str) -> Option<&'a Choice> {
    systems.iter().flat_map(|system| &system.choices).find(
        |choice| matches!(&choice.source, ChoiceSource::Download { sha256: s, .. } if s == sha256),
    )
}

pub fn find_id<'a>(systems: &'a [System], id: &str) -> Option<(&'a System, &'a Choice)> {
    systems.iter().find_map(|system| {
        system
            .choices
            .iter()
            .find(|choice| choice.id == id)
            .map(|choice| (system, choice))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const DRIVE: Option<Support> = Some(Support::Drive);

    fn parse(report: &Value) -> Vec<System> {
        serde_json::from_value(report.clone())
            .map(|report| systems(&report))
            .unwrap_or_default()
    }

    fn complete(mut report: Value) -> Value {
        report["schema_version"] = json!(1);
        report["sequence"] = json!(1);
        report["expires_unix"] = json!(1);
        report["saved_copy"] = json!(false);
        for (index, image) in report["images"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            for (key, value) in [
                ("id", json!(format!("i{index}"))),
                ("name", image["family"].clone()),
                ("released", json!("2026-01-01")),
                ("arch", json!("x86_64")),
                ("homepage", json!("https://h/")),
                ("size_bytes", json!(1)),
            ] {
                if image.get(key).is_none() {
                    image[key] = value;
                }
            }
        }
        report
    }

    fn report() -> Value {
        complete(json!({
            "families": [
                {"id": "ubuntu", "name": "Ubuntu", "uses": ["desktop", "server"], "icon_path": "/c/u.png"},
                {"id": "empty", "name": "Empty"},
                {"id": "windows", "name": "Windows"}
            ],
            "images": [
                {"family": "ubuntu", "version": "26.04.1", "edition": "desktop", "channel": "lts",
                 "url": "https://u/26.iso", "sha256": "aa"},
                {"family": "ubuntu", "version": "20.04.5", "edition": "desktop", "channel": "end_of_life",
                 "url": "https://u/20.iso", "sha256": "bb"},
                {"family": "windows", "version": "11", "channel": "stable", "official_page": "https://p/"},
                {"family": "ubuntu", "name": "Kubuntu", "version": "1", "channel": "stable", "arch": "aarch64", "usb_boot": false,
                 "note": "CD", "url": "https://u/cd.iso", "sha256": "cc"}
            ]
        }))
    }

    #[test]
    fn menu_lists_sorted_without_duplicates() {
        let system = |name: &str, used: &str, base: &str| System {
            id: String::new(),
            name: name.to_owned(),
            uses: vec![used.to_owned()],
            base: Some(base.to_owned()),
            icon: None,
            choices: Vec::new(),
            not_affiliated_with: None,
        };
        let systems = [
            system("Ubuntu", "server", "ubuntu"),
            system("Windows", "windows", "windows"),
            system("Debian", "office", "debian"),
            system("Kali", "security", "debian"),
        ];
        let terms = crate::terms::Terms::default();
        let all = MenuFilter::default().lists(&systems, &terms);
        assert_eq!(all.categories, ["office", "security", "server", "windows"]);
        assert_eq!(all.bases, ["debian", "ubuntu", "windows"]);
        assert_eq!(all.systems, ["Debian", "Kali", "Ubuntu", "Windows"]);
        let debian = MenuFilter {
            base: Some("debian".to_owned()),
            ..MenuFilter::default()
        };
        assert_eq!(debian.lists(&systems, &terms).systems, ["Debian", "Kali"]);
        let security = MenuFilter {
            category: Some("security".to_owned()),
            system: Some("Kali".to_owned()),
            ..debian
        };
        assert_eq!(security.lists(&systems, &terms).systems, ["Kali"]);
        assert_eq!(security.apply(&systems).len(), 1);
    }

    #[test]
    fn report_taxonomy_gives_the_labels() {
        let mut report = report();
        report["taxonomy"] =
            json!({"uses": [{"id": "server", "en": "Servers", "fr": "Serveurs pro"}]});
        let shelf = serde_json::from_value(report)
            .map(|report| shelf(&report))
            .unwrap_or_default();
        assert_eq!(shelf.systems.len(), 2);
        assert_eq!(shelf.terms.uses().label("server", Lang::Fr), "Serveurs pro");
        assert_eq!(shelf.terms.bases().label("ubuntu", Lang::Fr), "Ubuntu");
    }

    #[test]
    fn systems_with_logo_and_versions_in_received_order() {
        let systems = parse(&report());
        assert_eq!(systems.len(), 2, "a system without an image is not shown");
        assert_eq!(systems[0].icon, Some(PathBuf::from("/c/u.png")));
        assert_eq!(systems[0].choices[0].label, "26.04.1 desktop LTS");
        assert_eq!(
            systems[0].choices[1].title(Lang::Fr),
            "20.04.5 desktop (fin de vie)"
        );
        assert_eq!(
            systems[0].choices[1].title(Lang::En),
            "20.04.5 desktop (end of life)"
        );
        assert!(systems[0].choices[1].end_of_life);
        assert_eq!(
            systems[1].choices[0].source,
            ChoiceSource::OfficialPage("https://p/".to_owned())
        );
    }

    #[test]
    fn keyboard_menu_counts_only_writable_items_and_finds_a_choice_again() {
        let systems = parse(&report());

        assert_eq!(
            MenuFilter::default().writable(&systems, DRIVE).len(),
            2,
            "a CD image is not written"
        );
        assert!(matches!(
            find_url(&systems, "https://u/20.iso"),
            Some((system, choice)) if system.name == "Ubuntu" && choice.end_of_life
        ));
        assert!(find_url(&systems, "https://elsewhere/").is_none());
    }

    #[test]
    fn category_or_single_system() {
        let systems = parse(&report());
        assert!(systems[1].uses.is_empty());
        let server = MenuFilter {
            category: Some("server".to_owned()),
            ..MenuFilter::default()
        };
        assert_eq!(server.apply(&systems).len(), 1);
        let windows = MenuFilter {
            system: Some("Windows".to_owned()),
            ..MenuFilter::default()
        };
        assert_eq!(windows.apply(&systems)[0].name, "Windows");
        let cd = &systems[0].choices[2];
        assert_eq!(cd.label, "1 aarch64");
        assert!(!cd.goes_to(DRIVE) && cd.goes_to(Some(Support::Disc { free_bytes: None })));
        assert_eq!(
            source_note(cd, DRIVE, Lang::Fr).as_deref(),
            Some("Ne démarre pas depuis une clé : gravez-la sur un disque")
        );
        assert_eq!(cd.note.as_deref(), Some("CD"));
        assert_eq!(cd.name, "Kubuntu", "a variant keeps its own name");
    }

    #[test]
    fn unreadable_report_nothing_to_offer() {
        assert!(parse(&json!({"other": 1})).is_empty());
    }

    #[test]
    fn search_finds_an_image_by_its_name_or_its_system() {
        let systems = parse(&report());
        let filter = |search: &str| MenuFilter {
            search: search.to_owned(),
            ..MenuFilter::default()
        };
        let names = |f: &MenuFilter| -> Vec<String> {
            f.apply(&systems)
                .into_iter()
                .flat_map(|s| f.choices(s))
                .map(|c| c.name.clone())
                .collect()
        };
        assert_eq!(names(&filter("KUBUNTU")), ["Kubuntu"]);
        assert_eq!(names(&filter("ubuntu")).len(), 3);
        assert_eq!(names(&filter("WINDOWS")), ["windows"]);
        assert!(filter("nothing").apply(&systems).is_empty());
    }

    #[test]
    fn processor_keeps_its_images_and_the_keyboard_index_follows() {
        let systems = parse(&report());
        let arm = MenuFilter {
            arch: Some("aarch64".to_owned()),
            ..MenuFilter::default()
        };
        let shown: Vec<&str> = arm
            .apply(&systems)
            .into_iter()
            .flat_map(|s| arm.choices(s))
            .map(|c| c.arch.as_str())
            .collect();
        assert_eq!(shown, ["aarch64"]);
        assert!(
            arm.writable(&systems, DRIVE).is_empty(),
            "the ARM image is a CD"
        );
        let x86 = MenuFilter {
            arch: Some("x86_64".to_owned()),
            ..MenuFilter::default()
        };
        assert_eq!(x86.writable(&systems, DRIVE).len(), 2);
        assert_eq!(
            MenuFilter::default()
                .lists(&systems, &crate::terms::Terms::default())
                .arches,
            ["x86_64", "aarch64"]
        );
        assert_eq!(arch_label("aarch64", Lang::Fr), "aarch64 (ARM, 64 bits)");
    }

    #[test]
    fn catalog_name_follows_its_url_in_the_command() {
        let shared = "https://share.example/files/686/download";
        let mut report = report();
        report["images"][0]["url"] = json!(shared);
        report["images"][0]["file_name"] = json!("GLF-OS-STABLE.iso");
        let catalog = CatalogState::Ready(parse(&report));
        assert_eq!(catalog.file_name_of(shared), Some("GLF-OS-STABLE.iso"));
        assert_eq!(catalog.file_name_of("https://u/20.iso"), None);
        assert_eq!(catalog.file_name_of("https://elsewhere/download"), None);
        assert_eq!(CatalogState::Loading.file_name_of(shared), None);
        let flags = crate::command::WriteView {
            file_name: catalog.file_name_of(shared),
            ..crate::command::WriteView::image(shared)
        }
        .arguments();
        assert!(flags.ends_with(&["--file-name".to_owned(), "GLF-OS-STABLE.iso".to_owned()]));
    }

    #[test]
    fn a_download_with_its_signed_hash_goes_by_its_id() {
        let catalog = CatalogState::Ready(parse(&report()));
        assert_eq!(catalog.image_id("https://u/26.iso", ""), Some("i0"));
        assert_eq!(catalog.image_id("https://u/26.iso", " AA "), Some("i0"));
        assert_eq!(
            catalog.image_id("https://u/26.iso", "bb"),
            None,
            "a hash typed over the signed one"
        );
        assert_eq!(catalog.image_id("https://u/cd.iso", ""), Some("i3"));
        assert_eq!(catalog.image_id("https://elsewhere/26.iso", ""), None);
        assert_eq!(CatalogState::Loading.image_id("https://u/26.iso", ""), None);
    }

    #[test]
    fn hybrid_image_adds_its_mode_to_the_command() {
        let mut report = report();
        report["images"][0]["usb_boot"] = json!(false);
        report["images"][0]["hybrid"] = json!(true);
        let catalog = CatalogState::Ready(parse(&report));
        assert!(catalog.hybrid_of("https://u/26.iso"));
        assert!(!catalog.hybrid_of("https://u/20.iso"));
        let view = |raw| crate::command::WriteView {
            raw,
            hybrid: catalog.hybrid_of("https://u/26.iso"),
            ..crate::command::WriteView::image("https://u/26.iso")
        };
        assert!(
            view(false)
                .arguments()
                .windows(2)
                .any(|w| w == ["--mode", "hybrid"])
        );
        assert!(
            view(true)
                .arguments()
                .windows(2)
                .any(|w| w == ["--mode", "raw"]),
            "raw wins"
        );
    }

    #[test]
    fn third_party_build_says_so_in_both_languages() {
        let mut report = report();
        report["families"][0]["not_affiliated_with"] = json!("Canonical");
        let systems = parse(&report);
        let ubuntu = systems
            .iter()
            .find(|s| s.id == "ubuntu")
            .map(|s| s.not_affiliated_with.as_deref());
        assert_eq!(ubuntu, Some(Some("Canonical")));
        assert_eq!(
            affiliation_note("Microsoft", Lang::En),
            "Not affiliated with Microsoft"
        );
        assert_eq!(
            affiliation_note("Microsoft", Lang::Fr),
            "Sans lien avec Microsoft"
        );
    }
}
