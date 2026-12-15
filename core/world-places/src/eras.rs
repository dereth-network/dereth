//! Where each era's public world database is published, and how a copy of it is named in a cache.
//!
//! Every era is a layer of the world a Dereth server hosts, `empyrean-world`
//! (`dereth-network/empyrean-world`) for the three AC1 eras and `empyrean-world-newdereth` for New
//! Dereth: the world SQL its newest release's manifest names for the layer, zipped
//! ([`Form::Layer`]).
//!
//! | Era | Layer | Until a release zips its world SQL |
//! |---|---|---|
//! | end of retail | `2014-05-may-patch`, its checkpoint | the dump it is converted from: ACE's world database with its patches (`ACEmulator/ACE-World-16PY-Patches`), pinned with the SHA-256 of its zip |
//! | Infiltration | `2005-02-infiltration`, its checkpoint | ACE's February 2005 world database (`ACEmulator/ACE-World-16PY`), pinned the same way |
//! | Launch | `base` | the base layer's world SQL (`base.world.sql`) in one `empyrean-world` release, pinned with the SHA-256 of the SQL |
//! | New Dereth | `2026-12-emergence`, Emergence, its own world's written layer | the layer's world SQL (`2026-12-emergence.world.sql`) in one `empyrean-world-newdereth` release, pinned with the SHA-256 of the SQL |
//!
//! A copy is kept as one file per release: a layer's zip as it came, `<asset prefix><tag>.sql.zip`,
//! the release being the one holding it; the dumps' SQL under its own name, so a cache a server's
//! import tool keeps holds the same files under the same names; a layer's unzipped SQL as
//! `<asset prefix><tag>.sql`.

use dereth_primitives::EraId;

/// What a release carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// A zip holding the dump, `<asset prefix><tag>.sql.zip`.
    SqlZip,
    /// The SQL itself, the release's asset [`EraDatabase::asset`].
    Sql,
    /// A zip holding a built world and the SQL it was built from (`world.sql`), named
    /// `<asset prefix><anything>.zip` beside a `-source.zip`.
    BuiltWorld,
    /// A layer of a world released in layers ([`EraDatabase::layer`]): its world SQL zipped, where
    /// the newest release's `manifest.json` names it; until a release zips it, the database
    /// [`EraDatabase::fallback`] names.
    Layer,
}

/// One era's public world database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EraDatabase {
    pub era: EraId,
    /// The GitHub repository whose releases carry it.
    pub repository: &'static str,
    pub asset_prefix: &'static str,
    /// The release used; empty for the newest.
    pub tag: &'static str,
    /// The SHA-256 of the pinned release's asset (its zip, or its SQL), lowercase hex; empty for
    /// the newest.
    pub sha256: &'static str,
    pub form: Form,
    /// The release's asset that is the SQL, for a [`Form::Sql`] database; empty for the others.
    pub asset: &'static str,
    /// The layer, for a [`Form::Layer`] database; empty for the others.
    pub layer: &'static str,
    /// What a [`Form::Layer`] database reads while the world's releases don't zip the layer's
    /// world SQL.
    pub fallback: Option<&'static EraDatabase>,
}

/// The end of retail's checkpoint dump, pinned: what the era reads until `empyrean-world` zips its
/// checkpoint's world SQL.
pub const EOR_DUMP: EraDatabase = EraDatabase {
    era: EraId::Eor,
    repository: "ACEmulator/ACE-World-16PY-Patches",
    asset_prefix: "ACE-World-Database-",
    tag: "v0.9.296",
    sha256: "e56c594197b03a96963b14e3db61ad205d47f63a69d0c1c72e9bef78878f180c",
    form: Form::SqlZip,
    asset: "",
    layer: "",
    fallback: None,
};

/// Infiltration's checkpoint dump, pinned the same way.
pub const INFILTRATION_DUMP: EraDatabase = EraDatabase {
    era: EraId::Infiltration,
    repository: "ACEmulator/ACE-World-16PY",
    asset_prefix: "ACE-World-16PY-db-",
    tag: "v0.8.8",
    sha256: "bbd0396e4382c555388d89e2f341fd79cf3647e78a9ef34e5f8717ddd3d9cb49",
    form: Form::SqlZip,
    asset: "",
    layer: "",
    fallback: None,
};

