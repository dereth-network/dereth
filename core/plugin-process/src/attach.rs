//! Plugins that connect of their own accord (a sidecar the player starts): a listener, the
//! endpoint file it is found by, and a package made from each one's manifest for the host to load.

use std::path::{Path, PathBuf};
use std::time::Duration;

use dereth_plugin_api::Value;
use dereth_plugin_package::Package;
use dereth_plugin_remote::{Frame, Hello};

use super::engine::{Attached, ATTACHED_ORIGIN};
use super::owner_only;
use super::transport::Listener;

/// The keys of a manifest a connecting plugin's hello may name.
const MANIFEST_KEYS: &[&str] = &[
    "id",
    "name",
    "version",
    "api",
    "game",
    "description",
    "authors",
    "license",
    "homepage",
    "permissions",
    "capabilities",
    "contexts",
    "net",
];

/// The folder, in a client's settings folder, that holds an endpoint file for each client running
/// ([`endpoint_file_in`]).
pub const ENDPOINTS_DIR_NAME: &str = "plugin-endpoints";

/// Where plugins that connect of their own accord connect: every one that proves the token is let
/// in.
#[derive(Debug)]
pub struct AttachPoint {
    listener: Listener,
    attached: Attached,
    endpoint_file: Option<PathBuf>,
}

impl AttachPoint {
    /// Listen for plugins, and write the endpoint file at `endpoint_file`, readable by this account
    /// alone: the headless client's.
    ///
    /// # Errors
    /// No port, no random source, or the file could not be written.
    pub fn open(endpoint_file: Option<&Path>) -> Result<Self, String> {
        Self::open_as("dereth-headless", endpoint_file)
    }

