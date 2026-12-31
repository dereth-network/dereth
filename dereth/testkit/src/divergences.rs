//! The client divergence register: where the Dereth client deliberately does something the retail
//! client did not.
//!
//! A divergence is a **choice**, not a defect and not a feature still to be built: the retail
//! behaviour is known, this client does something else on purpose, and the reason is written
//! down. A place where this client reproduces an odd retail behaviour on purpose is not a
//! divergence, because it matches retail.
//!
//! Each [`Divergence`] has a stable id, and the behaviour rows that assert it name that id in
//! their `divergence` field. The first ones are numbered, `CD-001` to `CD-043`
//! ([`LAST_NUMBERED`]); every later one is named, `CD-` and a short lowercase name joined by
//! hyphens (`CD-camera-follows-slope`), so changes made on separate branches never compete for
//! the next number. Named entries follow the numbered ones in alphabetical order, so two
//! branches that each add one insert them at different places. The link is required in both directions: a row whose `since` is
//! "this client" -- a claim read off this client's own rule rather than off retail -- must name a
//! divergence, and a divergence that no row names is a claim nothing asserts. A row stamped
//! "tooling" is a developer affordance, such as running with no server: it is recorded and
//! asserted but not published, and it names no divergence. Code at a
//! divergence's site may cite its id, in behaviour terms, the way the server's code cites its `V`
//! numbers.
//!
//! Each entry is a headline: what changes and, in a line, why. The rows that name the entry
//! carry the detail, and their tests the exact behaviour.
//!
//! The public list, `dereth/DIVERGENCES.md`, is generated from this table and the rows that
//! name each id, and [`render`] is compared against it by this module's own test, so the file
//! cannot drift from the registry. Rewriting it is the goldens' deliberate act: run this module's
//! tests with the golden rewrite variable ([`crate::golden::REWRITE_VAR`]) set.

use crate::behaviours::{self, Behaviour};

/// One deliberate difference from the retail client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divergence {
    /// `CD-` and three digits up to [`LAST_NUMBERED`], or `CD-` and a lowercase name joined by
    /// hyphens for every later one. Stable: an id is never reused, and a divergence that is
    /// withdrawn keeps its id out of circulation.
    pub id: &'static str,
    /// A short name for the divergence, in words a player would recognise.
    pub title: &'static str,
    /// What this client does differently from the retail client, in one plain sentence.
    pub change: &'static str,
    /// Why, or what the player notices, in one line.
    pub why: &'static str,
}

/// The id prefix of the rows that are support for converted Asheron's Call 2 content rather than
/// differences from the game: what a world converted from Asheron's Call 2 needs drawn or played
/// its own way, acting only where that world's own records name what changes, so never on the
/// game's own content. They are listed apart ([`render`]), and are not differences to correct.
pub const CONVERTED_CONTENT: &str = "CD-ac2-";

impl Divergence {
    /// Whether this row is support for converted content ([`CONVERTED_CONTENT`]).
    #[must_use]
    pub fn converted_content(&self) -> bool {
        self.id.starts_with(CONVERTED_CONTENT)
    }
}

/// The ids of divergences that were withdrawn because the client turned out to behave as retail
/// does. Each keeps its number out of circulation, so the register skips it.
pub static WITHDRAWN: &[&str] = &["CD-020"];

/// The last numbered divergence. Every divergence after it is named, never numbered.
pub const LAST_NUMBERED: u32 = 43;

/// Whether `id` is a named divergence's id: `CD-` and lowercase letters and digits in words
/// joined by single hyphens, beginning with a letter.
#[must_use]
pub fn is_named_id(id: &str) -> bool {
    id.strip_prefix("CD-").is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_lowercase())
            && name.split('-').all(|word| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    })
}

