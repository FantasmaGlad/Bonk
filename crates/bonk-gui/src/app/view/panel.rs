use std::time::Instant;

use bonk_hal::Disk;
use iced::Element;
use iced::widget::{button, checkbox, column, container, progress_bar, row, text, text_input};

use bonk_core::write::Phase;

use crate::theme;
use crate::transfer::Outcome;
use bonk_ui::errors::technical;
use bonk_ui::outcome;
use bonk_ui::recap;
use bonk_ui::text as phrases;

use super::super::catalog::{CatalogState, find_url};
use super::super::{App, Focus, Message, VaultMessage, WriteState};
use super::menu::{menu_button, menu_list};
use super::{boxed, ring};

impl App {
    pub(super) fn write_panel<'a>(&'a self, disk: &'a Disk) -> Option<Element<'a, Message>> {
        let WriteState::Draft {
            disk_id,
            image,
            hash,
            raw,
            mbr,
            chosen,
        } = &self.write
        else {
            return None;
        };
        // One erasing action on screen at a time: the vault panel replaces the write panel of its disk.
        (disk_id == &disk.id && self.vault.disk_id() != Some(disk.id.as_str()))
            .then(|| boxed(self.draft_panel(disk, image, hash, (*raw, *mbr), *chosen)))
    }

    /// Above the list, independent of it: the disk may be unplugged while the child still runs, and it must
    /// stay cancellable.
    pub(super) fn active_panel(&self) -> Option<Element<'_, Message>> {
        match &self.write {
            WriteState::Running {
                phase,
                done,
                total,
                rate,
                ..
            } => Some(boxed(self.running_panel(*phase, *done, *total, *rate))),
            WriteState::Finished { outcome, .. } => Some(boxed(self.finished_panel(outcome))),
            WriteState::Idle | WriteState::Draft { .. } => None,
        }
    }

    fn draft_panel<'a>(
        &'a self,
        disk: &'a Disk,
        image: &'a str,
        hash: &'a str,
        (raw, mbr): (bool, bool),
        chosen: Instant,
    ) -> Element<'a, Message> {
        let title = self.lang.pick(
            "WRITE AN IMAGE TO THIS DISK",
            "ÉCRIRE UNE IMAGE SUR CE DISQUE",
        );
        let mut panel = column![text(title).size(14)]
            .spacing(8)
            .extend(self.image_choice(image));
        if self.advanced {
            panel = panel.push(self.manual_options(image, hash, raw, mbr));
        }
        panel = panel.extend(self.vault_button(disk));
        panel.push(self.recap(disk, image, chosen)).into()
    }

    pub(super) fn image_choice<'a>(&'a self, image: &'a str) -> Vec<Element<'a, Message>> {
        let lang = self.lang;
        let mut parts: Vec<Element<'a, Message>> = Vec::new();
        if self.offline {
            parts.push(
                text(lang.pick(
                    "Offline mode: choose an image file on this computer.",
                    "Mode hors ligne : choisissez une image présente sur cet ordinateur.",
                ))
                .size(13)
                .color(theme::muted())
                .into(),
            );
        } else {
            parts.push(ring(
                menu_button(&self.catalog, image, self.menu_open, lang),
                self.has_focus(Focus::Menu),
            ));
        }
        if let (CatalogState::Ready(systems), true) = (&self.catalog, self.menu_open) {
            parts.push(menu_list(&self.model, systems, self.menu_index));
        }
        parts.extend(self.catalog_note(image));
        parts.push(self.advanced_button());
        parts
    }

    fn catalog_note(&self, image: &str) -> Option<Element<'_, Message>> {
        let lang = self.lang;
        if let Some(warning) = self.anyway_warning() {
            return Some(
                container(text(warning).size(13))
                    .padding([8, 12])
                    .width(iced::Fill)
                    .style(theme::warning_banner)
                    .into(),
            );
        }
        match &self.catalog {
            CatalogState::Failed(error) => Some(
                text(format!(
                    "{} {}",
                    lang.pick("Catalog unavailable.", "Catalogue indisponible."),
                    technical(error)
                ))
                .size(13)
                .color(theme::muted())
                .into(),
            ),
            CatalogState::Ready(systems) if find_url(systems, image).is_some() => Some(
                text(lang.pick(
                    "Official link and hash from the signed catalog: nothing to set.",
                    "Lien officiel et empreinte du catalogue signé : rien à régler.",
                ))
                .size(13)
                .color(theme::muted())
                .into(),
            ),
            _ => None,
        }
    }

    fn advanced_button(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let label = if self.advanced {
            lang.pick(
                "Hide the manual image and options",
                "Masquer l'image manuelle et les options",
            )
        } else {
            lang.pick("Other image or options...", "Autre image ou options...")
        };
        ring(
            button(text(label).size(13))
                .on_press(Message::ToggleAdvanced)
                .padding([4, 10])
                .style(theme::card_button(false)),
            self.has_focus(Focus::Advanced),
        )
    }

    fn vault_button(&self, disk: &Disk) -> Option<Element<'_, Message>> {
        let open = self.vault.disk_id().is_some_and(|id| id == disk.id);
        (!open).then(|| {
            button(text(bonk_ui::vault::VaultWords::new(self.lang).open).size(13))
                .on_press(Message::Vault(VaultMessage::Open))
                .padding([4, 10])
                .style(theme::card_button(false))
                .into()
        })
    }

    fn recap<'a>(
        &'a self,
        disk: &'a Disk,
        image: &'a str,
        chosen: Instant,
    ) -> Element<'a, Message> {
        let lang = self.lang;
        // One clock read per render: the countdown, the button state and its label cannot disagree.
        let elapsed = chosen.elapsed();
        let empty = image.trim().is_empty();
        let refused = self.refuses_address(image);
        let ready = self.write_ready(image, elapsed);
        let refusal = refused.then(|| -> Element<'a, Message> {
            text(self.address_refusal())
                .size(13)
                .color(theme::muted())
                .into()
        });
        let boot = self
            .boot_line()
            .map(|line| -> Element<'a, Message> { text(line).size(13).into() });
        column![text(recap::image_line(lang, &self.catalog, image)).size(14)]
            .extend(boot)
            .push(text(recap::disk_line(lang, disk)).size(14))
            .push(
                container(text(recap::warning(lang)).size(13))
                    .padding([8, 12])
                    .width(iced::Fill)
                    .style(theme::warning_banner),
            )
            .push(ring(
                button(text(phrases::write_button(lang, elapsed, empty)).size(14))
                    .on_press_maybe(ready.then_some(Message::StartWrite))
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ))
            .extend(refusal)
            .spacing(8)
            .into()
    }

    fn manual_options<'a>(
        &'a self,
        image: &'a str,
        hash: &'a str,
        raw: bool,
        mbr: bool,
    ) -> Element<'a, Message> {
        let lang = self.lang;
        let raw_label = lang.pick(
            "Write the bytes as they are, without refusing a non-bootable image",
            "Écrire les octets tels quels, sans refuser une image non amorçable",
        );
        let mbr_label = lang.pick(
            "Windows drive: MBR table, boots in BIOS and UEFI up to 2 TiB (unchecked: GPT, UEFI only)",
            "Clé Windows : table MBR, démarre en BIOS et en UEFI jusqu'à 2 Tio (décochée : GPT, UEFI seul)",
        );
        let image_hint = lang.pick(
            "Path or https:// address of the image (.img, .iso, .gz, .xz, .zst, .bz2, .zip, .7z, .vhd, .vhdx, .qcow2, .vmdk)",
            "Chemin ou adresse https:// de l'image (.img, .iso, .gz, .xz, .zst, .bz2, .zip, .7z, .vhd, .vhdx, .qcow2, .vmdk)",
        );
        let hash_hint = lang.pick(
            "SHA-256 hash, or path or address of SHA256SUMS (required for an address)",
            "Empreinte SHA-256, ou chemin ou adresse de SHA256SUMS (exigée pour une adresse)",
        );
        column![
            self.image_row(image, image_hint),
            self.hash_input(hash, hash_hint),
            self.option_box(raw, raw_label, Some(Message::ToggleRaw), Focus::Raw),
            self.option_box(mbr, mbr_label, Some(Message::ToggleMbr), Focus::Mbr),
        ]
        .spacing(8)
        .into()
    }

    pub(super) fn image_row<'a>(&'a self, image: &'a str, hint: &'a str) -> Element<'a, Message> {
        let lang = self.lang;
        row![
            ring(
                text_input(hint, image)
                    .on_input(Message::ImageInput)
                    .on_submit(Message::StartWrite)
                    .padding(8)
                    .size(14)
                    .style(theme::input_style),
                self.has_focus(Focus::Image),
            ),
            ring(
                button(text(lang.pick("Choose the image...", "Choisir l'image...")).size(14))
                    .on_press(Message::BrowseImage)
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Browse),
            ),
        ]
        .spacing(8)
        .align_y(iced::Center)
        .into()
    }

    pub(super) fn hash_input<'a>(&'a self, hash: &'a str, hint: &'a str) -> Element<'a, Message> {
        ring(
            text_input(hint, hash)
                .on_input(Message::HashInput)
                .padding(8)
                .size(14)
                .style(theme::input_style),
            self.has_focus(Focus::Hash),
        )
    }

    /// `toggle`: absent when the option cannot be changed now.
    pub(super) fn option_box<'a>(
        &'a self,
        checked: bool,
        label: &'a str,
        toggle: Option<fn(bool) -> Message>,
        focus: Focus,
    ) -> Element<'a, Message> {
        ring(
            checkbox(checked)
                .label(label)
                .on_toggle_maybe(toggle)
                .size(16)
                .text_size(13),
            self.has_focus(focus),
        )
    }

    fn running_panel(
        &self,
        phase: Phase,
        done: u64,
        total: Option<u64>,
        rate: f64,
    ) -> Element<'_, Message> {
        let lang = self.lang;
        let (line, fraction) = phrases::progress(lang, phase, done, total, rate);
        column![
            text(line).size(14),
            progress_bar(0.0..=1.0, fraction).girth(14),
            ring(
                button(text(lang.pick("Cancel", "Annuler")).size(14))
                    .on_press(Message::CancelWrite)
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ),
        ]
        .spacing(8)
        .into()
    }

    fn finished_panel<'a>(&'a self, outcome: &Outcome) -> Element<'a, Message> {
        let lang = self.lang;
        let message = outcome::message_with_explain(lang, outcome);
        column![
            text(message).size(14),
            ring(
                button(text(lang.pick("Close", "Fermer")).size(14))
                    .on_press(Message::DismissWrite)
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ),
        ]
        .spacing(8)
        .into()
    }
}
