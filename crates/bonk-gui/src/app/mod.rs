// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod blocking;
mod catalog;
mod command;
mod drives;
mod navigation;
mod proxy;
mod settings;
#[cfg(test)]
mod tests;
mod view;

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::time::Duration;

use bonk_hal::notify::Notifications;
use bonk_hal::{Lang, enumerate_disks};
use bonk_net::Leaving;
#[cfg(test)]
use iced::Size;
use iced::keyboard;
use iced::widget::scrollable;
use iced::{Subscription, Task, Theme};

#[cfg(test)]
use bonk_core::write::Phase;
use bonk_ui::browse::BrowseMessage;
pub(crate) use bonk_ui::burn::BurnMessage;
use bonk_ui::library::{self, LibraryMessage};
pub(crate) use bonk_ui::model::{Effect, Focus, Message, Model, Nav, REFRESH_EVERY, WriteState};
use bonk_ui::proxy::ProxyMessage;
pub(crate) use bonk_ui::vault::{VaultMessage, VaultState};

use crate::session::Session;
use crate::theme;
use crate::transfer;
#[cfg(test)]
use crate::transfer::Outcome;
use blocking::{off_thread, off_thread_result};
use bonk_ui::command::ViewOptions;
use bonk_ui::settings::{LangChoice, ThemeChoice};

use navigation::{LIST, NO_FIELD, PAGE, leaves_the_field, map_key};
use view::Place;

#[derive(Debug, Default, Clone)]
pub(crate) struct Start {
    pub(crate) view: ViewOptions,
    pub(crate) lang: Option<Lang>,
    pub(crate) theme: ThemeChoice,
    pub(crate) dark: bool,
    pub(crate) image: Option<String>,
    pub(crate) proxy: bonk_net::ProxySetting,
    pub(crate) session: Session,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct App {
    model: Model,
    program: PathBuf,
    notifications: Option<Notifications>,
    session: Session,
    erase: Place,
    erase_vault: Place,
}

impl Deref for App {
    type Target = Model;

    fn deref(&self) -> &Model {
        &self.model
    }
}

impl DerefMut for App {
    fn deref_mut(&mut self) -> &mut Model {
        &mut self.model
    }
}

fn snap(id: &'static str, y: f32) -> Task<Message> {
    iced::widget::operation::snap_to(id, scrollable::RelativeOffset { x: 0.0, y })
}

impl App {
    pub(crate) const ASKS_BEFORE_CLOSING: bool = true;

    pub(crate) fn new(start: Start) -> (Self, Task<Message>) {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("bonk"));
        let (mut app, effects) = Self::started(start, crate::locale::detect(), program);
        let task = app.run(effects);
        app.follow_exits();
        theme::set_incognito(app.incognito());
        (app, task)
    }

    fn started(start: Start, system_lang: Lang, program: PathBuf) -> (Self, Vec<Effect>) {
        let lang = start.lang.unwrap_or(system_lang);
        let (mut model, mut effects) = Model::new(start.view, lang);
        model.system_lang = system_lang;
        model.lang_choice = LangChoice::from_lang(start.lang);
        model.theme_choice = start.theme;
        model.dark = start.dark;
        model.proxy.saved = start.proxy;
        model.use_tor = start.session.incognito();
        if let Some(id) = start.image {
            effects.extend(model.request_image(id));
        }
        let app = Self {
            model,
            program,
            notifications: None,
            session: start.session,
            erase: Place::default(),
            erase_vault: Place::default(),
        };
        (app, effects)
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        let submitted = matches!(message, Message::ImageSubmitted);
        let focused = self.focus.clone();
        let standing = self.standing();
        let mut effects = self.model.update(message);
        for id in crate::link_macos::take() {
            effects.extend(self.model.update(Message::RequestImage(id)));
        }
        let leaving = self.session.exits.leaving();
        effects.extend(self.model.set_leaving(leaving));
        self.session.keep(self.use_tor);
        self.notify();
        let mut task = self.run(effects);
        let arrived = (standing.iter().zip(self.standing())).any(|(before, now)| now && !before);
        if arrived || self.reaches_the_active_panel(focused.as_ref()) {
            task = Task::batch([task, snap(PAGE, 0.0)]);
        }
        self.follow_exits();
        theme::set_incognito(self.incognito());
        if submitted || leaves_the_field(focused.as_ref(), self.focus.as_ref()) {
            Task::batch([task, iced::widget::operation::focus(NO_FIELD)])
        } else {
            task
        }
    }

