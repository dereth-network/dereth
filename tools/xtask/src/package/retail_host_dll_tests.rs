//! Behaviour: none (tooling: Asheron's Call's retail host library in the launcher's Windows
//! packages: its header check, where each package carries it, which host can have it, and the
//! release workflow that builds it once and hands it to the package jobs).

use super::auberean;
use super::dereth;
use super::launcher;
use super::retail_host_dll::{self, FILE};
use super::targets::{self, Os, Target};
use super::tests::pe;
use crate::util::workspace_root;

fn target(triple: &str) -> Target {
    targets::find_dereth(triple).expect("a desktop target")
}

/// A 32-bit x86 library importing `imports` and exporting `export`, as the host library is.
fn library(imports: &[&str], export: &str, machine: u16) -> Vec<u8> {
    let mut b = pe(machine, 2, imports, &[], false);
    let opt = 0x98;
    // PE32: its data directories where PE32 keeps them.
    b[opt..opt + 2].copy_from_slice(&0x10Bu16.to_le_bytes());
    b[opt + 92..opt + 96].copy_from_slice(&16u32.to_le_bytes());
    b.copy_within(opt + 112..opt + 112 + 128, opt + 96);
    b[0x96..0x98].copy_from_slice(&0x2102u16.to_le_bytes());
    // The export table, inside the one section.
    let (va, raw, dir) = (0x1000u32, 0x200usize, 0x300usize);
    let rva = va + 0x300;
    let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let at = raw + dir;
    put(&mut b, at + 20, 1);
    put(&mut b, at + 24, 1);
    put(&mut b, at + 28, rva + 40);
    put(&mut b, at + 32, rva + 44);
    put(&mut b, at + 36, rva + 48);
    put(&mut b, at + 40, va + 0x500);
    put(&mut b, at + 44, rva + 52);
    b[at + 52..at + 52 + export.len()].copy_from_slice(export.as_bytes());
    put(&mut b, opt + 96, rva);
    put(&mut b, opt + 100, 64);
    b
}

/// The library passes as a 32-bit x86 DLL that exports `start` and imports no Visual C++
/// runtime; one without `start`, a 64-bit one, or one that imports the runtime is refused,
/// naming why.
#[test]
fn the_library_is_a_32_bit_dll_exporting_start_with_the_c_runtime_linked_in() {
    let good = library(&["KERNEL32.dll", "WS2_32.dll"], "start", 0x14C);
    let d = retail_host_dll::check(&good).expect("passes");
    assert!(d.starts_with("PE32 i386 DLL, start at 0x1500"), "{d}");
    let no_start = library(&["KERNEL32.dll"], "begin", 0x14C);
    assert!(retail_host_dll::check(&no_start).unwrap_err()[0].contains("exports no start"));
    let runtime = library(&["KERNEL32.dll", "VCRUNTIME140.dll"], "start", 0x14C);
    assert!(retail_host_dll::check(&runtime)
        .unwrap_err()
        .iter()
        .any(|p| p.contains("crt-static")));
    let wide = library(&["KERNEL32.dll"], "start", 0x8664);
    assert!(retail_host_dll::check(&wide).unwrap_err()[0].contains("32-bit x86"));
    assert!(retail_host_dll::check(b"not a program").is_err());
}

/// Every Windows package that holds the launcher carries the library beside it, and no other
/// system's does: the retail client starts only on Windows. No package carries the starter.
#[test]
fn every_windows_launcher_package_carries_the_library_and_no_starter() {
    for t in targets::DESKTOP_TRIPLES.iter().map(|t| target(t)) {
        for (required, package) in [
            (dereth::contents(t).0, "dereth"),
            (auberean::contents(t).0, "auberean"),
            (launcher::contents(t).0, "launcher"),
        ] {
            let carries = required.iter().any(|f| f.ends_with(FILE));
            assert_eq!(carries, t.os == Os::Windows, "{package} {}", t.triple);
            assert!(
                !required.iter().any(|f| f.contains("dereth-retail-start")),
                "{package} {}",
                t.triple
            );
        }
    }
    assert_eq!(FILE, "dereth_plugin_host_retail.dll");
    assert_eq!(retail_host_dll::TRIPLE, "i686-pc-windows-msvc");
}

/// A Windows host with the 32-bit target builds the library itself; any other host, or one
/// without the target, must be given it, and is told how.
#[test]
fn a_host_that_cannot_build_the_library_is_told_to_pass_one() {
    if std::env::var_os(retail_host_dll::ENV).is_some() {
        return;
    }
    let host = |os, installed: Option<&[&str]>| targets::Host {
        os: Some(os),
        zigbuild: false,
        zig: false,
        installed: installed.map(|i| i.iter().map(|s| (*s).to_owned()).collect()),
        glibc: None,
    };
    assert_eq!(
        retail_host_dll::refusal(None, &host(Os::Windows, Some(&[retail_host_dll::TRIPLE]))),
        None
    );
    let missing = retail_host_dll::refusal(None, &host(Os::Windows, Some(&[]))).unwrap();
    assert!(
        missing.contains("rustup target add i686-pc-windows-msvc"),
        "{missing}"
    );
    for os in [Os::Linux, Os::Mac] {
        let why = retail_host_dll::refusal(None, &host(os, None)).unwrap();
        assert!(why.contains("--retail-host-dll <file>"), "{why}");
        let given = std::path::Path::new(FILE);
        assert_eq!(retail_host_dll::refusal(Some(given), &host(os, None)), None);
    }
}

/// The launcher's release workflow builds the library once, on Windows beside the friends
/// library, and gives it to the package jobs, whose Windows smoke run finds the same file beside
/// the launcher.
#[test]
fn the_release_workflow_builds_the_library_once_and_the_windows_package_carries_it() {
    let file = ".github/workflows/release-launcher.yml";
    let workflow = std::fs::read_to_string(workspace_root().join(file)).expect(file);
    for needed in [
        "cargo xtask package retail-host-dll --out friends-library".to_owned(),
        format!("friends-library/{FILE}"),
        format!("--retail-host-dll friends-library/{FILE}"),
        format!("cmp \"$dir/{FILE}\" \"friends-library/{FILE}\""),
    ] {
        assert!(workflow.contains(&needed), "{file}: {needed}");
    }
}

/// `cargo xtask build` puts the library for the checkout's launcher in the target directory's
/// release folder for the retail client's target, where a launcher built in the checkout looks for
/// it.
#[test]
fn a_working_build_puts_the_library_where_the_checkouts_launcher_looks() {
    let target = std::path::Path::new("ws").join("target");
    assert_eq!(
        retail_host_dll::checkout_library(&target),
        target
            .join("i686-pc-windows-msvc")
            .join("release")
            .join("dereth_plugin_host_retail.dll")
    );
}
