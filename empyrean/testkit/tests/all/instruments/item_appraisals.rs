//! ACE: Source/ACE.Server/Network/Structure/AppraiseInfo.cs::BuildProfile
//! An instrument: what the server answers when an ordinary character looks at each kind of thing in
//! the world, made fresh. One line for each kind, with the answer as it goes over the wire, so
//! that a reader of recorded answers can read these too.
//! Fixture: a virtual-time server on the retail dats and a world pack.

#[cfg(feature = "real-content")]
mod real {
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use empyrean_content::corrections::report::CorrectionsReport;
    use empyrean_content::PackContent;
    use empyrean_entity::enums::WeenieType;
    use empyrean_world::factories::world_object_factory::create_new_world_object_by_wcid_in_world;
    use empyrean_world::network::structure::appraise_info;
    use empyrean_world::world_objects::world_object;

    use crate::support::real_content_bot::real::{create_character_with, dats, pack};

    /// The pack at `APPRAISALS_WORLD`, any world's; without it the tests' own.
    fn world() -> PackContent {
        let Some(path) = std::env::var_os("APPRAISALS_WORLD") else {
            return pack();
        };
        PackContent::open(std::path::Path::new(&path))
            .unwrap_or_else(|e| panic!("the pack at {} (APPRAISALS_WORLD): {e}", path.display()))
    }

    /// Writes `class <tab> type <tab> the answer in hex` for every kind to the file
    /// `APPRAISALS_OUT`, or prints it, and says how many it made. `APPRAISALS_WORLD` names another
    /// world's pack.
    #[test]
    #[ignore = "instrument: writes the server's appraisal of every kind of thing; run explicitly by name"]
    fn what_the_server_answers_about_each_kind() {
        let world = world();
        // the corrections are part of reading the pack, so the answers have them; this says how many
        let fixes = CorrectionsReport::of(world.base());
        println!(
            "era {}; {} of {} corrections apply",
            fixes.era,
            fixes.summary().applies,
            fixes.summary().entries
        );
        let mut l = create_character_with(dats(), world, &[44, 6, 21, 22, 24]);
        l.enter_world();
        let looker = l.g;
        let w = &mut l.ts.world;

        let mut kinds: Vec<u32> = w
            .content
            .get_all_weenie_class_names()
            .iter()
            .map(|(id, _)| *id)
            .collect();
        kinds.sort_unstable();
        let (mut lines, mut made) = (String::new(), 0);
        let (mut not_made, mut no_answer) = (Vec::new(), Vec::new());
        for class in kinds {
            let Some(kind) = w.content.get_cached_weenie(class).map(|k| k.weenie_type) else {
                continue;
            };
            if matches!(kind, WeenieType::Admin | WeenieType::Sentinel) {
                continue;
            }
            let Some(thing) = create_new_world_object_by_wcid_in_world(w, class) else {
                not_made.push(class);
                continue;
            };
            let thing = {
                let id = thing.guid;
                assert!(w.objects.insert(thing).is_ok(), "{class}: its id is taken");
                id
            };
            // some things answer only in their place in the world, as a house's sign needs its house
            let answer = catch_unwind(AssertUnwindSafe(|| {
                appraise_info::appraise_info_new(w, thing, looker, true)
            }));
            let Ok(answer) = answer else {
                no_answer.push(class);
                continue;
            };
            let mut wire = Vec::new();
            appraise_info::write(&mut wire, &answer);
            write!(lines, "{class}\t{kind:?}\t").expect("a string takes it");
            for b in wire {
                write!(lines, "{b:02x}").expect("a string takes it");
            }
            lines.push('\n');
            world_object::destroy(w, thing, false, false);
            made += 1;
        }
        match std::env::var_os("APPRAISALS_OUT") {
            Some(path) => std::fs::File::create(&path)
                .and_then(|mut f| f.write_all(lines.as_bytes()))
                .unwrap_or_else(|e| panic!("{} (APPRAISALS_OUT): {e}", path.display())),
            None => print!("{lines}"),
        }
        println!("{made} kinds answered for");
        println!("{} not made: {not_made:?}", not_made.len());
        println!("{} with no answer alone: {no_answer:?}", no_answer.len());
        assert!(made > 0, "no kind of thing was made");
    }
}
