//! What a picture, an edit, another month and other files cost, counted.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::ThreadId;

use dereth_dat::ContainerEra;
use dereth_primitives::{DataId, Vec3};
use lyceum_stage::{world, Changed, Files, Look, Stage, Thing, What, Work};

use crate::toy::{at, Toy, BOX, BOX_AT, HOME, HOUSE, LEVEL, NORTH, TOWER};
use crate::{settle, stage, SIZE};

/// A record on the card, in bytes.
const RECORD: u64 = 48;

/// What `stage` did since `before`.
fn since(stage: &Stage, before: Work) -> Work {
    let now = stage.work();
    Work {
        pictures: now.pictures - before.pictures,
        writes: now.writes - before.writes,
        things: now.things - before.things,
        bytes: now.bytes - before.bytes,
    }
}

/// A box of the host's in the village, `x` meters from its landblock's west edge.
fn thing(x: f32) -> Thing {
    Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: at([x, 10.0, LEVEL]),
        model: Some(BOX),
        ..Thing::default()
    }
}

#[test]
fn a_draw_with_nothing_new_draws_nothing_and_sends_nothing() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let before = stage.work();
    for _ in 0..100 {
        assert!(!stage.draw(&look, SIZE));
    }
    assert_eq!(since(&stage, before), Work::default());
}

#[test]
fn an_edit_is_one_record_written_and_the_next_picture_has_it() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.fill((0..500).map(|i: u16| (i.into(), thing(f32::from(i) * 0.3))));
    settle(&mut stage, &look);

    let one = Work {
        pictures: 1,
        writes: 1,
        things: 1,
        bytes: RECORD,
    };
    let mut now = thing(60.0);
    let edits: [fn(&mut Thing); 6] = [
        |t| t.frame.origin.x += 5.0,
        |t| t.size = 2.5,
        |t| t.tint = Some([200, 100, 50]),
        |t| t.last = 7,
        |t| t.kind = 3,
        |t| t.hidden = true,
    ];
    for edit in edits {
        edit(&mut now);
        let before = stage.work();
        stage.set(200, Some(now));
        assert!(stage.draw(&look, SIZE));
        assert_eq!(since(&stage, before), one);
        assert!(!stage.draw(&look, SIZE), "it is shown already");
    }

    let before = stage.work();
    stage.set(200, None);
    assert!(stage.draw(&look, SIZE));
    assert_eq!(since(&stage, before), one, "taken away");
}

#[test]
fn a_thing_set_to_what_it_is_costs_nothing() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.set(1, Some(thing(10.0)));
    settle(&mut stage, &look);
    let before = stage.work();
    stage.set(1, Some(thing(10.0)));
    stage.set(2, None);
    assert!(!stage.draw(&look, SIZE));
    assert_eq!(since(&stage, before), Work::default());
}

#[test]
fn marked_land_costs_a_bit_for_every_landblock_and_no_picture_twice() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let before = stage.work();
    stage.mark_land([HOME, NORTH, HOME]);
    assert!(stage.draw(&look, SIZE));
    let marked = Work {
        pictures: 1,
        bytes: 65_536 / 8,
        ..Work::default()
    };
    assert_eq!(since(&stage, before), marked);
    // The same ones in another order.
    stage.mark_land([NORTH, HOME]);
    assert!(!stage.draw(&look, SIZE));
    assert_eq!(since(&stage, before), marked);
    stage.mark_land([]);
    assert!(stage.draw(&look, SIZE));
}

#[test]
fn another_month_is_a_picture_and_no_record() {
    let mut look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let months = |i: u16| Thing {
        first: i % 12,
        last: i % 12 + 3,
        ..thing(f32::from(i))
    };
    stage.fill((0..100).map(|i| (i.into(), months(i))));
    settle(&mut stage, &look);
    for month in 1..12 {
        look.month = month;
        let before = stage.work();
        assert!(stage.draw(&look, SIZE));
        let did = since(&stage, before);
        assert_eq!((did.pictures, did.writes, did.things), (1, 0, 0));
        assert!(did.bytes < 8192, "only the picture's own facts are sent");
    }
}

