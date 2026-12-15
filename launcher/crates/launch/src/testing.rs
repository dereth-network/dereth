//! Synthetic dats and installs, and one world list's answers, for tests in this crate and the ones
//! above it.

use std::path::Path;

use crate::datset::{DatRole, Iterations};

pub use crate::dat::testdat::{build as dat_bytes, eor as eor_dat_bytes};

/// Write a Classic pair, `portal.dat` and `cell.dat`, with the given iterations.
pub fn write_classic_set(dir: &Path, portal: u32, cell: u32) {
    std::fs::create_dir_all(dir).expect("create the test folder");
    std::fs::write(
        dir.join("portal.dat"),
        crate::dat::testdat::pre_tod(false, portal),
    )
    .expect("write a test dat");
    std::fs::write(
        dir.join("cell.dat"),
        crate::dat::testdat::pre_tod(true, cell),
    )
    .expect("write a test dat");
}

/// Write a folder of the four dats with the given iteration counts. Missing counts are missing files.
pub fn write_dat_set(dir: &Path, it: Iterations) {
    std::fs::create_dir_all(dir).expect("create the test folder");
    for (role, set, sub) in [
        (DatRole::Portal, 1, 0),
        (DatRole::Cell, 2, 1),
        (DatRole::Local, 3, 1),
        (DatRole::Highres, 1, 0x6946_6948),
    ] {
        if let Some(n) = it.get(role) {
            std::fs::write(
                dir.join(role.file_name()),
                crate::dat::testdat::eor(set, sub, n),
            )
            .expect("write a test dat");
        }
    }
}

/// Write a folder of Asheron's Call 2's four data files with the given iteration counts, each a
/// container in the game's own layout ([`crate::auberean::LAYOUT`]) written by the shared
/// container's writer, its list holding the iterations 1 to its count. Missing counts are missing
/// files.
pub fn write_auberean_set(dir: &Path, it: Iterations) {
    for (role, name, set, subset) in [
        (DatRole::Portal, "portal.dat", 1, 0),
        (DatRole::Cell, "cell_1.dat", 2, 1),
        (DatRole::Local, "local_English.dat", 3, 0x8000_0001),
        (DatRole::Highres, "highres.dat", 1, 0x6946_6948),
    ] {
        if let Some(n) = it.get(role) {
            write_auberean_file(dir, name, set, subset, n);
        }
    }
}

/// Write one of Asheron's Call 2's data files at `dir/name`, its header saying `set` and `subset`,
/// with the iterations 1 to `n` in its list.
pub fn write_auberean_file(dir: &Path, name: &str, set: u32, subset: u32, n: u32) {
    std::fs::create_dir_all(dir).expect("create the test folder");
    let info = dereth_dat::DiskFileInfo {
        magic: 0x5442,
        block_size: 0x400,
        file_size: 0x400 + 0x400 * 16,
        data_set: set,
        data_subset: subset,
        free_head: 0,
        free_tail: 0,
        free_count: 0,
        btree_root: 0,
        young_lru: 0,
        old_lru: 0,
        use_lru: false,
        master_map_id: 0,
        eng_pack_vnum: 104,
        game_pack_vnum: 3,
        version_major: [0; 16],
        version_minor: 0x2E01,
    };
    let mut w = dereth_dat::DatWriter::create_as(&dir.join(name), &crate::auberean::LAYOUT, &info)
        .expect("create a test data file");
    let list = dereth_dat::iteration::encode(&(1..=n).collect::<Vec<_>>());
    w.save(dereth_dat::ITERATION_LIST, &list, 1, 0, 0)
        .expect("write its iterations");
}

/// One world list as every launcher reads it: what its sources answer, and the worlds a launcher
/// shows from those answers. Each launcher's own test reads it through that launcher and compares
/// what it shows with [`from_the_hub`] and [`from_the_community`].
pub mod world_list {
    use crate::serverlist::{COMMUNITY_LIST_URL, HUB_LIST_URL};
    use crate::world::{Emulator, World};

    /// When the list is read, in seconds since the epoch: 2026-10-11T18:00:00Z.
    pub const READ_AT: u64 = 1_791_741_600;

