//! The check that a client is the one the host is for, acclient 00.00.11.6096 (12 June 2015), by
//! its program's SHA-256: any other starts without the host.

use std::path::Path;

use sha2::{Digest, Sha256};

/// The SHA-256 of acclient 00.00.11.6096's program, as the community's copy has it.
pub const SHA256: &str = "f512d6c494015d2afbff43d0cb98aa6b9d8c9d27e5deab73178eba35d88e6f6e";

/// What a player is told of a client that isn't the one.
pub const NOT_THE_CLIENT: &str = "not acclient 00.00.11.6096";

/// The SHA-256 of `bytes`, in lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether the program `bytes` is the client the host is for.
#[must_use]
pub fn is_the_client(bytes: &[u8]) -> bool {
    sha256_hex(bytes) == SHA256
}

/// The client program at `exe`, checked: why it starts without the host, when it does.
///
/// # Errors
/// It isn't acclient 00.00.11.6096 ([`NOT_THE_CLIENT`]), or it doesn't read.
pub fn check(exe: &Path) -> Result<(), String> {
    let bytes = std::fs::read(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    if is_the_client(&bytes) {
        Ok(())
    } else {
        Err(NOT_THE_CLIENT.to_owned())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the client the host is for, told by its program's SHA-256).

    use super::*;

    /// Only the program whose SHA-256 is 6096's is the client; another, or one that doesn't
    /// read, is refused with the reason a player is shown.
    #[test]
    fn only_the_6096_program_by_its_sha256_is_the_client() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(!is_the_client(b"another acclient.exe"));
        let dir =
            std::env::temp_dir().join(format!("dereth-retail-start-client-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let other = dir.join("acclient.exe");
        std::fs::write(&other, b"MZ another build").unwrap();
        assert_eq!(check(&other), Err(NOT_THE_CLIENT.to_owned()));
        assert!(check(&dir.join("missing.exe"))
            .unwrap_err()
            .contains("missing.exe"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The installed acclient 00.00.11.6096 is the client.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail install: acclient.exe beside the dats"
    )]
    fn the_installed_6096_client_is_the_client() {
        let dir = std::env::var_os("DERETH_TEST_DAT_DIR").expect("DERETH_TEST_DAT_DIR is set");
        let exe = Path::new(&dir).join("acclient.exe");
        assert_eq!(check(&exe), Ok(()));
    }
}