#[test]
fn things_stood_together_are_one_write() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.set(0, Some(thing(1.0)));
    settle(&mut stage, &look);
    let before = stage.work();
    stage.fill((1..=5_000).map(|i: u16| (i.into(), thing(f32::from(i) * 0.02))));
    assert!(stage.draw(&look, SIZE));
    let did = since(&stage, before);
    assert_eq!((did.writes, did.things), (1, 5_000));
    assert_eq!(did.bytes, 5_000 * RECORD + facts(&mut stage, &look));

    stage.clear();
    assert!(stage.draw(&look, SIZE));
    assert_eq!(stage.stand(What::Thing(7)), None);
    let village = What::Object {
        block: HOME,
        index: 0,
    };
    assert!(stage.stand(village).is_some(), "the files' own stay");
}

/// How many bytes a picture's own facts are.
fn facts(stage: &mut Stage, look: &Look) -> u64 {
    let before = stage.work();
    let other = Look {
        month: look.month + 1,
        ..look.clone()
    };
    assert!(stage.draw(&other, SIZE));
    since(stage, before).bytes
}

#[test]
fn a_model_is_read_once_however_many_things_use_it() {
    let look = Look::default();
    let files = Toy::village().shared();
    let mut stage = stage(&files, &look);
    // The village has a box, and a tower of two more.
    let read = files.times_read(BOX);
    stage.fill((0..1_000).map(|i: u16| (i.into(), thing(f32::from(i) * 0.1))));
    settle(&mut stage, &look);
    assert_eq!(files.times_read(BOX), read);
    assert_eq!(files.times_read(TOWER), 1);
}

#[test]
fn the_same_files_read_again_draw_and_send_nothing() {
    let look = Look::default();
    let files = Toy::village().shared();
    let mut stage = stage(&files, &look);
    stage.set(1, Some(thing(10.0)));
    settle(&mut stage, &look);
    let before = stage.work();
    let read = files.times_read(BOX);
    stage.read(files.clone());
    assert_eq!(settle(&mut stage, &look), 0);
    assert_eq!(since(&stage, before), Work::default());
    assert!(files.times_read(BOX) > read, "they were read");
}

#[test]
fn of_other_files_only_what_differs_is_sent() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let before = stage.work();
    let mut moved = Toy::village();
    let [x, y, z] = BOX_AT;
    moved.stand([x + 3.0, y, z]);
    stage.read(moved.shared());
    assert_eq!(settle(&mut stage, &look), 1);
    let did = since(&stage, before);
    assert_eq!((did.writes, did.things, did.bytes), (1, 1, RECORD));
    let stand = stage.stand(What::Object {
        block: HOME,
        index: 0,
    });
    assert_eq!(stand.map(|s| s.frame), Some(at([x + 3.0, y, z])));

    // Other land is all that is sent, and nothing that stands on it.
    let before = stage.work();
    let mut raised = Toy::village();
    raised.stand([x + 3.0, y, z]);
    raised.put_land(NORTH, |x, _| (12 + x, 0));
    stage.read(raised.shared());
    assert_eq!(settle(&mut stage, &look), 1);
    let did = since(&stage, before);
    assert_eq!((did.writes, did.things), (0, 0));
    assert!(did.bytes > 0);
}

/// The number of the record of `block` that `end` names: its land, or what stands on it.
fn of(block: u16, end: u32) -> DataId {
    DataId(u32::from(block) << 16 | end)
}

#[test]
fn of_files_whose_differences_are_known_only_those_are_read() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let before = stage.work();
    let [x, y, z] = BOX_AT;
    let moved = || {
        let mut files = Toy::village();
        files.stand([x + 3.0, y, z]);
        files
    };
    let files = moved().shared();
    let changed = Changed {
        cell: vec![of(HOME, 0xFFFE)],
        ..Changed::default()
    };
    stage.change(files.clone(), &changed);
    assert_eq!(settle(&mut stage, &look), 1);
    let did = since(&stage, before);
    assert_eq!((did.writes, did.things, did.bytes), (1, 1, RECORD));
    assert_eq!(files.times_read(of(HOME, 0xFFFF)), 0);
    assert_eq!(files.times_read(BOX), 0);

    // Raised land is read alone, and shown as if all of it had been.
    let before = stage.work();
    let mut raised = moved();
    raised.put_land(NORTH, |x, _| (12 + x, 0));
    let files = raised.shared();
    let changed = Changed {
        cell: vec![of(NORTH, 0xFFFF)],
        ..Changed::default()
    };
    stage.change(files.clone(), &changed);
    assert_eq!(settle(&mut stage, &look), 1);
    assert_eq!(since(&stage, before).writes, 0);
    assert_eq!(files.times_read(of(HOME, 0xFFFF)), 0);
    let north = world(u32::from(NORTH) << 16, Vec3::new(24.0, 24.0, 0.0)).truncate();
    assert_eq!(stage.ground(north).map(|g| g.0), Some(26.0));

    // Nothing changed is nothing done.
    let before = stage.work();
    stage.change(files, &Changed::default());
    assert!(!stage.busy());
    assert!(!stage.draw(&look, SIZE));
    assert_eq!(since(&stage, before), Work::default());
}

