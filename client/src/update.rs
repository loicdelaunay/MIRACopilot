//! GitHub is the transport. Trust only releases signed by the embedded Ed25519 key.
use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use ring::{digest, signature};
use semver::Version;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::PathBuf,
    time::Duration,
};
use tokio::sync::watch;

const RELEASES: &str = "https://github.com/loicdelaunay/MIRACopilot/releases";
const ASSET: &str = "mira-client-windows-x64.zip";
const LIMIT: u64 = 128 * 1024 * 1024;
#[derive(Clone, PartialEq, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Downloading,
    Current,
    Empty,
    Ready(String, PathBuf),
    Failed(String),
}
impl State {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading)
    }
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Vérification automatique désactivée".into(),
            Self::Checking => "Recherche d’une nouvelle version…".into(),
            Self::Downloading => "Téléchargement et vérification…".into(),
            Self::Current => "Version à jour".into(),
            Self::Empty => "Aucune version stable publiée".into(),
            Self::Ready(v, _) => format!("Version {v} installée • active au prochain démarrage"),
            Self::Failed(message) => message.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    sha256: BTreeMap<String, String>,
}

fn public_key() -> Result<[u8; 32]> {
    let hex = include_str!("update-key.hex").trim();
    ensure!(hex.is_ascii() && hex.len() == 64, "Clé publique invalide");
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)?;
    }
    Ok(out)
}

fn verified(
    bytes: &[u8],
    sig: &[u8],
    key: &[u8],
    current: &str,
) -> Result<Option<(Version, String)>> {
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(bytes, sig)
        .map_err(|_| anyhow::anyhow!("Signature de mise à jour invalide"))?;
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    let v = Version::parse(&manifest.version)?;
    ensure!(v.pre.is_empty() && v.build.is_empty(), "Version instable");
    if v <= Version::parse(current)? {
        return Ok(None);
    }
    Ok(Some((
        v,
        manifest
            .sha256
            .get(ASSET)
            .context("Archive Windows manquante")?
            .clone(),
    )))
}

fn fetch(client: &Client, path: &str, max: u64) -> Result<Option<Vec<u8>>> {
    let response = client
        .get(format!("{RELEASES}/{path}"))
        .send()
        .context("GitHub indisponible")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    response
        .error_for_status()
        .context("Échec du téléchargement")?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= max, "Fichier trop volumineux");
    Ok(Some(bytes))
}

fn extract(archive: Vec<u8>, expected: &str, dest: &std::path::Path) -> Result<()> {
    let digest = digest::digest(&digest::SHA256, &archive);
    let actual: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(actual == expected, "Empreinte SHA-256 incorrecte");
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))?;
    let file = zip.by_name("mira-client.exe")?;
    let size = file.size();
    ensure!(
        file.is_file() && size > 0 && size <= LIMIT,
        "Exécutable invalide"
    );
    let mut target = fs::File::create_new(dest)?;
    ensure!(
        std::io::copy(&mut file.take(LIMIT + 1), &mut target)? == size,
        "Archive tronquée"
    );
    target.sync_all()?;
    Ok(())
}

fn install(tx: &watch::Sender<State>) -> Result<State> {
    ensure!(cfg!(windows), "Windows requis");
    let client = Client::builder()
        .https_only(true)
        .user_agent("MIRA-Copilot-Updater")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(90))
        .build()?;
    let Some(bytes) = fetch(&client, "latest/download/update.json", 16384)? else {
        return Ok(State::Empty);
    };
    let sig =
        fetch(&client, "latest/download/update.json.sig", 64)?.context("Signature introuvable")?;
    let Some((version, hash)) = verified(&bytes, &sig, &public_key()?, mira_protocol::VERSION)?
    else {
        return Ok(State::Current);
    };
    tx.send_replace(State::Downloading);
    let archive = fetch(&client, &format!("download/v{version}/{ASSET}"), LIMIT)?
        .context("Version introuvable")?;
    let path = std::env::current_exe()?.canonicalize()?;
    let parent = path.parent().context("Chemin inconnu")?;
    let stage = tempfile::tempdir_in(parent)
        .context("Dossier d’installation non accessible en écriture")?;
    let next = stage.path().join("mira-client.exe");
    extract(archive, &hash, &next)?;
    let backup = stage.path().join("previous.exe");
    fs::copy(&path, &backup)?;
    if let Err(e) = self_replace::self_replace(&next) {
        if !path.exists() && fs::rename(&backup, &path).is_err() {
            let recovery = stage.keep();
            anyhow::bail!("Restauration manuelle depuis {}", recovery.display());
        }
        return Err(e).context("Installation impossible, vérifiez les permissions");
    }
    Ok(State::Ready(version.to_string(), path))
}

pub fn start(rt: &tokio::runtime::Handle) -> watch::Receiver<State> {
    let (tx, rx) = watch::channel(State::Checking);
    rt.spawn_blocking(move || {
        let result = install(&tx).unwrap_or_else(|e| State::Failed(e.to_string()));
        tx.send_replace(result);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signatures_and_versions() {
        let key = signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        use signature::KeyPair;
        let pk = key.public_key().as_ref();
        assert_ne!(pk, public_key().unwrap());
        for v in ["0.1.9", "0.1.10", "0.1.11", "0.2.0-beta.1"] {
            let data =
                serde_json::to_vec(&serde_json::json!({"version":v,"sha256":{(ASSET):"demo"}}))
                    .unwrap();
            let sig = key.sign(&data);
            assert!(verified(b"tampered", sig.as_ref(), pk, "0.1.0").is_err());
            assert!(verified(&data, sig.as_ref(), &public_key().unwrap(), "0.1.0").is_err());
            let check = verified(&data, sig.as_ref(), pk, "0.1.10");
            if v.contains("beta") {
                assert!(check.is_err());
            } else {
                assert_eq!(check.unwrap().is_some(), v == "0.1.11");
            }
        }
    }
    #[test]
    fn only_verified_executable_is_extracted() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("new.exe");
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["mira-client.exe", "../unexpected.txt"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"sample").unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        assert!(extract(bytes.clone(), "invalid", &dest).is_err());
        assert!(!dest.exists());
        let hash: String = digest::digest(&digest::SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        extract(bytes, &hash, &dest).unwrap();
        assert_eq!(fs::read(dest).unwrap(), b"sample");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
