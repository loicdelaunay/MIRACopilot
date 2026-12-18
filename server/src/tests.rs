use super::{db, router};
use futures_util::{SinkExt, StreamExt};
use mira_protocol::{Action, Event, Login, Progress, Signal, Squad};
use std::time::Duration;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Peer = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
async fn login(addr: &str, key: &str, room: &str) -> Peer {
    let (mut peer, _) = connect_async(addr).await.unwrap();
    let msg = serde_json::to_string(&Login {
        key: key.into(),
        room: room.into(),
    })
    .unwrap();
    peer.send(Message::Text(msg.into())).await.unwrap();
    peer
}
async fn send(p: &mut Peer, action: Action) {
    p.send(Message::Text(
        serde_json::to_string(&action).unwrap().into(),
    ))
    .await
    .unwrap();
}
async fn read(p: &mut Peer) -> Event {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Message::Text(json) = p.next().await.unwrap().unwrap() {
                return serde_json::from_str(&json).unwrap();
            }
        }
    })
    .await
    .unwrap()
}
async fn state(p: &mut Peer) -> Squad {
    loop {
        match read(p).await {
            Event::Welcome(_) => continue,
            Event::State(s) => return s,
            e => panic!("{e:?}"),
        }
    }
}

#[tokio::test]
async fn squad_round_trip() {
    let db = db::open(std::path::Path::new(":memory:")).unwrap();
    let captain = db::account(&db, "Lead", false).unwrap();
    let wing = db::account(&db, "Wing", false).unwrap();
    let invitation = db::room(&db, "Blue", "Lead").unwrap();
    db::assign(&db, "Wing", "Blue", true).unwrap();
    let other = db::room(&db, "Red", "Wing").unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, router(db)).await.unwrap() });
    assert!(matches!(
        read(&mut login(&url, "bad", &invitation).await).await,
        Event::Refused(_)
    ));
    assert!(matches!(
        read(&mut login(&url, &wing, "bad").await).await,
        Event::Refused(_)
    ));
    let mut lead = login(&url, &captain, &invitation).await;
    assert_eq!(state(&mut lead).await.members.len(), 1);
    assert!(matches!(
        read(&mut login(&url, &captain, &invitation).await).await,
        Event::Busy
    ));
    let mut red = login(&url, &wing, &other).await;
    assert_eq!(state(&mut red).await.room, "Red");
    let mut pilot = login(&url, &wing, &invitation).await;
    assert_eq!(state(&mut pilot).await.members.len(), 2);
    assert_eq!(state(&mut lead).await.members.len(), 2);
    send(
        &mut pilot,
        Action::Report {
            signal: Signal::Sos,
        },
    )
    .await;
    assert_eq!(
        state(&mut lead).await.member("Wing").unwrap().signal,
        Signal::Sos
    );
    state(&mut pilot).await;
    use mira_protocol::Telemetry;
    let report = Telemetry {
        ship: Some("Cutlass Black".into()),
        health: Some(93),
        oxygen: Some(88),
        hull: Some(29),
        shields: Some(0),
        ..Default::default()
    };
    let publish = Action::Publish {
        sample: Some(report.clone()),
    };
    send(&mut pilot, publish.clone()).await;
    let blue = state(&mut lead).await;
    assert!(blue.member("Lead").unwrap().telemetry.is_none());
    assert_eq!(
        blue.member("Wing").unwrap().telemetry.as_ref(),
        Some(&report)
    );
    assert_eq!(state(&mut pilot).await, blue);
    send(
        &mut pilot,
        Action::Publish {
            sample: Some(Telemetry {
                health: Some(101),
                ..report
            }),
        },
    )
    .await;
    assert!(matches!(read(&mut pilot).await, Event::Error(_)));
    send(&mut pilot, Action::Publish { sample: None }).await;
    assert!(
        state(&mut lead)
            .await
            .member("Wing")
            .unwrap()
            .telemetry
            .is_none()
    );
    state(&mut pilot).await;
    send(&mut pilot, publish).await;
    state(&mut lead).await;
    state(&mut pilot).await;
    let assign = || Action::Assign {
        target: None,
        text: "Ralliement".into(),
    };
    send(&mut pilot, assign()).await;
    assert!(matches!(read(&mut pilot).await, Event::Error(_)));
    send(&mut lead, assign()).await;
    assert!(
        state(&mut lead)
            .await
            .member("Lead")
            .unwrap()
            .order
            .is_none()
    );
    let order = state(&mut pilot)
        .await
        .member("Wing")
        .unwrap()
        .order
        .clone()
        .unwrap();
    assert_eq!(order.text, "Ralliement");
    let ack = Action::Advance {
        id: order.id,
        from: Progress::Sent,
    };
    send(&mut lead, ack.clone()).await;
    assert!(matches!(read(&mut lead).await, Event::Error(_)));
    send(&mut pilot, ack.clone()).await;
    assert_eq!(
        state(&mut lead)
            .await
            .member("Wing")
            .unwrap()
            .order
            .as_ref()
            .unwrap()
            .progress,
        Progress::Accepted
    );
    state(&mut pilot).await;
    send(&mut pilot, ack).await;
    assert!(matches!(read(&mut pilot).await, Event::Error(_)));
    pilot.close(None).await.unwrap();
    assert_eq!(state(&mut lead).await.members.len(), 1);
    let mut pilot = login(&url, &wing, &invitation).await;
    let restored = state(&mut pilot).await;
    assert_eq!(
        restored
            .member("Wing")
            .unwrap()
            .order
            .as_ref()
            .unwrap()
            .progress,
        Progress::Accepted
    );
    assert_eq!(restored.member("Wing").unwrap().signal, Signal::Standby);
    assert!(restored.member("Wing").unwrap().telemetry.is_none());
    state(&mut lead).await;
    send(
        &mut pilot,
        Action::Advance {
            id: order.id,
            from: Progress::Accepted,
        },
    )
    .await;
    assert_eq!(
        state(&mut lead)
            .await
            .member("Wing")
            .unwrap()
            .order
            .as_ref()
            .unwrap()
            .progress,
        Progress::Done
    );
    send(&mut lead, Action::Cancel { id: order.id }).await;
    assert!(
        state(&mut lead)
            .await
            .member("Wing")
            .unwrap()
            .order
            .is_none()
    );
    send(
        &mut red,
        Action::Report {
            signal: Signal::Ready,
        },
    )
    .await;
    let isolated = state(&mut red).await;
    assert_eq!(isolated.members.len(), 1);
    assert!(isolated.member("Wing").unwrap().telemetry.is_none());
    assert_eq!(isolated.member("Wing").unwrap().signal, Signal::Ready);
    server.abort();
}

