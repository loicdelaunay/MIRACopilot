mod accounts;
mod admin;
mod db;

use anyhow::{Result, ensure};
use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    routing::get,
};
use clap::{Parser, Subcommand};
use mira_protocol::{Access, Action, Event, Member, Squad};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, interval, timeout},
};

#[derive(Parser)]
#[command(version = mira_protocol::VERSION, about = "MIRA • serveur d’escouade")]
struct Args {
    #[arg(long, default_value = "mira.db", global = true)]
    db: PathBuf,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    /// Générer la clé de création du premier administrateur
    AdminKey,
    /// Lancer le service WebSocket
    Serve {
        #[arg(long, default_value = "127.0.0.1:8787")]
        bind: SocketAddr,
        /// Chaîne de certificats TLS au format PEM
        #[arg(long, requires = "key")]
        cert: Option<PathBuf>,
        /// Clé privée TLS au format PEM
        #[arg(long, requires = "cert")]
        key: Option<PathBuf>,
    },
    /// Créer un compte et afficher sa clé personnelle une seule fois
    Account { name: String },
    /// Créer un espace et affecter son chef
    Room {
        name: String,
        #[arg(long)]
        leader: String,
    },
    /// Remplacer une clé de compte
    RotateKey { name: String },
    /// Supprimer l’espace et ses directives
    DeleteRoom { name: String },
    /// Supprimer un joueur qui ne dirige plus d’espace
    DeleteAccount { name: String },
    /// Lister les comptes et les espaces
    List,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let db = db::open(&args.db)?;
    match args.cmd.unwrap_or(Cmd::Serve {
        bind: "127.0.0.1:8787".parse()?,
        cert: None,
        key: None,
    }) {
        Cmd::Serve {
            bind,
            cert: Some(cert),
            key: Some(key),
        } => {
            let config = axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key).await?;
            println!("MIRA • wss://{bind}/ws");
            axum_server::bind_rustls(bind, config)
                .serve(router(db).into_make_service())
                .await?;
        }
        Cmd::Serve { bind, .. } => {
            ensure!(
                bind.ip().is_loopback(),
                "Hors du PC, fournissez --cert et --key ou utilisez un proxy TLS devant 127.0.0.1"
            );
            let socket = tokio::net::TcpListener::bind(bind).await?;
            println!(
                "MIRA • ws://{}/ws • HTTP local, utiliser un proxy TLS pour Internet",
                socket.local_addr()?
            );
            axum::serve(socket, router(db))
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
        Cmd::Account { name } => println!("{}", db::account(&db, &name, false)?),
        Cmd::AdminKey => println!("{}", db::admin_key(&db)?),
        Cmd::RotateKey { name } => println!("{}", db::account(&db, &name, true)?),
        Cmd::Room { name, leader } => println!("{}", db::room(&db, &name, &leader)?),
        Cmd::DeleteRoom { name } => ensure!(
            db.execute("DELETE FROM rooms WHERE name=?", [name])? == 1,
            "Espace inconnu"
        ),
        Cmd::DeleteAccount { name } => ensure!(
            db.execute("DELETE FROM accounts WHERE name=?", [name])? == 1,
            "Compte inconnu"
        ),
        Cmd::List => {
            let mut query=db.prepare("SELECT 'Compte • '||name FROM accounts UNION ALL SELECT 'Espace • '||name||' / chef • '||leader FROM rooms")?;
            for row in query.query_map([], |r| r.get::<_, String>(0))? {
                println!("{}", row?);
            }
        }
    }
    Ok(())
}

struct Room {
    state: Squad,
    last_sample: HashMap<String, Instant>,
    dirty: bool,
    // Coalesce updates for slow peers. Encode each snapshot only once.
    live: watch::Sender<axum::extract::ws::Utf8Bytes>,
}
impl Room {
    fn publish(&mut self) {
        self.dirty = false;
        let json = serde_json::to_string(&Event::State(self.state.clone())).expect("plain JSON");
        self.live.send_replace(json.into());
    }