/// The base's world SQL in one `empyrean-world` release, unzipped: what Launch reads until a
/// release zips it.
pub const LAUNCH_SQL: EraDatabase = EraDatabase {
    era: EraId::Launch,
    repository: "dereth-network/empyrean-world",
    asset_prefix: "empyrean-world-base-",
    tag: "v0.1.1",
    sha256: "3fc00aabd12237aa904d641da839bc1dc98625091a42714504b5aa896da5c32b",
    form: Form::Sql,
    asset: "base.world.sql",
    layer: "",
    fallback: None,
};

/// A layer of `empyrean-world`, read through its newest release's manifest.
const fn layer_of(
    era: EraId,
    asset_prefix: &'static str,
    layer: &'static str,
    fallback: &'static EraDatabase,
) -> EraDatabase {
    layer_in(
        "dereth-network/empyrean-world",
        era,
        asset_prefix,
        layer,
        fallback,
    )
}

/// A layer of the world released in `repository`, read through its newest release's manifest.
const fn layer_in(
    repository: &'static str,
    era: EraId,
    asset_prefix: &'static str,
    layer: &'static str,
    fallback: &'static EraDatabase,
) -> EraDatabase {
    EraDatabase {
        era,
        repository,
        asset_prefix,
        tag: "",
        sha256: "",
        form: Form::Layer,
        asset: "",
        layer,
        fallback: Some(fallback),
    }
}

/// The end of retail, the May 2014 patch: `empyrean-world`'s checkpoint.
pub const EOR: EraDatabase = layer_of(
    EraId::Eor,
    "empyrean-world-2014-05-may-patch-",
    "2014-05-may-patch",
    &EOR_DUMP,
);

/// February 2005, the Infiltration patch: `empyrean-world`'s checkpoint.
pub const INFILTRATION: EraDatabase = layer_of(
    EraId::Infiltration,
    "empyrean-world-2005-02-infiltration-",
    "2005-02-infiltration",
    &INFILTRATION_DUMP,
);

/// November 1999, the launch: `empyrean-world`'s base.
pub const LAUNCH: EraDatabase =
    layer_of(EraId::Launch, "empyrean-world-base-", "base", &LAUNCH_SQL);

/// Emergence's world SQL in one `empyrean-world-newdereth` release, unzipped: what New Dereth
/// reads until a release zips it.
pub const NEW_DERETH_SQL: EraDatabase = EraDatabase {
    era: EraId::NewDereth,
    repository: "dereth-network/empyrean-world-newdereth",
    asset_prefix: "empyrean-world-newdereth-2026-12-emergence-",
    tag: "v0.1.5",
    sha256: "fc579488592c9a10d923a1f88f61d9671a76822cc86e5d6221b5050347a4e59a",
    form: Form::Sql,
    asset: "2026-12-emergence.world.sql",
    layer: "",
    fallback: None,
};

/// New Dereth, Emergence: `empyrean-world-newdereth`'s written layer.
pub const NEW_DERETH: EraDatabase = layer_in(
    "dereth-network/empyrean-world-newdereth",
    EraId::NewDereth,
    "empyrean-world-newdereth-2026-12-emergence-",
    "2026-12-emergence",
    &NEW_DERETH_SQL,
);

/// Every era's database.
pub const ALL: [EraDatabase; 4] = [LAUNCH, INFILTRATION, EOR, NEW_DERETH];

