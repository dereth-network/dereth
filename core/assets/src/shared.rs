//! One copy of a decoded record for everything in the process that reads the same bytes.
//!
//! Several clients may play in one process, each with its own world. A record they all read, such
//! as the spell table, is the same for each: [`read`] hands every reader the copy the first one
//! made, for as long as any of them holds it. It is kept by the bytes it was made from, so a
//! patched record is another record, and one nobody holds is let go.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use dereth_dat::ContainerEra;
use dereth_primitives::DataId;

use crate::{AssetError, Decode};

/// What was read (its type and `salt`), and its bytes' length and two hashes.
type Key = (TypeId, u64, usize, u64, u64);
type Held = HashMap<Key, Weak<dyn Any + Send + Sync>>;

fn held() -> &'static Mutex<Held> {
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    HELD.get_or_init(Mutex::default)
}

fn hash(first: u8, bytes: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    first.hash(&mut h);
    h.write(bytes);
    h.finish()
}

/// What `make` reads out of `bytes`, or the copy already made of the same bytes. `salt` tells
/// apart the ways of reading them.
///
/// # Errors
/// `make`'s own; nothing is kept then.
pub fn read<T, E>(salt: u64, bytes: &[u8], make: impl FnOnce() -> Result<T, E>) -> Result<Arc<T>, E>
where
    T: Send + Sync + 'static,
{
    let key = (
        TypeId::of::<T>(),
        salt,
        bytes.len(),
        hash(0, bytes),
        hash(1, bytes),
    );
    let find = |held: &Held| {
        let there = held.get(&key).and_then(Weak::upgrade)?;
        there.downcast::<T>().ok()
    };
    if let Some(there) = find(&held().lock().unwrap_or_else(PoisonError::into_inner)) {
        return Ok(there);
    }
    // Read outside the lock. Of two readers at once, the later takes the earlier's copy.
    let made = Arc::new(make()?);
    let mut held = held().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(there) = find(&held) {
        return Ok(there);
    }
    if held.len() == held.capacity() {
        held.retain(|_, w| w.strong_count() > 0);
    }
    let kept: Arc<dyn Any + Send + Sync> = Arc::<T>::clone(&made);
    held.insert(key, Arc::downgrade(&kept));
    Ok(made)
}

/// Record `id`'s payload decoded as `era` lays it out, or the copy already made of the same bytes.
///
/// # Errors
/// As [`Decode::decode_payload_in`].
pub fn decoded<T>(era: ContainerEra, id: DataId, bytes: &[u8]) -> Result<Arc<T>, AssetError>
where
    T: Decode + Send + Sync + 'static,
{
    let salt = u64::from(id.0) << 1 | u64::from(era == ContainerEra::Classic);
    read(salt, bytes, || T::decode_payload_in(era, id, bytes))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: one copy of a record, however many read it)
    use super::*;

    fn text(bytes: &[u8]) -> Result<Arc<String>, std::string::FromUtf8Error> {
        read(0, bytes, || String::from_utf8(bytes.to_vec()))
    }

    #[test]
    fn readers_of_the_same_bytes_hold_one_copy_and_other_bytes_are_another() {
        let first = text(b"shared: the first").unwrap();
        let again = text(b"shared: the first").unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(*text(b"shared: the other").unwrap(), "shared: the other");
        // The same bytes read as something else, or in another way, are not that copy.
        let len = read(0, b"shared: the first", || Ok::<_, ()>(17_usize)).unwrap();
        assert_eq!(*len, 17);
        let salted = read(1, b"shared: the first", || Ok::<_, ()>(String::new())).unwrap();
        assert!(!Arc::ptr_eq(&first, &salted));
    }

    #[test]
    fn a_copy_nobody_holds_is_let_go_and_a_failure_is_not_kept() {
        let held = Arc::downgrade(&text(b"shared: let go").unwrap());
        assert!(held.upgrade().is_none());
        assert_eq!(*text(b"shared: let go").unwrap(), "shared: let go");
        assert!(read(0, b"shared: fails", || Err::<String, _>(())).is_err());
        assert_eq!(*text(b"shared: fails").unwrap(), "shared: fails");
    }
}