#[test]
fn a_changed_model_is_read_with_all_that_is_made_of_it() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.set(1, Some(thing(10.0)));
    settle(&mut stage, &look);
    let radius = stage.bounds(BOX).expect("a box").1;
    let tower = stage.bounds(TOWER).expect("a tower").1;

    // Another box, of which the tower is made: both are read, and the house isn't.
    let mut files = Toy::village();
    files.grow_box(4.0);
    let files = files.shared();
    let changed = Changed {
        portal: vec![BOX],
        ..Changed::default()
    };
    let before = stage.work();
    stage.change(files.clone(), &changed);
    settle(&mut stage, &look);
    assert_eq!(since(&stage, before).things, 0, "no thing is another");
    assert!(stage.bounds(BOX).expect("a box").1 > radius);
    assert!(stage.bounds(TOWER).expect("a tower").1 > tower);
    assert_eq!(files.times_read(BOX), 1);
    assert_eq!(files.times_read(HOUSE), 0);

    // One the files lacked stood as a marker, and is read once they have it.
    let mut lacks = Toy::village();
    let record = lacks.take_portal(TOWER);
    stage.change(
        lacks.shared(),
        &Changed {
            portal: vec![BOX, TOWER],
            ..Changed::default()
        },
    );
    settle(&mut stage, &look);
    assert_eq!(stage.bounds(TOWER), None);
    assert_eq!(stage.bounds(BOX).expect("a box").1, radius);
    let mut has = Toy::village();
    has.put_portal(TOWER, record);
    stage.change(
        has.shared(),
        &Changed {
            portal: vec![TOWER],
            ..Changed::default()
        },
    );
    settle(&mut stage, &look);
    assert_eq!(stage.bounds(TOWER).expect("a tower").1, tower);
}

#[test]
fn a_changed_color_is_seen_wherever_it_is_used() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    let before = stage.work();
    let mut files = Toy::village();
    let changed = Changed {
        portal: vec![files.paint_boxes(0xFF10_2030)],
        ..Changed::default()
    };
    stage.change(files.shared(), &changed);
    assert_eq!(settle(&mut stage, &look), 1);
    let did = since(&stage, before);
    assert_eq!(did.things, 0);
    assert!(did.bytes > 0, "the box's and the tower's faces");
}

#[test]
fn files_changed_again_before_they_were_read_miss_nothing() {
    let look = Look::default();
    let [x, y, z] = BOX_AT;
    let month = |n: u8| {
        let mut files = Toy::village();
        if n >= 1 {
            files.stand([x + 3.0, y, z]);
        }
        if n >= 2 {
            files.put_land(NORTH, |x, _| (12 + x, 0));
        }
        if n >= 3 {
            files.grow_box(4.0);
        }
        files.shared()
    };
    let changes = [
        Changed {
            cell: vec![of(HOME, 0xFFFE)],
            ..Changed::default()
        },
        Changed {
            cell: vec![of(NORTH, 0xFFFF)],
            ..Changed::default()
        },
        Changed {
            portal: vec![BOX],
            ..Changed::default()
        },
    ];
    let mut stage = stage(&month(0), &look);
    for (n, changed) in (1..).zip(&changes) {
        stage.change(month(n), changed);
        stage.draw(&look, SIZE);
    }
    settle(&mut stage, &look);
    let village = What::Object {
        block: HOME,
        index: 0,
    };
    let stands = stage.stand(village).expect("the box").frame;
    assert_eq!(stands, at([x + 3.0, y, z]));
    let north = world(u32::from(NORTH) << 16, Vec3::new(24.0, 24.0, 0.0)).truncate();
    assert_eq!(stage.ground(north).map(|g| g.0), Some(26.0));
    assert!(stage.bounds(BOX).expect("a box").1 > 2.0);
    // And all the way back.
    for (n, changed) in (0..3).zip(&changes).rev() {
        stage.change(month(n), changed);
    }
    settle(&mut stage, &look);
    assert_eq!(stage.stand(village).expect("the box").frame, at(BOX_AT));
    assert_eq!(stage.ground(north).map(|g| g.0), Some(LEVEL));
    assert!(stage.bounds(BOX).expect("a box").1 < 2.0);
}

