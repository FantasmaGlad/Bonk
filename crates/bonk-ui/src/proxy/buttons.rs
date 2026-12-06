use super::ProxyMessage;
use crate::model::{Focus, Model};

#[derive(Debug, Clone)]
pub struct ProxyButton {
    pub label: &'static str,
    pub message: ProxyMessage,
    pub enabled: bool,
    pub focus: Option<Focus>,
}

fn button(
    label: &'static str,
    message: ProxyMessage,
    enabled: bool,
    focus: Option<Focus>,
) -> ProxyButton {
    ProxyButton {
        label,
        message,
        enabled,
        focus,
    }
}

impl Model {
    /// The buttons of the proxy relay section, in order, as every screen shows them.
    #[must_use]
    pub fn proxy_buttons(&self) -> Vec<ProxyButton> {
        let lang = self.lang;
        let draft = !self.proxy.address.trim().is_empty();
        let mut buttons = vec![
            button(
                lang.pick("Test", "Tester"),
                ProxyMessage::Test,
                self.proxy_testable(),
                Some(Focus::ProxyTest),
            ),
            button(
                lang.pick("Save", "Enregistrer"),
                ProxyMessage::Save,
                self.proxy_editable() && draft,
                Some(Focus::ProxySave),
            ),
        ];
        if let Some(pause) = self.proxy_pause_switch() {
            let label = if pause {
                lang.pick("Pause", "Mettre en pause")
            } else {
                lang.pick("Resume", "Reprendre")
            };
            buttons.push(button(
                label,
                ProxyMessage::TogglePause,
                true,
                Some(Focus::ProxyPause),
            ));
        }
        buttons.extend(self.removal_buttons());
        buttons
    }

    fn removal_buttons(&self) -> Vec<ProxyButton> {
        let lang = self.lang;
        if self.proxy.confirm_remove {
            vec![
                button(
                    lang.pick("Confirm removal", "Confirmer le retrait"),
                    ProxyMessage::ConfirmRemove,
                    true,
                    Some(Focus::ProxyRemove),
                ),
                button(
                    lang.pick("Cancel", "Annuler"),
                    ProxyMessage::CancelRemove,
                    true,
                    None,
                ),
            ]
        } else if self.proxy_removable() {
            vec![button(
                lang.pick("Remove", "Retirer"),
                ProxyMessage::Remove,
                true,
                Some(Focus::ProxyRemove),
            )]
        } else {
            Vec::new()
        }
    }
}
