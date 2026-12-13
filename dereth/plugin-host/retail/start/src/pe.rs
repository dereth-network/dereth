//! Windows programs' export tables, read from a file or from a running program's memory: where
//! the host's `start` is in the host library and which build the library is, and where the
//! system's library loader is in the client.
//!
//! Both are read the same way, through [`Image`]: a file's bytes are found through its sections
//! ([`FileImage`]), a loaded module's at its base plus the address the table names.

/// The machine a 32-bit x86 program is built for.
const MACHINE_I386: u16 = 0x14C;
/// The header flag of a library.
const IS_DLL: u16 = 0x2000;
/// The optional header's magic: 32-bit, and 64-bit.
const PE32: u16 = 0x10B;
const PE32_PLUS: u16 = 0x20B;

/// A program's image, read a piece at a time by addresses relative to its base.
pub trait Image {
    /// `len` bytes at `rva`; none where the image has nothing there.
    fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>>;
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// What the headers say: the machine, the flags, and where the export table is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Headers {
    pub machine: u16,
    pub characteristics: u16,
    pub pe32_plus: bool,
    /// The export table's address and size; none when the image exports nothing.
    pub exports: Option<(u32, u32)>,
}

impl Headers {
    /// Whether this is a 32-bit x86 library, as the retail client loads.
    #[must_use]
    pub fn is_32bit_library(&self) -> bool {
        self.machine == MACHINE_I386 && !self.pe32_plus && self.characteristics & IS_DLL != 0
    }
}

/// The headers of `image`.
///
/// # Errors
/// It isn't a Windows program, or its headers are cut short.
pub fn headers(image: &impl Image) -> Result<Headers, String> {
    let bad = |what: &str| format!("not a Windows program: {what}");
    let dos = image.read(0, 0x40).ok_or_else(|| bad("too short"))?;
    if dos.get(..2) != Some(b"MZ") {
        return Err(bad("no MZ header"));
    }
    let pe = u32_at(&dos, 0x3C).ok_or_else(|| bad("too short"))?;
    let nt = image
        .read(pe, 24)
        .ok_or_else(|| bad("its PE header is cut short"))?;
    if nt.get(..4) != Some(b"PE\0\0") {
        return Err(bad("no PE header"));
    }
    let machine = u16_at(&nt, 4).ok_or_else(|| bad("too short"))?;
    let characteristics = u16_at(&nt, 22).ok_or_else(|| bad("too short"))?;
    let optional = pe.checked_add(24).ok_or_else(|| bad("too short"))?;
    let magic = image
        .read(optional, 2)
        .and_then(|b| u16_at(&b, 0))
        .ok_or_else(|| bad("its optional header is cut short"))?;
    let (count_at, dirs_at, pe32_plus) = match magic {
        PE32 => (92, 96, false),
        PE32_PLUS => (108, 112, true),
        m => return Err(bad(&format!("an optional header of kind {m:#06x}"))),
    };
    let opt = image
        .read(optional, dirs_at + 8)
        .ok_or_else(|| bad("its optional header is cut short"))?;
    let count = u32_at(&opt, count_at).ok_or_else(|| bad("too short"))?;
    let exports = (count > 0)
        .then(|| Some((u32_at(&opt, dirs_at)?, u32_at(&opt, dirs_at + 4)?)))
        .flatten()
        .filter(|&(rva, size)| rva != 0 && size != 0);
    Ok(Headers {
        machine,
        characteristics,
        pe32_plus,
        exports,
    })
}

/// A function a program exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported {
    /// At this address from the program's base.
    At(u32),
    /// As another library's function: the library's name (without `.dll`) and the function's.
    Forwarded { library: String, function: String },
}

/// The address, from the image's base, of the function `image` exports as `name`.
///
/// # Errors
/// The image doesn't read, exports nothing called `name`, or exports it as another library's
/// (a forwarder, which has no address of its own here).
pub fn export(image: &impl Image, name: &str) -> Result<u32, String> {
    match find_export(image, name)? {
        Exported::At(rva) => Ok(rva),
        Exported::Forwarded { library, function } => Err(format!(
            "{name} is another library's, forwarded to {library}.{function}"
        )),
    }
}