    fn flush(&mut self, now: Instant) {
        for member in &mut self.state.members {
            if self
                .last_sample
                .get(&member.name)
                .is_some_and(|last| now.duration_since(*last) >= Duration::from_secs(4))
            {
                self.last_sample.remove(&member.name);
                member.telemetry = None;
                self.dirty = true;
            }
        }
        if self.dirty {
            self.publish();
        }
    }
}

struct Hub {
    db: rusqlite::Connection,
    rooms: HashMap<String, Room>,
}
type Shared = Arc<Mutex<Hub>>;
#[derive(Debug)]
struct AlreadyConnected;
impl std::fmt::Display for AlreadyConnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Compte déjà connecté à cet espace")
    }
}
impl std::error::Error for AlreadyConnected {}

fn router(db: rusqlite::Connection) -> Router {
    let shared = Arc::new(Mutex::new(Hub {
        db,
        rooms: HashMap::new(),
    }));
    // Sample all pilots into one snapshot per room per tick, independent of squad size.
    let weak = Arc::downgrade(&shared);
    tokio::spawn(async move {
        let mut tick = interval(Duration::from_millis(200));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let Some(hub) = weak.upgrade() else { break };
            if let Ok(mut h) = hub.try_lock() {
                let now = Instant::now();
                for room in h.rooms.values_mut() {
                    room.flush(now);
                }
            }
        }
    });
    let routes = Router::new()
        .merge(admin::routes())
        .route("/health", get(|| async { "ok" }))
        .route(
            "/ws",
            get(
                |ws: WebSocketUpgrade, State(hub): State<Shared>| async move {
                    ws.max_frame_size(4096).max_message_size(4096).on_upgrade(
                        move |socket| async move {
                            let _ = session(socket, hub).await;
                        },
                    )
                },
            ),
        )
        .with_state(shared);
    Router::new()
        .nest("/miracopilot", routes.clone())
        .merge(routes)
}

// SQLite and its transaction lock never block an async reactor thread.
async fn run<T: Send + 'static>(
    hub: &Shared,
    f: impl FnOnce(&mut Hub) -> Result<T> + Send + 'static,
) -> Result<T> {
    let hub = hub.clone();
    tokio::task::spawn_blocking(move || f(&mut hub.lock().expect("hub lock"))).await?
}

impl Hub {
    fn join(
        &mut self,
        login: &db::Ticket,
    ) -> Result<(
        String,
        String,
        watch::Receiver<axum::extract::ws::Utf8Bytes>,
    )> {
        let (name, room, leader) = db::auth(&self.db, login)?
            .ok_or(anyhow::anyhow!("Clé invalide ou espace non autorisé"))?;
        let order = db::restore(&self.db, &room, &name)?;
        let channel = self.rooms.entry(room.clone()).or_insert_with(|| Room {
            last_sample: HashMap::new(),
            dirty: false,
            state: Squad {
                room: room.clone(),
                leader,
                members: vec![],
            },
            live: watch::channel("".into()).0,
        });
        ensure!(channel.state.member(&name).is_none(), AlreadyConnected);
        ensure!(channel.state.members.len() < 64, "Espace complet");
        channel.state.members.push(Member {
            name: name.clone(),
            telemetry: None,
            signal: Default::default(),
            order,
        });
        let rx = channel.live.subscribe();
        channel.publish();
        Ok((name, room, rx))
    }
    fn action(&mut self, room: &str, name: &str, a: Action) -> Result<()> {
        let channel = self
            .rooms
            .get_mut(room)
            .ok_or(anyhow::anyhow!("Espace fermé"))?;
        if let Action::Publish { ref sample } = a {
            let active = sample.is_some();
            channel
                .state
                .apply(name, a, rand::random)
                .map_err(anyhow::Error::msg)?;
            if active {
                channel.last_sample.insert(name.to_owned(), Instant::now());
                channel.dirty = true;
            } else {
                channel.last_sample.remove(name);
                channel.publish();
            }
            return Ok(());
        }
        let mut next = channel.state.clone();
        let save = !matches!(a, Action::Report { .. });
        next.apply(name, a, rand::random)
            .map_err(anyhow::Error::msg)?;
        if save {
            db::persist(&mut self.db, &channel.state, &next)
                .map_err(|_| anyhow::anyhow!("Écriture impossible"))?;
        }
        channel.state = next;
        channel.publish();
        Ok(())
    }
    fn leave(&mut self, room: &str, name: &str) {
        if let Some(channel) = self.rooms.get_mut(room) {
            channel.last_sample.remove(name);
            channel.state.members.retain(|m| m.name != name);
            if channel.state.members.is_empty() {
                self.rooms.remove(room);
            } else {
                channel.publish();
            }
        }
    }
}

