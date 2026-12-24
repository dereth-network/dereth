//! The id tables the interface's screens look their layouts, words and pictures up in, joined
//! where a world of an earlier month holds a shorter one than the installed files.
//!
//! A record is its own id and four hash tables, each a bucket index, a compressed count and that
//! many keys with their values: the ids, their names, and the same two again for internal use.

use crate::archive::intrusive_hash_table_header;
use crate::cursor::Cursor;
use crate::error::DatError;

/// One hash table: its bucket index, and each key with its value's bytes as they are stored.
type Table<'a> = (u8, Vec<(u32, &'a [u8])>);

/// `own`, with the entries of `beneath` whose keys it lacks after its own.
pub(super) fn with_missing_entries(own: &[u8], beneath: &[u8]) -> Result<Vec<u8>, DatError> {
    let (mut own, mut beneath) = (Cursor::new(own), Cursor::new(beneath));
    let mut out = own.u32()?.to_le_bytes().to_vec();
    beneath.u32()?;
    for named in [false, true, false, true] {
        let (index, mut entries) = table(&mut own, named)?;
        for (key, value) in table(&mut beneath, named)?.1 {
            if entries.iter().all(|(k, _)| *k != key) {
                entries.push((key, value));
            }
        }
        out.push(index);
        out.extend(compressed(entries.len())?);
        for (key, value) in entries {
            out.extend(key.to_le_bytes());
            out.extend(value);
        }
    }
    Ok(out)
}

fn table<'a>(c: &mut Cursor<'a>, named: bool) -> Result<Table<'a>, DatError> {
    let header = intrusive_hash_table_header(c)?;
    let mut entries = Vec::new();
    for _ in 0..header.count {
        let key = c.u32()?;
        let from = c.position();
        if named {
            c.archive_string_bytes()?;
        } else {
            c.u32()?;
        }
        entries.push((key, &c.buffer()[from..c.position()]));
    }
    Ok((header.bucket_index.unwrap_or(0), entries))
}

/// A count as [`Cursor::compressed_u32`] reads it, in its two shorter forms: no table comes near
/// the third.
fn compressed(n: usize) -> Result<Vec<u8>, DatError> {
    match u16::try_from(n) {
        Ok(n @ 0..0x80) => Ok(vec![n.to_le_bytes()[0]]),
        Ok(n @ 0x80..0x4000) => Ok((n | 0x8000).to_be_bytes().to_vec()),
        _ => Err(DatError::Overrun(n)),
    }
}