/// The function `image` exports as `name`: where it is, or whose it is.
///
/// # Errors
/// The image doesn't read, or exports nothing called `name`.
pub fn find_export(image: &impl Image, name: &str) -> Result<Exported, String> {
    let (dir, size) = headers(image)?
        .exports
        .ok_or("the program exports nothing")?;
    let cut = || "its export table is cut short".to_owned();
    let table = image.read(dir, 40).ok_or_else(cut)?;
    let functions = u32_at(&table, 20).ok_or_else(cut)?;
    let names = u32_at(&table, 24).ok_or_else(cut)?;
    let functions_at = u32_at(&table, 28).ok_or_else(cut)?;
    let names_at = u32_at(&table, 32).ok_or_else(cut)?;
    let ordinals_at = u32_at(&table, 36).ok_or_else(cut)?;
    for i in 0..names {
        let entry = names_at.checked_add(i.checked_mul(4).ok_or_else(cut)?);
        let at = entry
            .and_then(|e| image.read(e, 4))
            .and_then(|b| u32_at(&b, 0))
            .ok_or_else(cut)?;
        if read_name(image, at, name.len() + 1).as_deref() != Some(name.as_bytes()) {
            continue;
        }
        let ordinal = ordinals_at
            .checked_add(i.checked_mul(2).ok_or_else(cut)?)
            .and_then(|o| image.read(o, 2))
            .and_then(|b| u16_at(&b, 0))
            .ok_or_else(cut)?;
        if u32::from(ordinal) >= functions {
            return Err(cut());
        }
        let rva = functions_at
            .checked_add(u32::from(ordinal) * 4)
            .and_then(|f| image.read(f, 4))
            .and_then(|b| u32_at(&b, 0))
            .ok_or_else(cut)?;
        if (dir..dir.saturating_add(size)).contains(&rva) {
            let to = read_name(image, rva, 256).ok_or_else(cut)?;
            let to = String::from_utf8_lossy(&to).into_owned();
            let (library, function) = to
                .rsplit_once('.')
                .ok_or_else(|| format!("{name} is forwarded to {to}, which names no library"))?;
            return Ok(Exported::Forwarded {
                library: library.to_owned(),
                function: function.to_owned(),
            });
        }
        return Ok(Exported::At(rva));
    }
    Err(format!("the program exports no {name}"))
}

/// The name at `at`, read up to its end but no further than `most` bytes; none when it runs past
/// that or past the image.
fn read_name(image: &impl Image, at: u32, most: usize) -> Option<Vec<u8>> {
    let mut name = Vec::new();
    let mut next = at;
    while name.len() < most {
        let chunk = image.read(next, 16).or_else(|| image.read(next, 1))?;
        for &b in &chunk {
            if b == 0 {
                return Some(name);
            }
            name.push(b);
        }
        next = next.checked_add(u32::try_from(chunk.len()).ok()?)?;
    }
    None
}

/// A program's file, read through its sections.
#[derive(Debug)]
pub struct FileImage<'a> {
    bytes: &'a [u8],
    headers_size: u32,
    /// Each section's address, its size there, and where its bytes are in the file and how many.
    sections: Vec<(u32, u32, u32, u32)>,
}

