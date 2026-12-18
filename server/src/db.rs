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
            PRIMARY KEY(room,player));")?;
    Ok(db)
}

pub fn digest(key: &str) -> Vec<u8> {
    Sha256::digest(key).to_vec()
}

fn token(prefix: &str) -> String {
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
    Ok(code)
}

pub fn rotate_room(db: &Connection, name: &str) -> Result<String> {
    let code = token("join");
    ensure!(
        db.execute(
            "UPDATE rooms SET invite_hash=?2 WHERE name=?1",
            params![name, digest(&code)]
        )? == 1,
        "Espace inconnu"
    );
    Ok(code)
}

pub struct Ticket {
    pub key: Vec<u8>,
    pub invite: Vec<u8>,
}
impl From<&Login> for Ticket {
    fn from(value: &Login) -> Self {
        Self {
            key: digest(&value.key),
            invite: digest(&value.invite),
        }
    }
}
pub fn auth(db: &Connection, login: &Ticket) -> Result<Option<(String, String, String)>> {
    Ok(db
        .query_row(
            "SELECT a.name,r.name,r.leader FROM accounts a CROSS JOIN rooms r
        WHERE key_hash=?1 AND invite_hash=?2",
            params![login.key, login.invite],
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
    db.execute(
        "INSERT OR REPLACE INTO management VALUES(1,?)",
        [digest(&key)],
    )?;
    Ok(key)
}

pub fn admin(db: &Connection, key: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM management WHERE hash=?)",
        [digest(key)],
        |r| r.get(0),
    )?)
}

pub fn save_player(
    db: &mut Connection,
    name: &str,
    email: &str,
    hash: &str,
    reset: bool,
) -> Result<Vec<u8>> {
    validate(name)?;
    let tx = db.transaction()?;
    let key = account(&tx, name, reset)?;
    tx.execute("INSERT INTO players VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET password_hash=excluded.password_hash,email=excluded.email",params![name,email,hash])?;
    tx.commit()?;
    Ok(digest(&key))
}

pub fn player(db: &Connection, email: &str) -> Result<Option<(String, Vec<u8>)>> {
    Ok(db.query_row("SELECT p.password_hash,a.key_hash FROM players p JOIN accounts a USING(name) WHERE p.email=?",[email],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
}
