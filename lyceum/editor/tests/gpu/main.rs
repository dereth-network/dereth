//! Behaviour: none (tooling: the world editor, off screen over the retail dats)
//! The editor opened on the sample world over the retail dats, drawn off screen on a device: its
//! window (`editing`), its Characters tab (`characters`), its weenie editor (`weenies`) and its
//! world and dungeons (`world`), and the helpers they share.
//! Fixture: the retail dats in `$DERETH_TEST_DAT_DIR` and a device; run with `--test-threads=1`.

#![cfg(gpu)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use dereth_dat::testing::ScratchDir;
use dereth_input::host::HostEvent;
use dereth_input::keys::MouseButton;
use dereth_primitives::Vec3;
use lyceum_editor::app::EditorApp;
use lyceum_foundry::pick;

use editing::{
    change_in_world, choose_piece, difference, drawn, fly_for, grid_point, hold_key, hover, key,
    new_portal, spawn_of, type_in, world_sql, HIDEOUT_ENTRANCES, SERVER_BLANKS, SERVER_PORTALS,
};

const HOLTBURG: u16 = 0xA9B4;

mod characters;
mod editing;
mod weenies;
mod world;

/// One device at a time in this binary.
fn gpu_lock() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_tree(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

/// The pack tool's sample world, copied into a scratch folder.
fn sample(tag: &str) -> (ScratchDir, PathBuf) {
    dereth_dat::testing::require_dats();
    let dir = ScratchDir::new(tag).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    copy_tree(&from.join("holtburg"), &dir.path().join("holtburg"));
    std::fs::copy(from.join("world.lock"), dir.path().join("world.lock")).unwrap();
    std::fs::write(
        dir.path().join("world.toml"),
        "key = \"sample-world\"\npacks = [\"holtburg\"]\nout = \"build\"\n",
    )
    .unwrap();
    let world = dir.path().join("world.toml");
    (dir, world)
}

fn editor(world: &Path) -> EditorApp {
    editor_with(world, &[])
}

/// The editor on `world`, with `more` on its command line.
fn editor_with(world: &Path, more: &[&str]) -> EditorApp {
    // The model browser's pictures and placements are kept in cargo's own folder, and read no
    // server database from the user's cache; a test may name its own.
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("editor-cache");
    let argv: Vec<String> = [
        world.to_str().unwrap(),
        "--dats",
        dereth_dat::testing::dat_dir().to_str().unwrap(),
        "--headless",
        "--size",
        "800x600",
        "--landblock",
        "A9B4",
        "--no-weenies",
        "--thumbnails",
        cache.to_str().unwrap(),
    ]
    .iter()
    .chain(more)
    .map(|s| (*s).to_owned())
    .collect();
    let args = lyceum_editor::args::parse(&argv).unwrap();
    let cfg = lyceum_editor::args::runtime_config(&args).unwrap();
    EditorApp::open(&args, cfg).unwrap()
}

/// The frame drawn last: its width, height and pixels, red, green, blue, alpha.
fn capture(ed: &mut EditorApp, dir: &Path) -> (usize, usize, Vec<u8>) {
    let path = dir.join("frame.png");
    ed.capture(&path).unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    let channels = info.line_size / info.width as usize;
    let mut rgba = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    for px in buf[..info.buffer_size()].chunks_exact(channels) {
        rgba.extend_from_slice(&[px[0], px[1], px[2], if channels == 4 { px[3] } else { 255 }]);
    }
    (info.width as usize, info.height as usize, rgba)
}

/// Where a test leaves the frames worth looking at: cargo's own temporary folder.
fn shots(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("editor-shots")
        .join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pixel(img: &(usize, usize, Vec<u8>), x: f32, y: f32) -> [u8; 3] {
    let (w, h, px) = img;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (x, y) = (
        (x.round().max(0.0) as usize).min(w - 1),
        (y.round().max(0.0) as usize).min(h - 1),
    );
    let i = (y * w + x) * 4;
    [px[i], px[i + 1], px[i + 2]]
}

fn click(ed: &mut EditorApp, at: (f32, f32)) {
    ed.queue(HostEvent::CursorMoved {
        x: f64::from(at.0),
        y: f64::from(at.1),
    });
    ed.queue(HostEvent::MouseInput {
        button: MouseButton::Left,
        pressed: true,
    });
    ed.frame();
    ed.queue(HostEvent::MouseInput {
        button: MouseButton::Left,
        pressed: false,
    });
    ed.frame();
}

/// The sample's west stone, `0x0200040B` placed by the pack at (24, 24) on the ground: the first
/// static after Holtburg's own 114. The camera is put looking at it; answers its place.
fn stone_west(ed: &mut EditorApp) -> Vec3 {
    let z = ed.session.ground(HOLTBURG, 24.0, 24.0).unwrap();
    // From the south-west, so the north arrow is not drawn along the up one.
    ed.look_at(HOLTBURG, Vec3::new(24.0, 24.0, z + 1.5), 22.0, -40.0, -25.0);
    for _ in 0..3 {
        ed.frame();
    }
    let o = pick::block_origin(HOLTBURG);
    Vec3::new(o.x + 24.0, o.y + 24.0, z)
}