#[test]
fn revoked_credentials() {
    let db = db::open(std::path::Path::new(":memory:")).unwrap();
    let key = db::account(&db, "One", false).unwrap();
    let room = db::room(&db, "A", "One").unwrap();
    let mut login = Login { key, room };
    let next = db::account(&db, "One", true).unwrap();
    assert!(db::auth(&db, &(&login).into()).unwrap().is_none());
    login.key = next;
    assert!(db::auth(&db, &(&login).into()).unwrap().is_some());
    db.execute("DELETE FROM rooms", []).unwrap();
    assert!(db::auth(&db, &(&login).into()).unwrap().is_none());
}

#[tokio::test]
async fn authenticated_tls() {
    use std::sync::Arc;
    use tokio_tungstenite::{Connector, connect_async_tls_with_config};
    let identity = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let config = axum_server::tls_rustls::RustlsConfig::from_pem(
        identity.cert.pem().into_bytes(),
        identity.key_pair.serialize_pem().into_bytes(),
    )
    .await
    .unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(identity.cert.der().clone()).unwrap();
    let tls = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    let url = format!("wss://{}/ws", socket.local_addr().unwrap());
    let db = db::open(std::path::Path::new(":memory:")).unwrap();
    let key = db::account(&db, "Lead", false).unwrap();
    let room = db::room(&db, "Blue", "Lead").unwrap();
    let server = tokio::spawn(async move {
        axum_server::from_tcp_rustls(socket, config)
            .unwrap()
            .serve(router(db).into_make_service())
            .await
            .unwrap()
    });
    let (mut client, _) =
        connect_async_tls_with_config(&url, None, false, Some(Connector::Rustls(Arc::new(tls))))
            .await
            .unwrap();
    client
        .send(Message::Text(
            serde_json::to_string(&Login { key, room }).unwrap().into(),
        ))
        .await
        .unwrap();
    assert_eq!(state(&mut client).await.leader, "Lead");
    server.abort();
}

