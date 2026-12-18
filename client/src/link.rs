use anyhow::{Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use mira_protocol::{Access, Action, Event, Squad, Telemetry};
use std::time::Duration;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const DEFAULT_URL: &str = "wss://loicdelaunay.com/miracopilot/ws";

#[derive(Clone, Default)]
pub struct Link {
    pub registered: bool,
    pub me: String,
    pub squad: Option<Squad>,
    pub status: String,
    pub commands: Option<mpsc::Sender<Action>>,
    pub telemetry: Option<watch::Sender<Option<Telemetry>>>,
}

pub struct Connection {
    pub state: watch::Receiver<Link>,
    task: JoinHandle<()>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn endpoint(input: &str) -> Result<String> {
    let mut url = url::Url::parse(input)?;
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Adresse invalide"
    );
    ensure!(
        url.scheme() == "wss"
            || (url.scheme() == "ws"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))),
        "Utilisez wss:// en dehors de ce PC"
    );
    if url.path() == "/" {
        url.set_path("/ws");
    }
    Ok(url.into())
}

pub fn connect(
    runtime: &tokio::runtime::Handle,
    input: &str,
    mut login: Access,
) -> Result<Connection> {
    let url = endpoint(input)?;
    if let Access::Player(c) = &login {
        ensure!(c.email.contains('@'), "Adresse e-mail requise");
        ensure!(
            (12..=256).contains(&c.password.chars().count()),
            "Mot de passe de 12 à 256 caractères requis"
        );
        if let Some(name) = &c.register_as {
            ensure!(!name.is_empty(), "Choisissez un pseudo");
        }
        ensure!(
            c.invite.starts_with("join_") || (c.invite.is_empty() && c.register_as.is_some()),
            "Invitation de l’espace requise"
        );
    }
    let (tx, state) = watch::channel(Link {
        status: "Connexion…".into(),
        ..Default::default()
    });
    let task = runtime.spawn(async move {
        loop {
            match session(&url, &mut login, &tx).await {
                Ok(false) => break,
                Ok(true) => sleep(Duration::from_secs(5)).await,
                Err(_) => {
                    tx.send_replace(Link {
                        status: "Serveur indisponible • nouvel essai dans 3 s".into(),
                        ..Default::default()
                    });
                    sleep(Duration::from_secs(3)).await;
                }
            }
        }
    });
    Ok(Connection { state, task })
}

async fn session(url: &str, login: &mut Access, tx: &watch::Sender<Link>) -> Result<bool> {
    let (mut socket, _) = timeout(Duration::from_secs(8), connect_async(url)).await??;
    socket
        .send(Message::Text(serde_json::to_string(login)?.into()))
        .await?;
    let (sender, mut actions) = mpsc::channel::<Action>(16);
    // Per-session channel. Pending samples are replaced, never queued or replayed.
    let (publish, mut samples) = watch::channel(None::<Telemetry>);
    let mut link = Link::default();
    let mut last_input = Instant::now();
    let mut stale_at = None;
    loop {
        tokio::select! {
            _=sleep_until(last_input + Duration::from_secs(24))=>bail!("Serveur sans réponse"),
            _=sleep_until(stale_at.unwrap_or(last_input)), if stale_at.is_some()=>{
                // A broken downlink must not leave the last flight snapshot on screen.
                stale_at=None;
                if let Some(squad)=link.squad.as_mut(){
                    for m in &mut squad.members {m.telemetry=None;}
                    tx.send_replace(link.clone());
                }
            }
            msg=socket.next()=>{
                last_input=Instant::now();
                match msg {
                    Some(Ok(Message::Text(json)))=>match serde_json::from_str::<Event>(&json)?{
                        Event::Registered=>{
                            tx.send_replace(Link{status:"Compte créé. Connectez-vous avec une invitation.".into(),registered:true,..Default::default()});
                            return Ok(false)
                        }
                        Event::Welcome(name)=>{
                            if let Access::Player(c)=login { c.register_as=None; }
                            link.me=name;
                        }
                        Event::State(state)=>{
                            stale_at=state.members.iter().any(|m|m.telemetry.is_some()).then(||last_input+Duration::from_secs(5));
                            link.squad=Some(state);
                            link.status="En ligne".into();
                            link.commands=Some(sender.clone());
                            link.telemetry=Some(publish.clone());
                            tx.send_replace(link.clone());
                        }
                        Event::Busy=>{
                            // A broken TCP session can still occupy the room until its ping expires.
                            tx.send_replace(Link{status:"Compte déjà connecté • nouvel essai dans 5 s".into(),..Default::default()});
                            return Ok(true)
                        }
                        Event::Refused(reason)=>{
                            tx.send_replace(Link{status:reason,..Default::default()});
                            return Ok(false)
                        }
                        Event::Error(err)=>{link.status=err;tx.send_replace(link.clone());}
                    },
                    Some(Ok(Message::Ping(_)))=>socket.flush().await?,
                    Some(Ok(Message::Pong(_)))=>{},
                    _=>bail!("Connexion fermée"),
                }
            }
            Some(action)=actions.recv()=>{
                timeout(Duration::from_secs(4),socket.send(Message::Text(serde_json::to_string(&action)?.into()))).await??;
            }
            result=samples.changed()=>{
                result?;
                let action=Action::Publish{sample:samples.borrow_and_update().clone()};
                timeout(Duration::from_secs(2),socket.send(Message::Text(serde_json::to_string(&action)?.into()))).await??;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secure_endpoints() {
        assert_eq!(
            endpoint("ws://127.0.0.1:8787").unwrap(),
            "ws://127.0.0.1:8787/ws"
        );
        assert!(endpoint("ws://remote.example.org").is_err());
        assert!(endpoint("wss://remote.example.org").is_ok());
        assert!(endpoint("wss://foo:bar@remote.example.org").is_err());
    }
}
