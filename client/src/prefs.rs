use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::{Connection, OptionalExtension};

pub struct Preferences(Connection);
impl Preferences {
    pub fn open() -> Result<Self> {
        let dir = ProjectDirs::from("", "MIRA", "MiraCopilot")
            .context("Dossier utilisateur indisponible")?;
        std::fs::create_dir_all(dir.data_local_dir())?;
        let db = Connection::open(dir.data_local_dir().join("client.db"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS preferences (name TEXT PRIMARY KEY,value TEXT NOT NULL)",
        )?;
        Ok(Self(db))
    }
    pub fn get(&self, key: &str) -> Option<String> {
        self.0
            .query_row("SELECT value FROM preferences WHERE name=?", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }
    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO preferences VALUES(?,?)",
            [key, value],
        )?;
        Ok(())
    }
}
