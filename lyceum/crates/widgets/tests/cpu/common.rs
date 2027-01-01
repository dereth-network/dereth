//! A person at the widgets: a mouse, a keyboard, a clipboard and a clock that stands still, on an
//! egui context alone. What is drawn is found by its name in the accessibility tree.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use egui::accesskit::{Node, Role, Toggled};
use egui::{
    pos2, vec2, Context, Event, FontFamily, Galley, Key, Modifiers, MouseWheelUnit, OutputCommand,
    PointerButton, Pos2, RawInput, Rect, Shape, TextureId, Ui, Vec2,
};
use lyceum_widgets::theme;

/// How much time a frame takes.
const FRAME: f64 = 1.0 / 60.0;

/// Something that is drawn, and a person who does things to it.
pub struct Person<T> {
    pub ctx: Context,
    /// What is drawn, with everything the test wants to know of it.
    pub it: T,
    draw: fn(&mut T, &mut Ui),
    size: Vec2,
    now: f64,
    /// When the next frame is wanted.
    due: Option<f64>,
    held: Modifiers,
    pointer: Pos2,
    /// Where a button of the mouse was let go of last, and when.
    clicked: (Pos2, f64),
    clipboard: String,
    nodes: Vec<Node>,
    texts: Vec<(String, Rect)>,
    /// The program's own pictures that are in view, and their places.
    pub pictures: Vec<(TextureId, Rect)>,
    /// The letters of the fonts that were written with.
    letters: HashMap<FontFamily, HashSet<char>>,
    /// How many frames were run.
    pub frames: usize,
}

impl<T> Person<T> {
    /// Someone in front of `it`, drawn by `draw` in a window of this size.
    pub fn new(size: [f32; 2], it: T, draw: fn(&mut T, &mut Ui)) -> Self {
        let ctx = Context::default();
        theme::put_on(&ctx);
        ctx.enable_accesskit();
        let mut person = Self {
            ctx,
            it,
            draw,
            size: size.into(),
            now: 0.0,
            due: Some(0.0),
            held: Modifiers::NONE,
            pointer: Pos2::ZERO,
            clicked: (Pos2::ZERO, f64::NEG_INFINITY),
            clipboard: String::new(),
            nodes: Vec::new(),
            texts: Vec::new(),
            pictures: Vec::new(),
            letters: HashMap::new(),
            frames: 0,
        };
        person.settle();
        person
    }

