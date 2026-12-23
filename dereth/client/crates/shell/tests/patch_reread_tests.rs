//! After a data patch, the interfaces draw the patched records: a record of the classic portal
//! patched through the data-patch path is the one the classic interface's art reads, though the
//! interface was built over the files before the patch.

use super::*;
use crate::{app::CoreApp, platform::host::NullHost};
use dereth_dat::overlay::OverlayDir;
use dereth_primitives::DataId;
use dereth_protocol::admin::DddData;

/// The record patched: the classic character screen's left panel.
const PATCHED: u32 = dereth_classic_ui::art::CHARACTER_PANEL;
/// The record whose picture it is patched to: another full-screen picture of the same portal.
const REPLACEMENT: u32 = 0x0600_1239;

struct Client {
    app: CoreApp<NullHost>,
    shell: ClientShell<NullHost>,
    art: std::sync::Arc<dereth_classic_ui::art::ClassicArt>,
}

impl Client {
    /// The client over a world drawn from the files before Throne of Destiny, its overlay kept in
    /// `overlay` (empty), with the classic interface built over the files as they open.
    fn new(state: &std::path::Path, overlay: &std::path::Path) -> Self {
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: 800,
            height: 600,
            dat_dir: dereth_dat::testing::both_sets_dir(),
            world_base: Some(dereth_primitives::ContainerEra::Classic),
            overlay_dat_dir: Some(overlay.to_path_buf()),
            preferences_file: state.join("prefs.ini"),
            ..Default::default()
        };
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            |_| Ok(dereth_client_runtime::app::Platform::headless(800, 600)),
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
        )
        .expect("both dat sets and a device-free presentation");
        let mut shell =
            ClientShell::with_window_events(app.window.raw_handle(), Default::default());
        app.start_shell(&mut shell).expect("real input and UI");
        struct Fonts;
        impl dereth_classic_dat::fonts::FontSource for Fonts {
            fn rasterize(
                &self,
                _: &dereth_classic_dat::fonts::FontSpec,
            ) -> Result<dereth_classic_dat::fonts::FontAtlas, String> {
                Ok(Default::default())
            }
        }
        // As the classic interface is brought up: its portal is the world's, as it opened.
        let portal = dereth_classic_dat::ClassicPortal::of_store(&app.store)
            .expect("the world's own portal is the classic one");
        let art = std::sync::Arc::new(
            dereth_classic_ui::art::ClassicArt::new(portal, &Fonts).expect("the art"),
        );
        let mut ui = dereth_classic_ui::runtime::ClassicUi::new(
            dereth_classic_ui::resources::Resources::new(
                std::sync::Arc::clone(&art),
                Err("World creation tables unavailable".into()),
                None,
            ),
            dereth_classic_ui::art::ClassicPaths {
                state: state.join("classic"),
            },
            dereth_classic_ui::panels::factory,
            (800, 600),
        );
        ui.start(&mut app.ui_context())
            .expect("the classic interface starts");
        shell.classic.ui = Some(ui);
        let mut c = Self { app, shell, art };
        c.frame();
        c
    }

    fn frame(&mut self) {
        assert!(self.app.frame(&mut self.shell));
    }

    /// Patch `id` of the portal to `payload` through the data-patch path, and end the patch as
    /// `DDD_EndDDD` does.
    fn patch(&mut self, id: u32, payload: &[u8]) {
        let iteration = self
            .app
            .store
            .portal()
            .entry(DataId(id))
            .map_or(0, |e| e.iteration)
            + 1;
        let m = DddData {
            dat_file_type: 0,
            dat_file_id: 1,
            resource_type: 0x0C,
            resource_id: id,
            iteration,
            compressed: 0,
            version: 1,
            data_size: u32::try_from(payload.len()).expect("small") + 4,
            data: payload.to_vec(),
        };
        let (outcome, _) = self.app.ddd.on_data(&m);
        assert!(outcome.wrote(), "the patch is written: {outcome:?}");
        self.app.ddd_invalidation = Some(self.app.ddd.on_end());
        self.app.invalidate_after_ddd();
    }
}

