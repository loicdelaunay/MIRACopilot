#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod demo;
mod game;
#[cfg(test)]
mod headless;
mod link;
mod prefs;
mod ui;
mod update;
use game::{Game, Readings};
use gpui_kit::{
    component::{Theme, ThemeMode, input::InputState},
    *,
};
use link::{Connection, Link};
use mira_protocol::{Access, Action, Login, Signup, Telemetry};
use prefs::Preferences;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Me,
    Squad,
    Orders,
    Settings,
}

struct Panel {
    runtime: tokio::runtime::Handle,
    prefs: Option<Preferences>,
    page: Page,
    demo: bool,
    started: Instant,
    sequence: i64,
    readings: Readings,
    game: Option<Game>,
    shared: Link,
    connection: Option<Connection>,
    target: Option<String>,
    details: bool,
    url: Entity<InputState>,
    register: bool,
    auto_update: bool,
    updater: Option<tokio::sync::watch::Receiver<update::State>>,
    update_state: update::State,
    account: Option<link::Directory>,
    nickname: Entity<InputState>,
    key: Entity<InputState>,
    phrase: Entity<InputState>,
    directive: Entity<InputState>,
    sharing: bool,
    consent_open: bool,
    last_sent: Option<(Instant, Telemetry)>,
    error: String,
}