    /// One frame with these events in it.
    pub fn frame(&mut self, events: Vec<Event>) {
        self.now += FRAME;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.now),
            events,
            ..RawInput::default()
        };
        let (it, draw) = (&mut self.it, self.draw);
        let mut out = self.ctx.run_ui(input, |ui| draw(it, ui));
        self.frames += 1;
        let delay = out
            .viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX);
        self.due = (delay < Duration::from_secs(1 << 30)).then_some(self.now + delay.as_secs_f64());
        for command in &out.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.clipboard.clone_from(text);
            }
        }
        if let Some(tree) = out.platform_output.accesskit_update.take() {
            self.nodes = tree.nodes.into_iter().map(|(_, n)| n).collect();
        }
        self.texts.clear();
        self.pictures.clear();
        for s in &out.shapes {
            pictures(&s.shape, s.clip_rect, &mut self.pictures);
            texts(&s.shape, s.clip_rect, &mut |place, galley| {
                self.texts.push((galley.text().to_owned(), place));
                read(&self.ctx, galley, &mut self.letters);
            });
        }
        out.drop_without_applying_deltas();
    }

    /// Frames for as long as one is asked for at once.
    pub fn settle(&mut self) -> &mut Self {
        let before = self.frames;
        while self.due.is_some_and(|d| d <= self.now + FRAME / 2.0) {
            assert!(
                self.frames - before < 300,
                "frames without an end, because of {:?}",
                self.ctx.repaint_causes()
            );
            self.frame(Vec::new());
        }
        self
    }

    /// Lets time pass, with the frames that come due in it.
    pub fn wait(&mut self, seconds: f64) -> &mut Self {
        let end = self.now + seconds;
        while let Some(due) = self.due.filter(|d| *d <= end) {
            self.now = self.now.max(due - FRAME);
            self.frame(Vec::new());
        }
        self.now = self.now.max(end);
        self
    }

    fn send(&mut self, event: Event) -> &mut Self {
        self.frame(vec![event]);
        self.settle()
    }

    /// Where the things with this name are: what a list over the window offers before anything
    /// else, then the ones it is the label of before the ones that only hold it, and each from the
    /// top.
    pub fn all(&self, name: &str) -> Vec<Rect> {
        let mut all: Vec<(u8, Rect)> = self
            .nodes
            .iter()
            .filter(|n| {
                [n.label(), n.value(), n.description(), n.placeholder()].contains(&Some(name))
            })
            .filter_map(|n| {
                let rank = match n.role() {
                    Role::ListBoxOption => 0,
                    _ if n.label() == Some(name) => 1,
                    _ => 2,
                };
                Some((rank, place(n)?))
            })
            .collect();
        let key = |(rank, r): &(u8, Rect)| (*rank, r.min.y, r.min.x);
        all.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
        all.dedup();
        all.into_iter().map(|(_, r)| r).collect()
    }

    /// What a list over the window offers, as far as it is in view, from the top: its words, its
    /// place, and whether it is the chosen one.
    pub fn offered(&self) -> Vec<(&str, Rect, bool)> {
        let options = self
            .nodes
            .iter()
            .filter(|n| n.role() == Role::ListBoxOption);
        let mut all: Vec<_> = options
            .filter_map(|n| Some((n.label()?, place(n)?, n.is_selected() == Some(true))))
            .collect();
        all.sort_by(|a, b| a.1.min.y.partial_cmp(&b.1.min.y).unwrap());
        all
    }

    /// The words of what a list over the window offers.
    pub fn offers(&self) -> Vec<&str> {
        self.offered()
            .into_iter()
            .map(|(words, ..)| words)
            .collect()
    }

    /// The chosen one of what a list over the window offers.
    pub fn chosen(&self) -> Option<&str> {
        let chosen = self.offered().into_iter().find(|(.., chosen)| *chosen);
        chosen.map(|(words, ..)| words)
    }

    /// The headings in view, from the top.
    pub fn headings(&self) -> Vec<&str> {
        let heads = self.nodes.iter().filter(|n| n.role() == Role::Heading);
        let mut all: Vec<_> = heads
            .filter_map(|n| Some((place(n)?, n.label()?)))
            .collect();
        all.sort_by(|a, b| a.0.min.y.partial_cmp(&b.0.min.y).unwrap());
        all.into_iter().map(|(_, words)| words).collect()
    }

    /// There is something with this name.
    pub fn sees(&self, name: &str) -> bool {
        !self.all(name).is_empty()
    }

    /// Where these words are written, letter for letter.
    pub fn written(&self, words: &str) -> Vec<Rect> {
        let here = self.texts.iter().filter(|(t, _)| t == words);
        here.map(|(_, r)| *r).collect()
    }

    /// These words are written somewhere.
    pub fn reads(&self, words: &str) -> bool {
        !self.written(words).is_empty()
    }

    /// The middle of the first thing with this name.
    #[track_caller]
    pub fn at(&self, name: &str) -> Pos2 {
        match self.all(name).first() {
            Some(r) => r.center(),
            None => panic!("nothing here is called {name:?}"),
        }
    }

    /// The middle of the button with this label that says it is one of `of`.
    #[track_caller]
    pub fn button_of(&self, label: &str, of: &str) -> Pos2 {
        let mut all = self.nodes.iter().filter(|n| n.role() == Role::Button);
        let it = all.find(|n| n.label() == Some(label) && n.description() == Some(of));
        match it.and_then(place) {
            Some(r) => r.center(),
            None => panic!("no button {label:?} of {of:?}"),
        }
    }

    /// What a thing says of itself: its label or its value, found by its description.
    pub fn told(&self, name: &str) -> Vec<String> {
        self.nodes
            .iter()
            .filter(|n| [n.label(), n.description()].contains(&Some(name)))
            .filter_map(|n| {
                n.value()
                    .or_else(|| n.label().filter(|l| *l != name))
                    .map(str::to_owned)
            })
            .collect()
    }

    /// Whether the first thing with this name is one that is chosen.
    pub fn is_lit(&self, name: &str) -> bool {
        let mut called = self.nodes.iter().filter(|n| n.label() == Some(name));
        called.next().and_then(Node::is_selected) == Some(true)
    }

    /// Whether the first thing with this name that can be ticked is.
    #[track_caller]
    pub fn ticked(&self, name: &str) -> bool {
        let boxes = self.nodes.iter().filter(|n| n.label() == Some(name));
        match boxes.filter_map(Node::toggled).next() {
            Some(on) => on == Toggled::True,
            None => panic!("nothing here called {name:?} can be ticked"),
        }
    }

    pub fn move_to(&mut self, to: Pos2) -> &mut Self {
        self.pointer = to;
        self.send(Event::PointerMoved(to))
    }

    pub fn button(&mut self, button: PointerButton, pressed: bool) -> &mut Self {
        self.clicked = (self.pointer, self.now);
        self.send(Event::PointerButton {
            pos: self.pointer,
            button,
            pressed,
            modifiers: self.held,
        })
    }

    #[track_caller]
    pub fn click(&mut self, name: &str) -> &mut Self {
        self.click_at(self.at(name))
    }

    /// A click of its own: one that would be the second of two waits until it isn't.
    pub fn click_at(&mut self, at: Pos2) -> &mut Self {
        self.move_to(at);
        let (near, soon) = self.ctx.options(|o| {
            let o = &o.input_options;
            (o.max_click_dist, o.max_double_click_delay)
        });
        let (last, when) = self.clicked;
        if last.distance(at) < near {
            // Three clicks have twice the time of two.
            self.wait((when + 2.0 * soon - self.now).max(0.0));
        }
        self.button(PointerButton::Primary, true)
            .button(PointerButton::Primary, false)
    }

    #[track_caller]
    pub fn double_click(&mut self, name: &str) -> &mut Self {
        self.double_click_at(self.at(name))
    }

    pub fn double_click_at(&mut self, at: Pos2) -> &mut Self {
        self.click_at(at)
            .button(PointerButton::Primary, true)
            .button(PointerButton::Primary, false)
    }

    #[track_caller]
    pub fn right_click(&mut self, name: &str) -> &mut Self {
        self.move_to(self.at(name))
            .button(PointerButton::Secondary, true)
            .button(PointerButton::Secondary, false)
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) -> &mut Self {
        self.move_to(from).button(PointerButton::Primary, true);
        for part in [0.2, 0.6, 1.0] {
            self.move_to(from + (to - from) * part);
        }
        self.button(PointerButton::Primary, false)
    }

    /// Turns the wheel by lines: up is more than nought.
    pub fn wheel(&mut self, lines: f32) -> &mut Self {
        self.send(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, lines),
            phase: egui::TouchPhase::Move,
            modifiers: self.held,
        })
    }

    /// Holds these keys down; Ctrl is the one of shortcuts, as on most keyboards.
    pub fn hold(&mut self, keys: Modifiers) -> &mut Self {
        self.held = Modifiers {
            command: keys.ctrl,
            ..keys
        };
        self.send(Event::ModifiersChanged(self.held))
    }

    /// The events of a key that goes down: what it types, or the copy, cut or paste it is.
    pub fn strokes(&self, key: Key, text: Option<&str>) -> Vec<Event> {
        let m = self.held;
        if m.ctrl && !m.shift && !m.alt {
            match key {
                Key::C => return vec![Event::Copy],
                Key::X => return vec![Event::Cut],
                Key::V => return vec![Event::Paste(self.clipboard.clone())],
                _ => {}
            }
        }
        let mut events = vec![event(key, m, true)];
        events.extend(
            text.filter(|_| !m.ctrl && !m.alt)
                .map(|t| Event::Text(t.to_owned())),
        );
        events
    }

    fn stroke(&mut self, key: Key, text: Option<&str>) -> &mut Self {
        let events = self.strokes(key, text);
        self.frame(events);
        self.settle();
        self.send(event(key, self.held, false))
    }

    pub fn key(&mut self, key: Key) -> &mut Self {
        self.stroke(key, (key == Key::Space).then_some(" "))
    }

    /// A key while others are held.
    pub fn key_with(&mut self, keys: Modifiers, key: Key) -> &mut Self {
        let held = self.held;
        self.hold(keys);
        self.key(key);
        self.hold(held)
    }

    /// Types a text key by key. A line's end is Enter, a tab is Tab.
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        for c in text.chars() {
            match c {
                '\n' => self.key(Key::Enter),
                '\t' => self.key(Key::Tab),
                c => {
                    let text = c.to_string();
                    self.stroke(Key::from_name(&text).unwrap_or(Key::F35), Some(&text))
                }
            };
        }
        self
    }

    pub fn paste(&mut self, text: &str) -> &mut Self {
        self.clipboard = text.to_owned();
        self.key_with(Modifiers::CTRL, Key::V)
    }

    /// What was copied last.
    pub fn copied(&self) -> &str {
        &self.clipboard
    }
}