    /// The hub's list, one page: two ACE worlds whose heartbeats say they are up (twelve on) and
    /// starting (none on), a world the launcher's table knows by its list id, whose heartbeat
    /// says it is down, and an Empyrean world linked to the hub, up (three on), which the hub
    /// names a WebSocket endpoint and a status document for, and which told the hub, when it
    /// asked, that it plays Infiltration. One ACE world's row names a plain `ws://` endpoint on
    /// another machine, which no launcher follows. Every heartbeat, and the answer, counts until
    /// 2099.
    #[must_use]
    pub fn hub_page() -> String {
        let row = |name: &str,
                   family: &str,
                   address: &str,
                   port: u16,
                   id: &str,
                   state: &str,
                   players: Option<u32>| {
            serde_json::json!({
                "slug": crate::serverlist::slug_for(name), "name": name, "isDemo": false,
                "emulator": {"family": family},
                "endpoint": {"mode": "manual", "address": address, "port": port},
                "provenance": {"externalId": id, "legacyType": "PvE"},
                "status": {"state": state, "playersOnline": players,
                           "source": "server-heartbeat", "expiresAt": "2099-01-01T00:00:00.000Z"},
            })
        };
        let mut frostfell = row(
            "Frostfell",
            "ACE",
            "192.0.2.11",
            9010,
            "6b1f8d6e-0c55-4c1a-9d0e-31a2c7d0a002",
            "maintenance",
            Some(0),
        );
        frostfell["websocketUrl"] = serde_json::json!("ws://192.0.2.11:9180/");
        let mut ironwood = row(
            "Ironwood",
            "Empyrean",
            "192.0.2.13",
            9060,
            "6b1f8d6e-0c55-4c1a-9d0e-31a2c7d0a004",
            "online",
            Some(3),
        );
        ironwood["websocketUrl"] = serde_json::json!(IRONWOOD_WEBSOCKET);
        ironwood["statusUrl"] = serde_json::json!(IRONWOOD_STATUS);
        ironwood["statusPing"] = serde_json::json!({
            "state": "open", "playersOnline": 3, "era": "infiltration", "eraFeatures": "1:0000ff",
            "software": "Empyrean", "version": "0.3.7", "name": "Ironwood",
            "askedAt": "2098-12-31T23:57:00.000Z", "expiresAt": "2099-01-01T00:00:00.000Z"});
        serde_json::json!({"data": [
            row("Coldeve", "ACE", "192.0.2.10", 9000, "6b1f8d6e-0c55-4c1a-9d0e-31a2c7d0a001", "online", Some(12)),
            frostfell,
            row("Seedsow", "GDL", "192.0.2.12", 9050, "394C58D0-885D-466B-B17F-D7E0B96FE3E2", "offline", None),
            ironwood,
        ], "nextOffset": null})
        .to_string()
    }

    /// The WebSocket endpoint the hub names for Ironwood, the world linked to it.
    pub const IRONWOOD_WEBSOCKET: &str = "wss://ironwood.example.org/ws";

    /// Ironwood's status document, as the hub names it.
    pub const IRONWOOD_STATUS: &str = "https://ironwood.example.org/status";

    /// The community's own list: a plain ACE world, and the world the launcher's table knows.
    pub const COMMUNITY: &str = r"<?xml version='1.0' encoding='utf-8'?>
<ArrayOfServerItem>
  <ServerItem>
    <id>9d17ce44-7db5-40c1-b7bb-a01c9de21d00</id><name>AChard</name>
    <description>ACE EOR PVP</description><emu>ACE</emu>
    <server_host>192.0.2.20</server_host><server_port>9000</server_port>
    <type>PvP</type><status>Stable</status>
  </ServerItem>
  <ServerItem>
    <id>394C58D0-885D-466B-B17F-D7E0B96FE3E2</id><name>Seedsow</name><emu>GDL</emu>
    <server_host>192.0.2.12</server_host><server_port>9050</server_port>
  </ServerItem>
</ArrayOfServerItem>";

