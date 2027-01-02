//! What stands in an update of a world that starts from a month of another, the newest as a rule:
//! everybody and everything its months place up to it, as [`lyceum_annals`] folds them, and what
//! each is drawn with. It stands in for the server's database in the editor's session, and is
//! changed as the update's own rows ([`crate::mirror`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lyceum_annals::run::Read;
use lyceum_annals::{whole, Annals, Draft, ItemId, View};
use rayon::prelude::*;

use crate::content::Schema;
use crate::mirror::{self, Below, Layer, Mirror, PLACEMENT};
use crate::repo::{item_of, RowPack, BUILDER_FOLDERS};
use crate::sql_ids::{server_content, ServerContent};

/// So many things are written as SQL and read back at once.
const EACH: usize = 1024;

/// When each file that says what stands in a world was saved, and how long it is: another program
/// that saves one changes it.
pub type Stamps = BTreeMap<PathBuf, Option<(SystemTime, u64)>>;

/// That of the file at `path`, which needn't be there.
#[must_use]
pub fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Those of the world in the folder `home`, as they are now: the rows of its own packs.
#[must_use]
pub fn stamps(home: &Path) -> Stamps {
    let mut out = Stamps::new();
    let mut todo = vec![(home.to_owned(), false)];
    while let Some((dir, in_pack)) = todo.pop() {
        let is_pack = dir.join("pack.toml").is_file();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (path, name) = (e.path(), e.file_name());
            let name = name.to_string_lossy();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let is_rows = !(is_pack && BUILDER_FOLDERS.contains(&&*name));
                if is_rows && !name.starts_with('.') {
                    todo.push((path, in_pack || is_pack));
                }
            } else if (in_pack || is_pack) && name.ends_with(".toml") && name != "pack.toml" {
                let stamp = stamp(&path);
                out.insert(path, stamp);
            }
        }
    }
    out
}

/// What stands in an update, and its rows of it.
#[derive(Debug)]
pub struct Standing {
    mirror: Mirror,
    /// What the update's pack has rows of, as the session's files.
    files: Vec<(PathBuf, String)>,
    content: ServerContent,
    newer: Option<String>,
}