    /// Listen for plugins as the host `host`, and write the endpoint file at `endpoint_file`,
    /// readable by this account alone.
    ///
    /// # Errors
    /// No port, no random source, or the file could not be written.
    pub fn open_as(host: &str, endpoint_file: Option<&Path>) -> Result<Self, String> {
        let listener = Listener::bind()?;
        if let Some(path) = endpoint_file {
            let text = Value::map()
                .with("endpoint", listener.endpoint())
                .with("token", listener.token())
                .with("host", host)
                .with("pid", i64::from(std::process::id()))
                .to_json();
            owner_only::write_file(path, text.as_bytes())
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(Self {
            listener,
            attached: Attached::default(),
            endpoint_file: endpoint_file.map(Path::to_path_buf),
        })
    }

    /// The endpoint file it wrote.
    #[must_use]
    pub fn endpoint_file(&self) -> Option<&Path> {
        self.endpoint_file.as_deref()
    }

    #[must_use]
    pub fn endpoint(&self) -> &str {
        self.listener.endpoint()
    }

    #[must_use]
    pub fn token(&self) -> &str {
        self.listener.token()
    }

    /// The connections waiting for their packages to load, which the engine takes them from.
    #[must_use]
    pub fn attached(&self) -> Attached {
        self.attached.clone()
    }

    /// A plugin that connected and proved the token, as the package to load for it; `None` when
    /// none is waiting. Its hello is read within `wait`.
    ///
    /// # Errors
    /// The plugin's manifest does not read; it is refused and let go.
    pub fn poll(&self, wait: Duration) -> Option<Result<Package, String>> {
        match self.listener.poll(wait) {
            Ok(Some((link, hello))) => Some(self.admit(link, hello)),
            Ok(None) => None,
            Err(e) => Some(Err(e)),
        }
    }

    /// [`Self::poll`] without waiting: a hello is read as it arrives, at this call or a later one.
    ///
    /// # Errors
    /// As [`Self::poll`].
    pub fn poll_now(&self) -> Option<Result<Package, String>> {
        match self.listener.poll_now() {
            Ok(Some((link, hello))) => Some(self.admit(link, hello)),
            Ok(None) => None,
            Err(e) => Some(Err(e)),
        }
    }

    /// A plugin that proved the token, as the package to load for it, its connection kept for the
    /// engine; refused and let go when its manifest does not read.
    fn admit(&self, mut link: super::Connection, hello: Hello) -> Result<Package, String> {
        let manifest = hello.plugin.clone().unwrap_or_default();
        let id = manifest.get("id").as_str().unwrap_or_default().to_owned();
        let refuse = |link: &mut super::Connection, why: String| {
            let _ = link.send(&Frame::Refused {
                reason: why.clone(),
            });
            link.close();
            Err(why)
        };
        let toml = match manifest_toml(&manifest) {
            Ok(t) => t,
            Err(why) => return refuse(&mut link, why),
        };
        if let Some((mut old, _)) = self.attached.borrow_mut().remove(&id) {
            // A second connection as the same plugin takes the place of the one still waiting.
            let _ = refuse(&mut old, "another connection took its place".to_owned());
        }
        self.attached.borrow_mut().insert(id.clone(), (link, hello));
        Ok(Package {
            origin: format!("{ATTACHED_ORIGIN}{id}"),
            files: [
                ("plugin.toml".to_owned(), toml.into_bytes()),
                (ATTACHED_ENTRY.to_owned(), Vec::new()),
            ]
            .into(),
        })
    }

    /// [`Self::poll`] until a plugin connects, within `wait`.
    ///
    /// # Errors
    /// As [`Self::poll`], or none connected in time.
    pub fn accept(&self, wait: Duration) -> Result<Package, String> {
        let until = std::time::Instant::now() + wait;
        loop {
            if let Some(r) = self.poll(wait) {
                return r;
            }
            if std::time::Instant::now() >= until {
                return Err("no plugin connected in time".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for AttachPoint {
    fn drop(&mut self) {
        if let Some(path) = &self.endpoint_file {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The entry of a package made for a plugin that connected: an empty file the engine never runs.
const ATTACHED_ENTRY: &str = "attached";

/// Where a client whose settings folder is `settings` writes its endpoint file:
/// `plugin-endpoints/<its process id>.json`, in a folder only this account can enter. The files of
/// clients no longer running are removed first: one whose endpoint answers nothing.
///
/// # Errors
/// The folder could not be made.
pub fn endpoint_file_in(settings: &Path) -> std::io::Result<PathBuf> {
    let dir = settings.join(ENDPOINTS_DIR_NAME);
    owner_only::create_dir(&dir)?;
    sweep_stale(&dir);
    Ok(dir.join(format!("{}.json", std::process::id())))
}

/// Remove the endpoint files in `dir` of clients no longer running: each whose endpoint nothing
/// listens at, or which does not read.
fn sweep_stale(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let endpoint = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| Value::from_json(&t).ok())
            .and_then(|v| v.get("endpoint").as_str().map(str::to_owned));
        let live = endpoint
            .as_deref()
            .and_then(super::transport::parse_endpoint)
            .is_some_and(|addr| {
                std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
            });
        if !live {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// A TOML value from a manifest's JSON: a string, a list of strings, or a table of either.
fn toml_value(v: &Value, key: &str) -> Result<String, String> {
    match v {
        Value::Str(_) => Ok(v.to_json()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::List(l) => {
            let items = l
                .iter()
                .map(|e| match e {
                    Value::Str(_) => Ok(e.to_json()),
                    _ => Err(format!("the manifest's {key} is not a list of strings")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("[{}]", items.join(", ")))
        }
        _ => Err(format!("the manifest's {key} is not a string or a list")),
    }
}

/// A manifest's JSON as `plugin.toml`, the package's entry the empty file the engine never runs,
/// and a `[process]` table, so that only the engine for plugins of their own takes it.
fn manifest_toml(m: &Value) -> Result<String, String> {
    let map = m.as_map().ok_or("the hello names no manifest")?;
    if let Some(k) = map.keys().find(|k| !MANIFEST_KEYS.contains(&k.as_str())) {
        return Err(format!(
            "the manifest's key {k:?} is not one a connecting plugin names"
        ));
    }
    let mut top = String::new();
    let mut tables = String::new();
    for (k, v) in map {
        match v {
            Value::Map(t) => {
                tables.push_str(&format!("[{k}]\n"));
                for (tk, tv) in t {
                    tables.push_str(&format!(
                        "{} = {}\n",
                        Value::from(tk.as_str()).to_json(),
                        toml_value(tv, &format!("{k}.{tk}"))?
                    ));
                }
            }
            v => top.push_str(&format!("{k} = {}\n", toml_value(v, k)?)),
        }
    }
    Ok(format!(
        "{top}entry = \"{ATTACHED_ENTRY}\"\n{tables}[process]\ncommand = [\"{ATTACHED_ENTRY}\"]\n"
    ))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a connecting plugin's manifest written as a package's; the remote cases
    //! in the test kit pin the binding).
    use super::manifest_toml;
    use dereth_plugin_api::Value;

    #[test]
    fn a_connecting_plugins_manifest_becomes_a_package_only_the_process_engine_takes() {
        let m = Value::map()
            .with("id", "example.side")
            .with("name", "Side \"car\"")
            .with("version", "1.0.0")
            .with("api", "0.8")
            .with("permissions", Value::map().with("auto.loot", "Loots."));
        let toml = manifest_toml(&m).expect("a manifest");
        assert!(toml.contains("name = \"Side \\\"car\\\"\""), "{toml}");
        assert!(
            toml.contains("[permissions]\n\"auto.loot\" = \"Loots.\""),
            "{toml}"
        );
        assert!(
            toml.ends_with("[process]\ncommand = [\"attached\"]\n"),
            "{toml}"
        );
        assert!(manifest_toml(&m.clone().with("process", Value::map())).is_err());
    }
}