#[test]
fn expiry_is_per_pilot_and_never_saved() {
    use super::Hub;
    use mira_protocol::Telemetry;
    let db = db::open(std::path::Path::new(":memory:")).unwrap();
    let key = db::account(&db, "Lead", false).unwrap();
    let room = db::room(&db, "Blue", "Lead").unwrap();
    let before = db.total_changes();
    let mut hub = Hub {
        db,
        rooms: Default::default(),
    };
    let (_, _, _watch) = hub.join(&(&Login { key, room }).into()).unwrap();
    hub.action(
        "Blue",
        "Lead",
        Action::Publish {
            sample: Some(Telemetry {
                health: Some(0),
                ..Default::default()
            }),
        },
    )
    .unwrap();
    let channel = hub.rooms.get_mut("Blue").unwrap();
    let now = tokio::time::Instant::now();
    channel.flush(now);
    assert_eq!(
        channel.state.members[0].telemetry.as_ref().unwrap().health,
        Some(0)
    );
    channel.flush(now + Duration::from_secs(5));
    assert!(channel.state.members[0].telemetry.is_none());
    assert_eq!(hub.db.total_changes(), before);
    assert!(
        serde_json::from_str::<Action>(
            r#"{"type":"Publish","sample":{"health":75,"location":"hidden"}}"#
        )
        .is_err()
    );
}
#[tokio::test]
async fn admin_and_space_selection() {
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let db = db::open(std::path::Path::new(":memory:")).unwrap();
    let key = db::admin_key(&db).unwrap();
    let sock = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = sock.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(sock, router(db)).await.unwrap() });
    let post = |token: String, data: Value| async move {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let body = data.to_string();
        let msg = format!(
            "POST /miracopilot/admin/api HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(msg.as_bytes()).await.unwrap();
        let mut res = String::new();
        s.read_to_string(&mut res).await.unwrap();
        let (header, body) = res.split_once("\r\n\r\n").unwrap();
        (
            header[9..12].parse::<u16>().unwrap(),
            serde_json::from_str::<Value>(body).unwrap(),
        )
    };
    let setup =
        json!({"op":"setup","key":key,"email":"a@example.net","password":"testing password"});
    assert_eq!(post(key.clone(), json!({"op":"list"})).await.0, 401);
    assert_eq!(post("".into(), setup.clone()).await.0, 200);
    assert_eq!(post("".into(), setup).await.0, 400);
    assert_eq!(
        post(
            "".into(),
            json!({"op":"login","email":"a@example.net","password":"invalid password"})
        )
        .await
        .0,
        400
    );
    let auth = post(
        "".into(),
        json!({"op":"login","email":"A@example.net","password":"testing password"}),
    )
    .await;
    let token = auth.1["session"].as_str().unwrap();
    let api = |body| post(token.to_owned(), body);
    let url = format!("ws://{addr}/miracopilot/ws");
    let signup = || async {
        let (mut peer, _) = connect_async(&url).await.unwrap();
        peer.send(Message::Text(r#"{"name":"Guest"}"#.into()))
            .await
            .unwrap();
        read(&mut peer).await
    };
    assert!(matches!(signup().await, Event::Refused(_)));
    assert_eq!(
        api(json!({"op":"create_account","name":"Lead"})).await.0,
        200
    );
    for room in ["Blue", "Red"] {
        assert_eq!(
            api(json!({"op":"create_room","name":room,"leader":"Lead"}))
                .await
                .0,
            200
        );
    }
    let pilot = api(json!({"op":"create_account","name":"Wing","room":"Blue"}))
        .await
        .1;
    let key = pilot["key"].as_str().unwrap();
    assert!(
        matches!(read(&mut login(&url,key,"").await).await,Event::Spaces{name,rooms,key:None} if name=="Wing" && rooms==["Blue"])
    );
    assert!(matches!(
        read(&mut login(&url, key, "Red").await).await,
        Event::Refused(_)
    ));
    assert_eq!(
        api(json!({"op":"assign","name":"Wing","room":"Red","enabled":true}))
            .await
            .0,
        200
    );
    assert!(
        matches!(read(&mut login(&url,key,"").await).await,Event::Spaces{rooms,..} if rooms==["Blue","Red"])
    );
    assert!(matches!(
        read(&mut login(&url, key, "Red").await).await,
        Event::Welcome(_)
    ));
    assert_eq!(
        api(json!({"op":"assign","name":"Wing","room":"Blue","enabled":false}))
            .await
            .0,
        200
    );
    assert!(matches!(
        read(&mut login(&url, key, "Blue").await).await,
        Event::Refused(_)
    ));
    assert_eq!(
        api(json!({"op":"configure","opened":true,"lobby":"Red"}))
            .await
            .0,
        200
    );
    assert!(
        matches!(signup().await,Event::Spaces{key:Some(k),rooms,..} if k.starts_with("mira_")&&rooms==["Red"])
    );
    let list = api(json!({"op":"list"})).await.1;
    assert!(!list.to_string().contains(key));
    assert_eq!(api(json!({"op":"logout"})).await.0, 200);
    assert_eq!(api(json!({"op":"list"})).await.0, 401);
    server.abort();
}

#[test]
fn upgrade_preserves_accounts_and_requires_explicit_membership() {
    let path = std::env::temp_dir().join(db::token("mira-test") + ".db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE accounts(name TEXT PRIMARY KEY COLLATE NOCASE,key_hash BLOB UNIQUE NOT NULL);
        CREATE TABLE rooms(name TEXT PRIMARY KEY COLLATE NOCASE,invite_hash BLOB UNIQUE NOT NULL,leader TEXT NOT NULL REFERENCES accounts(name));").unwrap();
    let lead = db::account(&db, "Lead", false).unwrap();
    let wing = db::account(&db, "Wing", false).unwrap();
    db::room(&db, "Blue", "Lead").unwrap();
    drop(db);
    let db = db::open(&path).unwrap();
    assert_eq!(db::spaces(&db, &db::digest(&lead)).unwrap().1, ["Blue"]);
    assert!(db::spaces(&db, &db::digest(&wing)).unwrap().1.is_empty());
    db::assign(&db, "Wing", "Blue", true).unwrap();
    db.execute(
        "INSERT INTO administrator VALUES(1,'admin@example.org','test')",
        [],
    )
    .unwrap();
    assert!(db::admin_key(&db).is_err());
    drop(db);
    let db = db::open(&path).unwrap();
    assert_eq!(db::spaces(&db, &db::digest(&wing)).unwrap().1, ["Blue"]);
    drop(db);
    std::fs::remove_file(path).unwrap();
}
