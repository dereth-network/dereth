//! The graphics driver's line in a report: the driver's name and version, and which card it
//! drives, in the same form on every backend that can say.

/// The vendor ids whose drivers number their versions in their own layout.
const NVIDIA: u32 = 0x10DE;
const INTEL: u32 = 0x8086;

/// The user-mode driver version Windows reports for an adapter, four 16-bit parts packed into
/// 64 bits, as `a.b.c.d`.
#[must_use]
pub fn windows_driver_version(packed: u64) -> String {
    let part = |shift: u32| (packed >> shift) & 0xFFFF;
    format!("{}.{}.{}.{}", part(48), part(32), part(16), part(0))
}

/// A Vulkan driver's version number in its vendor's layout: NVIDIA's 10.8.8.6 bits, Intel's 18.14
/// on Windows, and otherwise the standard major.minor.patch.
#[must_use]
pub fn vulkan_driver_version(vendor: u32, version: u32, windows: bool) -> String {
    if vendor == NVIDIA {
        format!(
            "{}.{}.{}.{}",
            version >> 22,
            (version >> 14) & 0xFF,
            (version >> 6) & 0xFF,
            version & 0x3F
        )
    } else if vendor == INTEL && windows {
        format!("{}.{}", version >> 14, version & 0x3FFF)
    } else {
        format!(
            "{}.{}.{}",
            version >> 22,
            (version >> 12) & 0x3FF,
            version & 0xFFF
        )
    }
}

/// The driver's line: `driver` (its name and version, as much as is known) and the card's vendor
/// and device ids.
#[must_use]
pub fn driver_line(driver: &str, vendor: u32, device: u32) -> String {
    let driver = driver.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{driver} (vendor {vendor:#06X}, device {device:#06X})")
}

/// What a Vulkan device says of its driver: its name and its own words for its version where it
/// reports them, and the version number in its vendor's layout.
#[must_use]
pub fn vulkan_driver(name: &str, info: &str, vendor: u32, version: u32, windows: bool) -> String {
    let said = format!("{} {}", name.trim(), info.trim());
    let number = vulkan_driver_version(vendor, version, windows);
    if said.trim().is_empty() {
        number
    } else {
        format!("{}, version {number}", said.trim())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the driver line a performance capture's head carries).
    use super::*;

    #[test]
    fn the_windows_driver_version_is_four_dotted_parts() {
        // 32.0.101.6979, an Intel Arc driver.
        let packed = (32_u64 << 48) | (101 << 16) | 6979;
        assert_eq!(windows_driver_version(packed), "32.0.101.6979");
        assert_eq!(windows_driver_version(0), "0.0.0.0");
    }

    #[test]
    fn each_vendor_numbers_its_vulkan_driver_in_its_own_layout() {
        // NVIDIA 566.36: 566 << 22 | 36 << 14.
        assert_eq!(
            vulkan_driver_version(NVIDIA, (566 << 22) | (36 << 14), true),
            "566.36.0.0"
        );
        // Intel on Windows 101.6979: 101 << 14 | 6979.
        assert_eq!(
            vulkan_driver_version(INTEL, (101 << 14) | 6979, true),
            "101.6979"
        );
        // Intel elsewhere (Mesa) and everyone else: major.minor.patch.
        let mesa = (24 << 22) | (2 << 12) | 8;
        assert_eq!(vulkan_driver_version(INTEL, mesa, false), "24.2.8");
        assert_eq!(vulkan_driver_version(0x1002, mesa, true), "24.2.8");
    }

    #[test]
    fn the_driver_line_names_the_driver_and_the_card() {
        assert_eq!(
            driver_line("32.0.101.6979", 0x8086, 0xE20B),
            "32.0.101.6979 (vendor 0x8086, device 0xE20B)"
        );
        assert_eq!(
            driver_line(
                &vulkan_driver("NVIDIA", " 566.36 ", NVIDIA, (566 << 22) | (36 << 14), true),
                NVIDIA,
                0x2684
            ),
            "NVIDIA 566.36, version 566.36.0.0 (vendor 0x10DE, device 0x2684)"
        );
        // A driver that names nothing still has its number.
        assert_eq!(vulkan_driver("", "", 0x1002, 1 << 22, false), "1.0.0");
    }
}