/// Every divergence, in id order.
pub static DIVERGENCES: &[Divergence] = &[
    Divergence {
        id: "CD-001",
        title: "A resolution change keeps the window where it is",
        change: "A resolution change, or leaving full screen, keeps the window's top-left corner \
                 instead of re-centring it.",
        why: "A window the player has placed stays where they put it.",
    },
    Divergence {
        id: "CD-002",
        title: "Full screen is a borderless window over the whole monitor",
        change: "Full screen covers the window's monitor at its own size and never changes the \
                 display mode, so the resolution setting does not apply there.",
        why: "Other monitors, windows and overlays are left alone.",
    },
    Divergence {
        id: "CD-003",
        title: "Full screen does not float over other windows",
        change: "The window is never kept on top of other windows, windowed or full screen.",
        why: "With a borderless full screen, floating only gets in the way.",
    },
    Divergence {
        id: "CD-004",
        title: "A resolution is real screen pixels at any desktop scaling",
        change: "The client is aware of desktop scaling, so the configured resolution is exactly \
                 that many pixels on any monitor. On macOS it is points instead \
                 (CD-mac-window-goes-by-points).",
        why: "A window the desktop enlarges no longer fits the monitor it was sized for.",
    },
    Divergence {
        id: "CD-005",
        title: "Full screen waits for the world under the modern and classic interfaces",
        change: "Under the modern and classic interfaces the screens before the world are always a \
                 window; full screen is applied on entering the world and the switch key works \
                 only there. Horizon, which draws those screens at the player's own size, is full \
                 screen there when asked, as the final client was.",
        why: "The final client's full screen there switched the monitor to their fixed 800 by 600; \
              this client switches no display mode, and those screens drawn at the monitor's \
              size would be an 800 by 600 island in its corner.",
    },
    Divergence {
        id: "CD-006",
        title: "The window title names the account",
        change: "The window title is the client's name and the account it logged in with.",
        why: "It tells several clients on one machine apart on the task bar.",
    },
    Divergence {
        id: "CD-007",
        title: "The client's files live in a folder of its own",
        change: "Preferences and key maps live in Dereth's own settings folder, copied from the \
                 original game's folder on the first run on Windows.",
        why: "The client never shares a directory with a retail installation.",
    },
    Divergence {
        id: "CD-008",
        title: "More than one client can run at once",
        change: "Any number of clients can run side by side on one machine.",
        why: "Players ran several accounts at once, and the clients they used allowed it.",
    },
    Divergence {
        id: "CD-009",
        title: "Brightness changes the game's picture and nothing else",
        change: "The brightness curve is applied to the game's own picture, not to the whole \
                 display.",
        why: "The rest of the desktop is left as it was; in the game the picture is the same.",
    },
    Divergence {
        id: "CD-010",
        title: "The world of February 2005 under today's screens",
        change: "Given the February 2005 data files (beside the later ones, or in \
                 --classic-dat-dir) and an Infiltration world (--era infiltration), the client \
                 draws that world \
                 under the end-of-retail screens, leaving out the windows and buttons for \
                 systems the world lacks.",
        why: "Every era is played over one set of screens.",
    },
    Divergence {
        id: "CD-011",
        title: "Landscape Detail Textures draws the ground's detail texture",
        change: "With the option on (it is off by default), the ground's detail texture is drawn \
                 near the player, as clients before the final one drew it.",
        why: "The final client kept the option but no longer read it.",
    },
    Divergence {
        id: "CD-012",
        title: "The ground and the sky of any world are a live choice of three eras' styles",
        change: "Terrain Mode and Sky Mode choose the ground and the sky separately, for any \
                 world, from three eras' styles, taking effect on the next frame.",
        why: "Which era's look a world is seen in is a presentation choice.",
    },
    Divergence {
        id: "CD-013",
        title: "A terrain type the chosen region does not name is drawn as its neighbours",
        change: "A ground corner whose terrain type the region does not name is drawn as its most \
                 common named neighbour, not as a filler picture.",
        why: "The surrounding ground is the closest thing the region has.",
    },
    Divergence {
        id: "CD-014",
        title: "The objects of any world can take another era's look",
        change: "Object Mode draws any world's creatures, items, buildings and scenery in their \
                 Classic or Modern look, part by part, while collision and motion stay the world's.",
        why: "Which era's models a world is seen in is a presentation choice.",
    },
    Divergence {
        id: "CD-015",
        title: "The classic interface, chosen live",
        change: "The Interface option switches between the modern and the classic interface on \
                 the next frame, keeping the game, the preferences and each interface's key map.",
        why: "Both interfaces are offered over any world, sharing one set of options.",
    },
    Divergence {
        id: "CD-016",
        title: "The modern interface's Create Spell page",
        change: "On a world with spell research, the modern interface's magic window gains a \
                 Create Spell tab that works as the classic research page does.",
        why: "Spell research is offered in both interfaces.",
    },
    Divergence {
        id: "CD-017",
        title: "The character screen's message",
        change: "The server's character screen message is shown: in a floating Announcements \
                 window in the modern interface, and in the message box in the classic one.",
        why: "A world's message to its players is seen in both interfaces.",
    },
    Divergence {
        id: "CD-018",
        title: "The performance panel",
        change: "An option, or a key the player binds, shows a frame-rate and frame-time panel \
                 over either interface.",
        why: "A frame-rate panel that belongs to no interface.",
    },
    Divergence {
        id: "CD-019",
        title: "Every key that can be bound does something",
        change: "Show Cloak works, and this client's own saved bindings are answered by the modern \
                 interface and named in key-conflict prompts.",
        why: "A key that can be bound works when it is bound.",
    },
    Divergence {
        id: "CD-021",
        title: "One set of options pages for both interfaces",
        change: "Both interfaces show the same four options pages over one set of options, with \
                 dead rows gone, and the client starts in a window at 1024 by 768.",
        why: "Either interface's pages show what the other set.",
    },
    Divergence {
        id: "CD-022",
        title: "One set of key bindings for both interfaces, a key map for each",
        change: "Both interfaces' key pages list one set of bindings, each interface keeps its \
                 own key maps, and rows that do nothing are left off.",
        why: "One set of available keys, with defaults and saved maps per interface.",
    },
    Divergence {
        id: "CD-023",
        title: "The classic Keyboard Configuration page binds every key",
        change: "The classic page binds each stance's combat action and the formerly permanent \
                 keys, accepts Shift, Ctrl and Alt, and defaults to the game's 2004 key map.",
        why: "Every classic key can be bound.",
    },
    Divergence {
        id: "CD-024",
        title: "A censored word keeps the quotes around it",
        change: "With Filter Language on, a censored word becomes four asterisks and the \
                 punctuation around it stays, so the line keeps its quotes.",
        why: "Losing the quotes was a fault.",
    },
    Divergence {
        id: "CD-025",
        title: "The 3D view fills any screen",
        change: "The world view fills the whole screen at any resolution, where retail's stopped \
                 at 3000 by 2000.",
        why: "Retail's limit left the backdrop showing on large screens.",
    },
    Divergence {
        id: "CD-026",
        title: "Degrade Distance applies on every world",
        change: "The Degrade Distance setting moves where detail changes on worlds from before \
                 Throne of Destiny too, where the 2005 client had no such setting and chose \
                 detail from the distance alone.",
        why: "One setting that does the same thing on every world.",
    },
    Divergence {
        id: "CD-027",
        title: "Chat availability does not depend on an open menu",
        change: "Disabling the current chat destination falls back to Say even while its window or menu row is absent.",
        why: "Rebuilding or switching the interface cannot leave an unavailable destination selected.",
    },
    Divergence {
        id: "CD-028",
        title: "Vendor carts track completed transfers",
        change: "Completed purchases and sales remove only their fulfilled basket rows; unfulfilled and opposite-basket rows remain until explicitly cleared or the vendor session ends. Finite stock remains listed while it is only in the buy basket.",
        why: "A basket describes outstanding choices, and adding an item to it does not purchase the stock.",
    },
    Divergence {
        id: "CD-029",
        title: "Clear is handled as an unregistered chat command",
        change: "The client forwards @clear to the shard instead of accepting it as a local command, and text-management help no longer lists it. Existing chat text stays visible.",
        why: "An unsupported local command must not silently accept a request it cannot perform.",
    },
    Divergence {
        id: "CD-030",
        title: "Successful research clears the tested formula",
        change: "A confirmed successful formula test clears the formula in either interface, including a successful test of an already-known spell. Failed tests keep the formula.",
        why: "The completed formula leaves room for the next experiment while failures remain available for correction.",
    },
    Divergence {
        id: "CD-031",
        title: "A world's own data is kept in an overlay over the installed files",
        change: "Data a server sends during the update exchange is written into that world's \
                 overlay folder (--overlay-dat-dir; else, in the per-user cache, one for each \
                 world a server serves, in a folder for the server; in a browser, one per server \
                 in its own storage), never into the installed data files; a purge hides records \
                 there rather than deleting them. With a server that sends the world's overlay \
                 manifest, an overlay made against other files, for a blocked world or for \
                 another world's folder is refused, and every record is checked against the \
                 manifest; a manifest or a record too long for one message comes in parts, taken \
                 once every part is in, and the deletions it names are written whether it comes before the \
                 start of the patch or after it. The end of a patch waits for a manifest still \
                 to come, or its missing parts, a minute at most, and then goes without them. \
                 Records are written a share of each frame, so a backlog never holds one frame for long. A refused world is not \
                 played: the session ends before the character list, and a refusal the client can \
                 tell at the start is made before it connects. \
                 The overlay a client kept for a world over other files than those in use now is \
                 thrown away, and the world patches the files in use afresh.",
        why: "One set of installed files serves every world, each world's changes stay its own, \
              and a server cannot change the files the player installed.",
    },
    Divergence {
        id: "CD-032",
        title: "Logging off tears the world down",
        change: "When the server answers a log-off, the world the character left is torn down at \
                 once: its scene, its objects and its sounds. The final client left it standing \
                 behind the character screen until the next character entered.",
        why: "Nothing of a world the player has left goes on being seen or heard.",
    },
    Divergence {
        id: "CD-033",
        title: "The classic paper doll's later slots open from one button",
        change: "On a world with cloaks, trinkets or aetheria, the classic interface's paper doll \
                 has an accessories button beside the shield. It opens a flyout over the doll \
                 holding each aetheria sigil the character has unlocked over the cloak and the \
                 trinket, as slots that work as the doll's own do. A trinket or an aetheria let \
                 go on the figure goes into its own slot; the final client's figure refused them \
                 and took them only on their own slots. The classic interface never had these \
                 slots.",
        why: "Later worlds' equipment can be worn and seen in the classic interface, and the \
              doll keeps its own layout.",
    },
    Divergence {
        id: "CD-034",
        title: "A world's systems reach the client as one shared bitfield",
        change: "--era-features takes the world's whole set of systems as the bitfield the \
                 server's status ping and the launcher use (the table's version, then the bits \
                 in hex), as well as by name. A system the client's table and the bitfield's do \
                 not both have is left to the era's table, never read as missing.",
        why: "The server, the launcher and the client agree on one form, and a client older or \
              newer than its server still reads the systems they share.",
    },
    Divergence {
        id: "CD-035",
        title: "The logon version is the world's",
        change: "--logon-version sets the version string the login request carries. The final \
                 client always sent 1802; without the switch this client does too.",
        why: "A world whose server accepts only its own client's string can be played with this \
              one.",
    },
    Divergence {
        id: "CD-036",
        title: "A world can be played by its own client's rules",
        change: "--world-profile names a set of rules compiled into the client, the ones a \
                 world's own client changed: burden, run and jump, which weapons rule out a \
                 shield, what an appraisal and some refusals say, and a few more. The final \
                 client had one set of these rules, hard-coded; without the switch this client \
                 plays by it.",
        why: "A character on such a world carries, moves and reads what that world's server \
              expects.",
    },
    Divergence {
        id: "CD-037",
        title: "An opt-in remaster of the graphics",
        change: "A Remaster box on every interface's Client page draws the world with a renderer \
                 of this client's own and modern light, on the desktop Vulkan and Direct3D 12 \
                 renderers, with a box for each of its effects under it, and with an art pack's \
                 models and look where a pack was given and its box is on. Ticking it takes \
                 effect at once, in the running session, under whichever interface is shown; \
                 unticking it gives back Retail Look's frame exactly. Everything the game reads \
                 still comes from the ordinary walk of the world. The box is off by default, and \
                 the browser client does not contain the remaster. Heavier \
                 frames lower the frame rate, and three things follow the frame time as they do \
                 on a slower machine: the automatic degrade, so detail levels and which far \
                 objects are drawn can shift; through the degrade, which objects at the edge of \
                 the drawing distance can be picked and selected; and the client's physics, which \
                 steps by the time a frame took, so the predicted positions the client reports \
                 are integrated in other steps.",
        why: "The 1999 art drawn with today's graphics, for a player who asks for it, without \
              changing how the game plays.",
    },
    Divergence {
        id: "CD-038",
        title: "The time of day this client draws can be set from chat",
        change: "/tod (or @tod) is a chat command of this client's own: alone it says the time of \
                 day the sky is drawn at and whether that is the server's clock; given a fraction \
                 of the day from 0 to 1, or midnight, dawn, noon, dusk or night, it draws the sky \
                 and its light from that hour on; reset returns to the server's clock. It moves \
                 only this client's sky clock, the offset the --time-of-day switch sets at start, \
                 and is never sent to the server. The final client had no such command.",
        why: "A player can look at the world by day or by night without waiting for the hour.",
    },
    Divergence {
        id: "CD-039",
        title: "Smooth Animation under Horizon",
        change: "Under the Horizon interface, a box on its options page (Smooth Animation, on \
                 until the player turns it off) draws every animated body between its \
                 animation's keyframes, at any frame rate, where the final client steps each part \
                 from one keyframe to the next. The animations are advanced, fire their hooks and \
                 move the bodies as they do with it off, and what bodies collide with is posed at \
                 the keyframes either way; the classic and modern interfaces never draw it.",
        why: "Bodies move as smoothly as the rest of the picture at high frame rates without \
              changing how the game plays; a player who wants the final client's steps turns it \
              off.",
    },
    Divergence {
        id: "CD-040",
        title: "A camera drag hides the pointer once the drag has moved it",
        change: "While the mouse turns the camera the pointer is hidden and held still as the \
                 final client held it, but only once the drag has moved it past the drag \
                 threshold of about four pixels; the final client hid it the moment mouse look \
                 began. A click of the button that turns the camera, which examines or \
                 selects, never hides it. The press that began a drag is never taken for the \
                 first click of a double-click: a click at once after the drag, where the \
                 pointer is shown again, is a single click.",
        why: "A click does not make the pointer blink, and the browser client does not ask to \
              lock the pointer for every click. A quick turn of the camera followed by a click \
              selects or examines and never uses what is under the pointer.",
    },
    Divergence {
        id: "CD-041",
        title: "Smooth Movement under Horizon",
        change: "Under the Horizon interface, a box on its options page (Smooth Movement, on until \
                 the player turns it off) draws every other player, creature and moving object \
                 gliding between the physics steps that move it thirty times a second, where the \
                 final client draws it where its last step left it; the player's own character \
                 is drawn so too, and the game's camera, which moves only on those steps, is drawn \
                 following it, standing from it a step behind as it stood at each step. Each is \
                 drawn a step behind, \
                 on the way physics carried it, never ahead of where physics has it; anything put \
                 somewhere rather than stepped there (a teleport, a portal, a recall, a \
                 correction too far to walk) is drawn where it lands at once. Where each object \
                 is, what it collides with and what is sent are the same either way; what follows \
                 the drawing follows it (what it holds, its parts' lights and sounds, and the \
                 parts a click is tested against, so a click selects what is drawn under the \
                 pointer). The classic and modern interfaces never draw it.",
        why: "Other characters and creatures, and the player's own, move and turn as smoothly as \
              the rest of the picture at high frame rates without changing how the game plays; a \
              player who wants the final client's steps turns it off.",
    },
    Divergence {
        id: "CD-042",
        title: "The world steps on a steady beat on a 60 Hz display",
        change: "The world is stepped once a thirtieth of a second has passed since its last \
                 step, less two milliseconds. The final client waited for the whole thirtieth, so \
                 on a display refreshing at 60 Hz, whose two frames add up to exactly that, it \
                 stepped after two frames or after three as the clock's last digits and each \
                 frame's jitter fell, irregularly, 20 to 25 times a second, and the same at 30, \
                 120 and 240 Hz; this client steps every second frame at 60 Hz, 30 times a \
                 second, and as evenly at the others. Other refresh rates step as before, and a \
                 very high frame rate steps up to 32 times a second rather than 30. Every step \
                 covers the time that has passed, so everything moves as far each second as \
                 before.",
        why: "Movement and animation on the most common displays are even rather than \
              stuttering, without changing how the game plays.",
    },
    Divergence {
        id: "CD-043",
        title: "The weather this client draws can be set from chat",
        change: "/weather (or @weather) is a chat command of this client's own: alone it says the \
                 weather drawn and whether it is the day's own; clear, rain or snow draws the sky, \
                 its light and its fog as a clear or a rainy day in place of the one the calendar \
                 gives; reset returns to the day's own. It changes only what this \
                 client draws, never the calendar, and is never sent to the server. The final \
                 client had no such command.",
        why: "A player can look at the world in the rain, the snow or the sun without waiting for \
              the day.",
    },
    Divergence {
        id: "CD-ac2-dungeon-ledges",
        title: "A body does not hang on a converted dungeon's ledges and walls",
        change: "In a dungeon a world's overlay names in its dungeon light, a body in the air is \
                 not held where the final client would hang it: its head is stopped only by a \
                 wall or ceiling it moves into, and turns along that; its feet glance off a \
                 surface too steep to stand on, or a floor's edge they cannot land on; and feet \
                 landing on a floor's very edge stand just inside it. Every other dungeon, as \
                 every retail world's are, keeps the final client's rules, where a jump past a \
                 ledge or down beside a leaning wall could leave a body hanging in the air.",
        why: "Dungeons built from Asheron's Call 2 have long open edges and leaning rock, such as \
              a ramp spiraling round a shaft, and a jump there must land or fall, never hang.",
    },
    Divergence {
        id: "CD-ac2-dungeon-light",
        title: "A world can light its own dungeons",
        change: "In a dungeon a world's overlay names in its dungeon light, the indoor ambient \
                 is the dungeon's own color in place of the game's dim white; the \
                 dungeon's own fog is drawn while the player is inside, whatever the hour \
                 outside, and none for a dungeon whose record names none; the viewer carries no light, as in Asheron's Call \
                 2; and what stands in the dungeon is lit by each of its lights at the \
                 light's own strength (its intensity over 0.14 times its reach squared), falling \
                 off over one plus ten times the square of the distance over the reach, in place \
                 of the full intensity over the distance, as are the lights a converted land's own \
                 things carry there; and the lit color of what stands in it is doubled, as Asheron's \
                 Call 2 doubles it. The game's own lights there (an object, creature or spell of \
                 the game's) light it as they light anything elsewhere. The remaster draws it in \
                 the same light, doubled the same way, and its indoor lamps leave it to that light. Every other dungeon, \
                 as every retail world's are, is lit as before. The final client lit every dungeon \
                 alike.",
        why: "Dungeons made to be seen in their own light, such as those built from \
              Asheron's Call 2, keep their dark, their colors and their haze instead of the \
              game's bright even light, and the creatures and things in them are no brighter \
              than their walls.",
    },
    Divergence {
        id: "CD-ac2-glow-layer",
        title: "A converted world's glows keep their strength in the remaster",
        change: "With the remaster on, the additive cards of a converted land's own effects (its \
                 flames, sparks and glows) are added to the finished frame in display values, as \
                 the classic look adds them, after the remaster's linear light, bloom and \
                 smoothing, which would otherwise dim them: added in linear light, a glow over a \
                 bright surface adds a fraction of what it adds in display values, and the \
                 smoothing averages a flickering card away. The game's own effects, and a \
                 world's own, are drawn by the remaster as before. The final client had no \
                 remaster.",
        why: "Flames and glows made to be added in display values, such as those built from \
              Asheron's Call 2, keep the strength they were made with when the remaster is on.",
    },
    Divergence {
        id: "CD-ac2-particle-curves",
        title: "A world can shape its own particles' size and fade",
        change: "The particles of an emitter a world's overlay names in its particle curves take \
                 their size and opacity at each age from the curve, in straight lines between \
                 its keys, in place of the emitter's one straight line from birth to death; a \
                 particle can so fade in and then out. Every other emitter, as every retail \
                 world's are, draws its particles as before. The final client grew and faded \
                 every particle in a straight line.",
        why: "Glows and flames made to fade in and out, such as those built from Asheron's \
              Call 2, keep their steady look instead of flashing at every birth.",
    },
    Divergence {
        id: "CD-ac2-room-light",
        title: "A world can light its own rooms",
        change: "A room a world's overlay names in its room light takes the color the record \
                 gives each of its vertices, as Asheron's Call 2 baked every light its record \
                 lists for them (each falling off over one plus ten times the square of the \
                 distance over its reach, with no cut-off) and shaded it by how squarely that \
                 light meets the surface, in place of the burn of the nearest \
                 static lights about the player; the ambient and the lights about it add to it as \
                 before, and the room's lit color is then doubled before its picture takes it, as \
                 Asheron's Call 2's stages double theirs; the remaster lights the room's walls with \
                 the same colors, doubled the same way. The game's own lights (an object, creature or spell of the \
                 game's) add to the doubled color as they add to any room's, and fill it no brighter \
                 than they fill any room. Every other room, as every retail world's are, is burned \
                 and drawn as before. The final client burned every room with its nearest lights \
                 alike and doubled none.",
        why: "Rooms made to be lit by every one of their lights, such as those built from \
              Asheron's Call 2, keep their pools of light and their dark corners.",
    },
    Divergence {
        id: "CD-ac2-sky-tints",
        title: "A world can color its sky by the hour",
        change: "A world whose overlay carries sky tints gives each of its sky objects a color \
                 at each time of day, which multiplies the object's own color and opacity, and \
                 lays a share of the time's fog color over the sky before the land is drawn. \
                 Both looks color the sky's objects; the classic look lays the fog over them. A \
                 world without them, as every retail world is, draws its sky as before. The \
                 final client's sky had no colors of its own.",
        why: "A world with a sky of its own, such as one built from Asheron's Call 2, can show \
              a blue day, an orange dusk and a dark night with its own pictures.",
    },
    Divergence {
        id: "CD-ac2-slope-camera",
        title: "The camera does not bob over converted land",
        change: "On a land laid on a grid finer than the game's, as a world converted from \
                 Asheron's Call 2 is, the camera aligned to the slope leaves out the first 7 \
                 degrees of the rise ahead and eases into the rest over about a second, so it \
                 still looks up a hill but no longer pitches with every bump. On the game's own \
                 land, as every retail world's is, it follows the slope as the final client did.",
        why: "AC2's ground is bumpy at the scale of its 8 m squares, and the game's slope follow, \
              made for land that runs flat for 24 m, bobbed the view with each one.",
    },
    Divergence {
        id: "CD-ac2-surface-detail",
        title: "A world can detail its own surfaces",
        change: "With Environment Detail Textures on, a building or dungeon surface a world's \
                 overlay names in its surface detail is detailed by its own picture, at its own \
                 tiling, added to the surface (less a half) before it is lit, in place of the \
                 region's building or dungeon detail multiplied over it; a placed object's \
                 surface it names is detailed by its own picture the same way, in the classic look \
                 and the remaster alike. Every other \
                 surface, as every retail world's are, is detailed as before. The final client \
                 detailed every building surface alike, every dungeon surface alike, and no \
                 object.",
        why: "Walls and placed objects made with detail of their own, such as those built from \
              Asheron's Call 2, keep the grain they were made with instead of one picture \
              shared by every wall, or none.",
    },
    Divergence {
        id: "CD-background-frame-rate",
        title: "Frame rate limits for the active window and the background",
        change: "Every interface's Client Options page has a Max FPS, the most frames a \
                 second while the window is the active one, and a Max Background FPS, for while \
                 it is not, \
                 each offering 10, 30, 60, 90, 120, 144, 240 and Unlimited. At first the active \
                 window has no limit and the background is held to about ten frames a second, as \
                 the final client always did; a window nobody can see rests to about sixty a \
                 second whatever its limit, and a minimized window draws none \
                 (CD-minimized-draws-nothing). The final client had neither limit.",
        why: "A player can hold the frame rate down to save power or heat, or keep the game \
              smooth in a window beside another or while recording it; one who wants the \
              lighter load in the background keeps the default.",
    },
    Divergence {
        id: "CD-bulk-patch",
        title: "The patch can come as one TCP stream",
        change: "Answering a server's update exchange with an overlay of its own, the desktop                  client asks for the patch as a stream (a flag in its answer, which a server that                  knows none ignores). A server that offers one (Empyrean) names a port and a                  single-use token; the client reads every record from a TCP connection to that                  port at the server's address, as fast as the connection carries them, and                  applies each as the record message it stands for, checked against the overlay                  manifest as before: once the manifest and the start of the patch are in, and for                  a share of each frame, so the screens go on drawing its progress. An offer it did not ask for, or cannot open, is declined                  whole; a stream that breaks, stalls or ends early is declined with the records                  still pending, which the server then sends the old way, and so is one that has brought all it can while its records still wait for the manifest or the start of the patch a minute later, or a minute after the last part of a manifest sent in parts. The stream brings the overlay manifest too, ahead of the records, from a server that offers it so; one that ends before the manifest is whole is declined at once, and the server sends the manifest the old way as well. In the browser,                  playing over the server's WebSocket endpoint, the client asks for the same                  stream over a second connection to that endpoint, which the page opens and the                  client paces by the bytes it grants the server, withholding them while its                  records wait to be written. --no-bulk-patch never asks. The final client had no                  such stream.",
        why: "The update exchange's own messages need a fixed rate the slowest client can keep \
              up with; past it the client's lost-packet list overflows and the patch stops. A \
              stream paced by TCP takes a large world's data in a fraction of the time. The manifest of a large world is itself many megabytes, most of the wait when only a little of the world is new.",
    },
    Divergence {
        id: "CD-character-settings",
        title: "A character can have client settings of its own",
        change: "The Client Options page starts with Use Character-specific Settings, off at first. \
                 While it is on, what is changed on the page is kept for the character being \
                 played alone, and everything it has not changed follows the settings every \
                 character shares. The final client had one set of client settings for all \
                 characters.",
        why: "A player can have one character play quietly, or in a smaller window, without \
              changing the others.",
    },
    Divergence {
        id: "CD-chat-links",
        title: "Web addresses in chat are links",
        change: "An http or https address in any chat line, in every interface, is a link: \
                 Horizon underlines it in its link color, the modern interface draws it in the \
                 color a clickable name has, and the classic interface underlines it in its \
                 line's color. A click asks whether to open the whole address in the browser, \
                 and only a yes opens it. No other kind of address is a link, and a copied line \
                 is its plain text. The final client had no links in its chat but names.",
        why: "A player can follow an address someone shares without copying it out by hand, \
              and nothing opens without the player saying so.",
    },
    Divergence {
        id: "CD-detach",
        title: "A window can be closed while its character plays on",
        change: "Detach, on the gameplay options page and in Horizon's menu, closes the window and \
                 leaves the character playing, after asking; the launcher's Sessions page opens a \
                 window on it again. Closing the window any other way logs the character out. A \
                 game that is on no list of sessions, such as one started from Lyceum to try a \
                 month or one in a browser, has no Detach. The final client's character left with \
                 its window.",
        why: "A player can leave a character standing somewhere, or a plugin at work, without a \
              window, and come back to it.",
    },
    Divergence {
        id: "CD-device-lost-ends-the-run",
        title: "A lost graphics device is reported, and the client closes",
        change: "When the graphics device is lost (the driver removed or reset it, or the card \
                 stopped responding) the client shows an error box saying so, with what the \
                 device and its driver said of why, and closes with an error that its crash log \
                 keeps. It does not make a new device and go on. The final client reset a lost \
                 device and went on drawing, and closed without a word when the reset failed.",
        why: "A modern graphics card that stops responding is reset by the system and comes back \
              as a new device, which nothing drawn so far survives; saying so, and why, leaves the \
              player and a bug report something to go on instead of a client that vanished.",
    },
    Divergence {
        id: "CD-drawn-world-map",
        title: "The map page can show a map drawn from the world's land",
        change: "With the Use Original Map option of the modern, fixed and classic interfaces off \
                 (it is on at first), the map page shows the world drawn from its own land in \
                 place of the game's picture, inside that picture's frame, with a mark on every \
                 place the page names. The game's picture stays until the land is drawn. The wheel \
                 zooms the drawn map and dragging moves it. The final client had its picture only, \
                 which did neither.",
        why: "The game's picture is small and shows one month's world; a drawn one is sharper and \
              shows the land the player is walking on, on any world.",
    },
    Divergence {
        id: "CD-era-action-availability",
        title: "Commands follow the world's era",
        change: "Commands for systems the world announces it lacks (the Marketplace and PK arena recalls, PK Lite, @die, housing, @corpse, corpse permits, @log, the later allegiance commands) are refused locally, and help leaves them out. Where @lifestone is no recall, as at launch, it asks whether to kill the character, sends only on a Yes, and its help says so. A world without spell tabs keeps one bar of favorites. Navigation only offers the recalls the world has. On a world announced as from before March 2002, a monster is on the radar only while it moves, and players and people are on it always. On one from before November 2001 the fellowship panel gives fellows who share evenly an even part of the experience each.",
        why: "A client that visits different eras should offer actions the current world supports and explain unavailable commands without sending them.",
    },
    Divergence {
        id: "CD-era-endurance-information",
        title: "Endurance information follows the world's era",
        change: "A world announced without the Endurance benefits, as at launch, shows no attribute-derived bonuses on the character sheet, and the Endurance command reports that it is unavailable.",
        why: "A client visiting Launch worlds should not advertise stamina, regeneration or resistance benefits absent from those worlds.",
    },
    Divergence {
        id: "CD-fellowship-invitation-closes-when-withdrawn",
        title: "A fellowship invitation that runs out closes",
        change: "When the server withdraws a fellowship invitation, as it does when the player \
                 lets it run out, its box closes and nothing is sent; the next invitation shows a \
                 box of its own. The final client left the box up: a later click answered an \
                 invitation already gone, and while it was up later invitations showed no box.",
        why: "An invitation the player let run out no longer hides the next one, and no \
              answer goes out for it after the server has dropped it.",
    },
    Divergence {
        id: "CD-fixed-panels",
        title: "An interface of fixed panels",
        change: "The Interface option also offers the fixed panels the game had before its windows \
                 could be moved: the vitals along the top, the chat and a nine-slot hotbar along \
                 the bottom, a side panel for every other page, and the world drawn in what they \
                 leave. The panels of later years open in the side panel or over the view. On any \
                 world.",
        why: "Many players knew the game with this interface.",
    },
    Divergence {
        id: "CD-horizon-status-bars",
        title: "Horizon's status bars in its own colors or the original game's",
        change: "Under the Horizon interface, the health, stamina and mana bars of its parameter \
                 bar, party list and fellowship window are green, gold and pink at first, and the \
                 parameter bar's numbers are large. Its options page has a Status Bar Colors \
                 drop-down, whose Classic choice draws the bars in the final client's red, amber \
                 and blue, and a Large Status Bar Numbers box, which unticked draws the numbers \
                 smaller, on the line of the bars' titles. The classic and modern interfaces have \
                 neither option.",
        why: "Horizon keeps its own look, and a player who wants the bars to read as they always \
              did can have them.",
    },
    Divergence {
        id: "CD-interface-pictures-beneath-a-world",
        title: "Pictures an earlier month never had are drawn from the installed files",
        change: "On a world whose overlay deletes pictures the final client's screens name, such \
                 as the health bars and the indicators on a world of an earlier month, the \
                 screens draw those from the installed files, and find the words and layouts \
                 the month had no entry for by the installed files' entries. Every picture the \
                 world has, changed or not, is drawn as the world has it.",
        why: "Each month's client had screens to fit its pictures. Every month is played here \
              under the final client's screens, which would have gaps.",
    },
    Divergence {
        id: "CD-interface-scale",
        title: "The interface can be drawn two or three times larger",
        change: "The Classic, Fixed and Modern interfaces have an Interface Scale option of 100%, \
                 200% and 300%, as far as the window has room for them. At 200% every pixel of the \
                 interface and of the game's pointer is two by two, the window of the screens \
                 before the world is twice as large, and the world keeps the screen's own pixels. \
                 A larger scale keeps window places of its own, apart from the character's. At \
                 100%, where it starts, nothing is different from the final client, which has one \
                 size.",
        why: "Pictures and letters made for 800 by 600 pixels are too small to read on a screen of \
              3840 by 2160.",
    },
    Divergence {
        id: "CD-land-reaches-its-draw-distance",
        title: "Land is drawn out to the draw distance",
        change: "The far plane is moved out to the farthest land the landscape draws, so at a long \
                 draw distance, or from high above the land, far mountains are drawn whole. The \
                 final client's far plane stayed at 4,000 meters and cut away land past it, \
                 showing the sky in its place, at the Very High and Extreme draw distances. \
                 The sky is drawn as before.",
        why: "A long draw distance exists to show far land; mountains cut flat or missing where \
              they should stand looked broken, most of all on a world of high, dense land.",
    },
    Divergence {
        id: "CD-larger-receive-buffer",
        title: "A larger network receive buffer",
        change: "The client asks for a 4 MiB receive buffer, where the final client asked for \
                 128 KiB.",
        why: "A world update's first messages arrive together and overflowed the smaller \
              buffer, so a large update fell back to its slowest form.",
    },
    Divergence {
        id: "CD-lost-player-is-kept",
        title: "A player who falls out of the world can still be brought back",
        change: "When the player's own body falls out of every room that is loaded, it stays \
                 where it left the last one and the client keeps the player's object until the \
                 server moves him. The final client destroyed it after 25 seconds, as it does any \
                 object outside the world.",
        why: "A recall or an administrator's teleport brings the player back without logging in \
              again.",
    },
    Divergence {
        id: "CD-mac-command-key",
        title: "On a Mac, Command works as Control",
        change: "On a Mac either Command key reaches the client as Control, and the key pages name \
                 it Left Cmd, Right Cmd or Cmd. The Control key stays Control. A chord the system \
                 keeps for Command (Tab, Q, H or Space) is pressed with Control and shown with \
                 it. The final client ran on Windows only.",
        why: "Mac shortcuts, copy and paste among them, are pressed with Command, and macOS keeps \
              several Control chords for itself.",
    },
    Divergence {
        id: "CD-mac-window-goes-by-points",
        title: "On macOS a window's size is in points",
        change: "On macOS the size of the client's window and the pointer's place in it are in \
                 points, and the picture of the interfaces with a fixed size is drawn at that size \
                 and scaled to fill the window, so a Retina screen shows it as large as any other; \
                 Horizon, which sizes itself, is drawn at the window's own pixels, or the render \
                 scale's share of them. The final client ran only where a window's size is in the \
                 screen's pixels.",
        why: "A resolution in the screen's pixels is half as wide and half as tall on a Retina \
              screen, which makes the login window very small.",
    },
    Divergence {
        id: "CD-minimized-draws-nothing",
        title: "A minimized window draws nothing",
        change: "While its window is minimized the client draws and presents no frames; the \
                 world, the network, input, plugins and chat go on as before, at the background \
                 pace, or thirty frames a second while a plugin is running \
                 (CD-plugins-tick-in-the-background). The final client drew every frame while \
                 minimized, about ten a second.",
        why: "Nobody can see a minimized window, and drawing it cost several clients on one \
              computer a large share of its graphics card and processor.",
    },
    Divergence {
        id: "CD-network-channel-lines",
        title: "Dereth Network channel lines are drawn as channel lines",
        change: "A Dereth Network channel reaches every client as a tell from the channel, since \
                 a tell is all the final client can draw. This client draws it as a channel \
                 line instead, in the channel color, with the channel's name in brackets and the \
                 speaker saying the line, and draws the world's echo of a line the player told a \
                 channel as the player's own channel line. Nothing sent or received changes, a \
                 reply still goes to the channel, and every other tell is drawn as before.",
        why: "A channel's conversation reads as a conversation among its members rather than as \
              the channel telling the player what each of them said.",
    },
    Divergence {
        id: "CD-other-world-examine-page",
        title: "Players of other worlds are examined on a page of their own",
        change: "A world answers the examination of a player of another world, or of something \
                 one holds, with an item's page for the final client: the character's name, \
                 a line that the player is on another world and a line naming the world. Each \
                 of this client's interfaces, modern, classic and Horizon, shows a page of its \
                 own instead, in its own style: the name, that line, the player's figure where \
                 its examine window shows one (the classic window shows the face its world \
                 shares, or the player's icon when it shares none), and rows for the world and, \
                 when its world shares them, the level, race, gender and title. Nothing sent \
                 changes, and anything else examined keeps each interface's pages.",
        why: "The page reads like the character page a player expects of a person, without \
              the unknown attributes, value and burden the final client's pages would show.",
    },
    Divergence {
        id: "CD-players-of-other-worlds",
        title: "Players of other worlds can be faded or hidden, and clicks go through them",
        change: "A world of the Dereth Network shows players of linked worlds as people under \
                 its network stand-in ids, named with their addresses. This client tells one by \
                 the id, the player flag and the address together, draws the world half of such a \
                 name dimmer, and its Players of Other Worlds option draws them, with what they \
                 hold, Solid (at first), Faded or Hidden: Hidden leaves them out of the picture, \
                 off the radar, out of selection and out of what plugins are told, while what \
                 they say still shows in chat, and choosing it says in the chat that they still \
                 see and hear the player. Whatever the choice, a click on one, or on what one \
                 holds, goes through to what the player sees behind, but an item dropped on one \
                 is never given or sold to a player, a creature or a vendor behind, where the \
                 final client gave the click to the nearest object drawn. Nothing else under \
                 those ids is treated apart.",
        why: "A player can tell at a glance who is visiting from another world, keep a crowded \
              place clear of them, and is never kept from the creature in front of them by one.",
    },
    Divergence {
        id: "CD-plugins",
        title: "Plugins run inside the client, sandboxed",
        change: "The client can load plugin packages of Lua scripts that show windows and markers \
                 and act only through the interface's own requests, within a memory and time \
                 budget and the world's policy; the plugin audit is answered with every loaded \
                 plugin. A plugin loads once it is ticked in the plugin panel (the ones the \
                 launcher installs start ticked), and with no plugin loaded it behaves as retail.",
        why: "Players relied on add-ons; a sandboxed host can be carried to the web and seen \
              truthfully by a world.",
    },
    Divergence {
        id: "CD-plugins-tick-in-the-background",
        title: "Plugins keep their pace in the background",
        change: "While a plugin is running, the desktop client runs at least thirty frames a \
                 second whatever its frame rate limit, and draws only as often as the limit \
                 says: in the background, at first, it still draws about ten a second, and the \
                 frames between run the network, the world, the interface and the plugins \
                 without drawing. With no plugin running it keeps the limit for every frame. \
                 The final client ran its whole loop about ten times a second in the \
                 background, and anything that ran inside it with it.",
        why: "A plugin acts through the client's frames, so one playing for the player in a \
              window in the background answered three times slower than one in front, or one \
              on the client with no window.",
    },
    Divergence {
        id: "CD-refused-arrival-stays-at-its-spot",
        title: "A player put somewhere they cannot stand stays there and can walk out",
        change: "When the player arrives from a teleport at a place where he cannot be put \
                 down, such as partly inside a floor, the body stays at that place, standing, \
                 and can walk out of it; his first move tells the server where he really is. \
                 The final client moved nothing: the body stayed where it stood before the \
                 teleport, or, when the place was not loaded yet, stayed frozen out of the world \
                 once it was.",
        why: "A bad teleport destination leaves the player somewhere they can walk away from, not \
              back where he was or frozen out of the world.",
    },
    Divergence {
        id: "CD-refused-update-ends-the-game",
        title: "A world update the client won't write ends the game",
        change: "A record of a world's update that the client won't write, though the final \
                 client would have saved it (its compressed data does not inflate, it belongs in \
                 another data file, it is one of the overlay's own records, its version is too \
                 large, or it is not the record the world's overlay manifest names), ends the \
                 game with an error box saying the world sent data the game can't read; in a \
                 browser the page goes back to the launcher with that message. The final client \
                 saved such a record as it came, and one that did not inflate failed only when it \
                 came to be read.",
        why: "Nothing the client can't trust is written, and the player learns why at once \
              instead of from a failure later on.",
    },
    Divergence {
        id: "CD-report-commands",
        title: "Commands to copy a report of the view and record a performance capture",
        change: "/report (or @report) prints one line and puts it on the clipboard: where the \
                 player stands as /loc says it, where the camera stands, how it is turned and how \
                 wide it sees, the time of day and the weather, how the frame is drawn, the \
                 window's size and the client's version and commit. /perfcapture (or \
                 @perfcapture), with a number of seconds or none for ten, records every frame's \
                 time for that long, and where it went, and saves it to a file in the settings \
                 folder, saying where. Neither sends anything. The final client had neither.",
        why: "A player who sees something drawn wrong, or slow frames, can hand over exactly what \
              is needed to see it again on another machine.",
    },
    Divergence {
        id: "CD-reports-player-count",
        title: "A login tells the Dereth Network's hub the world's player count",
        change: "The count a world gives at login goes to the hub with the world's address and \
                 port, and nothing else, for the launcher's list of worlds. There is no setting to \
                 turn it off. A world on the player's own computer or network is not reported.",
        why: "Most worlds have no other way to say how many are on; a world's count is public and \
              says nothing of who is playing.",
    },
    Divergence {
        id: "CD-resizable-window",
        title: "On macOS the window can be dragged to any size",
        change: "On macOS the player can drag the window's edges, down to the login size, and the \
                 picture and the interface follow. Leaving full screen comes back to a dragged \
                 size, and the next start opens at the size the window closed at, which this \
                 client keeps beside the saved resolution; choosing a resolution still sizes the \
                 window to it. A screen held at the login size cannot \
                 be dragged. The final client's window kept the size its resolution named.",
        why: "A Mac window is expected to resize.",
    },
    Divergence {
        id: "CD-settings-saved-by-change",
        title: "A client saves only the settings changed in it",
        change: "A client that closes writes the settings that were changed in it, and leaves the \
                 others as the preferences file has them by then; its key map is written when a \
                 key was changed. The final client wrote every setting and the whole key map each \
                 time it closed.",
        why: "With several clients open, the last to close would put back what was changed in \
              another.",
    },
    Divergence {
        id: "CD-ultrawide-view",
        title: "Ultrawide screens show more to the sides",
        change: "A window wider than 16:9 shows the world as tall as a 16:9 window does and more of \
                 it to the left and right, up to 130 degrees across. The final client's Field of \
                 View sets the width of the view, so the wider its window, the less it shows above \
                 and below.",
        why: "On a 21:9 or 32:9 screen the final client's view is a low strip that shows little \
              above and below the player.",
    },
    Divergence {
        id: "CD-unreadable-update-ends-the-game",
        title: "A world update the client can't read ends the game",
        change: "A record of a world's update that the client can't read (its payload is shorter \
                 or longer than it says, its compressed flag is neither 0 nor 1, or, sent in \
                 parts, its parts make another record or none) ends the game with an error box \
                 saying the world sent data the game can't read; in a browser the page goes back \
                 to the launcher with that message. The final client dropped such a record \
                 without a word and waited for it on the patch screen forever.",
        why: "The world sends the same record every time, so the wait could never end.",
    },
    Divergence {
        id: "CD-use-waits-for-arrival",
        title: "A use made while still arriving waits for the arrival",
        change: "A use of something in the world made while the player is still arriving from \
                 a portal or the log-in (before the client has told the server it has arrived) \
                 is held, and sent straight after the client reports its arrival. Uses of the \
                 player's own things go at once. The final client sent every use at once.",
        why: "A server that ignores a use made before the arrival, as Empyrean does a portal's, \
              would otherwise drop it without a word, and a player who clicks a nearby portal \
              on landing would get nothing.",
    },
    Divergence {
        id: "CD-vital-plus-ten-needs-its-cost",
        title: "The +10 button of Health, Stamina and Mana is gray until ten levels are affordable",
        change: "On the attributes page, the +10 button of Health, Stamina or Mana goes by what \
                 ten levels cost, as the six attributes' +10 button does. The final client lit it \
                 as soon as one level was affordable.",
        why: "A lit button the player can't pay for does nothing: the server refuses the raise.",
    },
    Divergence {
        id: "CD-world-lists",
        title: "A world's own portals and places come over the game connection",
        change: "The client says in its answer to a server's update exchange that it takes the \
                 lists the world publishes, its portals and its places, and a server that \
                 publishes them (Empyrean, when its operator turns it on) says so. The client \
                 then asks for them a small part at a time while it plays, for its maps and for \
                 the routes its plugins plan, and keeps them on disk by world, so a list that \
                 has not changed is not sent again. The built-in lists of the world's era give \
                 way to them. A server that says nothing is asked nothing. The final client had \
                 neither lists nor routes.",
        why: "A world playing one month of the game has that month's portals, which no list made \
              for a whole era has right; and a world on a player's own machine has no web address \
              to read them from.",
    },
    Divergence {
        id: "CD-world-starting-areas",
        title: "A world's own starting towns are on the creation map",
        change: "On a world whose character-creation table names starting areas of its own, \
                 the town page of the end-of-retail screens puts each on the map where it \
                 starts, a dot with its name over it; a dot chooses its area, the title names \
                 it, and the page's Random draws among the world's areas. A world that brings \
                 its own map picture has that picture on the page, each area where the map \
                 pages would mark it. The final client showed only its own four towns' pins \
                 on its own map.",
        why: "A world with towns of its own can offer them when a character is made.",
    },
];

