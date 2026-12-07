//! A sampler asked for a level bias is made on any device: with the bias where the device's
//! samplers take one, and without it where they take none (a portability implementation over
//! Metal), whose shaders lay it on themselves.
//!
//! Behaviour: none (experimental)

use dereth_gfx::SamplerDesc;

#[test]
fn a_sampler_asked_for_a_level_bias_is_made_on_any_device_with_nothing_reported() {
    let mut d = crate::hardware();
    eprintln!("samplers take a bias: {}", d.caps().sampler_lod_bias);
    for lod_bias in [-1.0, -0.415, 0.0] {
        let s = d
            .create_sampler(&SamplerDesc {
                lod_bias,
                ..SamplerDesc::default()
            })
            .expect("a sampler");
        d.bind_sampler(s).expect("bound in the table");
    }
    crate::no_validation_errors();
}