    /// What fetching `url` brings: the hub's page when `hub_answers`, else a failure; the
    /// community's list; and nothing from anywhere else.
    pub fn fetch(
        hub_answers: bool,
    ) -> impl FnMut(&str) -> Result<Vec<u8>, String> + Send + 'static {
        move |url: &str| {
            if url.starts_with(HUB_LIST_URL) {
                if hub_answers {
                    Ok(hub_page().into_bytes())
                } else {
                    Err(format!("{url}: HTTP 502"))
                }
            } else if url == COMMUNITY_LIST_URL {
                Ok(COMMUNITY.as_bytes().to_vec())
            } else {
                Err(format!("{url}: not found"))
            }
        }
    }

    /// A world as a launcher shows it, in brief: its key, its name, the server software it runs, the
    /// era it plays (none: the end of retail), the address it is reached at, how many are on, and
    /// the WebSocket endpoint a browser reaches it at directly (none: through the relay).
    pub type Summary = (
        String,
        String,
        Emulator,
        Option<String>,
        Option<String>,
        Option<u32>,
        Option<String>,
    );

    /// `w` in brief.
    #[must_use]
    pub fn summary(w: &World) -> Summary {
        (
            w.slug.clone(),
            w.name.clone(),
            w.emulator,
            w.era.clone(),
            w.endpoint
                .as_ref()
                .map(|e| format!("{}:{}", e.address, e.port)),
            w.players,
            w.websocket_url.clone(),
        )
    }

    fn of(
        slug: &str,
        name: &str,
        emulator: Emulator,
        era: Option<&str>,
        address: &str,
        players: Option<u32>,
    ) -> Summary {
        (
            slug.to_owned(),
            name.to_owned(),
            emulator,
            era.map(str::to_owned),
            Some(address.to_owned()),
            players,
            None,
        )
    }

    /// The worlds a launcher shows from the hub's list, with how many are on as the hub has it,
    /// and the era the Empyrean world told the hub it plays.
    #[must_use]
    pub fn from_the_hub() -> Vec<Summary> {
        vec![
            of(
                "coldeve",
                "Coldeve",
                Emulator::Ace,
                None,
                "192.0.2.10:9000",
                Some(12),
            ),
            of(
                "frostfell",
                "Frostfell",
                Emulator::Ace,
                None,
                "192.0.2.11:9010",
                Some(0),
            ),
            of(
                "seedsow",
                "Seedsow",
                Emulator::Gdle,
                Some("infiltration"),
                "192.0.2.12:9050",
                None,
            ),
            reached(
                IRONWOOD_WEBSOCKET,
                of(
                    "ironwood",
                    "Ironwood",
                    Emulator::Empyrean,
                    Some("infiltration"),
                    "192.0.2.13:9060",
                    Some(3),
                ),
            ),
        ]
    }

    /// `s`, reached directly at the WebSocket endpoint `websocket`.
    fn reached(websocket: &str, s: Summary) -> Summary {
        let (slug, name, emulator, era, address, players, _) = s;
        let websocket = Some(websocket.to_owned());
        (slug, name, emulator, era, address, players, websocket)
    }

    /// The worlds a launcher shows from the community's list, when the hub does not answer.
    #[must_use]
    pub fn from_the_community() -> Vec<Summary> {
        vec![
            of(
                "achard",
                "AChard",
                Emulator::Ace,
                None,
                "192.0.2.20:9000",
                None,
            ),
            of(
                "seedsow",
                "Seedsow",
                Emulator::Gdle,
                Some("infiltration"),
                "192.0.2.12:9050",
                None,
            ),
        ]
    }
}

/// A plugin's zip: `uses` is its manifest's tail (its permissions and web domains).
#[must_use]
pub fn plugin_zip(id: &str, version: &str, api: &str, uses: &str) -> Vec<u8> {
    let manifest = format!(
        "id = \"{id}\"\nname = \"Meter\"\nversion = \"{version}\"\napi = \"{api}\"\n{uses}"
    );
    dereth_plugin_package::Package {
        origin: String::new(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), b"print(1)".to_vec()),
        ]
        .into(),
    }
    .to_zip()
}