impl EraDatabase {
    /// The database of `era`.
    #[must_use]
    pub const fn of(era: EraId) -> &'static Self {
        match era {
            EraId::Launch => &LAUNCH,
            EraId::Infiltration => &INFILTRATION,
            EraId::Eor => &EOR,
            EraId::NewDereth => &NEW_DERETH,
        }
    }

    /// Whether one release is pinned.
    #[must_use]
    pub const fn pinned(&self) -> bool {
        !self.tag.is_empty()
    }

    /// The pinned release's zip: `<prefix><tag>.sql.zip`.
    #[must_use]
    pub fn zip_name(&self, tag: &str) -> String {
        format!("{}{tag}.sql.zip", self.asset_prefix)
    }

    /// The download address of the pinned release's asset: its zip, or its SQL.
    #[must_use]
    pub fn download_url(&self, tag: &str) -> String {
        let asset = match self.form {
            Form::Sql => self.asset.to_owned(),
            _ => self.zip_name(tag),
        };
        self.asset_url(tag, &asset)
    }

    /// The download address of release `tag`'s asset `asset`.
    #[must_use]
    pub fn asset_url(&self, tag: &str, asset: &str) -> String {
        format!(
            "https://github.com/{}/releases/download/{tag}/{asset}",
            self.repository
        )
    }

    /// The world's own name, its repository's: what its manifests say they are of.
    #[must_use]
    pub fn world(&self) -> &'static str {
        self.repository
            .rsplit_once('/')
            .map_or(self.repository, |(_, name)| name)
    }

    /// The name a copy of release `tag` is kept under: its layer's zip as it came for a
    /// [`Form::Layer`] database, its SQL ([`Self::sql_name`]) for the others.
    #[must_use]
    pub fn kept_file(&self, tag: &str) -> String {
        match self.form {
            Form::Layer => format!("{}{tag}.sql.zip", self.asset_prefix),
            _ => self.sql_name(tag),
        }
    }

    /// The copy of this database a folder holding the files `names` keeps: the pinned release's;
    /// for one following its newest release, the newest kept, else its fallback's.
    #[must_use]
    pub fn kept_name<'a>(&self, names: impl Iterator<Item = &'a str> + Clone) -> Option<String> {
        if self.pinned() {
            let name = self.sql_name(self.tag);
            return names.clone().any(|n| n == name).then_some(name);
        }
        let numbers = |tag: &str| -> Vec<u64> {
            tag.trim_start_matches('v')
                .split('.')
                .map(|n| n.parse().unwrap_or(0))
                .collect()
        };
        names
            .clone()
            .filter_map(|n| {
                let end = match self.form {
                    Form::Layer => ".sql.zip",
                    _ => ".sql",
                };
                let tag = n.strip_prefix(self.asset_prefix)?.strip_suffix(end)?;
                tag.starts_with('v').then(|| (numbers(tag), n.to_owned()))
            })
            .max()
            .map(|(_, n)| n)
            .or_else(|| self.fallback.and_then(|f| f.kept_name(names)))
    }

    /// The address of the release list's newest release.
    #[must_use]
    pub fn latest_url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/releases/latest",
            self.repository
        )
    }

    /// Whether the asset named `name` is this database's zip, or its SQL.
    #[must_use]
    pub fn is_world_asset(&self, name: &str, tag: &str) -> bool {
        match self.form {
            Form::SqlZip => name == self.zip_name(tag),
            Form::Sql => name == self.asset,
            Form::Layer => false,
            Form::BuiltWorld => {
                name.starts_with(self.asset_prefix)
                    && name.ends_with(".zip")
                    && !name.ends_with("-source.zip")
            }
        }
    }

    /// The name of release `tag`'s SQL in a cache: `<prefix><tag>.sql`.
    #[must_use]
    pub fn sql_name(&self, tag: &str) -> String {
        format!("{}{tag}.sql", self.asset_prefix)
    }

    /// Whether `member`, a path inside the release's zip, is its SQL.
    #[must_use]
    pub fn is_sql_member(&self, member: &str, tag: &str) -> bool {
        let file = member.rsplit('/').next().unwrap_or(member);
        match self.form {
            Form::SqlZip => file == self.sql_name(tag),
            Form::Sql | Form::Layer => false,
            Form::BuiltWorld => file == "world.sql",
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (where each era's database is fetched from and how it is named).
    use super::*;

    #[test]
    fn each_era_names_its_database_and_how_a_copy_is_kept() {
        for (era, db, layer) in [
            (EraId::Launch, &LAUNCH, "base"),
            (EraId::Infiltration, &INFILTRATION, "2005-02-infiltration"),
            (EraId::Eor, &EOR, "2014-05-may-patch"),
            (EraId::NewDereth, &NEW_DERETH, "2026-12-emergence"),
        ] {
            assert_eq!(EraDatabase::of(era), db);
            let world = if era == EraId::NewDereth {
                "empyrean-world-newdereth"
            } else {
                "empyrean-world"
            };
            assert_eq!((db.form, db.layer, db.world()), (Form::Layer, layer, world));
            assert!(!db.pinned());
            assert_eq!(
                db.kept_file("v0.1.2"),
                format!("{world}-{layer}-v0.1.2.sql.zip")
            );
            assert!(db.fallback.is_some_and(EraDatabase::pinned));
        }
        assert_eq!(
            EOR_DUMP.download_url(EOR_DUMP.tag),
            "https://github.com/ACEmulator/ACE-World-16PY-Patches/releases/download/v0.9.296/ACE-World-Database-v0.9.296.sql.zip"
        );
        assert_eq!(
            EOR_DUMP.sql_name(EOR_DUMP.tag),
            "ACE-World-Database-v0.9.296.sql"
        );
        assert!(EOR_DUMP.is_sql_member("ACE-World-Database-v0.9.296.sql", EOR_DUMP.tag));
        assert_eq!(
            INFILTRATION_DUMP.sql_name("v0.8.8"),
            "ACE-World-16PY-db-v0.8.8.sql"
        );
        assert_eq!(
            LAUNCH_SQL.download_url(LAUNCH_SQL.tag),
            "https://github.com/dereth-network/empyrean-world/releases/download/v0.1.1/base.world.sql"
        );
        assert!(LAUNCH_SQL.is_world_asset("base.world.sql", LAUNCH_SQL.tag));
        assert!(!LAUNCH_SQL.is_world_asset("base.pack", LAUNCH_SQL.tag));
        assert_eq!(
            LAUNCH_SQL.sql_name("v0.1.1"),
            "empyrean-world-base-v0.1.1.sql"
        );
        assert_eq!(
            NEW_DERETH_SQL.download_url(NEW_DERETH_SQL.tag),
            "https://github.com/dereth-network/empyrean-world-newdereth/releases/download/v0.1.5/2026-12-emergence.world.sql"
        );
        assert!(NEW_DERETH_SQL.is_world_asset("2026-12-emergence.world.sql", "v0.1.5"));
        assert!(!NEW_DERETH_SQL.is_world_asset("2026-12-emergence.pack", "v0.1.5"));
    }

    /// A folder keeps the newest release of a layer's world SQL it holds, by version and not by
    /// name, else the layer's fallback, the pinned release.
    #[test]
    fn the_copy_kept_is_the_newest_of_the_layers_else_its_fallbacks() {
        let kept = |db: &EraDatabase, names: &[&str]| db.kept_name(names.iter().copied());
        assert_eq!(kept(&EOR, &["notes.txt"]), None);
        assert_eq!(
            kept(&EOR, &["ACE-World-Database-v0.9.296.sql", "x"]).as_deref(),
            Some("ACE-World-Database-v0.9.296.sql")
        );
        assert_eq!(
            kept(
                &EOR,
                &[
                    "ACE-World-Database-v0.9.296.sql",
                    "empyrean-world-2014-05-may-patch-v0.1.9.sql.zip",
                    "empyrean-world-2014-05-may-patch-v0.1.10.sql.zip",
                    "empyrean-world-2014-05-may-patch-v0.1.11.sql.zip.partial",
                ]
            )
            .as_deref(),
            Some("empyrean-world-2014-05-may-patch-v0.1.10.sql.zip")
        );
        assert_eq!(
            EOR.kept_file("v0.1.2"),
            "empyrean-world-2014-05-may-patch-v0.1.2.sql.zip"
        );
        // The base's unzipped SQL is its fallback's, under the same prefix.
        assert_eq!(
            kept(&LAUNCH, &["empyrean-world-base-v0.1.1.sql"]).as_deref(),
            Some("empyrean-world-base-v0.1.1.sql")
        );
    }
}
