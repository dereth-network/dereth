//! What the shaders that choose what is drawn rely on.

/// A driver for Direct3D lost half of every workgroup's sums in the memory it shares, and with them
/// every other strip of the land, though what it was given was right. So nothing is kept there.
#[test]
fn what_is_drawn_is_added_up_without_memory_a_workgroup_shares() {
    let text = include_str!("../../src/shaders/choose.wgsl");
    let code: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(l))
        .collect();
    assert!(code.contains("@compute"));
    for shared in ["var<workgroup>", "workgroupBarrier", "workgroupUniformLoad"] {
        assert!(!code.contains(shared), "{shared}");
    }
}