/// A source's `plugins.json` listing `zips`, each at `<id>.zip` beside the list.
#[must_use]
pub fn plugin_list(zips: &[&[u8]]) -> Vec<u8> {
    use dereth_plugin_package::catalog::{Catalog, Entry};
    let mut c = Catalog::default();
    for z in zips {
        let probe = Entry::for_zip(z, "x.zip", "", "").expect("a plugin's zip");
        let e = Entry::for_zip(z, &format!("{}.zip", probe.id), "Notes.", "2026-10-26")
            .expect("a plugin's zip");
        c.put(e);
    }
    c.to_json().into_bytes()
}

/// [`plugin_list`], including the lists at `include`.
#[must_use]
pub fn plugin_list_including(zips: &[&[u8]], include: &[&str]) -> Vec<u8> {
    let mut c = dereth_plugin_package::catalog::Catalog::parse(&plugin_list(zips))
        .expect("a list")
        .catalog;
    c.include = include.iter().map(|s| (*s).to_owned()).collect();
    c.to_json().into_bytes()
}

/// A packed art pack holding only its manifest, which names `id` and `version` (and `id` as its
/// name).
#[must_use]
pub fn art_pack(id: &str, version: &str) -> Vec<u8> {
    let manifest =
        format!("[pack]\nname = \"{id}\"\nformat = 1\nid = \"{id}\"\nversion = \"{version}\"\n");
    let files =
        std::collections::BTreeMap::from([("manifest.toml".to_owned(), manifest.into_bytes())]);
    dereth_assets::packed_art::pack_files(id, &format!("hash-{id}-{version}"), &files)
        .expect("a packed pack")
}

/// A source's `art.json` listing `packs` (each a packed file), each at `<id>.dat` beside the list.
#[must_use]
pub fn art_list(packs: &[&[u8]]) -> Vec<u8> {
    use dereth_art_catalog::{Catalog, Entry};
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "dereth-art-list-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("a test folder");
    let mut c = Catalog {
        name: String::new(),
        packs: Vec::new(),
    };
    for (i, bytes) in packs.iter().enumerate() {
        let path = dir.join(format!("{i}.dat"));
        std::fs::write(&path, bytes).expect("a test pack");
        let packed = dereth_assets::packed_art::read_manifest(&path).expect("a packed pack");
        let id = dereth_assets::art_pack::ArtPackManifest::parse(&packed.manifest)
            .expect("its manifest")
            .about
            .id;
        let sha = dereth_plugin_package::catalog::sha256_hex(bytes);
        let e = Entry::for_packed(
            &packed,
            &dereth_assets::art_pack::About::default(),
            &format!("{id}.dat"),
            bytes.len() as u64,
            &sha,
            "Notes.",
            "2026-11-08",
        )
        .expect("an entry");
        c.packs.push(e);
    }
    let _ = std::fs::remove_dir_all(&dir);
    c.to_json().into_bytes()
}

/// Write a plugin's folder at `dir`, as an author keeps it on disk: its `plugin.toml`, for this
/// client's API version, and its script.
pub fn write_plugin_folder(dir: &Path, id: &str, name: &str, version: &str) {
    std::fs::create_dir_all(dir).expect("create the plugin's folder");
    let manifest = format!(
        "id = \"{id}\"\nname = \"{name}\"\nversion = \"{version}\"\napi = \"{}\"\nentry = \"main.lua\"\ndescription = \"Says hi\"\n",
        dereth_plugin_api::ApiVersion::CURRENT
    );
    std::fs::write(dir.join("plugin.toml"), manifest).expect("write its manifest");
    std::fs::write(dir.join("main.lua"), "print(\"hi\")\n").expect("write its script");
}

/// A player's state that doesn't list the worlds the launcher knows of its own: a test that reads a
/// list whole wants the list it gave, and those worlds are real servers.
#[must_use]
pub fn without_built_in_worlds() -> crate::state::LauncherState {
    crate::state::LauncherState {
        hide_built_in_worlds: true,
        ..crate::state::LauncherState::default()
    }
}
