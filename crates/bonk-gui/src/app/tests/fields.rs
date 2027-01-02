// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_ui::settings::SettingsMessage;
use iced::event::Status;
use iced::{Event, Point, Rectangle};
use iced_test::core::widget::operation::Outcome;
use iced_test::core::{clipboard, mouse, renderer::Headless};
use iced_test::futures::futures::{StreamExt, executor::block_on};
use iced_test::runtime::user_interface::Cache;
use iced_test::runtime::{Action, UserInterface, task::into_stream};
use iced_test::selector::Candidate;
use iced_test::simulator::{self, press_key};

use super::*;

pub(super) type Window<'a> = UserInterface<'a, Message, Theme, iced::Renderer>;

fn window(app: &App) -> Simulator<'_, Message> {
    let size = Size::new(1200.0, 1600.0);
    Simulator::with_size(iced::Settings::default(), size, app.view())
}

fn fields(app: &App) -> Vec<Point> {
    let mut found = Vec::new();
    let _ = window(app).find(|candidate: Candidate<'_>| -> Option<()> {
        if let Candidate::TextInput { visible_bounds, .. } = candidate {
            found.extend(visible_bounds.map(|bounds: Rectangle| bounds.center()));
        }
        None
    });
    found
}

fn ready(mut app: App) -> App {
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    app.advanced = true;
    age_the_choice(&mut app);
    app.focus = Some(Focus::Action);
    app
}

fn writing() -> App {
    let mut app = ready(menu::app_with_menu());
    app.menu_open = true;
    app
}

fn burning() -> App {
    ready(burn::burner_chosen())
}

fn in_the_settings() -> App {
    let mut app = writing();
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app
}

fn locked_settings() -> App {
    let mut app = in_the_settings();
    app.proxy.status = bonk_ui::proxy::ProxyStatus::Testing;
    app
}

fn in_the_catalog() -> App {
    let mut app = writing();
    let _ = app.update(Message::Browse(BrowseMessage::Open));
    app
}

const SCREENS: [(fn() -> App, usize); 5] = [
    (writing, 3),
    (burning, 4),
    (in_the_settings, 3),
    (locked_settings, 3),
    (in_the_catalog, 1),
];

#[test]
fn enter_stays_in_every_text_field_and_writes_nothing() {
    for (screen, count) in SCREENS {
        let points = fields(&screen());
        assert_eq!(points.len(), count);
        for point in points {
            let mut app = screen();
            let mut shown = window(&app);
            shown.point_at(point);
            let _ = shown.simulate(simulator::click());
            let status = shown.tap_key(Named::Enter);
            let messages: Vec<Message> = shown.into_messages().collect();
            assert_eq!(status, Status::Captured, "{:?} {point:?}", app.screen);
            for message in messages {
                let _ = app.update(message);
            }
            assert!(matches!(app.write, WriteState::Draft { .. }), "{point:?}");
        }
    }
}

#[test]
fn enter_in_an_open_filter_writes_nothing() {
    for screen in [writing as fn() -> App, in_the_catalog] {
        let search = fields(&screen())[0];
        let mut opened = 0;
        for x in (20..1180).step_by(40) {
            let mut app = screen();
            app.focus = Some(Focus::Action);
            let mut shown = window(&app);
            shown.point_at(Point::new(x as f32, search.y + 38.0));
            let _ = shown.simulate(simulator::click());
            if shown.tap_key(Named::Enter) == Status::Captured {
                continue;
            }
            let messages: Vec<Message> = shown.into_messages().collect();
            if !matches!(messages[..], [Message::FilterOpened]) {
                continue;
            }
            opened += 1;
            for message in messages {
                let _ = app.update(message);
            }
            keys::nav(&mut app, Nav::Activate);
            assert!(matches!(app.write, WriteState::Draft { .. }), "{x}");
            assert_eq!(app.screen, screen().screen);
        }
        assert!(opened > 0, "{:?}", screen().screen);
    }
}

#[test]
fn enter_in_the_search_of_the_menu_chooses_the_marked_image() {
    let mut app = writing();
    app.menu_index = 1;
    let search = fields(&app)[0];
    let mut shown = window(&app);
    shown.point_at(search);
    let _ = shown.simulate(simulator::click());
    assert_eq!(shown.tap_key(Named::Enter), Status::Captured);
    let messages: Vec<Message> = shown.into_messages().collect();
    for message in messages {
        let _ = app.update(message);
    }
    assert!(
        matches!(&app.write, WriteState::Draft { image, .. } if image == "https://u/24.iso"),
        "{:?}",
        app.write
    );
}

pub(super) fn headless() -> iced::Renderer {
    block_on(<iced::Renderer as Headless>::new(
        iced::Font::with_name("Fira Sans"),
        16.into(),
        Some("tiny-skia"),
    ))
    .unwrap_or_else(|| panic!("no renderer"))
}

pub(super) fn carry_out(
    task: Task<Message>,
    ui: &mut Window<'_>,
    renderer: &iced::Renderer,
) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(mut actions) = into_stream(task) else {
        return messages;
    };
    while let Some(action) = block_on(actions.next()) {
        match action {
            Action::Output(message) => messages.push(message),
            Action::Widget(operation) => {
                let mut next = Some(operation);
                while let Some(mut operation) = next.take() {
                    ui.operate(renderer, operation.as_mut());
                    if let Outcome::Chain(chained) = operation.finish() {
                        next = Some(chained);
                    }
                }
            }
            _ => {}
        }
    }
    messages
}

fn key(ui: &mut Window<'_>, renderer: &mut iced::Renderer, key: Event) -> Status {
    let mut messages = Vec::new();
    let (_, statuses) = ui.update(
        &[key],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    statuses[0]
}

#[test]
fn tab_releases_the_field_of_the_window() {
    let size = Size::new(1200.0, 1600.0);
    let typed = || press_key(Key::Character("a".into()), Some("a".into()));
    let mut app = writing();
    app.menu_open = false;
    app.focus = Some(Focus::Hash);
    let mut renderer = headless();
    let hash = fields(&app)[1];
    let mut ui = Window::build(app.view(), size, Cache::default(), &mut renderer);
    let _ = ui.update(
        &simulator::click().collect::<Vec<_>>(),
        mouse::Cursor::Available(hash),
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    assert_eq!(key(&mut ui, &mut renderer, typed()), Status::Captured);
    let tab = press_key(Named::Tab, None);
    assert_eq!(key(&mut ui, &mut renderer, tab), Status::Ignored);
    let cache = ui.into_cache();
    let task = app.update(Message::Nav(Nav::Next));
    let mut ui = Window::build(app.view(), size, cache, &mut renderer);
    carry_out(task, &mut ui, &renderer);
    assert_eq!(key(&mut ui, &mut renderer, typed()), Status::Ignored);
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else {
            found.push(path);
        }
    }
}

#[test]
fn every_field_and_every_list_is_built_in_one_place() {
    let mut found = Vec::new();
    let view = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/view");
    sources(&view, &mut found);
    found.retain(|path| {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        ["text_input(", "pick_list(", "text_editor", "combo_box"]
            .iter()
            .any(|built| text.contains(built))
    });
    assert_eq!(found, [view.join("field.rs")]);
}