/// Behaviour: net.dat-patch.every-view-reads-the-patched-records
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn the_classic_interface_draws_a_portal_record_patched_after_it_was_built() {
    let state =
        dereth_dat::testing::ScratchDir::new("patch-reread-state").expect("a scratch directory");
    let overlay = dereth_dat::testing::ScratchDir::new("patch-reread").expect("a scratch folder");
    let overlay = overlay.path().join("overlay");
    OverlayDir::new(&overlay).expect("an overlay folder");
    let mut c = Client::new(state.path(), &overlay);

    let before = c.art.image(PATCHED).expect("the 2005 panel decodes");
    // The replacement's picture, as a record of the patched id: a picture record names itself.
    let mut replacement = c
        .app
        .store
        .portal()
        .read(DataId(REPLACEMENT))
        .expect("the replacement record");
    replacement[..4].copy_from_slice(&PATCHED.to_le_bytes());
    let want = c.art.image(REPLACEMENT).expect("the replacement decodes");
    assert!(*before != *want, "the two pictures differ");

    let generation = c.app.store_generation();
    let assets = std::sync::Arc::clone(&c.app.anim_assets);
    c.patch(PATCHED, &replacement);
    assert_eq!(
        c.app.store_generation(),
        generation + 1,
        "the files reopened"
    );
    assert!(
        c.app.store.portal().read(DataId(PATCHED)).expect("reads") == replacement,
        "the reopened files read the patched record"
    );
    assert!(
        !std::sync::Arc::ptr_eq(&assets, &c.app.anim_assets),
        "the preview spaces' assets are built over the reopened files"
    );

    c.frame();
    let after = c.art.image(PATCHED).expect("the patched panel decodes");
    assert!(
        *after == *want,
        "the classic interface's art reads the patched record, not the one it decoded before"
    );
    assert!(
        c.art.portal().get(PATCHED) == Some(replacement),
        "the art reads the reopened files"
    );
}

/// **A screen built after a patch is built from the layouts patched in**, one the interface had
/// loaded before included: the intro's layout is patched to show another picture, and an intro
/// built then names that picture.
///
/// Behaviour: net.dat-patch.every-view-reads-the-patched-records
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_layout_loaded_before_the_patch_is_read_again() {
    const INTRO: DataId = DataId(0x2100_0001);
    const HELD: u32 = 0x0600_6EBC;
    const SENT: u32 = 0x0600_610F;
    let state =
        dereth_dat::testing::ScratchDir::new("patch-layout-state").expect("a scratch directory");
    let overlay = dereth_dat::testing::ScratchDir::new("patch-layout").expect("a scratch folder");
    let overlay = overlay.path().join("overlay");
    OverlayDir::new(&overlay).expect("an overlay folder");
    let mut c = Client::new(state.path(), &overlay);
    // The intro's layout, as a screen built from it now loads it.
    let names = |c: &mut Client, picture: u32| {
        let ui = &mut c.shell.modern.ui.as_mut().expect("the interface").ui;
        let root = dereth_ui_screens::env::create_and_add_root_element(
            ui,
            dereth_ui::framework::LayoutEnum(0x1000_0002),
            dereth_ui::ElementId(0x1000_0419),
        )
        .expect("the intro's root");
        ui.remove_and_delete_root(root);
        let layout = ui.lib.get(INTRO).expect("the layout is loaded");
        format!("{layout:?}").contains(&format!("{:?}", DataId(picture)))
    };
    assert!(names(&mut c, HELD), "the files' own picture");

    let entry = c.app.store.local().entry(INTRO).expect("the layout");
    let mut payload = c.app.store.local().read(INTRO).expect("the record");
    let at = payload
        .windows(4)
        .position(|w| w == HELD.to_le_bytes())
        .expect("the layout names its picture");
    payload[at..at + 4].copy_from_slice(&SENT.to_le_bytes());
    let m = DddData {
        dat_file_type: 1,
        dat_file_id: 3,
        resource_type: 0x23,
        resource_id: INTRO.0,
        iteration: entry.iteration + 1,
        compressed: 0,
        version: 1,
        data_size: u32::try_from(payload.len()).expect("small") + 4,
        data: payload,
    };
    let (outcome, _) = c.app.ddd.on_data(&m);
    assert!(outcome.wrote(), "the patch is written: {outcome:?}");
    c.app.ddd_invalidation = Some(c.app.ddd.on_end());
    c.app.invalidate_after_ddd();
    c.frame();
    assert!(!names(&mut c, HELD), "the patched layout's picture alone");
}