impl Standing {
    /// What stands in the update of the world `annals` holds whose rows are written in the pack
    /// `name` in the folder `pack`; that needn't be there yet. `names` is the server's words for
    /// what its rows say.
    ///
    /// # Errors
    /// Words without rows, months that stop before the update, an update that is gone, and a file
    /// that doesn't read.
    pub fn read(
        annals: &Annals,
        names: &Schema,
        (name, pack): (&str, &Path),
    ) -> Result<Self, String> {
        // Where the months stop, the update may not be among them.
        if let Some(stopped) = &annals.stopped {
            return Err(stopped.lacks.why.clone());
        }
        let of_pack = |l: &lyceum_annals::Layer| pack.starts_with(&l.dir);
        let at = annals.layers.iter().rposition(of_pack);
        let at =
            at.ok_or_else(|| format!("{} is in none of the world's updates", pack.display()))?;
        let newest = annals
            .layers
            .last()
            .filter(|l| l.id != annals.layers[at].id);
        let newer = newest.map(|l| l.id.clone());
        let world = annals.world.parent().unwrap_or(Path::new("."));
        let (words, kinds) = mirror::rows_of(names)?;
        let draft = Draft::default();
        let view = View {
            annals,
            draft: &draft,
        };

        // The world's own rows: who of them is changed by the pack, and by which of its files.
        let own = (0_u16..)
            .zip(&annals.packs)
            .filter(|(_, p)| p.dir.starts_with(world));
        let mut target = u16::MAX;
        let (mut files, mut read) = (BTreeMap::new(), BTreeMap::new());
        let mut from: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
        for (place, p) in own {
            let is_target = p.dir == pack;
            if is_target {
                target = place;
            }
            for (rel, text) in RowPack::read(&p.dir)?.files {
                let file = p.dir.join(rel);
                let table: toml::Table =
                    toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
                for (kind, rows) in table.iter().filter(|(k, _)| kinds.contains(k)) {
                    let rows = rows.as_array().into_iter().flatten();
                    for item in rows.filter_map(|r| item_of(&words, kind, r.as_table()?)) {
                        if is_target {
                            files.insert(item.clone(), file.clone());
                        }
                        let from = from.entry(item).or_default();
                        if !is_target {
                            from.insert(file.clone());
                        }
                    }
                }
                read.insert(file, text);
            }
        }

        let kind_at = |name: &str| {
            let place = annals.schema.kinds.iter().position(|k| k.name == name)?;
            u8::try_from(place).ok()
        };
        let below_of = |item: ItemId, kind: &str| {
            let state = view.under(item, at, target);
            state.present.then(|| whole::table(&view, kind, &state))
        };
        let mut below = BTreeMap::new();
        for kind in &kinds {
            let Some(place) = kind_at(kind) else { continue };
            let all = annals.of_kind(place).par_iter();
            let those: Vec<_> = all
                .filter(|i| kind == PLACEMENT || from.contains_key(view.item_name(**i)))
                .filter_map(|i| Some((view.item_name(*i).to_owned(), below_of(*i, kind)?)))
                .collect();
            for (item, row) in those {
                let from = from.get(&item).cloned().unwrap_or_default();
                let kind = kind.clone();
                below.insert(item, Below { kind, row, from });
            }
        }

        let layer = Layer {
            id: annals.layers[at].id.clone(),
            world: world.to_owned(),
            pack: (name.to_owned(), pack.to_owned()),
            below,
            files,
            read,
            classes: mirror::classes_of(&annals.world),
        };
        let sql = pack.join("server").join("sql");
        let mut mirror = Mirror::of_layer(layer, names, &sql)?;
        let content = content(&mirror, &|kind| {
            let all = kind_at(kind).map_or(&[][..], |k| annals.of_kind(k));
            (all, Box::new(|i| below_of(i, kind)))
        })?;

        // What the pack changes, as the update has it.
        let mut held = Vec::new();
        for item in mirror.items_written() {
            let Some(id) = view.item(&item) else { continue };
            let state = view.state(id, at);
            if state.present {
                let kind = &annals.schema.kinds[usize::from(view.kind_of(id))].name;
                let row = whole::table(&view, kind, &state);
                held.push(mirror.hold(kind, &item, &row)?);
            }
        }
        Ok(Self {
            mirror,
            files: held,
            content,
            newer,
        })
    }

    /// The world's newest update, by its id, when it came after the one this is of: what is changed
    /// here is still the older one's.
    #[must_use]
    pub fn newer(&self) -> Option<&str> {
        self.newer.as_deref()
    }

    pub(crate) fn into_parts(self) -> (Mirror, Vec<(PathBuf, String)>, ServerContent) {
        (self.mirror, self.files, self.content)
    }

    /// The same things as a server's own world: what the doors of buildings are known by.
    #[must_use]
    pub fn content(&self) -> &ServerContent {
        &self.content
    }
}

type Rows<'a> = (
    &'a [ItemId],
    Box<dyn Fn(ItemId) -> Option<toml::Table> + Sync + 'a>,
);

/// Every weenie and every placement below the layer, read as a server's own world is.
fn content<'a>(mirror: &Mirror, of: &dyn Fn(&'a str) -> Rows<'a>) -> Result<ServerContent, String> {
    let mut out = ServerContent::default();
    for kind in ["weenie", PLACEMENT] {
        let (all, row) = of(kind);
        let parts: Vec<ServerContent> = all
            .par_chunks(EACH)
            .map(|some| {
                let rows = some.iter().filter_map(|i| row(*i));
                let sql: Vec<String> = rows
                    .map(|r| mirror.render(kind, &r))
                    .collect::<Result<_, _>>()?;
                Ok(server_content(&sql.join("\n")))
            })
            .collect::<Result<_, String>>()?;
        for part in parts {
            out.weenies.extend(part.weenies);
            out.houses.extend(part.houses);
            out.instances.extend(part.instances);
            out.links.extend(part.links);
        }
    }
    Ok(out)
}