async fn send(ws: &mut WebSocket, msg: Message) -> Result<()> {
    timeout(Duration::from_secs(5), ws.send(msg)).await??;
    Ok(())
}
async fn event(ws: &mut WebSocket, e: Event) -> Result<()> {
    send(ws, Message::Text(serde_json::to_string(&e)?.into())).await
}
async fn session(mut ws: WebSocket, hub: Shared) -> Result<()> {
    let Some(Ok(Message::Text(msg))) = timeout(Duration::from_secs(6), ws.recv()).await? else {
        return Ok(());
    };
    let access = serde_json::from_str::<Access>(&msg)?;
    drop(msg);
    let login = match access {
        Access::Login(login) if !login.room.is_empty() => Arc::new(db::Ticket::from(&login)),
        other => {
            let reply = run(&hub, move |h| {
                let (raw, created) = match other {
                    Access::Signup(s) => (db::signup(&mut h.db, &s.name)?, true),
                    Access::Login(l) => (l.key, false),
                };
                let (name, rooms) = db::spaces(&h.db, &db::digest(&raw))?;
                Ok(Event::Spaces {
                    name,
                    rooms,
                    key: created.then_some(raw),
                })
            })
            .await
            .unwrap_or_else(|e| Event::Refused(e.to_string()));
            return event(&mut ws, reply).await;
        }
    };
    let auth = login.clone();
    let (name, room, mut rx) = match run(&hub, move |h| h.join(&auth)).await {
        Ok(v) => v,
        Err(e) if e.is::<AlreadyConnected>() => return event(&mut ws, Event::Busy).await,
        Err(e) => return event(&mut ws, Event::Refused(e.to_string())).await,
    };
    let result=async {
        event(&mut ws,Event::Welcome(name.clone())).await?;
        let mut beat=interval(Duration::from_secs(10));
        let mut last=Instant::now();
        let mut budget=12;
        let mut window=Instant::now();
        loop {
            tokio::select!{
                _=beat.tick()=>{
                    if last.elapsed()>Duration::from_secs(25){break;}
                    let auth=login.clone();
                    if !run(&hub,move |h|Ok(db::auth(&h.db,&auth)?.is_some())).await?{
                        event(&mut ws,Event::Refused("Accès révoqué".into())).await?;
                        break;
                    }
                    send(&mut ws,Message::Ping(Default::default())).await?;
                }
                updated=rx.changed()=>{
                    updated?;
                    let msg=rx.borrow_and_update().clone();
                    send(&mut ws,Message::Text(msg)).await?;
                }
                input=ws.recv()=>{
                    last=Instant::now();
                    match input {
                        Some(Ok(Message::Text(msg)))=>{
                            if window.elapsed()>=Duration::from_secs(1){window=Instant::now();budget=12;}
                            if budget==0 {break;}
                            budget-=1;
                            let action:Action=serde_json::from_str(&msg)?;
                            let (who,where_)= (name.clone(),room.clone());
                            if let Err(e)=run(&hub,move|h|h.action(&where_,&who,action)).await {
                                event(&mut ws,Event::Error(e.to_string())).await?;
                            }
                        }
                        Some(Ok(Message::Pong(_)|Message::Ping(_)))=>{},
                        _=>break,
                    }
                }
            }
        }
        Ok(())
    }.await;
    run(&hub, move |h| {
        h.leave(&room, &name);
        Ok(())
    })
    .await?;
    result
}

#[cfg(test)]
mod tests;
