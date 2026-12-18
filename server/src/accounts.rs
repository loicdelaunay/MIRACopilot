use crate::{Shared, db, run};
use anyhow::{Result, bail, ensure};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rusqlite::OptionalExtension;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

static WORK: Semaphore = Semaphore::const_new(4);
static ATTEMPTS: LazyLock<Mutex<HashMap<String, (Instant, u8)>>> = LazyLock::new(Default::default);
const INVALID: &str = "E-mail ou mot de passe incorrect";

fn throttle(email: &str) -> Result<()> {
    let mut requests = ATTEMPTS.lock().unwrap();
    requests.retain(|_, (since, _)| since.elapsed() < Duration::from_secs(60));
    ensure!(requests.len() < 4096, "Serveur occupé");
    let (_, n) = requests
        .entry(email.to_owned())
        .or_insert((Instant::now(), 0));
    ensure!(*n < 8, "Trop de tentatives. Réessayez dans une minute.");
    *n += 1;
    Ok(())
}

pub fn address(input: &str) -> Result<String> {
    let email = input.trim().to_ascii_lowercase();
    let (left, right) = email.split_once('@').unwrap_or_default();
    ensure!(email.len()<=254 && email.is_ascii() && !left.is_empty() && left.len()<=64 &&
        !email.chars().any(|c|c.is_control() || c.is_whitespace()) &&
        !right.contains('@') && right.contains('.') && right.split('.').all(|s|!s.is_empty() && s.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'-')),
        "Adresse e-mail invalide");
    Ok(email)
}

// Do expensive password work outside the SQLite/room lock and cap concurrent memory usage.
async fn password(value: String, stored: Option<String>) -> Result<String> {
    ensure!(
        (12..=256).contains(&value.chars().count()),
        "Le mot de passe doit contenir 12 à 256 caractères"
    );
    let permit = WORK
        .try_acquire()
        .map_err(|_| anyhow::anyhow!("Serveur occupé, réessayez"))?;
    tokio::task::spawn_blocking(move || {
        let _hold = permit;
        if let Some(hash) = stored {
            let parsed = PasswordHash::new(&hash).map_err(|_| anyhow::anyhow!(INVALID))?;
            Argon2::default()
                .verify_password(value.as_bytes(), &parsed)
                .map_err(|_| anyhow::anyhow!(INVALID))?;
            return Ok(hash);
        }
        let salt = SaltString::encode_b64(&rand::random::<[u8; 16]>()).unwrap();
        Argon2::default()
            .hash_password(value.as_bytes(), &salt)
            .map(|p| p.to_string())
            .map_err(|_| anyhow::anyhow!("Hachage impossible"))
    })
    .await?
}

pub async fn authenticate(
    hub: &Shared,
    bootstrap: Option<String>,
    email: String,
    plain: String,
) -> Result<String> {
    let email = address(&email)?;
    throttle(&email)?;
    let address = email.clone();
    let check = bootstrap.clone();
    let stored = run(hub, move |h| {
        if let Some(key) = check {
            ensure!(
                db::admin(&h.db, &key)?,
                "Clé d’initialisation incorrecte ou déjà utilisée"
            );
            Ok(None)
        } else {
            Ok(h.db
                .query_row(
                    "SELECT password FROM administrator WHERE email=?",
                    [address],
                    |r| r.get::<_, String>(0),
                )
                .optional()?)
        }
    })
    .await?;
    let missing = stored.is_none() && bootstrap.is_none();
    let hash = password(plain, stored).await?;
    if missing {
        bail!(INVALID)
    }
    ATTEMPTS.lock().unwrap().remove(&email);
    run(hub, move |h| {
        let tx = h.db.transaction()?;
        if let Some(key) = bootstrap {
            ensure!(
                tx.execute("DELETE FROM management WHERE hash=?", [db::digest(&key)])? == 1,
                "Clé déjà utilisée"
            );
            tx.execute("INSERT INTO administrator VALUES(1,?,?)", [email, hash])?;
        }
        let session = db::token("session");
        tx.execute("DELETE FROM sessions WHERE expires<=unixepoch()", [])?;
        tx.execute(
            "INSERT INTO sessions VALUES(?,unixepoch()+28800)",
            [db::digest(&session)],
        )?;
        tx.commit()?;
        Ok(session)
    })
    .await
}
