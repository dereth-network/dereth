//! glam's rotations, projections and turning interpolation, with the same bits on every host.
//!
//! glam builds these from the host C runtime's `sin`, `cos` and the rest, which round differently
//! on Windows, Linux and macOS, so a rotation or a projection made with them can differ in the
//! last bit between machines, and so can everything placed or drawn through it. These are the same
//! matrices and quaternions laid out exactly as glam lays them out, their trigonometry taken from
//! [`dereth_primitives::num::math`] instead. The workspace's `clippy.toml` bans glam's own.
//!
//! Each module is named for the glam type it makes, and each function for the glam function it
//! stands in for: `mat4::from_rotation_z(a)` for `Mat4::from_rotation_z(a)`.

use dereth_primitives::num::math;

/// `sin` and `cos` of `x`.
fn sin_cos(x: f32) -> (f32, f32) {
    (math::sinf(x), math::cosf(x))
}

/// Rotations and projections as [`glam::Mat4`]s.
pub mod mat4 {
    use glam::{Mat4, Vec4};

    /// A turn of `angle` radians about the x axis.
    #[must_use]
    pub fn from_rotation_x(angle: f32) -> Mat4 {
        let (sina, cosa) = super::sin_cos(angle);
        Mat4::from_cols(
            Vec4::X,
            Vec4::new(0.0, cosa, sina, 0.0),
            Vec4::new(0.0, -sina, cosa, 0.0),
            Vec4::W,
        )
    }

    /// A turn of `angle` radians about the y axis.
    #[must_use]
    pub fn from_rotation_y(angle: f32) -> Mat4 {
        let (sina, cosa) = super::sin_cos(angle);
        Mat4::from_cols(
            Vec4::new(cosa, 0.0, -sina, 0.0),
            Vec4::Y,
            Vec4::new(sina, 0.0, cosa, 0.0),
            Vec4::W,
        )
    }

    /// A turn of `angle` radians about the z axis.
    #[must_use]
    pub fn from_rotation_z(angle: f32) -> Mat4 {
        let (sina, cosa) = super::sin_cos(angle);
        Mat4::from_cols(
            Vec4::new(cosa, sina, 0.0, 0.0),
            Vec4::new(-sina, cosa, 0.0, 0.0),
            Vec4::Z,
            Vec4::W,
        )
    }

    /// A left-handed perspective projection to depths 0 to 1: `fov_y` radians from the bottom of
    /// the view to its top, `aspect` its width over its height, between the planes `near` and
    /// `far`.
    #[must_use]
    pub fn perspective_lh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let (sin_fov, cos_fov) = super::sin_cos(0.5 * fov_y);
        let h = cos_fov / sin_fov;
        let w = h / aspect;
        let r = far / (far - near);
        Mat4::from_cols(
            Vec4::new(w, 0.0, 0.0, 0.0),
            Vec4::new(0.0, h, 0.0, 0.0),
            Vec4::new(0.0, 0.0, r, 1.0),
            Vec4::new(0.0, 0.0, -r * near, 0.0),
        )
    }

    /// [`perspective_lh`]'s right-handed twin.
    #[must_use]
    pub fn perspective_rh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let (sin_fov, cos_fov) = super::sin_cos(0.5 * fov_y);
        let h = cos_fov / sin_fov;
        let w = h / aspect;
        let r = far / (near - far);
        Mat4::from_cols(
            Vec4::new(w, 0.0, 0.0, 0.0),
            Vec4::new(0.0, h, 0.0, 0.0),
            Vec4::new(0.0, 0.0, r, -1.0),
            Vec4::new(0.0, 0.0, r * near, 0.0),
        )
    }
}

/// Rotations as [`glam::Mat3`]s.
pub mod mat3 {
    use glam::{Mat3, Vec3};

    /// A turn of `angle` radians about `axis`, which is of length one.
    #[must_use]
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Mat3 {
        let (sin, cos) = super::sin_cos(angle);
        let (xsin, ysin, zsin) = (axis * sin).into();
        let (x, y, z) = axis.into();
        let (x2, y2, z2) = (axis * axis).into();
        let omc = 1.0 - cos;
        let xyomc = x * y * omc;
        let xzomc = x * z * omc;
        let yzomc = y * z * omc;
        Mat3::from_cols(
            Vec3::new(x2 * omc + cos, xyomc + zsin, xzomc - ysin),
            Vec3::new(xyomc - zsin, y2 * omc + cos, yzomc + xsin),
            Vec3::new(xzomc + ysin, yzomc - xsin, z2 * omc + cos),
        )
    }
}

/// Rotations and their interpolation as [`glam::Quat`]s.
pub mod quat {
    use dereth_primitives::num::math;
    use glam::Quat;

    /// A turn of `angle` radians about the x axis.
    #[must_use]
    pub fn from_rotation_x(angle: f32) -> Quat {
        let (s, c) = super::sin_cos(angle * 0.5);
        Quat::from_xyzw(s, 0.0, 0.0, c)
    }

    /// A turn of `angle` radians about the y axis.
    #[must_use]
    pub fn from_rotation_y(angle: f32) -> Quat {
        let (s, c) = super::sin_cos(angle * 0.5);
        Quat::from_xyzw(0.0, s, 0.0, c)
    }

    /// A turn of `angle` radians about the z axis.
    #[must_use]
    pub fn from_rotation_z(angle: f32) -> Quat {
        let (s, c) = super::sin_cos(angle * 0.5);
        Quat::from_xyzw(0.0, 0.0, s, c)
    }

    /// `a · b`, summed in one order on every host: glam's own sums in the order its vector lanes
    /// do, which is not the same on x86 and ARM.
    fn dot(a: Quat, b: Quat) -> f32 {
        a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w
    }

    /// The turn `s` of the way from `from` to `to`, both of length one, at an even rate along the
    /// shorter way round; in a line, made of length one again, where the two are all but the same.
    /// The angle between them is the correctly rounded arc cosine where glam takes an approximation.
    #[must_use]
    pub fn slerp(from: Quat, to: Quat, s: f32) -> Quat {
        let (mut to, mut dot) = (to, dot(from, to));
        if dot < 0.0 {
            to = -to;
            dot = -dot;
        }
        if dot > 1.0 - f32::EPSILON {
            let q = from * (1.0 - s) + to * s;
            return q * (1.0 / self::dot(q, q).sqrt());
        }
        let theta = math::acosf(dot);
        let scale1 = math::sinf(theta * (1.0 - s));
        let scale2 = math::sinf(theta * s);
        let theta_sin = math::sinf(theta);
        (from * scale1 + to * scale2) * (1.0 / theta_sin)
    }
}

/// Rotations as [`glam::DQuat`]s.
pub mod dquat {
    use dereth_primitives::num::math;
    use glam::DQuat;

    /// A turn of `angle` radians about the y axis.
    #[must_use]
    pub fn from_rotation_y(angle: f64) -> DQuat {
        let half = angle * 0.5;
        DQuat::from_xyzw(0.0, math::sin(half), 0.0, math::cos(half))
    }
}

#[cfg(test)]
mod tests;
