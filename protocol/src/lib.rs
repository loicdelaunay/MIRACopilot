//! Only explicit squad actions cross this boundary. Game frames are client-only.
use serde::{Deserialize, Serialize};

pub const VERSION: &str = match option_env!("MIRA_RELEASE_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    pub key: String,
    #[serde(default)]
    pub room: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signup {
    pub name: String,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Access {
    Login(Login),
    Signup(Signup),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Signal {
    #[default]
    Standby,
    Ready,
    Moving,
    Engaged,
    Support,
    Sos,
}

impl Signal {
    pub const ALL: [Self; 6] = [
        Self::Standby,
        Self::Ready,
        Self::Moving,
        Self::Engaged,
        Self::Support,
        Self::Sos,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Standby => "En attente",
            Self::Ready => "Prêt",
            Self::Moving => "En route",
            Self::Engaged => "Engagé",
            Self::Support => "Besoin de renfort",
            Self::Sos => "SOS",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Progress {
    Sent,
    Accepted,
    Done,
}

impl Progress {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sent => "Transmis",
            Self::Accepted => "Reçu",
            Self::Done => "Terminé",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub text: String,
    pub progress: Progress,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
    pub signal: Signal,
    pub order: Option<Order>,
    #[serde(default)]
    pub telemetry: Option<Telemetry>,
}

/// Only these measurements may leave the client. Never serialize a game frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telemetry {
    pub health: Option<u8>,
    pub oxygen: Option<u8>,
    pub bpm: Option<u16>,
    pub nutrition: Option<u8>,
    pub hydration: Option<u8>,
    pub ship: Option<String>,
    pub speed_ms: Option<u32>,
    pub hull: Option<u8>,
    pub shields: Option<u8>,
    pub hydrogen: Option<u8>,
    pub quantum: Option<u8>,
}

impl Telemetry {
    pub fn valid(&self) -> bool {
        self != &Self::default()
            && self.ship.as_ref().is_none_or(|s| {
                !s.trim().is_empty() && s.chars().count() <= 64 && !s.chars().any(char::is_control)
            })
            && self.bpm.is_none_or(|b| b <= 1000)
            && [
                self.health,
                self.oxygen,
                self.nutrition,
                self.hydration,
                self.hull,
                self.shields,
                self.hydrogen,
                self.quantum,
            ]
            .into_iter()
            .flatten()
            .all(|n| n <= 100)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Squad {
    pub room: String,
    pub leader: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Action {
    Publish {
        sample: Option<Telemetry>,
    },
    Report {
        signal: Signal,
    },
    Assign {
        target: Option<String>,
        text: String,
    },
    Advance {
        id: i64,
        from: Progress,
    },
    Cancel {
        id: i64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Event {
    Spaces {
        name: String,
        rooms: Vec<String>,
        key: Option<String>,
    },
    Welcome(String),
    State(Squad),
    Error(String),
    Refused(String),
    Busy,
}

impl Squad {
    pub fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }

    /// The server and offline simulator enforce the same transitions.
    pub fn apply(
        &mut self,
        actor: &str,
        action: Action,
        mut next_id: impl FnMut() -> i64,
    ) -> Result<(), &'static str> {
        let me = self
            .members
            .iter()
            .position(|m| m.name == actor)
            .ok_or("Session terminée")?;
        match action {
            Action::Publish { sample } => {
                if sample.as_ref().is_some_and(|s| !s.valid()) {
                    return Err("Télémétrie invalide");
                }
                self.members[me].telemetry = sample;
            }
            Action::Report { signal } => self.members[me].signal = signal,
            Action::Advance { id, from } => {
                let order = self.members[me]
                    .order
                    .as_mut()
                    .filter(|o| o.id == id && o.progress == from)
                    .ok_or("Ordre remplacé ou annulé")?;
                order.progress = match order.progress {
                    Progress::Sent => Progress::Accepted,
                    Progress::Accepted => Progress::Done,
                    Progress::Done => return Err("Ordre déjà terminé"),
                };
            }
            _ if actor != self.leader => return Err("Action réservée au chef d’escouade"),
            Action::Assign { target, text } => {
                let text = text.trim();
                if text.is_empty()
                    || text.chars().count() > 160
                    || text.chars().any(char::is_control)
                {
                    return Err("Directive attendue • 1 à 160 caractères");
                }
                let mut count = 0;
                for m in &mut self.members {
                    if target.as_ref().map_or(m.name != actor, |t| t == &m.name) {
                        m.order = Some(Order {
                            id: next_id(),
                            text: text.into(),
                            progress: Progress::Sent,
                        });
                        count += 1;
                    }
                }
                if count == 0 {
                    return Err("Aucun destinataire connecté");
                }
            }
            Action::Cancel { id } => {
                let m = self
                    .members
                    .iter_mut()
                    .find(|m| m.order.as_ref().is_some_and(|o| o.id == id))
                    .ok_or("Ordre introuvable")?;
                m.order = None;
            }
        }
        Ok(())
    }
}
