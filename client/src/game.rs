//! The SDK lives here only. No serialization or squad transport.
use anyhow::{Result, ensure};
use mira_protocol::Telemetry;
use sc_field_catalog::{FIELDS, Kind, Surface, Value};
use sc_telemetry_client::{
    Passphrase,
    stream::{self, ConnectionStatus},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default, Clone, PartialEq)]
pub struct Readings {
    pub values: BTreeMap<&'static str, (String, Option<f32>)>,
    pub status: &'static str,
    pub bpm: Option<u16>,
    pub speed_ms: Option<u32>,
    pub ship: Option<String>,
}

impl Readings {
    /// Explicit allowlist. Raw frames, game handle, location and finances stay local.
    pub fn squad_sample(&self) -> Option<Telemetry> {
        let percent = |key| {
            self.level(key)
                .filter(|v| v.is_finite())
                .map(|v| (100. * v.clamp(0., 1.)).round() as u8)
        };
        let sample = Telemetry {
            health: percent("health"),
            oxygen: percent("oxygen"),
            bpm: self.bpm,
            nutrition: percent("hunger"),
            hydration: percent("thirst"),
            ship: self.ship.clone(),
            speed_ms: self.speed_ms,
            hull: percent("hull"),
            shields: percent("shields"),
            hydrogen: percent("h2_fuel"),
            quantum: percent("qt_fuel"),
        };
        sample.valid().then_some(sample)
    }

    pub fn value(&self, field: &str) -> String {
        self.values
            .get(field)
            .map(|v| v.0.clone())
            .unwrap_or_else(|| "—".into())
    }
    pub fn level(&self, field: &str) -> Option<f32> {
        self.values.get(field)?.1
    }
}

pub struct Game {
    task: stream::GameTask,
    rx: stream::Receivers,
    last: Instant,
}
impl Drop for Game {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Game {
    pub fn connect(runtime: &tokio::runtime::Handle, key: &str) -> Result<Self> {
        let _enter = runtime.enter();
        Self::dial("127.0.0.1:2942".into(), key)
    }
    fn dial(addr: String, key: &str) -> Result<Self> {
        let passphrase = Passphrase::parse(key)?;
        ensure!(passphrase.is_some(), "Phrase de télémétrie requise");
        let (send, rx) = stream::channels();
        let task = stream::spawn(
            stream::Dial {
                addr,
                passphrase,
                after_rejection: false,
                fast_until: None,
            },
            send,
        );
        Ok(Self {
            task,
            rx,
            last: Instant::now(),
        })
    }
    pub fn sample(&mut self) -> Readings {
        let mut data = Readings::default();
        if self.rx.frames.has_changed().unwrap_or(false) {
            self.last = Instant::now();
        }
        data.status = match &*self.rx.status.borrow() {
            ConnectionStatus::Connecting => "Connexion au jeu…",
            ConnectionStatus::Disconnected { .. } => "En attente du jeu",
            ConnectionStatus::Unauthenticated => "Phrase refusée",
            ConnectionStatus::Stale => "Flux interrompu",
            ConnectionStatus::Connected if self.last.elapsed() > Duration::from_secs(3) => {
                "Flux interrompu"
            }
            ConnectionStatus::Connected => {
                let frame = self.rx.frames.borrow_and_update();
                if let Some(frame) = frame.as_ref() {
                    for def in FIELDS {
                        let Some(value) = def.read(frame) else {
                            continue;
                        };
                        match (def.id, value) {
                            ("heart_rate", Value::F32(v)) if (0.0..=1000.0).contains(&v) => {
                                data.bpm = Some(v.round() as u16)
                            }
                            ("speed", Value::F32(v)) if v.is_finite() && v >= 0.0 => {
                                data.speed_ms = Some(v.round() as u32)
                            }
                            ("veh_name", Value::Str(v)) if !v.trim().is_empty() => {
                                data.ship =
                                    Some(v.chars().filter(|c| !c.is_control()).take(64).collect())
                            }
                            _ => {}
                        }
                        let level = match value {
                            Value::Gauge { current, max } if max > 0.0 => Some(current / max),
                            Value::F32(v) if def.kind == Kind::Ratio01 => Some(v),
                            _ => None,
                        };
                        let text = sc_field_catalog::format(def, value, Surface::Title);
                        data.values
                            .insert(def.id, (text, level.map(|v| v.clamp(0., 1.))));
                    }
                }
                "Jeu connecté"
            }
        };
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_mock::{MockServer, sample_frames};
    #[tokio::test]
    async fn official_stream() {
        let mock = MockServer::builder()
            .frames(sample_frames(200))
            .passphrase("mock")
            .start()
            .await;
        let mut client = Game::dial(mock.addr().to_string(), "mock").unwrap();
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let frame = client.sample();
                if frame.values.contains_key("heart_rate") {
                    assert!(frame.value("heart_rate").contains("BPM"));
                    assert!(frame.squad_sample().unwrap().bpm.is_some());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
        })
        .await
        .unwrap();
    }
}

#[cfg(test)]
mod wire {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use mira_protocol::{Access, Action, Credentials, Event, Squad};
    use sc_telemetry_mock::{MockServer, sample_frames};
    use tokio_tungstenite::{accept_async, tungstenite::Message};

    #[tokio::test]
    async fn private_fields_never_enter_websocket() {
        let mock = MockServer::builder()
            .frames(sample_frames(200))
            .passphrase("mock")
            .start()
            .await;
        let mut game = Game::dial(mock.addr().to_string(), "mock").unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("ws://{}/ws", listener.local_addr().unwrap());
        let mut link = crate::link::connect(
            &tokio::runtime::Handle::current(),
            &addr,
            Access::Player(Credentials {
                email: "pilot@example.org".into(),
                password: "not-a-real-password".into(),
                register_as: None,
                invite: "join_test".into(),
            }),
        )
        .unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            let login = socket.next().await.unwrap().unwrap();
            assert!(serde_json::from_str::<Credentials>(login.to_text().unwrap()).is_ok());
            for event in [
                Event::Welcome("Pilot".into()),
                Event::State(Squad {
                    room: "Blue".into(),
                    leader: "Pilot".into(),
                    members: vec![],
                }),
            ] {
                socket
                    .send(Message::Text(serde_json::to_string(&event).unwrap().into()))
                    .await
                    .unwrap();
            }
            link.state.changed().await.unwrap();
            let sender = link.state.borrow().telemetry.clone().unwrap();
            let mut data = loop {
                let frame = game.sample();
                if frame.bpm.is_some() {
                    break frame;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            };
            for id in ["location", "player_name", "uec", "qt_dest"] {
                data.values.insert(id, ("PRIVATE".into(), None));
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(150), socket.next())
                    .await
                    .is_err()
            );
            let expected = data.squad_sample().unwrap();
            sender.send_replace(Some(expected.clone()));
            let msg = socket.next().await.unwrap().unwrap();
            let text = msg.to_text().unwrap();
            assert!(!text.contains("PRIVATE") && !text.contains("mock"));
            assert_eq!(
                serde_json::from_str::<Action>(text).unwrap(),
                Action::Publish {
                    sample: Some(expected)
                }
            );
            sender.send_replace(None);
            let stop = socket.next().await.unwrap().unwrap();
            assert_eq!(
                serde_json::from_str::<Action>(stop.to_text().unwrap()).unwrap(),
                Action::Publish { sample: None }
            );
        })
        .await
        .unwrap();
    }
}