impl<'a> FileImage<'a> {
    /// The file `bytes`.
    ///
    /// # Errors
    /// Its headers or its section table are cut short.
    pub fn new(bytes: &'a [u8]) -> Result<Self, String> {
        let bad = |what: &str| format!("not a Windows program: {what}");
        if bytes.get(..2) != Some(b"MZ") {
            return Err(bad("no MZ header"));
        }
        let pe = u32_at(bytes, 0x3C).ok_or_else(|| bad("too short"))? as usize;
        let count = u16_at(bytes, pe + 6).ok_or_else(|| bad("its PE header is cut short"))?;
        let optional_size =
            u16_at(bytes, pe + 20).ok_or_else(|| bad("its PE header is cut short"))?;
        let headers_size =
            u32_at(bytes, pe + 24 + 60).ok_or_else(|| bad("its optional header is cut short"))?;
        let table = pe + 24 + usize::from(optional_size);
        let sections = (0..usize::from(count))
            .map(|i| {
                let s = table + i * 40;
                Some((
                    u32_at(bytes, s + 12)?,
                    u32_at(bytes, s + 8)?,
                    u32_at(bytes, s + 20)?,
                    u32_at(bytes, s + 16)?,
                ))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| bad("its section table is cut short"))?;
        Ok(Self {
            bytes,
            headers_size,
            sections,
        })
    }

    /// Where address `rva` is in the file, and how many bytes from there belong to it.
    fn offset(&self, rva: u32) -> Option<(usize, usize)> {
        // The headers, as the file has them, up to the first section.
        let headers = self
            .sections
            .iter()
            .map(|&(at, ..)| at)
            .min()
            .map_or(self.headers_size, |first| first.max(self.headers_size));
        if rva < headers {
            return Some((rva as usize, (headers - rva) as usize));
        }
        self.sections.iter().find_map(|&(at, size, raw, raw_size)| {
            let into = rva.checked_sub(at)?;
            (into < size.max(raw_size) && into < raw_size)
                .then(|| ((raw + into) as usize, (raw_size - into) as usize))
        })
    }
}

impl Image for FileImage<'_> {
    fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>> {
        let (at, room) = self.offset(rva)?;
        if len > room {
            return None;
        }
        self.bytes.get(at..at.checked_add(len)?).map(<[u8]>::to_vec)
    }
}

/// Where the host's `start` is in the host library `bytes`, from the library's base.
///
/// # Errors
/// It isn't a 32-bit x86 Windows library, or it exports no `start`.
pub fn start_offset(bytes: &[u8]) -> Result<u32, String> {
    let file = FileImage::new(bytes)?;
    let h = headers(&file)?;
    if h.machine == MACHINE_I386 && !h.pe32_plus && h.characteristics & IS_DLL == 0 {
        return Err("a 32-bit program, not a library".to_owned());
    }
    if !h.is_32bit_library() {
        return Err(format!(
            "not a 32-bit x86 Windows library (machine {:#06x}{})",
            h.machine,
            if h.pe32_plus { ", 64-bit" } else { "" }
        ));
    }
    export(&file, "start")
}