/// Where a thing is, if any of it is in view.
fn place(node: &Node) -> Option<Rect> {
    let b = node.bounds()?;
    #[allow(clippy::cast_possible_truncation)] // a place in the window
    let r = Rect::from_min_max(
        pos2(b.x0 as f32, b.y0 as f32),
        pos2(b.x1 as f32, b.y1 as f32),
    );
    (r.width() > 0.0 && r.height() > 0.0).then_some(r)
}

/// Goes through the texts of a shape that are in view, with their places.
fn texts(shape: &Shape, clip: Rect, each: &mut dyn FnMut(Rect, &Galley)) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, clip, each)),
        Shape::Text(t) => {
            let place = Rect::from_min_size(t.pos, t.galley.size());
            if clip.intersects(place) {
                each(place, &t.galley);
            }
        }
        _ => {}
    }
}

/// Goes through the pictures of a shape that are in view: what isn't of the texture of the letters.
fn pictures(shape: &Shape, clip: Rect, out: &mut Vec<(TextureId, Rect)>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| pictures(s, clip, out)),
        Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
            let place = mesh.calc_bounds();
            if clip.intersects(place) {
                out.push((mesh.texture_id, place));
            }
        }
        _ => {}
    }
}

/// A person can read a text only if its font has every letter of it: one that is missing is drawn
/// as a question mark.
fn read(ctx: &Context, galley: &Galley, letters: &mut HashMap<FontFamily, HashSet<char>>) {
    for section in &galley.job.sections {
        let family = &section.format.font_id.family;
        let has = letters.entry(family.clone()).or_insert_with(|| {
            ctx.fonts_mut(|f| f.fonts.font(family).characters().keys().copied().collect())
        });
        let text = &galley.job.text[section.byte_range.start.0..section.byte_range.end.0];
        for c in text.chars().filter(|c| *c != '\n') {
            assert!(has.contains(&c), "{family} has no {c:?} for {text:?}");
        }
    }
}

/// A key that goes down or up.
pub fn event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}
