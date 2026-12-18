use anyhow::{Result, ensure};
use mira_protocol::{Login, Order, Squad};
use rand::Rng;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub fn open(path: &std::path::Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch("
        PRAGMA journal_mode=WAL;
        PRAGMA foreign_keys=ON;
        PRAGMA busy_timeout=3000;
        CREATE TABLE IF NOT EXISTS accounts(name TEXT PRIMARY KEY COLLATE NOCASE, key_hash BLOB UNIQUE NOT NULL);
        CREATE TABLE IF NOT EXISTS players(
            name TEXT PRIMARY KEY COLLATE NOCASE REFERENCES accounts(name) ON DELETE CASCADE,
            email TEXT UNIQUE NOT NULL COLLATE NOCASE, password_hash TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS management(id INTEGER PRIMARY KEY CHECK(id=1), hash BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS rooms(name TEXT PRIMARY KEY COLLATE NOCASE, invite_hash BLOB UNIQUE NOT NULL,
            leader TEXT NOT NULL REFERENCES accounts(name));
        CREATE TABLE IF NOT EXISTS orders(room TEXT REFERENCES rooms(name) ON DELETE CASCADE,
            player TEXT REFERENCES accounts(name) ON DELETE CASCADE, payload TEXT NOT NULL,
            PRIMARY KEY(room,player));
        CREATE TABLE IF NOT EXISTS administrator(id INTEGER PRIMARY KEY CHECK(id=1),email TEXT NOT NULL,password TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sessions(hash BLOB PRIMARY KEY, expires INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS policy(id INTEGER PRIMARY KEY CHECK(id=1),opened INTEGER NOT NULL, lobby TEXT COLLATE NOCASE REFERENCES rooms(name) ON DELETE SET NULL);
        INSERT OR IGNORE INTO policy VALUES(1,0,NULL);
        CREATE TABLE IF NOT EXISTS memberships(player TEXT COLLATE NOCASE REFERENCES accounts(name) ON DELETE CASCADE,
            room TEXT COLLATE NOCASE REFERENCES rooms(name) ON DELETE CASCADE, PRIMARY KEY(player,room));
        INSERT OR IGNORE INTO memberships SELECT leader,name FROM rooms;
        CREATE TRIGGER IF NOT EXISTS leader_access AFTER INSERT ON rooms BEGIN
            INSERT OR IGNORE INTO memberships VALUES(NEW.leader,NEW.name); END;
        CREATE TRIGGER IF NOT EXISTS transfer_access AFTER UPDATE OF leader ON rooms BEGIN
            INSERT OR IGNORE INTO memberships VALUES(NEW.leader,NEW.name); END;")?;
    Ok(db)
}

pub fn digest(key: &str) -> Vec<u8> {
    Sha256::digest(key).to_vec()
}

pub fn token(prefix: &str) -> String {
    let bytes: [u8; 32] = rand::rng().random();
    format!(
        "{prefix}_{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}

fn validate(name: &str) -> Result<()> {
    ensure!(
        (1..=24).contains(&name.chars().count())
            && name.trim() == name
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || " -_".contains(c)),
        "Nom invalide (1–24 lettres, chiffres, espaces, - ou _)"
    );
    Ok(())
}

pub fn account(db: &Connection, name: &str, rotate: bool) -> Result<String> {
    validate(name)?;
    let key = token("mira");
    let sql = if rotate {
        "UPDATE accounts SET key_hash=?2 WHERE name=?1"
    } else {
        "INSERT INTO accounts VALUES(?1,?2)"
    };
    ensure!(
        db.execute(sql, params![name, digest(&key)])? == 1,
        "Compte inconnu"
    );
    Ok(key)
}

pub fn room(db: &Connection, name: &str, leader: &str) -> Result<String> {
    validate(name)?;
    let code = token("join");
    ensure!(
        db.execute(
            "INSERT INTO rooms SELECT ?1,?2,name FROM accounts WHERE name=?3",
            params![name, digest(&code), leader]
        )? == 1,
        "Chef inconnu"
    );
    Ok(name.into())
}

pub fn assign(db: &Connection, name: &str, room: &str, enabled: bool) -> Result<()> {
    if enabled {
        db.execute(
            "INSERT OR IGNORE INTO memberships VALUES(?,?)",
            [name, room],
        )?;
    } else {
        ensure!(
            !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM rooms WHERE name=? AND leader=? COLLATE NOCASE)",
                [room, name],
                |r| r.get::<_, bool>(0)
            )?,
            "Transférez d’abord le commandement"
        );
        db.execute(
            "DELETE FROM memberships WHERE player=? AND room=?",
            [name, room],
        )?;
    }
    Ok(())
}

pub fn spaces(db: &Connection, key: &[u8]) -> Result<(String, Vec<String>)> {
    let name: String = db
        .query_row("SELECT name FROM accounts WHERE key_hash=?", [key], |r| {
            r.get(0)
        })
        .map_err(|_| anyhow::anyhow!("Clé joueur incorrecte"))?;
    let mut q=db.prepare("SELECT r.name FROM rooms r JOIN memberships m ON m.room=r.name WHERE m.player=? ORDER BY r.name")?;
    let rooms = q
        .query_map([&name], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok((name, rooms))
}

pub fn signup(db: &mut Connection, name: &str) -> Result<String> {
    let tx = db.transaction()?;
    let (open, lobby): (bool, Option<String>) =
        tx.query_row("SELECT opened,lobby FROM policy", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    ensure!(
        open,
        "Inscription fermée • demandez une clé à l’administrateur"
    );
    let key =
        account(&tx, name, false).map_err(|_| anyhow::anyhow!("Pseudo invalide ou déjà pris"))?;
    if let Some(room) = lobby {
        assign(&tx, name, &room, true)?;
    }
    tx.commit()?;
    Ok(key)
}

pub struct Ticket {
    pub key: Vec<u8>,
    pub room: String,
}
impl From<&Login> for Ticket {
    fn from(value: &Login) -> Self {
        Self {
            key: digest(&value.key),
            room: value.room.clone(),
        }
    }
}
pub fn auth(db: &Connection, login: &Ticket) -> Result<Option<(String, String, String)>> {
    Ok(db
        .query_row(
            "SELECT a.name,r.name,r.leader FROM accounts a JOIN memberships m ON m.player=a.name JOIN rooms r ON r.name=m.room
        WHERE key_hash=?1 AND r.name=?2",
            params![login.key, login.room],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?)
}

pub fn restore(db: &Connection, room: &str, name: &str) -> Result<Option<Order>> {
    let payload: Option<String> = db
        .query_row(
            "SELECT payload FROM orders WHERE room=? AND player=?",
            [room, name],
            |r| r.get(0),
        )
        .optional()?;
    Ok(payload.map(|p| serde_json::from_str(&p)).transpose()?)
}

pub fn persist(db: &mut Connection, old: &Squad, new: &Squad) -> Result<()> {
    let tx = db.transaction()?;
    for (prev, m) in old.members.iter().zip(&new.members) {
        if m.order == prev.order {
            continue;
        }
        if let Some(o) = &m.order {
            tx.execute(
                "INSERT OR REPLACE INTO orders VALUES(?,?,?)",
                params![new.room, m.name, serde_json::to_string(o)?],
            )?;
        } else {
            tx.execute(
                "DELETE FROM orders WHERE room=? AND player=?",
                [&new.room, &m.name],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn admin_key(db: &Connection) -> Result<String> {
    let key = token("admin");
    ensure!(db.execute(
        "INSERT OR REPLACE INTO management SELECT 1,? WHERE NOT EXISTS(SELECT 1 FROM administrator)",
        [digest(&key)],
    )?==1,"Administrateur déjà configuré");
    Ok(key)
}

pub fn admin(db: &Connection, key: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM management WHERE hash=?)",
        [digest(key)],
        |r| r.get(0),
    )?)
}
