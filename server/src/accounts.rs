use crate::{Shared, db, run};
use anyhow::{Result, bail, ensure};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use mira_protocol::{Access, Credentials};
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

pub async fn create(
    hub: &Shared,
    name: String,
    email: String,
    plain: String,
    reset: bool,
) -> Result<Vec<u8>> {
    let email = address(&email)?;
    let hash = password(plain, None).await?;
    run(hub, move |h| {
        db::save_player(&mut h.db, &name, &email, &hash, reset)
    })
    .await
    .map_err(|_| anyhow::anyhow!("Pseudo invalide ou compte déjà utilisé"))
}

pub async fn authenticate(hub: &Shared, access: Access) -> Result<Option<db::Ticket>> {
    let Credentials {
        register_as,
        email,
        password: plain,
        invite,
    } = match access {
        Access::Legacy(login) => return Ok(Some((&login).into())),
        Access::Player(player) => player,
    };
    let email = address(&email)?;
    throttle(&email)?;
    let code = db::digest(invite.trim());
    let key = if let Some(name) = register_as {
        // Validate the invitation before creating an account when joining immediately.
        if !invite.is_empty() {
            let hash = code.clone();
            ensure!(
                run(hub, move |h| Ok(h.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM rooms WHERE invite_hash=?)",
                    [hash],
                    |r| r.get::<_, bool>(0)
                )?))
                .await?,
                "Invitation incorrecte"
            );
        }
        let key = create(hub, name, email.clone(), plain, false).await?;
        if invite.is_empty() {
            return Ok(None);
        }
        key
    } else {
        let address = email.clone();
        let found = run(hub, move |h| db::player(&h.db, &address)).await?;
        let Some((hash, key)) = found else {
            let _ = password(plain, None).await;
            bail!(INVALID);
        };
        password(plain, Some(hash)).await?;
        key
    };
    ATTEMPTS.lock().unwrap().remove(&email);
    Ok(Some(db::Ticket { key, invite: code }))
}