/// The village's files, which give nothing out until they are opened.
struct Shut {
    files: Toy,
    open: Mutex<bool>,
    opened: Condvar,
    /// The thread that draws, which must not ask.
    drawing: ThreadId,
}

impl Shut {
    fn open(&self) {
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.opened.notify_all();
    }

    fn wait(&self) {
        assert_ne!(
            std::thread::current().id(),
            self.drawing,
            "the drawing thread asks for a record"
        );
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        while !*open {
            open = self
                .opened
                .wait(open)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Files for Shut {
    fn portal(&self, id: DataId) -> Option<Vec<u8>> {
        self.wait();
        self.files.portal(id)
    }

    fn cell(&self, id: DataId) -> Option<Vec<u8>> {
        self.wait();
        self.files.cell(id)
    }

    fn era(&self, id: DataId) -> ContainerEra {
        self.files.era(id)
    }

    fn cell_era(&self) -> ContainerEra {
        self.files.cell_era()
    }
}

#[test]
fn no_picture_waits_for_a_file() {
    let files = Arc::new(Shut {
        files: Toy::village(),
        open: Mutex::new(false),
        opened: Condvar::new(),
        drawing: std::thread::current().id(),
    });
    let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let mut stage = Stage::new(&device, &queue, files.clone());
    let look = Look::default();
    stage.set(1, Some(thing(10.0)));
    assert!(stage.draw(&look, SIZE), "the thing is a marker on no land");
    assert!(stage.busy());
    assert_eq!(stage.bounds(BOX), None);
    stage.set(1, Some(thing(20.0)));
    assert!(stage.draw(&look, SIZE), "and can be edited meanwhile");
    files.open();
    settle(&mut stage, &look);
    assert!(stage.bounds(BOX).is_some());
}

#[test]
fn the_land_shows_before_what_stands_on_it_is_read() {
    let files = Toy::village().shared();
    let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let mut stage = Stage::new(&device, &queue, files.clone());
    assert!(stage.wait());
    let stood = DataId(u32::from(HOME) << 16 | 0xFFFE);
    assert_eq!(files.times_read(stood), 0);
    let look = Look::default();
    assert!(stage.draw(&look, SIZE));
    let home = world(u32::from(HOME) << 16, Vec3::ZERO).truncate();
    assert!(stage.ground(home).is_some());
    settle(&mut stage, &look);
    assert_ne!(files.times_read(stood), 0);
}

#[test]
fn what_stands_out_is_a_bit_for_each_thing_and_no_record() {
    let look = Look::default();
    let mut stage = stage(&Toy::village().shared(), &look);
    stage.fill((0..5_000).map(|i: u16| (i.into(), thing(f32::from(i) * 0.02))));
    settle(&mut stage, &look);
    let facts = facts(&mut stage, &look);
    let before = stage.work();
    stage.stand_out(Some(Box::new(|n| n % 3 == 0)));
    assert!(stage.draw(&look, SIZE));
    let did = since(&stage, before);
    assert_eq!((did.pictures, did.writes, did.things), (1, 0, 0));
    assert!(did.bytes <= facts + 5_100 / 8, "{} bytes", did.bytes);

    // The same answer again is no news, and another thing asks for itself.
    let before = stage.work();
    stage.stand_out(Some(Box::new(|n| n % 3 == 0)));
    assert!(!stage.draw(&look, SIZE));
    stage.set(5_002, Some(thing(3.0)));
    assert!(stage.draw(&look, SIZE));
    let did = since(&stage, before);
    assert_eq!((did.writes, did.things), (1, 1));
    assert_eq!(did.bytes, RECORD + facts + 4, "its bit too");
    stage.stand_out(None);
    assert!(stage.draw(&look, SIZE));
}
