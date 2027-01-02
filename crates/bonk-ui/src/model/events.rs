// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

pub fn ui_event(message: &Message) -> Option<(&'static str, String)> {
    Some(match message {
        Message::ToggleInternal(on) => ("toggle_internal", on.to_string()),
        Message::ToggleVirtual(on) => ("toggle_virtual", on.to_string()),
        Message::ToggleAll(on) => ("toggle_all", on.to_string()),
        Message::Select(id) => ("select_disk", id.clone()),
        Message::ToggleDetails => ("toggle_details", String::new()),
        Message::Nav(nav) => ("key", format!("{nav:?}")),
        Message::Copy => ("click_copy", String::new()),
        Message::ImageInput(text) => (
            "type_image_path",
            format!("{} characters", text.chars().count()),
        ),
        Message::HashInput(text) => ("type_hash", format!("{} characters", text.chars().count())),
        Message::ToggleRaw(on) => ("toggle_raw", on.to_string()),
        Message::ToggleTor(on) => ("toggle_tor", on.to_string()),
        Message::TorDetected(found) => ("tor_detected", found.is_some().to_string()),
        Message::OpenTorProject => ("click_tor_project", String::new()),
        Message::ToggleMbr(on) => ("toggle_mbr", on.to_string()),
        Message::BrowseImage => ("click_browse", String::new()),
        Message::ImagePicked(path) => (
            "image_picked",
            if path.is_some() { "chosen" } else { "none" }.to_owned(),
        ),
        Message::ImageSubmitted => ("submit_image_path", String::new()),
        Message::FieldSubmitted => ("submit_field", String::new()),
        Message::FilterOpened => ("open_filter", String::new()),
        Message::DeviceFile { .. } => ("image_picked", "chosen".to_owned()),
        Message::ToggleMenu => ("click_menu", String::new()),
        Message::RequestImage(id) => ("open_link", id.clone()),
        Message::MenuCategory(value)
        | Message::MenuBase(value)
        | Message::MenuSystem(value)
        | Message::MenuArch(value) => ("menu_filter", value.clone().unwrap_or_default()),
        Message::MenuSearch(_) => ("menu_search", String::new()),
        Message::MenuChose(choice) => ("menu_chose", choice.label.clone()),
        Message::ToggleAdvanced => ("click_advanced", String::new()),
        Message::StartWrite => ("click_write", String::new()),
        Message::CancelWrite => ("click_cancel_write", String::new()),
        Message::CloseRequested => ("close_window", String::new()),
        Message::KeepGoing => ("click_keep_going", String::new()),
        Message::CancelAndClose => ("click_cancel_and_close", String::new()),
        Message::DismissWrite => ("click_close_write", String::new()),
        Message::ConfirmInternal => ("click_confirm_internal", String::new()),
        Message::CloseInternal => ("click_close_internal", String::new()),
        Message::Vault(message) => return vault_event(message),
        Message::Burn(message) => return burn_event(message),
        Message::Settings(message) => return settings_event(*message),
        Message::Library(message) => return library_event(message),
        Message::Proxy(message) => return proxy_event(message),
        Message::Browse(message) => ("catalog_tab", format!("{message:?}")),
        Message::Tick
        | Message::Clock
        | Message::Pointer
        | Message::FieldEntered(_)
        | Message::Inspected(..)
        | Message::Loaded(_)
        | Message::Write(_)
        | Message::StopSent(_)
        | Message::CatalogLoaded(_)
        | Message::CatalogStopped => return None,
    })
}