    fn reaches_the_active_panel(&self, before: Option<&Focus>) -> bool {
        self.focus == Some(Focus::Action)
            && before != Some(&Focus::Action)
            && matches!(
                self.write,
                WriteState::Running { .. } | WriteState::Finished { .. }
            )
    }

    fn follow_exits(&mut self) {
        self.model.leaving = self.session.exits.leaving();
        if let Some(from) = self.model.to_stop() {
            self.session.exits.stop(from);
        }
    }

    fn notify(&mut self) {
        if cfg!(test) {
            return;
        }
        if let Some(notice) = self.model.notice() {
            self.notifications
                .get_or_insert_with(Notifications::start)
                .send(notice);
        }
    }

    fn run(&self, effects: Vec<Effect>) -> Task<Message> {
        Task::batch(effects.into_iter().map(|effect| self.accomplish(effect)))
    }

    fn accomplish(&self, effect: Effect) -> Task<Message> {
        match effect {
            Effect::Enumerate => enumerate(),
            Effect::LoadCatalog { proxy } => self.read_catalog(proxy),
            Effect::DetectTor => {
                let detected = off_thread(bonk_net::tor::detect);
                Task::perform(async { detected.await.flatten() }, Message::TorDetected)
            }
            Effect::Copy(text) => iced::clipboard::write(text),
            Effect::OpenLink(url) => {
                Task::perform(async move { bonk_hal::browser::open(url) }, |_| ()).discard()
            }
            Effect::PickImage => Task::perform(pick_image(self.lang), Message::ImagePicked),
            Effect::SaveSetting { .. } | Effect::Relaunch { .. } => self.settings_task(effect),
            Effect::StartWrite(args) => {
                Task::run(transfer::spawn(&self.program, &args), Message::Write)
            }
            Effect::CancelWrite(pid) => {
                Task::perform(off_thread(move || transfer::cancel(pid)), move |sent| {
                    (sent == Some(true)).then_some(Message::StopSent(pid))
                })
                .and_then(Task::done)
            }
            Effect::Exit => iced::exit(),
            Effect::ScrollList(y) => Task::batch([snap(LIST, y), snap(PAGE, y)]),
            Effect::ScrollMenu(y) => snap(view::menu::MENU, y),
            Effect::RunVault(args) => Task::run(transfer::spawn(&self.program, &args), |event| {
                Message::Vault(VaultMessage::Event(event))
            }),
            Effect::RunDownload(args) => {
                Task::run(transfer::spawn(&self.program, &args), |event| {
                    Message::Browse(BrowseMessage::DownloadEvent(event))
                })
            }
            Effect::PickVaultIso => Task::perform(pick_iso(self.lang), |path| {
                Message::Vault(VaultMessage::Picked(path))
            }),
            Effect::ListKept | Effect::RemoveKept(_) => self.library_task(effect),
            Effect::InspectImage(image) => self.inspect_task(image),
            Effect::TestProxy(_) | Effect::SaveProxy(_) | Effect::PauseProxy(_) => {
                self.proxy_task(effect)
            }
        }
    }

    fn read_catalog(&self, tor: Option<String>) -> Task<Message> {
        let program = self.program.clone();
        let exit = self.session.exits.open(match tor {
            Some(_) => Leaving::ThroughTor,
            None => Leaving::OutsideTor,
        });
        Task::perform(
            off_thread_result(move || catalog::read(&program, tor.as_deref(), &exit)),
            |read| match read.transpose() {
                Some(read) => Message::CatalogLoaded(read),
                None => Message::CatalogStopped,
            },
        )
    }

    fn proxy_task(&self, effect: Effect) -> Task<Message> {
        let program = self.program.clone();
        match effect {
            Effect::TestProxy(route) => {
                let exit = self.session.exits.open(Leaving::OutsideTor);
                Task::perform(
                    off_thread_result(move || proxy::test(&program, route.as_ref(), &exit)),
                    |tested| {
                        let tested = tested.transpose();
                        Message::Proxy(tested.map_or(ProxyMessage::Stopped, ProxyMessage::Tested))
                    },
                )
            }
            Effect::SaveProxy(route) => Task::perform(
                off_thread_result(move || proxy::save(&program, route.as_ref())),
                |saved| Message::Proxy(ProxyMessage::Saved(saved)),
            ),
            Effect::PauseProxy(paused) => Task::perform(
                off_thread_result(move || proxy::pause(&program, paused)),
                |saved| Message::Proxy(ProxyMessage::Saved(saved)),
            ),
            _ => Task::none(),
        }
    }