/// The rows that name `id` as their divergence, in registry order.
pub fn rows_of(id: &str) -> impl Iterator<Item = &'static Behaviour> + '_ {
    behaviours::all().filter(move |b| b.divergence == Some(id))
}

/// Look one divergence up by id.
#[must_use]
pub fn lookup(id: &str) -> Option<&'static Divergence> {
    DIVERGENCES.iter().find(|d| d.id == id)
}

/// Where the published list lives, relative to this crate's manifest.
pub const PUBLISHED: &str = "../DIVERGENCES.md";

/// The published list, as Markdown.
#[must_use]
pub fn render() -> String {
    let mut out = String::new();
    for paragraph in [
        "# Deliberate divergences from the retail client".to_owned(),
        "The Dereth client rebuilds the retail Asheron's Call client, and this is the list of \
         places where it deliberately behaves differently. Each row is a choice: the retail \
         behaviour is known, and this client does something else on purpose. Defects and \
         features not yet built are not listed, and neither is anything this client reproduces \
         from retail on purpose, however odd. The code names a row by its id: a number for the          first ones (`CD-001`), a short name for every later one (`CD-camera-follows-slope`). The \
         server's own list, against ACE, is \
         [`empyrean/DIVERGENCES.md`](../empyrean/DIVERGENCES.md)."
            .to_owned(),
        "Each row names the behaviour-registry rows that describe it and the test that asserts \
         each one, as a test path whose last parts can be passed to `cargo test` as a filter."
            .to_owned(),
        format!(
            "This file is generated from the register in `dereth-testkit` \
             (`src/divergences.rs`) and the registry rows that name each id; edit those, not \
             this file, and rewrite it with \
             `{}=1 cargo test -p dereth-testkit --lib divergences`.",
            crate::golden::REWRITE_VAR
        ),
    ] {
        out.push_str(&paragraph);
        out.push_str("\n\n");
    }
    table(
        &mut out,
        DIVERGENCES.iter().filter(|d| !d.converted_content()),
    );
    out.push_str("\n## Support for converted Asheron's Call 2 content\n\n");
    out.push_str(
        "These rows are not differences from the game to correct. Each is what a world converted \
         from Asheron's Call 2 needs drawn or played its own way, and acts only where that \
         world's own records name what it changes: a dungeon's cells, a surface, the sky. The \
         game's own content never reaches them, and a world without the records, as every \
         retail world is, is drawn and played exactly as the game does it. Their ids begin \
         `CD-ac2-`, and their code lives in the `ac2_content` modules.\n\n",
    );
    table(
        &mut out,
        DIVERGENCES.iter().filter(|d| d.converted_content()),
    );
    out
}

