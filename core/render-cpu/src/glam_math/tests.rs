//! Behaviour: none (the client's own arithmetic: glam's matrices with portable trigonometry)

use super::*;
use glam::{DQuat, Mat3, Mat4, Quat, Vec3};

/// Each value of `a` within `eps` of `b`'s.
fn near(a: &[f32], b: &[f32], eps: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= eps)
}

/// The angles and the turned quaternions the tests take.
const ANGLES: [f32; 5] = [-2.5, -0.3, 0.0, 0.7, std::f32::consts::FRAC_PI_2];

fn quats() -> [(Quat, Quat, f32); 3] {
    [
        (quat::from_rotation_x(0.4), quat::from_rotation_z(1.9), 0.3),
        (
            quat::from_rotation_y(-1.2),
            quat::from_rotation_x(2.8),
            0.75,
        ),
        (
            quat::from_rotation_z(0.5),
            -quat::from_rotation_z(0.5001),
            0.5,
        ),
    ]
}

/// **They are glam's own, laid out as glam lays them out**: every rotation, projection and turning
/// interpolation agrees with glam's to within a few units in the last place, which is all their
/// trigonometry may change.
#[test]
#[allow(clippy::disallowed_methods)] // glam's own, as the reference for the layout
fn they_are_glams_own_laid_out_as_glam_lays_them_out() {
    let axis = Vec3::new(0.3, -0.5, 0.8).normalize();
    for a in ANGLES {
        let pairs: [(Mat4, Mat4); 3] = [
            (mat4::from_rotation_x(a), Mat4::from_rotation_x(a)),
            (mat4::from_rotation_y(a), Mat4::from_rotation_y(a)),
            (mat4::from_rotation_z(a), Mat4::from_rotation_z(a)),
        ];
        for (ours, glams) in pairs {
            assert!(
                near(&ours.to_cols_array(), &glams.to_cols_array(), 1e-6),
                "{a}"
            );
        }
        let quats: [(Quat, Quat); 3] = [
            (quat::from_rotation_x(a), Quat::from_rotation_x(a)),
            (quat::from_rotation_y(a), Quat::from_rotation_y(a)),
            (quat::from_rotation_z(a), Quat::from_rotation_z(a)),
        ];
        for (ours, glams) in quats {
            assert!(near(&ours.to_array(), &glams.to_array(), 1e-6), "{a}");
        }
        assert!(near(
            &mat3::from_axis_angle(axis, a).to_cols_array(),
            &Mat3::from_axis_angle(axis, a).to_cols_array(),
            1e-6
        ));
        let d = dquat::from_rotation_y(f64::from(a));
        let g = DQuat::from_rotation_y(f64::from(a));
        assert!((d - g).length() < 1e-15, "{a}");
    }
    for (fov, aspect, near_plane, far_plane) in [(1.0, 1.5, 0.1, 1000.0), (1.6, 0.75, 0.25, 900.0)]
    {
        assert!(near(
            &mat4::perspective_lh(fov, aspect, near_plane, far_plane).to_cols_array(),
            &Mat4::perspective_lh(fov, aspect, near_plane, far_plane).to_cols_array(),
            1e-5
        ));
        assert!(near(
            &mat4::perspective_rh(fov, aspect, near_plane, far_plane).to_cols_array(),
            &Mat4::perspective_rh(fov, aspect, near_plane, far_plane).to_cols_array(),
            1e-5
        ));
    }
    for (from, to, s) in quats() {
        assert!(near(
            &quat::slerp(from, to, s).to_array(),
            &from.slerp(to, s).to_array(),
            2e-6
        ));
    }
}

/// The bits of `values`, as one line.
fn bits(values: &[f32]) -> String {
    values
        .iter()
        .map(|v| format!("{:08X}", v.to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An angle whose cosine macOS's C runtime rounds the other way where it takes the sine and the
/// cosine together, as glam does: about 0.0029 radians.
const SMALL: u32 = 0x3B3D_FD26;

/// **They are the same bits on every host**: a rotation, a projection, a turn about an axis, a
/// quaternion and a turn half way, pinned to the bit at an angle the host C runtimes round
/// differently, so glam's own fail here on at least one of them.
#[test]
fn they_are_the_same_bits_on_every_host() {
    // A value only known when it runs, as a client's angles are: a constant is folded as it builds.
    let a = std::hint::black_box(f32::from_bits(SMALL));
    let axis = Vec3::new(0.3, -0.5, 0.8).normalize();
    let (from, to, s) = quats()[0];
    let got = [
        bits(&mat4::from_rotation_z(a).to_cols_array()[..2]),
        bits(&mat4::perspective_lh(2.0 * a, 1.5, 0.1, 1000.0).to_cols_array()[..6]),
        bits(&mat3::from_axis_angle(axis, a).to_cols_array()),
        bits(&quat::from_rotation_x(2.0 * a).to_array()),
        bits(&quat::slerp(from, to, s).to_array()),
        format!("{:016X}", dquat::from_rotation_y(0.7).y.to_bits()),
    ];
    assert_eq!(
        got,
        [
            "3F7FFFBA 3B3DFD15",
            "4365F6B5 00000000 00000000 00000000 00000000 43AC7908",
            "3F7FFFC0 3B197DFB 3AC00D27 BB199369 3F7FFFCC 3A65DAC2 BABFC895 BA66BF54 3F7FFFE8",
            "3B3DFD15 00000000 00000000 3F7FFFBA",
            "3E1AB888 00000000 3E90970D 3F7283B4",
            "3FD5F209A5390A8B",
        ]
    );
}
