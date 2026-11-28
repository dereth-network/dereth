//! The position hashes: every choice the generator makes is a hash of a lattice point's global
//! coordinates and a running seed, so placements never depend on load order.

/// The landscape hash's sixteen bits for point `(x, y)` and `seed`, each taken as a 32-bit word.
// D2-03614
#[must_use]
#[allow(clippy::cast_sign_loss)] // the words' bits, wrapping arithmetic
pub fn hash16(x: i32, y: i32, seed: i32) -> u32 {
    let (x, y, s) = (x as u32, y as u32, seed as u32);
    let inner = x
        .wrapping_mul(y)
        .wrapping_mul(y)
        .wrapping_mul(s)
        .wrapping_mul(s)
        .wrapping_mul(0x2BD3_8901)
        .wrapping_add(0x6B3C_5F11);
    let v = s
        .wrapping_mul(0x6243_3D7D)
        .wrapping_sub(inner.wrapping_mul(x))
        .wrapping_sub(y.wrapping_mul(0x4A65_06DB));
    v >> 16
}

/// [`hash16`] as a fraction in `[0, 1)`: the sixteen bits times 2⁻¹⁶.
#[must_use]
pub fn fraction(x: i32, y: i32, seed: i32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // sixteen bits are exact in an f32
    let v = hash16(x, y, seed) as f32;
    v * (1.0 / 65_536.0)
}

/// [`fraction`] of lattice point `(x, y)` and a seed, the words' bits taken as signed.
#[must_use]
#[allow(clippy::cast_possible_wrap)] // the hash's arithmetic wraps
pub fn rand(x: u32, y: u32, seed: u32) -> f32 {
    // LINT-OK: the point and seed words' bits as signed words, not a float conversion
    fraction(x as i32, y as i32, seed as i32)
}

/// The point's scene hash: the sixteen-bit fraction that picks a scene among its kind's.
// D2-03732
#[must_use]
pub fn scene_fraction(x: u32, y: u32) -> f32 {
    let v = y
        .wrapping_mul(x)
        .wrapping_mul(x)
        .wrapping_mul(0x019A_266F)
        .wrapping_sub(0x4A65_06DB)
        .wrapping_mul(y)
        .wrapping_sub(x.wrapping_mul(0x6B3C_5F11))
        .wrapping_add(0xC649_DA05);
    #[allow(clippy::cast_precision_loss)] // sixteen bits
    let f = (v >> 16) as f32;
    f * (1.0 / 65_536.0)
}