/// One table of `rows`, with its header.
fn table<'a>(out: &mut String, rows: impl Iterator<Item = &'a Divergence>) {
    out.push_str("| id | divergence | why | behaviour rows / tests |\n");
    out.push_str("|---|---|---|---|\n");
    for d in rows {
        let tests: Vec<String> = rows_of(d.id)
            .map(|b| format!("`{}`: `{}`", b.id, b.station))
            .collect();
        out.push_str(&format!(
            "| {} | **{}.** {} | {} | {} |\n",
            d.id,
            d.title,
            cell(d.change),
            cell(d.why),
            tests.join("<br>")
        ));
    }
}

/// One table cell: a pipe would end the cell early.
fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviours::{RETAIL, THIS_CLIENT, TOOLING};
    use std::collections::BTreeSet;
    use std::path::Path;

    /// **A claim read off this client's own rule is a published divergence**, and only such a
    /// claim is: a `since: this client` row with no divergence would be a departure from retail
    /// that the public list leaves out, and a retail row naming one would put a retail behaviour
    /// on the list of differences. A tooling row is neither, and names none.
    #[test]
    fn a_row_names_a_divergence_exactly_when_it_is_read_off_this_client() {
        for b in behaviours::all() {
            assert_eq!(
                b.since == THIS_CLIENT,
                b.divergence.is_some(),
                "{}: since {:?} and divergence {:?} -- a row read off this client names the \
                 divergence it is part of, and no other row names one",
                b.id,
                b.since,
                b.divergence
            );
            assert!(
                [RETAIL, THIS_CLIENT, TOOLING].contains(&b.since),
                "{}: since {:?} is none of the three stamps",
                b.id,
                b.since
            );
            if b.since == TOOLING {
                assert!(
                    b.divergence.is_none(),
                    "{}: a tooling row is not published, so it names no divergence",
                    b.id
                );
            }
            if let Some(id) = b.divergence {
                assert!(
                    lookup(id).is_some(),
                    "{} names the divergence {id}, which the register does not hold",
                    b.id
                );
            }
        }
    }

    /// **A divergence nothing asserts is a claim with no test**, so every one is named by at least
    /// one row. The ids are unique: the numbered ones first, in order from `CD-001` to
    /// [`LAST_NUMBERED`] with no gap but the withdrawn numbers, then the named ones in
    /// alphabetical order.
    #[test]
    fn every_divergence_is_numbered_or_named_in_order_and_named_by_a_row() {
        let mut seen = BTreeSet::new();
        let numbered: Vec<String> = (1..=LAST_NUMBERED)
            .map(|n| format!("CD-{n:03}"))
            .filter(|id| !WITHDRAWN.contains(&id.as_str()))
            .collect();
        let (first, named) = DIVERGENCES.split_at(numbered.len().min(DIVERGENCES.len()));
        assert_eq!(
            first.iter().map(|d| d.id).collect::<Vec<_>>(),
            numbered,
            "the numbered divergences run in order from CD-001 to the last numbered, less the              withdrawn numbers"
        );
        for pair in named.windows(2) {
            assert!(
                pair[0].id < pair[1].id,
                "the named divergences stand in alphabetical order: {} before {}",
                pair[0].id,
                pair[1].id
            );
        }
        for d in named {
            assert!(
                is_named_id(d.id),
                "{} is neither numbered (up to the last numbered) nor a name: `CD-` and lowercase                  words joined by hyphens",
                d.id
            );
        }
        for d in DIVERGENCES {
            assert!(seen.insert(d.id), "{} is listed twice", d.id);
            assert!(
                rows_of(d.id).next().is_some(),
                "{} is named by no behaviour row, so nothing asserts it",
                d.id
            );
        }
    }

    /// The converted-content rows are named, never numbered, and listed under their own heading,
    /// after every difference from the game.
    #[test]
    fn converted_content_rows_are_named_and_listed_apart() {
        let converted: Vec<&str> = DIVERGENCES
            .iter()
            .filter(|d| d.converted_content())
            .map(|d| d.id)
            .collect();
        assert!(converted.contains(&"CD-ac2-dungeon-light"));
        assert!(converted.contains(&"CD-ac2-particle-curves"));
        assert!(converted.contains(&"CD-ac2-sky-tints"));
        assert!(converted.contains(&"CD-ac2-surface-detail"));
        let page = render();
        let heading = page
            .find("## Support for converted Asheron's Call 2 content")
            .expect("the heading");
        for d in DIVERGENCES {
            assert!(is_named_id(d.id) || !d.converted_content(), "{}", d.id);
            let at = page
                .find(&format!("| {} |", d.id))
                .expect("every row is listed");
            assert_eq!(
                at > heading,
                d.converted_content(),
                "{} is listed on the wrong side of the heading",
                d.id
            );
        }
    }

    /// A named id is `CD-` and lowercase words of letters and digits joined by single hyphens,
    /// beginning with a letter; a number is not a name.
    #[test]
    fn a_named_id_is_lowercase_words_joined_by_hyphens() {
        for id in [
            "CD-camera-follows-slope",
            "CD-hifi-in-dungeons",
            "CD-x2-zoom",
        ] {
            assert!(is_named_id(id), "{id}");
        }
        for id in [
            "CD-044",
            "CD-Camera-slope",
            "CD-camera--slope",
            "CD-camera-",
            "CD-",
            "camera-slope",
            "CD-camera_slope",
            "CD-2x-zoom",
        ] {
            assert!(!is_named_id(id), "{id}");
        }
    }

    /// The register is public text, held to the rule the registry's sentences are: behaviour a
    /// player would recognise, with no address and no internal name.
    #[test]
    fn no_divergence_carries_a_retail_citation_or_an_internal_name() {
        for d in DIVERGENCES {
            for (what, text) in [("title", d.title), ("change", d.change), ("why", d.why)] {
                assert!(
                    text.len() > 20,
                    "{}'s {what} is too short to say anything",
                    d.id
                );
                for bad in ["0x", " @ ", "::", "`", "|", "\n"] {
                    assert!(
                        !text.contains(bad),
                        "{}'s {what} carries {bad:?}: {text:?}",
                        d.id
                    );
                }
            }
        }
    }

    /// **The published list is what the register generates.** A changed row, a new divergence or
    /// a moved test changes the file, and the change is a diff to read; with the golden rewrite
    /// variable set the file is rewritten instead.
    #[test]
    fn the_published_list_is_what_the_register_generates() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PUBLISHED);
        let want = render();
        if crate::golden::rewriting() {
            std::fs::write(&path, want.as_bytes())
                .unwrap_or_else(|e| panic!("rewriting {}: {e}", path.display()));
            return;
        }
        let have = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} did not load: {e}", path.display()))
            .replace("\r\n", "\n");
        assert!(
            have == want,
            "{} is not what the register generates; rewrite it with {}=1 and read the diff",
            path.display(),
            crate::golden::REWRITE_VAR
        );
    }
}