pub(super) fn vault_event(message: &crate::vault::VaultMessage) -> Option<(&'static str, String)> {
    use crate::vault::VaultMessage;
    Some(match message {
        VaultMessage::Open => ("click_vault", String::new()),
        VaultMessage::Back => ("click_back_to_vault", String::new()),
        VaultMessage::Close => ("click_close_vault", String::new()),
        VaultMessage::Prepare => ("click_prepare_vault", String::new()),
        VaultMessage::Confirm => ("click_confirm_vault", String::new()),
        VaultMessage::Browse => ("click_add_iso", String::new()),
        VaultMessage::Picked(path) => ("iso_picked", path.is_some().to_string()),
        VaultMessage::Update => ("click_update_vault", String::new()),
        VaultMessage::Cancel => ("click_cancel_vault", String::new()),
        VaultMessage::Event(_) => return None,
    })
}

pub(super) fn burn_event(message: &crate::burn::BurnMessage) -> Option<(&'static str, String)> {
    use crate::burn::BurnMessage;
    match message {
        BurnMessage::ToggleErase(on) => Some(("toggle_erase", on.to_string())),
        BurnMessage::ToggleTest(on) => Some(("toggle_test_burn", on.to_string())),
        BurnMessage::Speed(_) => Some(("type_burn_speed", String::new())),
        BurnMessage::Copies(_) => Some(("type_burn_copies", String::new())),
        BurnMessage::ToggleVerify(on) => Some(("toggle_burn_verify", on.to_string())),
        BurnMessage::Drives(_) => None,
    }
}

pub(super) fn settings_event(
    message: crate::settings::SettingsMessage,
) -> Option<(&'static str, String)> {
    use crate::settings::SettingsMessage;
    Some(match message {
        SettingsMessage::Open => ("click_settings", String::new()),
        SettingsMessage::Close => ("click_close_settings", String::new()),
        SettingsMessage::ToggleLanguages => ("click_languages", String::new()),
        SettingsMessage::Language(choice) => ("choose_language", choice.config_value().to_owned()),
        SettingsMessage::Theme(choice) => ("choose_theme", choice.config_value().to_owned()),
        SettingsMessage::Offline(on) => ("toggle_offline", on.to_string()),
        SettingsMessage::IncognitoAtStart(on) => ("toggle_incognito_at_start", on.to_string()),
        SettingsMessage::Notify(on) => ("toggle_notifications", on.to_string()),
        SettingsMessage::Privacy => ("open_privacy", String::new()),
    })
}

pub(super) fn proxy_event(message: &crate::proxy::ProxyMessage) -> Option<(&'static str, String)> {
    use crate::proxy::ProxyMessage;
    Some(match message {
        ProxyMessage::Address(_) => ("type_proxy_address", String::new()),
        ProxyMessage::User(_) => ("type_proxy_user", String::new()),
        ProxyMessage::Password(_) => ("type_proxy_password", String::new()),
        ProxyMessage::Test => ("click_test_proxy", String::new()),
        ProxyMessage::Tested(result) => ("proxy_tested", result.is_ok().to_string()),
        ProxyMessage::Stopped => ("proxy_test_stopped", String::new()),
        ProxyMessage::Save => ("click_save_proxy", String::new()),
        ProxyMessage::Saved(result) => ("proxy_saved", result.is_ok().to_string()),
        ProxyMessage::TogglePause => ("click_pause_proxy", String::new()),
        ProxyMessage::Remove => ("click_remove_proxy", String::new()),
        ProxyMessage::ConfirmRemove => ("click_confirm_remove_proxy", String::new()),
        ProxyMessage::CancelRemove => ("click_cancel_remove_proxy", String::new()),
    })
}

pub(super) fn library_event(
    message: &crate::library::LibraryMessage,
) -> Option<(&'static str, String)> {
    use crate::library::LibraryMessage;
    Some(match message {
        LibraryMessage::Open => ("click_library", String::new()),
        LibraryMessage::Close => ("click_close_library", String::new()),
        LibraryMessage::Remove(sha256) => ("click_remove_kept", sha256.clone()),
        LibraryMessage::Write(sha256) => ("click_write_kept", sha256.clone()),
        LibraryMessage::Listed(_) | LibraryMessage::Removed(_) => return None,
    })
}
