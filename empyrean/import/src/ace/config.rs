//! What ACE's `Config.js` says of the server to be moved.

use std::path::{Path, PathBuf};

use empyrean_common::brand::ACE_PRODUCT;
use empyrean_common::config_manager::ConfigManager;
use empyrean_common::toml_config::{from_config_js_str, Converted};
use serde::Deserialize;

/// A `Config.js`, read. A relative path in it is from the folder it is in.
#[derive(Debug, Clone)]
pub struct AceConfig {
    /// ACE's folder: the one `Config.js` is in.
    pub folder: PathBuf,
    /// Its settings as Empyrean's, and those Empyrean has no place for.
    pub settings: Converted,
    pub databases: Databases,
    /// Where ACE looks for mods.
    pub mods: PathBuf,
}

/// The newest of ACE's updates of a shard, which ACE runs as it starts.
const LAST_UPDATE: &str = "2025-12-23-00-Fix-Night-Club-Shirt.sql";

impl AceConfig {
    /// Whether this ACE has run all its updates on its shard; none when it doesn't say.
    pub fn is_up_to_date(&self) -> Option<bool> {
        // In a container ACE keeps the list beside its `Config.js`.
        [
            "DatabaseSetupScripts/Updates/Shard/applied_updates.txt",
            "Shard_applied_updates.txt",
        ]
        .iter()
        .find_map(|list| std::fs::read_to_string(self.folder.join(list)).ok())
        .map(|ran| ran.lines().any(|l| l.trim() == LAST_UPDATE))
    }
}

/// The three databases ACE keeps, each with how it is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Databases {
    pub auth: Database,
    pub shard: Database,
    pub world: Database,
}

/// One database, and the MySQL or MariaDB server it is on.
#[derive(Clone, PartialEq, Eq)]
pub struct Database {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub name: String,
}

/// Without the password, so that none gets into a log.
impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}@{}:{}/{}", self.user, self.host, self.port, self.name)
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct File {
    my_sql: MySql,
    server: Server,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Server {
    world_name: Option<String>,
    mods_directory: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct MySql {
    authentication: Option<Connection>,
    shard: Option<Connection>,
    world: Option<Connection>,
}

/// What a section that is there leaves out is as ACE has it: no user and no name.
#[derive(Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Connection {
    host: String,
    port: Port,
    database: String,
    username: String,
    password: String,
}

/// ACE reads a number written as text too.
#[derive(Deserialize)]
#[serde(untagged)]
enum Port {
    Number(u16),
    Text(String),
}

impl Default for Connection {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: Port::Number(3306),
            database: String::new(),
            username: String::new(),
            password: String::new(),
        }
    }
}

impl AceConfig {
    /// Reads `file`.
    ///
    /// # Errors
    /// When it can't be read, or ACE couldn't read it either.
    pub fn read(file: &Path) -> Result<Self, String> {
        let why = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let text = std::fs::read_to_string(file).map_err(|e| why(&e))?;
        let file = std::path::absolute(file).map_err(|e| why(&e))?;
        let folder = file.parent().unwrap_or(&file).to_owned();
        Self::of(&text, folder).map_err(|e| why(&e))
    }

    fn of(text: &str, folder: PathBuf) -> Result<Self, String> {
        let mut settings = from_config_js_str(text).map_err(|e| e.to_string())?;
        let json = ConfigManager::parse_json(text).map_err(|e| e.to_string())?;
        let said: File = serde_json::from_value(json).map_err(|e| e.to_string())?;
        // The retail client keeps its windows under the world's name, so ACE's own stays.
        if said.server.world_name.is_none() {
            settings.config.server.world_name = ACE_PRODUCT.to_owned();
        }
        // It starts in another folder now.
        let dats = &mut settings.config.server.dat_files_directory;
        if !dats.trim().is_empty() {
            *dats = folder.join(&*dats).display().to_string();
        }
        let database = |c: Option<Connection>, name: &str| -> Result<Database, String> {
            let c = c.unwrap_or_else(|| Connection {
                database: name.to_owned(),
                username: "root".to_owned(),
                ..Connection::default()
            });
            let port = match c.port {
                Port::Number(n) => n,
                Port::Text(t) => (t.trim().parse())
                    .map_err(|_| format!("the database port {t:?} is not a number"))?,
            };
            Ok(Database {
                host: c.host,
                port,
                user: c.username,
                password: c.password,
                name: c.database,
            })
        };
        Ok(Self {
            databases: Databases {
                auth: database(said.my_sql.authentication, "ace_auth")?,
                shard: database(said.my_sql.shard, "ace_shard")?,
                world: database(said.my_sql.world, "ace_world")?,
            },
            mods: folder.join(said.server.mods_directory.as_deref().unwrap_or("Mods")),
            settings,
            folder,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_says_where_its_databases_and_mods_are() {
        let text = r#"{
            // ACE allows comments, a comma at the end, and numbers as text.
            "Server": { "WorldName": "Here", "ModsDirectory": "my/plugins", },
            "MySql": {
                "Authentication": { "Host": "db", "Port": "3307", "Database": "a", "Username": "u", "Password": "p" },
                "Shard": { "Database": "s", "Username": "u" },
            },
        }"#;
        let c = AceConfig::of(text, PathBuf::from("ace")).unwrap();
        assert_eq!(c.settings.config.server.world_name, "Here");
        let d = &c.databases;
        assert_eq!(format!("{:?}", d.auth), "u@db:3307/a");
        assert_eq!(d.auth.password, "p");
        assert_eq!(format!("{:?}", d.shard), "u@127.0.0.1:3306/s");
        assert_eq!(format!("{:?}", d.world), "root@127.0.0.1:3306/ace_world");
        assert!(c.mods.ends_with("my/plugins"));
    }
}
