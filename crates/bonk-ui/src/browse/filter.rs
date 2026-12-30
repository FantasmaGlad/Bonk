// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::search::{self, Support};

use crate::catalog::{Choice, System};
use crate::terms::Terms;

use super::labels::{Order, ordered};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BrowseFilter {
    pub search: String,
    pub uses: Option<String>,
    pub base: Option<String>,
    pub desktop: Option<String>,
    pub media: Option<String>,
    pub whole: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Options {
    pub uses: Vec<String>,
    pub bases: Vec<String>,
    pub desktops: Vec<String>,
    pub media: Vec<String>,
}

impl BrowseFilter {
    fn query(&self, support: Option<Support>) -> search::Query {
        search::Query {
            text: self.search.clone(),
            uses: self.uses.clone(),
            base: self.base.clone(),
            desktop: self.desktop.clone(),
            media: self.media.clone(),
            arch: None,
            support: support.filter(|_| !self.whole),
        }
    }

    pub fn apply<'a>(&self, systems: &'a [System], support: Option<Support>) -> Vec<&'a System> {
        let query = self.query(support);
        systems
            .iter()
            .filter(|system| {
                query.keeps_family(system.facts())
                    && system
                        .choices
                        .iter()
                        .any(|choice| self.keeps_choice(system, choice, support))
            })
            .collect()
    }

    #[must_use]
    pub fn keeps_choice(&self, system: &System, choice: &Choice, support: Option<Support>) -> bool {
        self.query(support)
            .keeps_image(system.facts(), choice.facts())
    }
}

#[must_use]
pub fn options(systems: &[System], terms: &Terms) -> Options {
    let choices = || systems.iter().flat_map(|system| &system.choices);
    Options {
        uses: terms.uses().ordered(systems.iter().flat_map(|s| &s.uses)),
        bases: terms
            .bases()
            .ordered(systems.iter().filter_map(|s| s.base.as_ref())),
        desktops: ordered(
            choices().filter_map(|c| c.desktop.as_deref()),
            Order::Desktops,
        ),
        media: ordered(choices().map(|c| c.media.as_str()), Order::Media),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::ChoiceSource;

    fn choice(name: &str, desktop: &str, media: &str) -> Choice {
        Choice {
            id: format!("{name}-{desktop}-{media}"),
            name: name.to_owned(),
            version: "1".to_owned(),
            channel: bonk_catalog::manifest::Channel::Stable,
            edition: None,
            label: "1".to_owned(),
            end_of_life: false,
            note: None,
            source: ChoiceSource::OfficialPage(String::new()),
            desktop: Some(desktop.to_owned()),
            media: media.to_owned(),
            arch: "x86_64".to_owned(),
            boot: None,
            routes: bonk_catalog::search::Routes {
                drive: true,
                vault: true,
                disc: true,
                size_bytes: None,
            },
        }
    }

    fn system(name: &str, uses: &[&str], choices: Vec<Choice>) -> System {
        System {
            id: String::new(),
            name: name.to_owned(),
            uses: uses.iter().map(|u| (*u).to_owned()).collect(),
            base: Some("debian".to_owned()),
            icon: None,
            choices,
            not_affiliated_with: None,
        }
    }

    fn shelf() -> Vec<System> {
        vec![
            system(
                "Ubuntu",
                &["office"],
                vec![
                    choice("Ubuntu", "gnome", "usb"),
                    choice("Kubuntu", "kde", "usb"),
                ],
            ),
            system(
                "Raspberry Pi OS",
                &["arm"],
                vec![choice("Raspberry Pi OS", "pixel", "sd")],
            ),
        ]
    }

    fn names(filter: &BrowseFilter, systems: &[System]) -> Vec<String> {
        filter
            .apply(systems, None)
            .iter()
            .map(|s| s.name.clone())
            .collect()
    }

    #[test]
    fn search_also_finds_a_variant_under_its_system() {
        let systems = shelf();
        let filter = BrowseFilter {
            search: " kubu ".to_owned(),
            ..BrowseFilter::default()
        };
        assert_eq!(names(&filter, &systems), ["Ubuntu"]);
    }

    #[test]
    fn desktop_and_media_must_match_on_a_variant() {
        let systems = shelf();
        let kde_sd = BrowseFilter {
            desktop: Some("kde".to_owned()),
            media: Some("sd".to_owned()),
            ..BrowseFilter::default()
        };
        assert!(names(&kde_sd, &systems).is_empty());
        let sd = BrowseFilter {
            media: Some("sd".to_owned()),
            ..BrowseFilter::default()
        };
        assert_eq!(names(&sd, &systems), ["Raspberry Pi OS"]);
    }

    #[test]
    fn options_follow_the_known_order_then_the_unknown() {
        let mut systems = shelf();
        systems[0].choices.push(choice("Ubuntu", "novel", "usb"));
        let offered = options(&systems, &Terms::default());
        assert_eq!(offered.desktops, ["gnome", "kde", "pixel", "novel"]);
        assert_eq!(offered.media, ["usb", "sd"]);
    }
}
