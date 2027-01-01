//! The pictures and models a change brings, as they go with it in its file: each by its SHA-256,
//! which is what the change's acts name it by.
//!
//! They come from strangers. Only what an act names is taken out of a file, into memory, and nothing
//! in the file says where it is put; what isn't the bytes the act means, or isn't a picture or a
//! model, is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::brought::{digest, Says, Store, ART};
use crate::parcel;
use crate::work::{Act, What};

/// The bytes of the files a change adds, by their names in its file: `art/<sha256>.png`.
#[derive(Clone, Default, PartialEq)]
pub struct Carried(BTreeMap<String, Arc<[u8]>>);

impl std::fmt::Debug for Carried {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// The files that `acts` add, by their names in a change's file, each with the SHA-256 in it.
fn named(acts: &[Act]) -> BTreeMap<String, String> {
    fn of(what: &What, out: &mut BTreeMap<String, String>) {
        match what {
            What::File {
                path,
                now: Some(Says::Bytes(sha256)),
                ..
            } => {
                let end = path.rsplit_once('.').map_or("", |p| p.1);
                out.insert(format!("{ART}/{sha256}.{end}"), sha256.clone());
            }
            What::Several(all) => all.iter().for_each(|w| of(w, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    acts.iter().for_each(|a| of(&a.what, &mut out));
    out
}

/// What each of `all` is kept under.
fn named_by(all: &Carried) -> BTreeSet<String> {
    all.0.values().map(|b| digest(b)).collect()
}

/// Whether `bytes` begin as the file called `name` has to.
fn begins(name: &str, bytes: &[u8]) -> bool {
    let first: &[u8] = match name.ends_with(".png") {
        true => b"\x89PNG\r\n\x1a\n",
        false => b"glTF",
    };
    bytes.starts_with(first)
}

impl Carried {
    /// Those that `acts` add, whose bytes are in `store`.
    ///
    /// # Errors
    /// One that isn't there.
    pub(crate) fn of(acts: &[Act], store: &Store) -> Result<Self, String> {
        let named = named(acts).into_iter();
        let read = |(name, sha256): (String, String)| Ok((name, store.read(&sha256)?.into()));
        named.map(read).collect::<Result<_, String>>().map(Self)
    }

    /// Those that `acts` add, out of the file `bytes` someone sent.
    ///
    /// # Errors
    /// One that is missing, or isn't what the acts mean.
    pub(crate) fn sent(acts: &[Act], bytes: &[u8]) -> Result<Self, String> {
        let named = named(acts);
        let names: Vec<&str> = named.keys().map(String::as_str).collect();
        let all = parcel::unpack_files(bytes, &names)?;
        let mut out = BTreeMap::new();
        for ((name, sha256), bytes) in named.iter().zip(all) {
            if digest(&bytes) != *sha256 || !begins(name, &bytes) {
                return Err(format!("{name} in it is damaged"));
            }
            out.insert(name.clone(), bytes.into());
        }
        Ok(Self(out))
    }

    /// That these are all `acts` add.
    ///
    /// # Errors
    /// One that is missing.
    pub(crate) fn has_all(&self, acts: &[Act]) -> Result<(), String> {
        match named(acts).into_keys().find(|n| !self.0.contains_key(n)) {
            Some(name) => Err(format!("{name} is missing from it")),
            None => Ok(()),
        }
    }

    /// Each by its name in the file.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.0.iter().map(|(name, bytes)| (name.as_str(), &**bytes))
    }

    /// Keeps them in `store`.
    ///
    /// # Errors
    /// As [`Store::keep`].
    pub fn keep(&self, store: &Store) -> Result<(), String> {
        self.0.values().try_for_each(|b| store.keep(b).map(drop))
    }

    /// Takes them out of `store` again, and that away when it holds nothing else.
    pub fn forget(&self, store: &Store) {
        for name in named_by(self) {
            let _ = std::fs::remove_file(store.path(&name));
        }
        let _ = std::fs::remove_dir(store.path(""));
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
