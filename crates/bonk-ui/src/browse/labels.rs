use bonk_hal::Lang;

/// Id, English and French label, in the order the filter offers them; any other id is shown as it is.
const DESKTOPS: [(&str, &str, &str); 19] = [
    ("gnome", "GNOME", "GNOME"),
    ("kde", "KDE Plasma", "KDE Plasma"),
    ("xfce", "Xfce", "Xfce"),
    ("cinnamon", "Cinnamon", "Cinnamon"),
    ("mate", "MATE", "MATE"),
    ("lxqt", "LXQt", "LXQt"),
    ("lxde", "LXDE", "LXDE"),
    ("budgie", "Budgie", "Budgie"),
    ("cosmic", "COSMIC", "COSMIC"),
    ("pantheon", "Pantheon", "Pantheon"),
    ("deepin", "DDE", "DDE"),
    ("enlightenment", "Enlightenment", "Enlightenment"),
    ("i3", "i3", "i3"),
    ("sway", "Sway", "Sway"),
    ("unity", "Unity", "Unity"),
    ("ukui", "UKUI", "UKUI"),
    ("pixel", "Raspberry Pi desktop", "Bureau Raspberry Pi"),
    ("choice", "Desktop of your choice", "Bureau au choix"),
    ("none", "No desktop", "Sans interface"),
];

const MEDIA: [(&str, &str, &str); 3] = [
    ("usb", "USB drive", "Clé USB"),
    ("sd", "SD card", "Carte SD"),
    (
        "optical",
        "CD or virtual machine",
        "CD ou machine virtuelle",
    ),
];

fn label(table: &[(&str, &'static str, &'static str)], id: &str, lang: Lang) -> String {
    table
        .iter()
        .find(|(known, _, _)| *known == id)
        .map_or_else(|| id.to_owned(), |(_, en, fr)| lang.pick(en, fr).to_owned())
}

#[must_use]
pub fn desktop_label(id: &str, lang: Lang) -> String {
    label(&DESKTOPS, id, lang)
}

#[must_use]
pub fn media_label(id: &str, lang: Lang) -> String {
    label(&MEDIA, id, lang)
}

/// Known ids first, in their order, then the others sorted: a new catalog value still appears.
pub(super) fn ordered<'a>(ids: impl Iterator<Item = &'a str>, known: Order) -> Vec<String> {
    let order: &[(&str, &str, &str)] = match known {
        Order::Desktops => &DESKTOPS,
        Order::Media => &MEDIA,
    };
    let mut ids: Vec<String> = ids.map(str::to_owned).collect();
    ids.sort_by_key(|id| {
        (
            order
                .iter()
                .position(|(known, _, _)| known == id)
                .unwrap_or(order.len()),
            id.clone(),
        )
    });
    ids.dedup();
    ids
}

#[derive(Clone, Copy)]
pub(super) enum Order {
    Desktops,
    Media,
}