impl Panel {
    fn new(runtime: tokio::runtime::Handle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = if cfg!(test) {
            None
        } else {
            Preferences::open().ok()
        };
        let pref = |name| prefs.as_ref().and_then(|db| db.get(name));
        let auto_update = pref("auto_update").as_deref() != Some("off");
        let updater = (auto_update && !cfg!(test)).then(|| update::start(&runtime));
        let demo = pref("demo").as_deref() != Some("off");
        let url = pref("endpoint").unwrap_or_else(|| link::DEFAULT_URL.into());
        let mut input = |placeholder: &'static str, secret: bool, value: String| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .masked(secret)
                    .default_value(value)
            })
        };
        let panel = Self {
            runtime,
            page: Page::Me,
            demo,
            started: Instant::now(),
            sequence: 10,
            details: false,
            target: None,
            error: if prefs.is_none() && !cfg!(test) {
                "Préférences locales indisponibles".into()
            } else {
                String::new()
            },
            prefs,
            readings: if demo {
                demo::readings(0.)
            } else {
                Readings::default()
            },
            shared: if demo { demo::link() } else { Link::default() },
            connection: None,
            game: None,
            url: input("wss://mira.exemple.fr/ws", false, url),
            register: false,
            update_state: if updater.is_some() {
                update::State::Checking
            } else {
                update::State::Idle
            },
            auto_update,
            updater,
            account: None,
            nickname: input("Pseudo dans l’escouade", false, String::new()),
            key: input("mira_…", true, String::new()),
            phrase: input("Game Telemetry Passphrase", true, String::new()),
            directive: input("Ex. Couvrir l’entrée du hangar 04", false, String::new()),
            sharing: false,
            consent_open: false,
            last_sent: None,
        };
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this.update(cx, |p, cx| p.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        panel
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if let Some(rx) = &mut self.updater {
            let state = rx.borrow_and_update().clone();
            if state != self.update_state {
                self.update_state = state;
                cx.notify();
            }
            if !self.update_state.busy() {
                self.updater = None;
            }
        }
        let reading = if self.demo {
            Some(demo::readings(self.started.elapsed().as_secs_f32()))
        } else {
            self.game.as_mut().map(Game::sample)
        };
        if let Some(data) = reading
            && self.readings != data
        {
            self.readings = data;
            if matches!(self.page, Page::Me | Page::Squad | Page::Settings) {
                cx.notify();
            }
        }
        if let Some(conn) = self.connection.as_mut()
            && conn.state.has_changed().unwrap_or(true)
        {
            let state = conn.state.borrow_and_update().clone();
            if let Some(directory) = &state.directory {
                let mut account = directory.clone();
                account.created |= self
                    .account
                    .as_ref()
                    .is_some_and(|a| a.created && a.key == account.key);
                self.account = Some(account);
                self.register = false;
                self.connection = None;
            }
            if state.squad.is_some() && self.shared.squad.is_none() && self.page == Page::Settings {
                self.page = Page::Squad;
            }
            let changed = self.shared.status != state.status || self.shared.squad != state.squad;
            // Consent belongs to one WebSocket, even if a quick reconnect skips the offline view.
            let new_session = !matches!((&self.shared.telemetry,&state.telemetry),
                (Some(a),Some(b)) if a.same_channel(b));
            if new_session {
                self.stop_sharing();
            }
            self.shared = state;
            if changed || new_session && self.shared.squad.is_some() {
                cx.notify();
            }
        }
        if self.sharing {
            self.publish_sample();
        }
    }

    fn stop_sharing(&mut self) {
        self.consent_open = false;
        self.last_sent = None;
        if std::mem::take(&mut self.sharing) {
            self.send_sample(None);
        }
    }

    fn send_sample(&mut self, sample: Option<Telemetry>) {
        if self.demo {
            self.act(Action::Publish { sample });
        } else if let Some(tx) = &self.shared.telemetry {
            tx.send_replace(sample);
        }
    }

    fn publish_sample(&mut self) {
        if !self.sharing {
            return;
        }
        let Some(sample) = self.readings.squad_sample() else {
            if self.last_sent.take().is_some() {
                self.send_sample(None);
            }
            return;
        };
        if let Some((sent, old)) = &self.last_sent {
            let period = if old == &sample { 1000 } else { 200 };
            if sent.elapsed() < Duration::from_millis(period) {
                return;
            }
        }
        self.last_sent = Some((Instant::now(), sample.clone()));
        self.send_sample(Some(sample));
    }

    fn simulate(&mut self, on: bool) {
        if on == self.demo {
            return;
        }
        self.stop_sharing();
        self.demo = on;
        self.account = None;
        self.game = None;
        self.connection = None;
        self.shared = if on { demo::link() } else { Link::default() };
        self.readings = if on {
            demo::readings(0.)
        } else {
            Readings::default()
        };
        self.target = None;
        if let Some(prefs) = &self.prefs {
            let _ = prefs.set("demo", if on { "on" } else { "off" });
        }
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.url.read(cx).value().trim().to_owned();
        let login = if self.register {
            Access::Signup(Signup {
                name: self.nickname.read(cx).value().trim().into(),
            })
        } else {
            Access::Login(Login {
                key: self.key.read(cx).value().trim().into(),
                room: String::new(),
            })
        };
        self.connect(addr, login);
        if self.connection.is_some() {
            self.key.update(cx, |i, cx| i.set_value("", window, cx));
        }
    }
    fn offline(&mut self) {
        self.simulate(false);
        self.stop_sharing();
        self.shared = Link::default();
        self.connection = None;
        self.target = None;
        self.register = false;
    }
    fn select_room(&mut self, room: String) {
        if let Some(a) = &self.account {
            self.connect(
                a.url.clone(),
                Access::Login(Login {
                    key: a.key.clone(),
                    room,
                }),
            );
        }
    }
    fn connect(&mut self, addr: String, login: Access) {
        match link::connect(&self.runtime, &addr, login) {
            Ok(conn) => {
                self.simulate(false);
                self.stop_sharing();
                self.shared = conn.state.borrow().clone();
                self.connection = Some(conn);
                self.target = None;
                if let Some(prefs) = &self.prefs {
                    let _ = prefs.set("endpoint", &addr);
                }
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Game::connect(&self.runtime, &self.phrase.read(cx).value()) {
            Ok(game) => {
                self.simulate(false);
                self.stop_sharing();
                self.readings = Readings::default();
                self.game = Some(game);
                self.phrase.update(cx, |i, cx| i.set_value("", window, cx));
            }
            Err(_) => self.error = "Phrase de télémétrie invalide".into(),
        }
    }

    fn act(&mut self, action: Action) {
        if self.demo {
            let Some(squad) = &mut self.shared.squad else {
                return;
            };
            let seq = &mut self.sequence;
            if let Err(e) = squad.apply(&self.shared.me, action, || {
                *seq += 1;
                *seq
            }) {
                self.error = e.into();
            }
        } else if let Some(tx) = &self.shared.commands {
            if tx.try_send(action).is_err() {
                self.error = "Envoi impossible, vérifiez la connexion".into();
            }
        } else {
            self.error = "Rejoignez une escouade depuis les réglages".into();
        }
    }
}

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("Tokio");
    let handle = rt.handle().clone();
    gpui_kit::application()
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1220.), px(840.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.), px(620.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("MIRA Copilot  •  Compagnon indépendant".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |w, cx| {
                cx.new(|cx| Panel::new(handle, w, cx))
            })
            .detach_and_log_err(cx);
        });
}