/// **Creation reads the creation table the world patched in**: a client over the end of retail's
/// files, sent the world's own creation table (its starting areas, `Arwic` and `Kehan`) through the
/// data-patch path before it makes a character, reads its files again, and the creation tables it
/// shows are the patched one's, not the one its files held.
///
/// So does the classic interface's creation, though the interface was built before the patch.
///
/// Behaviour: net.dat-patch.every-view-reads-the-patched-records
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn creation_reads_the_creation_table_the_world_patched_in() {
    use dereth_assets::Decode as _;
    let state =
        dereth_dat::testing::ScratchDir::new("patch-chargen-state").expect("a scratch directory");
    let overlay = dereth_dat::testing::ScratchDir::new("patch-chargen").expect("a scratch folder");
    let overlay = overlay.path().join("overlay");
    OverlayDir::new(&overlay).expect("an overlay folder");
    let cfg = dereth_client_runtime::config::Config {
        headless: true,
        connect: false,
        sound: false,
        world: false,
        width: 800,
        height: 600,
        dat_dir: dereth_dat::testing::dat_dir(),
        overlay_dat_dir: Some(overlay.clone()),
        preferences_file: state.path().join("prefs.ini"),
        ..Default::default()
    };
    let mut app = CoreApp::<NullHost>::bring_up_with_store(
        cfg,
        None,
        |_| Ok(dereth_client_runtime::app::Platform::headless(800, 600)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
    )
    .expect("the end of retail's files and a device-free presentation");
    let mut shell = ClientShell::with_window_events(app.window.raw_handle(), Default::default());
    app.start_shell(&mut shell).expect("real input and UI");
    assert!(app.frame(&mut shell));
    // The classic interface, built with the creation tables as they are before the patch.
    let before = shell.modern.ui.as_ref().expect("the shell's interface");
    shell.classic.ui = Some(dereth_classic_ui::runtime::ClassicUi::new(
        dereth_classic_ui::resources::Resources {
            creation: before.classic_creation_data(),
            ..Default::default()
        },
        dereth_classic_ui::art::ClassicPaths {
            state: state.path().join("classic"),
        },
        dereth_classic_ui::panels::factory,
        (800, 600),
    ));

    let id = DataId(0x0E00_0002);
    let held = dereth_assets::tables::CharGen::decode_payload(
        id,
        &app.store.portal().read(id).expect("the creation table"),
    )
    .expect("it decodes");
    let at = |cell: u32| dereth_primitives::Position {
        cell: dereth_primitives::CellId(cell),
        frame: dereth_primitives::Frame::default(),
    };
    let served = held
        .with_world_starts(&[
            ("Start: Kehan".into(), at(0x7A65_0010)),
            ("Start: Arwic".into(), at(0x6498_002C)),
        ])
        .expect("starting areas");
    let iteration = app.store.portal().entry(id).map_or(0, |e| e.iteration) + 1;
    let payload = served.encode();
    let m = DddData {
        dat_file_type: 0,
        dat_file_id: 1,
        resource_type: 0x0C,
        resource_id: id.0,
        iteration,
        compressed: 0,
        version: 1,
        data_size: u32::try_from(payload.len()).expect("small") + 4,
        data: payload,
    };
    let (outcome, _) = app.ddd.on_data(&m);
    assert!(outcome.wrote(), "the patch is written: {outcome:?}");
    app.ddd_invalidation = Some(app.ddd.on_end());
    app.invalidate_after_ddd();
    assert!(app.frame(&mut shell));
    assert_eq!(
        shell.shared.files_read,
        app.store_generation(),
        "the interfaces read the patched files again"
    );
    let tables = crate::ui::load_chargen_tables(&*app.store, &app.store).expect("the tables load");
    let names: Vec<&str> = tables
        .world
        .chargen
        .starter_areas
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["Arwic", "Kehan"],
        "creation offers the world's starting areas"
    );
    let classic = shell.classic.ui.as_ref().expect("the classic interface");
    let creation = classic.creation_data().expect("the creation tables");
    let names: Vec<&str> = creation.areas.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Arwic", "Kehan"], "so does the classic interface's");
    assert!(tables
        .world
        .chargen
        .heritage_groups
        .values()
        .all(|h| h.primary_start_areas == [0, 1]));
}