/// The commit the host library `bytes` was built from: the text it exports as `build`.
///
/// # Errors
/// It isn't a Windows program, exports no `build` (a library built before it said), or its text
/// doesn't end where a commit would.
pub fn build_of(bytes: &[u8]) -> Result<String, String> {
    let file = FileImage::new(bytes)?;
    let at = export(&file, "build")?;
    let text = read_name(&file, at, 64).ok_or("its build is cut short")?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    //! Behaviour: none (tooling: Windows programs' export tables, read from a file and from memory).

    use super::*;

    /// A program's image as it is loaded: its bytes at their addresses.
    struct Loaded(Vec<u8>);

    impl Image for Loaded {
        fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>> {
            let at = rva as usize;
            self.0.get(at..at + len).map(<[u8]>::to_vec)
        }
    }

    /// The headers' size, the one section's address and where its bytes are in the file.
    const HEADERS: u32 = 0x200;
    const SECTION: u32 = 0x1000;

    /// A 32-bit library's file (or, `loaded`, its image) exporting `names`, each at its address,
    /// with `forwarded` exported as another library's; `machine` and `dll` set its headers.
    #[allow(clippy::cast_possible_truncation)] // a few names, a few hundred bytes
    pub(crate) fn library(
        names: &[(&str, u32)],
        forwarded: Option<&str>,
        machine: u16,
        dll: bool,
        loaded: bool,
    ) -> Vec<u8> {
        let raw = if loaded { SECTION } else { HEADERS };
        // The section: the export table, its three lists, the names.
        let mut sec = vec![0u8; 40];
        let count = names.len() + usize::from(forwarded.is_some());
        let functions_at = SECTION + 40;
        let names_at = functions_at + 4 * count as u32;
        let ordinals_at = names_at + 4 * count as u32;
        let strings_at = ordinals_at + 2 * count as u32;
        let mut functions = Vec::new();
        let mut name_rvas = Vec::new();
        let mut ordinals = Vec::new();
        let mut strings = Vec::new();
        let all: Vec<(&str, Option<u32>)> = names
            .iter()
            .map(|&(n, a)| (n, Some(a)))
            .chain(forwarded.map(|n| (n, None)))
            .collect();
        for (i, (name, _)) in all.iter().enumerate() {
            name_rvas.push(strings_at + strings.len() as u32);
            strings.extend_from_slice(name.as_bytes());
            strings.push(0);
            ordinals.push(i as u16);
        }
        let forward_at = strings_at + strings.len() as u32;
        if forwarded.is_some() {
            strings.extend_from_slice(b"OTHER.Thing\0");
        }
        for (_, at) in &all {
            functions.push(at.unwrap_or(forward_at));
        }
        for f in &functions {
            sec.extend_from_slice(&f.to_le_bytes());
        }
        for n in &name_rvas {
            sec.extend_from_slice(&n.to_le_bytes());
        }
        for o in &ordinals {
            sec.extend_from_slice(&o.to_le_bytes());
        }
        sec.extend_from_slice(&strings);
        let size = sec.len() as u32;
        sec[20..24].copy_from_slice(&(count as u32).to_le_bytes());
        sec[24..28].copy_from_slice(&(count as u32).to_le_bytes());
        sec[28..32].copy_from_slice(&functions_at.to_le_bytes());
        sec[32..36].copy_from_slice(&names_at.to_le_bytes());
        sec[36..40].copy_from_slice(&ordinals_at.to_le_bytes());

        let mut b = vec![0u8; raw as usize];
        b[..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        b[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        let flags: u16 = 0x0102 | if dll { IS_DLL } else { 0 };
        b[0x96..0x98].copy_from_slice(&flags.to_le_bytes());
        let opt = 0x98;
        b[opt..opt + 2].copy_from_slice(&PE32.to_le_bytes());
        b[opt + 60..opt + 64].copy_from_slice(&HEADERS.to_le_bytes());
        b[opt + 92..opt + 96].copy_from_slice(&16u32.to_le_bytes());
        b[opt + 96..opt + 100].copy_from_slice(&SECTION.to_le_bytes());
        b[opt + 100..opt + 104].copy_from_slice(&size.to_le_bytes());
        let s = opt + 224;
        b[s..s + 6].copy_from_slice(b".edata");
        b[s + 8..s + 12].copy_from_slice(&size.to_le_bytes());
        b[s + 12..s + 16].copy_from_slice(&SECTION.to_le_bytes());
        b[s + 16..s + 20].copy_from_slice(&size.to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&raw.to_le_bytes());
        b.extend_from_slice(&sec);
        b
    }

    /// The host library's `start` is found in its file through its sections, and the same table
    /// read as a loaded image (as the client's memory holds it) gives the same addresses.
    #[test]
    fn an_export_is_found_in_a_file_and_in_a_loaded_image_alike() {
        let names = [("begin", 0x2010), ("start", 0x2340), ("stop", 0x2400)];
        let file = library(&names, None, MACHINE_I386, true, false);
        assert_eq!(start_offset(&file), Ok(0x2340));
        let image = FileImage::new(&file).unwrap();
        assert_eq!(export(&image, "stop"), Ok(0x2400));
        let loaded = Loaded(library(&names, None, MACHINE_I386, true, true));
        assert_eq!(export(&loaded, "start"), Ok(0x2340));
        assert_eq!(export(&loaded, "begin"), Ok(0x2010));
        // A name that only begins like one exported is not it.
        assert!(export(&loaded, "sta")
            .unwrap_err()
            .contains("exports no sta"));
        assert!(export(&loaded, "starting")
            .unwrap_err()
            .contains("exports no starting"));
    }

    /// A function exported as another library's has no address in this one: it is said whose it
    /// is, and refused where an address is needed.
    #[test]
    fn a_forwarded_export_is_refused() {
        let loaded = Loaded(library(
            &[("start", 0x2340)],
            Some("LoadLibraryW"),
            MACHINE_I386,
            true,
            true,
        ));
        let e = export(&loaded, "LoadLibraryW").unwrap_err();
        assert!(e.contains("forwarded to OTHER.Thing"), "{e}");
        assert_eq!(
            find_export(&loaded, "LoadLibraryW"),
            Ok(Exported::Forwarded {
                library: "OTHER".to_owned(),
                function: "Thing".to_owned()
            })
        );
        assert_eq!(find_export(&loaded, "start"), Ok(Exported::At(0x2340)));
    }

    /// A host library that isn't a 32-bit x86 library, or that has no `start`, is refused, and
    /// so is a file that isn't a program or whose tables are cut short anywhere.
    #[test]
    fn a_malformed_or_wrong_library_is_refused() {
        let wrong = |machine, dll| library(&[("start", 0x2340)], None, machine, dll, false);
        assert!(start_offset(&wrong(0x8664, true))
            .unwrap_err()
            .contains("not a 32-bit x86 Windows library"));
        assert!(start_offset(&wrong(MACHINE_I386, false))
            .unwrap_err()
            .contains("a 32-bit program, not a library"));
        let other = library(&[("begin", 0x2010)], None, MACHINE_I386, true, false);
        assert!(start_offset(&other)
            .unwrap_err()
            .contains("exports no start"));
        assert!(start_offset(b"not a program at all")
            .unwrap_err()
            .contains("not a Windows program"));
        let good = wrong(MACHINE_I386, true);
        // Cut anywhere, it is refused, never read past its end.
        for len in (0..good.len()).step_by(7) {
            assert!(start_offset(&good[..len]).is_err(), "cut at {len}");
        }
        // An export table that names a function past its list.
        let mut bad = good.clone();
        let ordinals = HEADERS as usize + 40 + 4 + 4;
        bad[ordinals..ordinals + 2].copy_from_slice(&5u16.to_le_bytes());
        assert!(start_offset(&bad).unwrap_err().contains("cut short"));
        // A PE header that says it is neither kind.
        let mut odd = good;
        odd[0x98..0x9A].copy_from_slice(&0x0107u16.to_le_bytes());
        assert!(start_offset(&odd).unwrap_err().contains("optional header"));
    }

    /// A library's build is the text its `build` export points at; a library that exports none
    /// says so.
    #[test]
    fn a_librarys_build_is_the_text_it_exports_as_build() {
        // One export, `build`, at the headers' signature: `PE` and a NUL, a text outside the
        // export table (an address inside it is another library's name).
        let file = library(&[("build", 0x80)], None, MACHINE_I386, true, false);
        assert_eq!(build_of(&file), Ok("PE".to_owned()));
        let older = library(&[("start", 0x2340)], None, MACHINE_I386, true, false);
        assert!(build_of(&older).unwrap_err().contains("exports no build"));
    }

    /// The host library as built, named by `DERETH_TEST_RETAIL_HOST_DLL`: a 32-bit x86 library
    /// whose `start` is found, inside its image, and which names its build.
    #[test]
    #[ignore = "reads a built host library, named by DERETH_TEST_RETAIL_HOST_DLL"]
    fn the_built_host_library_exports_start() {
        let path = std::env::var_os("DERETH_TEST_RETAIL_HOST_DLL")
            .expect("DERETH_TEST_RETAIL_HOST_DLL names the built host library");
        let bytes = std::fs::read(&path).expect("the host library reads");
        let file = FileImage::new(&bytes).unwrap();
        let h = headers(&file).unwrap();
        assert!(h.is_32bit_library(), "{h:?}");
        let start = start_offset(&bytes).expect("it exports start");
        assert!(file.read(start, 1).is_some(), "start is inside the image");
        println!("start at {start:#x} from the library's base");
        let build = build_of(&bytes).expect("it names its build");
        assert!(!build.is_empty());
        println!("built from {build}");
    }
}