    fn inspect_task(&self, image: String) -> Task<Message> {
        let program = self.program.clone();
        let args = bonk_ui::command::info_args(&image);
        Task::perform(
            off_thread(move || {
                command::run_json(&program, &args)
                    .ok()
                    .and_then(|output| serde_json::from_slice(&output).ok())
            }),
            move |report| Message::Inspected(image.clone(), report.flatten()),
        )
    }

    fn settings_task(&self, effect: Effect) -> Task<Message> {
        match effect {
            Effect::SaveSetting { key, value } => {
                let program = self.program.clone();
                Task::perform(
                    off_thread(move || settings::save(&program, key, value)),
                    |_| (),
                )
                .discard()
            }
            Effect::Relaunch { key, value } => {
                let (program, session) = (self.program.clone(), self.session.clone());
                Task::perform(
                    off_thread(move || {
                        settings::save(&program, key, value)
                            && settings::relaunch(&program, &session)
                    }),
                    |started| started == Some(true),
                )
                .then(|started| if started { iced::exit() } else { Task::none() })
            }
            _ => Task::none(),
        }
    }

    fn library_task(&self, effect: Effect) -> Task<Message> {
        match effect {
            Effect::ListKept => {
                let program = self.program.clone();
                Task::perform(
                    off_thread_result(move || {
                        command::run_json(&program, &bonk_ui::command::cache_list_args())
                            .and_then(|output| library::parse(&output))
                    }),
                    |listed| Message::Library(LibraryMessage::Listed(listed)),
                )
            }
            Effect::RemoveKept(sha256) => {
                let program = self.program.clone();
                Task::perform(
                    off_thread_result(move || {
                        command::run_json(&program, &bonk_ui::command::cache_clean_args(&sha256))
                            .map(drop)
                    }),
                    |removed| Message::Library(LibraryMessage::Removed(removed)),
                )
            }
            _ => Task::none(),
        }
    }

    pub(crate) fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            iced::time::every(REFRESH_EVERY).map(|_| Message::Tick),
            iced::event::listen_with(|event, status, _window| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    repeat,
                    ..
                }) if status == iced::event::Status::Ignored => map_key(&key, modifiers, repeat),
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::ImagePicked(Some(path)))
                }
                _ => None,
            }),
        ];
        if Self::ASKS_BEFORE_CLOSING {
            subscriptions.push(iced::window::close_requests().map(|_| Message::CloseRequested));
        }
        if self.counts_down() {
            subscriptions
                .push(iced::time::every(Duration::from_millis(500)).map(|_| Message::Clock));
        }
        Subscription::batch(subscriptions)
    }

    pub(crate) fn theme(&self) -> Theme {
        theme::bonk()
    }
}

fn enumerate() -> Task<Message> {
    Task::batch([
        Task::perform(
            off_thread_result(|| enumerate_disks().map_err(|error| error.to_string())),
            Message::Loaded,
        ),
        Task::perform(off_thread_result(drives::list), |listed| {
            Message::Burn(BurnMessage::Drives(listed))
        }),
    ])
}

async fn pick_iso(lang: Lang) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(lang.pick(
            "Choose the ISO to add to the vault",
            "Choisir l'ISO à ajouter au coffre",
        ))
        .add_filter(lang.pick("ISO images", "Images ISO"), &["iso", "ISO"])
        .pick_file()
        .await
        .map(|file| file.path().to_path_buf())
}

async fn pick_image(lang: Lang) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(lang.pick("Choose the image to write", "Choisir l'image à écrire"))
        .add_filter(
            lang.pick("Disk images", "Images de disque"),
            &[
                "iso", "img", "raw", "gz", "xz", "zst", "bz2", "zip", "7z", "vhd", "vhdx", "qcow2",
                "vmdk",
            ],
        )
        .add_filter(lang.pick("All files", "Tous les fichiers"), &["*"])
        .pick_file()
        .await
        .map(|file| file.path().to_path_buf())
}
