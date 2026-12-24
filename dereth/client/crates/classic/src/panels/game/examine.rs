//! The Examine window and its item, creature, character and spell pages. Content always comes
//! from an appraisal delivery.
use super::super::*;
use super::common::*;
use crate::int::i32_from;
use dereth_client_contract::examination::{appraisal_pane, inscription_editable, AppraisalPane};
use dereth_client_contract::view::AppraisalView;
use dereth_presentation::appraisal::{other_world_page, OtherWorldPage};
use dereth_presentation::spell;
#[derive(Debug, Default)]
pub struct Examine {
    object: Option<ObjectId>,
    spell: Option<u32>,
    inscription: Option<String>,
    inscription_dirty: bool,
    inscription_focus: bool,
    scroll: i32,
}
fn separator(f: &mut PanelFrame, y: i32) {
    image(f, 0x060012c5, rect(4, y, 275, 8), None, true, false);
    image(f, 0x060012c4, rect(279, y, 17, 8), None, false, false);
}
fn val<T: ToString>(v: Option<T>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "???".into())
}
impl Examine {
    fn commit_inscription(&mut self, ctx: &Context<'_>) -> Vec<PanelAction> {
        if !std::mem::take(&mut self.inscription_dirty) {
            return vec![];
        }
        let Some(object) = self.object.or_else(|| ctx.game.selected_object()) else {
            return vec![];
        };
        let Some(a) = ctx
            .game
            .appraisal(object)
            .filter(|a| can_inscribe(object, a, ctx.game))
        else {
            return vec![];
        };
        let text = self.inscription.get_or_insert_default();
        if text == " " || text == "\n" {
            text.clear();
        }
        if text.is_empty() && a.inscription.as_deref().unwrap_or("").is_empty() {
            return vec![];
        }
        vec![PanelAction::Game(UiRequest::SetInscription {
            object,
            text: text.clone(),
        })]
    }
}
impl Panel for Examine {
    fn id(&self) -> &'static str {
        if self.spell.is_some() {
            "examine-spell"
        } else {
            "examine"
        }
    }
    fn set_object(&mut self, id: ObjectId) {
        self.object = Some(id);
        self.spell = None;
        self.inscription = None;
        self.inscription_dirty = false;
        self.inscription_focus = false;
        self.scroll = 0;
    }
    fn set_spell(&mut self, id: u32) {
        self.spell = Some(id);
        self.object = None;
        self.inscription = None;
        self.inscription_dirty = false;
        self.inscription_focus = false;
        self.scroll = 0;
    }
    fn frame(&self, ctx: &Context<'_>) -> PanelFrame {
        let g = ctx.game;
        let height = ctx.layout.side_height();
        let mut f = PanelFrame::new(300, height);
        panel_backdrop(&mut f, height as i32);
        image(&mut f, 0x06001291, rect(0, 0, 276, 25), None, true, false);
        close(&mut f, 0x06001283, 0x06001282);
        if let Some(id) = self.spell {
            let data = g.spell_examine(id);
            let name = g
                .spell(id)
                .map(|s| s.name)
                .or_else(|| data.as_ref().map(|s| s.name.clone()))
                .unwrap_or_default();
            text(
                &mut f,
                rect(2, 2, 272, 20),
                name,
                "16-7",
                CREAM,
                1,
                false,
                None,
            );
            if let Some(s) = data {
                if let Some(entry) = g.spell(id) {
                    spell_icon(
                        &mut f,
                        s.icon,
                        entry.icon_power,
                        entry.bitfield,
                        rect(245, 30, 32, 32),
                        None,
                    );
                }
                text(
                    &mut f,
                    rect(9, 35, 235, 20),
                    format!(
                        "School: {}",
                        spell::school_name_in(s.school, g.era().map(|e| &e.world_rules))
                    ),
                    "16-7",
                    CREAM,
                    1,
                    false,
                    None,
                );
                separator(&mut f, 65);
                separator(&mut f, 113);
                separator(&mut f, 291);
                text(
                    &mut f,
                    rect(9, 76, 137, 20),
                    spell::mana_text(s.base_mana, s.mana_mod),
                    "15-6",
                    CREAM,
                    0,
                    false,
                    None,
                );
                if let Some(charge) = g.spell_charge(id) {
                    text(
                        &mut f,
                        rect(150, 51, 146, 20),
                        spell::charge_text(charge),
                        "15-6",
                        CREAM,
                        2,
                        false,
                        None,
                    );
                }
                if let Some(duration) = spell::duration_text_for(s.duration, g.era_features()) {
                    text(
                        &mut f,
                        rect(150, 76, 146, 20),
                        duration,
                        "15-6",
                        CREAM,
                        2,
                        false,
                        None,
                    );
                }
                if let Some(range) = spell::range_text(s.range) {
                    text(
                        &mut f,
                        rect(9, 93, 137, 20),
                        range,
                        "15-6",
                        CREAM,
                        0,
                        false,
                        None,
                    );
                }
                rich_scroll(
                    &ctx.resources.fonts,
                    &mut f,
                    rect(9, 121, 266, 170),
                    vec![crate::TextRun {
                        text: spell::display_text(
                            &s.description,
                            &spell::surviving_components(&s.components)
                                .into_iter()
                                .map(|(c, _)| c.name)
                                .collect::<Vec<_>>(),
                        ),
                        color: CREAM,
                    }],
                    "15-6",
                    self.scroll,
                );
                text(
                    &mut f,
                    rect(4, 299, 292, 20),
                    "FORMULA",
                    "15-6",
                    CREAM,
                    1,
                    false,
                    None,
                );
                let x = 150 - i32_from(s.components.len()) * 16;
                for (i, c) in s.components.iter().enumerate() {
                    if let Some(c) = c {
                        if let Some(icon) = c.icon {
                            component_icon(
                                &mut f,
                                icon.0,
                                rect(x + i32_from(i) * 32, 319, 32, 32),
                                None,
                            );
                        }
                        f.button(
                            format!("component:{}", c.scid),
                            rect(x + i32_from(i) * 32, 319, 32, 32),
                            "",
                            true,
                        )
                        .paint = false;
                    }
                }
            }
            return f;
        }
        let Some(object) = self.object.or_else(|| g.selected_object()) else {
            return f;
        };
        let appraisal = g.appraisal(object);
        let object_name = g.name(object).unwrap_or("");
        // A player of another world, or something one holds, takes this client's own page
        // (CD-other-world-examine-page), titled with string 0x34, the character's name alone.
        let other_world = appraisal.as_ref().and_then(other_world_page);
        let title = match (&appraisal, &other_world) {
            (Some(a), Some(_)) => a
                .gear_plating_name
                .clone()
                .unwrap_or_else(|| object_name.into()),
            _ => appraisal
                .as_ref()
                .filter(|a| a.character_title)
                .and_then(|a| a.allegiance_title.as_ref())
                .map(|t| format!("{t} {object_name}"))
                .unwrap_or_else(|| object_name.into()),
        };
        text(
            &mut f,
            rect(2, 2, 272, 20),
            title,
            "16-7",
            CREAM,
            1,
            false,
            None,
        );
        let Some(a) = appraisal else {
            text(
                &mut f,
                rect(9, 85, 266, 192),
                "Receiving information...",
                "15-6",
                CREAM,
                0,
                true,
                None,
            );
            return f;
        };
        if let Some(page) = &other_world {
            other_world_page_frame(&mut f, ctx, &a, page, object);
            return f;
        }
        let pane = appraisal_pane(a.creature, a.template, a.character_title);
        if pane != AppraisalPane::Item {
            // A creature with a face (a character, or a person of the world such as a shopkeeper)
            // shows the face; any other creature its type's icon.
            let face = ctx.classic.portraits.get(&object);
            if pane == AppraisalPane::Creature {
                if let Some(portrait) = face {
                    draw_portrait(&mut f, portrait, ctx.resources.art.as_deref(), 179);
                    image(&mut f, 0x060012c6, rect(172, 25, 7, 60), None, true, false);
                } else {
                    tile_icon(&mut f, g, object, 190, 40);
                }
            }
            separator(&mut f, 85);
            separator(&mut f, 291);
            image(&mut f, 0x060012c6, rect(230, 25, 7, 60), None, true, false);
            text(
                &mut f,
                rect(232, 26, 66, 15),
                "character",
                "15-6",
                CREAM,
                1,
                false,
                None,
            );
            text(
                &mut f,
                rect(232, 40, 66, 15),
                "level",
                "15-6",
                CREAM,
                1,
                false,
                None,
            );
            text(
                &mut f,
                rect(232, 52, 66, 33),
                val(a.level),
                "35-16",
                CREAM,
                1,
                false,
                None,
            );
            if pane == AppraisalPane::Character {
                if let Some(portrait) = ctx.classic.portraits.get(&object) {
                    draw_portrait(&mut f, portrait, ctx.resources.art.as_deref(), 179);
                }
                image(&mut f, 0x060012c6, rect(172, 25, 7, 60), None, true, false);
                // The character's lines sit two pixels inside their box.
                rich_scroll_inset(
                    &ctx.resources.fonts,
                    &mut f,
                    rect(0, 299, 281, ctx.layout.side_height() as i32 - 303),
                    2,
                    super::appraisal::character(&a, g.name(object).unwrap_or("")),
                    "15-6",
                    self.scroll,
                );
                text(
                    &mut f,
                    rect(2, 29, 168, 17),
                    a.gender_heritage_display
                        .clone()
                        .unwrap_or_else(|| "Unknown Gender".into()),
                    "15-6",
                    CREAM,
                    1,
                    false,
                    None,
                );
                text(
                    &mut f,
                    rect(2, 46, 168, 17),
                    a.profession
                        .clone()
                        .unwrap_or_else(|| "Unknown Profession".into()),
                    "15-6",
                    CREAM,
                    1,
                    false,
                    None,
                );
                text(
                    &mut f,
                    rect(2, 63, 168, 17),
                    dereth_presentation::appraisal::pk_status_text_in(&a).to_owned(),
                    "15-6",
                    CREAM,
                    1,
                    false,
                    None,
                );
            } else {
                text(
                    &mut f,
                    rect(2, 52, if face.is_some() { 168 } else { 176 }, 20),
                    a.creature_display_name.clone().unwrap_or_default(),
                    "15-6",
                    CREAM,
                    1,
                    false,
                    None,
                );
            }
            for (i, (name, value)) in dereth_presentation::appraisal::creature_rows(&a)
                .iter()
                .enumerate()
            {
                let y = 93 + i32_from(i) * 22;
                image(&mut f, 0x060012c3, rect(4, y, 292, 20), None, false, false);
                text(
                    &mut f,
                    rect(11, y + 2, 141, 16),
                    name,
                    "16-7",
                    CREAM,
                    0,
                    false,
                    None,
                );
                text(
                    &mut f,
                    rect(156, y + 2, 136, 16),
                    value,
                    "16-7",
                    CREAM,
                    2,
                    false,
                    None,
                );
            }
        } else {
            tile_icon(&mut f, g, object, 245, 35);
            // Stretched, the description grows and the inscription keeps to the bottom.
            let dy = ctx.layout.side_height() as i32 - 362;
            separator(&mut f, 77);
            separator(&mut f, 277 + dy);
            text(
                &mut f,
                rect(6, 32, 237, 16),
                a.value
                    .map_or("Value: ???".into(), |v| format!("Value: {}p", number(v))),
                "16-7",
                CREAM,
                1,
                false,
                None,
            );
            text(
                &mut f,
                rect(6, 52, 237, 16),
                a.burden.filter(|v| *v >= 0).map_or_else(
                    || {
                        if a.launch_wording {
                            "Unknown Mass"
                        } else {
                            "Unknown Burden"
                        }
                        .into()
                    },
                    |v| format!("{} Burden Units", number(v)),
                ),
                "16-7",
                CREAM,
                1,
                false,
                None,
            );
            rich_scroll(
                &ctx.resources.fonts,
                &mut f,
                rect(9, 85, 266, 192 + dy),
                super::appraisal::rich(&a),
                "15-6",
                self.scroll,
            );
            image(
                &mut f,
                0x0600126f,
                rect(4, 285 + dy, 292, 73),
                None,
                false,
                false,
            );
            if a.inscribable {
                let editable = can_inscribe(object, &a, g);
                let contents = self
                    .inscription
                    .clone()
                    .or(a.inscription.clone())
                    .unwrap_or_default();
                let scribe = if self.inscription.is_some() {
                    if contents.is_empty() {
                        ""
                    } else {
                        g.character_name().unwrap_or("")
                    }
                } else {
                    a.scribe_name.as_deref().unwrap_or("")
                };
                let editor = f.edit(
                    "inscription",
                    rect(4, 285 + dy, 292, 55),
                    contents,
                    1000,
                    true,
                    editable,
                );
                editor.background = None;
                editor.font = "15-6".into();
                editor.color = DARK;
                if scribe.is_empty()
                    && !self.inscription_focus
                    && self.inscription.as_deref().unwrap_or("").is_empty()
                {
                    text(
                        &mut f,
                        rect(6, 301 + dy, 288, 39),
                        "(inscribe here)",
                        "italic-15-6",
                        DARK,
                        1,
                        true,
                        None,
                    );
                }
                text(
                    &mut f,
                    rect(6, 342 + dy, 288, 17),
                    if scribe.is_empty() {
                        String::new()
                    } else {
                        format!("--{scribe}")
                    },
                    "italic-15-6",
                    DARK,
                    2,
                    false,
                    None,
                );
            }
        }
        f
    }
    fn event(&mut self, e: ControlEvent, ctx: &Context<'_>) -> Vec<PanelAction> {
        match e {
            ControlEvent::Pointer {
                x,
                y,
                pressed: true,
            } => {
                let dy = ctx.layout.side_height() as i32 - 362;
                self.inscription_focus = rect(4, 285 + dy, 292, 55).contains(x, y);
                if self.inscription_focus {
                    let refusal = self
                        .object
                        .or_else(|| ctx.game.selected_object())
                        .and_then(|object| inscription_refusal(object, ctx.game));
                    if let Some(text) = refusal {
                        return vec![PanelAction::Host(HostAction::LocalFeedback {
                            severity: crate::panels::FeedbackSeverity::Information,
                            text,
                        })];
                    }
                }
            }
            ControlEvent::Activate(id) if id == "close" => {
                let mut actions = self.commit_inscription(ctx);
                actions.push(PanelAction::Game(UiRequest::CancelAppraisal));
                actions.push(PanelAction::Close);
                return actions;
            }
            ControlEvent::Commit { id } if id == "inscription" => {
                self.inscription_focus = false;
                return self.commit_inscription(ctx);
            }
            ControlEvent::Edit { id, text } if id == "inscription" => {
                self.inscription = Some(text);
                self.inscription_dirty = true;
            }
            ControlEvent::Scroll { id, value } if id == "description" => self.scroll = value.max(0),
            ControlEvent::Activate(id) if id.starts_with("component:") => {
                if let Some(object) = id[10..]
                    .parse::<u32>()
                    .ok()
                    .and_then(|s| ctx.game.component_object_id(s))
                {
                    return vec![PanelAction::Game(UiRequest::Select(object))];
                }
            }
            _ => {}
        }
        vec![]
    }
}

fn can_inscribe(object: ObjectId, a: &AppraisalView, g: &dyn GameView) -> bool {
    inscription_editable(
        g.inscription_mouse_facts(object),
        a.owned_by_player,
        a.viewer_is_psr,
        a.scribe_name.as_deref().unwrap_or(""),
        g.character_name().unwrap_or(""),
    )
}

/// This client's own page for a player of another world, or something one holds
/// (CD-other-world-examine-page), in the character page's frame: the player's face (its
/// holder's, for what one holds: the face the holder's own appraisal carries, else the one the
/// held object's appraisal carries, which its world answers for the holder) in the corner the
/// character page keeps for the level, or the player's icon while the face is not known; the
/// page's line beside it, across the room the character page gives its lines and face; and its
/// rows of a label and a value where the attributes go. No level box, attribute cells, value,
/// burden or text.
fn other_world_page_frame(
    f: &mut PanelFrame,
    ctx: &Context<'_>,
    a: &AppraisalView,
    page: &OtherWorldPage,
    object: ObjectId,
) {
    const FIGURE: i32 = 240;
    let player = a.other_world.as_ref().map_or(object, |o| o.player);
    let face = ctx
        .classic
        .portraits
        .get(&player)
        .or_else(|| ctx.classic.portraits.get(&object));
    if let Some(portrait) = face {
        draw_portrait(f, portrait, ctx.resources.art.as_deref(), FIGURE);
    } else {
        tile_icon(f, ctx.game, player, FIGURE + 10, 40);
    }
    image(f, 0x060012c6, rect(230, 25, 7, 60), None, true, false);
    separator(f, 85);
    text(
        f,
        rect(2, 46, 226, 17),
        page.line.clone(),
        "15-6",
        CREAM,
        1,
        false,
        None,
    );
    for (i, row) in page.rows.iter().enumerate() {
        let y = 93 + i32_from(i) * 22;
        image(f, 0x060012c3, rect(4, y, 292, 20), None, false, false);
        text(
            f,
            rect(11, y + 2, 70, 16),
            row.label.clone(),
            "16-7",
            CREAM,
            0,
            false,
            None,
        );
        // A title can be long: the value has the row past its label.
        text(
            f,
            rect(85, y + 2, 207, 16),
            row.value.clone(),
            "16-7",
            CREAM,
            2,
            false,
            None,
        );
    }
}

// A character's portrait, its left edge at `left`: three palette ranges over the face, with the
// eyes mirrored.
fn draw_portrait(
    f: &mut PanelFrame,
    portrait: &ClassicPortrait,
    art: Option<&crate::art::ClassicArt>,
    left: i32,
) {
    // The face's textures and palettes come from the classic portal. A palette it does not have
    // (a colour later than its era) leaves that range to the eye texture's own palette.
    let Some(art) = art else {
        return;
    };
    let textures: Vec<_> = portrait
        .textures
        .iter()
        .map(|t| art.indexed_texture(&format!("{t:08X}")))
        .collect();
    let Some(Some(eyes)) = textures.first() else {
        return;
    };
    if textures.iter().any(Option::is_none) {
        return;
    }
    let fallback = art.palette(eyes.palette);
    let sources = portrait
        .palettes
        .map(|id| art.palette(id).or_else(|| fallback.clone()));
    let palette = portrait_palette(&sources);
    for (texture, x, y, w, h, flip_x) in [
        (portrait.textures[0], left, 25, 25, 25, false),
        (portrait.textures[0], left + 25, 25, 25, 25, true),
        (portrait.textures[1], left, 50, 50, 10, false),
        (portrait.textures[2], left, 60, 50, 25, false),
    ] {
        if texture != 0 {
            f.screen.commands.push(Command::IndexedImage {
                did: format!("{texture:08X}"),
                palette: palette.clone(),
                x,
                y,
                width: w,
                height: h,
                clip: Some([left, 25, left + 52, 85]),
                flip_x,
            });
        }
    }
}
pub(super) fn portrait_palette(sources: &[Option<Vec<[u8; 4]>>; 3]) -> Vec<[u8; 4]> {
    let mut result = vec![[0, 0, 0, 255]; 256];
    for (source, start, end) in [(2, 0, 24), (1, 24, 32), (0, 32, 40)] {
        if let Some(palette) = &sources[source] {
            for (i, slot) in result.iter_mut().enumerate().take(end).skip(start) {
                if let Some(color) = palette.get(i) {
                    *slot = *color;
                }
            }
        }
    }
    result
}

/// The examined object's picture: the same tile the pack shows for it, its kind's background
/// behind the icon and its enchantments' colour in the icon's edge.
fn tile_icon(f: &mut PanelFrame, g: &dyn GameView, object: ObjectId, x: i32, y: i32) {
    let decoration = g.slot_decoration(object).or_else(|| {
        g.icon(object)
            .map(|icon| dereth_client_contract::view::SlotDecoration {
                icon_id: icon.0,
                ..Default::default()
            })
    });
    if let Some(d) = decoration.filter(|d| d.icon_id != 0 || d.is_player) {
        f.screen.commands.push(crate::Command::ItemIcon {
            recipe: crate::item_art::recipe(&d, crate::item_art::Surface::Tile),
            x,
            y,
            width: 32,
            height: 32,
            clip: None,
        });
    }
}

#[cfg(test)]
mod spell_tests {
    use super::*;
    #[derive(Debug)]
    struct Spell(&'static str);
    impl GameView for Spell {
        fn spell_examine(&self, _: u32) -> Option<dereth_client_contract::SpellExamineView> {
            use dereth_client_contract::{SpellExamineComponent, SpellExamineView};
            Some(SpellExamineView {
                name: "Void spell".into(),
                description: self.0.into(),
                school: 5,
                base_mana: -1,
                mana_mod: 2,
                duration: 119.9,
                range: 0.9144,
                components: vec![
                    None,
                    Some(SpellExamineComponent {
                        name: "Hidden".into(),
                        ..Default::default()
                    }),
                    Some(SpellExamineComponent {
                        name: "Lead Scarab".into(),
                        icon: Some(DataId(1)),
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            })
        }
    }
    /// Behaviour: spell-examine.text.school-and-surviving-components
    #[test]
    fn a_classic_spell_examination_shows_void_and_only_surviving_component_text() {
        for (description, expected) in [
            ("x", "x\nCOMPONENTS:\n     Lead Scarab"),
            ("😀", "😀\n\nCOMPONENTS:\n     Lead Scarab"),
        ] {
            let game = Spell(description);
            let ctx = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: dereth_primitives::LocalTime(0.0),
                game: &game,
                pregame: &Default::default(),
                keyboard: &Default::default(),
                settings: &Default::default(),
                map_teleport_allowed: false,
                classic: &Default::default(),
            };
            let mut p = Examine::default();
            p.set_spell(1);
            let frame = p.frame(&ctx);
            let texts: Vec<&str> = frame
                .screen
                .commands
                .iter()
                .filter_map(|c| match c {
                    crate::Command::TextBox { text, .. } | crate::Command::Text { text, .. } => {
                        Some(text.as_str())
                    }
                    _ => None,
                })
                .collect();
            assert!(texts.contains(&"School: Void Magic"));
            assert!(texts.contains(&"Mana: 0 + 2 per target"));
            assert!(texts.contains(&"Duration: 1 min."));
            assert!(texts.contains(&"Range: 1.0 yds."));
            let description = frame
                .screen
                .commands
                .iter()
                .find_map(|c| match c {
                    crate::Command::RichTextBox { runs, .. } => {
                        Some(runs.iter().map(|r| r.text.as_str()).collect::<String>())
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(description, expected);
        }
    }
}

/// What a press on the inscription says when the player cannot write there.
fn inscription_refusal(object: ObjectId, g: &dyn GameView) -> Option<String> {
    let a = g.appraisal(object)?;
    let pane = appraisal_pane(a.creature, a.template, a.character_title);
    // The page for a player of another world has no inscription to press on.
    if pane != AppraisalPane::Item || other_world_page(&a).is_some() || can_inscribe(object, &a, g)
    {
        return None;
    }
    let scribe = a.scribe_name.as_deref().unwrap_or("");
    let own = g
        .character_name()
        .is_some_and(|name| scribe.eq_ignore_ascii_case(name));
    Some(if scribe.is_empty() && !a.inscribable {
        "This item is not inscribable.".into()
    } else if scribe.is_empty() || own {
        "Item must be in your inventory to inscribe.".into()
    } else {
        format!("Only {scribe} can change the inscription")
    })
}

#[cfg(test)]
mod inscription_refusal_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;

    #[derive(Debug)]
    struct View(AppraisalView, Option<(bool, u32)>);
    impl GameView for View {
        fn appraisal(&self, _: ObjectId) -> Option<AppraisalView> {
            Some(self.0.clone())
        }
        fn inscription_mouse_facts(&self, _: ObjectId) -> Option<(bool, u32)> {
            self.1
        }
        fn character_name(&self) -> Option<&str> {
            Some("Me")
        }
    }
    #[test]
    fn a_press_on_an_inscription_the_player_cannot_write_says_why() {
        let says = |inscribable: bool, scribe: Option<&str>| {
            let view = View(
                AppraisalView {
                    inscribable,
                    scribe_name: scribe.map(str::to_owned),
                    ..Default::default()
                },
                Some((inscribable, 0)),
            );
            inscription_refusal(ObjectId(8), &view)
        };
        assert_eq!(
            says(false, None).as_deref(),
            Some("This item is not inscribable.")
        );
        assert_eq!(
            says(true, None).as_deref(),
            Some("Item must be in your inventory to inscribe."),
            "nobody's writing, on something not carried"
        );
        assert_eq!(
            says(true, Some("Me")).as_deref(),
            Some("Item must be in your inventory to inscribe.")
        );
        assert_eq!(
            says(true, Some("Asheron")).as_deref(),
            Some("Only Asheron can change the inscription")
        );
    }
}

#[cfg(test)]
mod appraisal_tests {
    use super::*;
    use dereth_client_contract::snapshot::GameSnapshot;

    #[derive(Debug)]
    struct View {
        profile: AppraisalView,
        live: Option<(bool, u32)>,
    }
    impl GameView for View {
        fn selected_object(&self) -> Option<ObjectId> {
            Some(ObjectId(8))
        }
        fn appraisal(&self, _: ObjectId) -> Option<AppraisalView> {
            Some(self.profile.clone())
        }
        fn inscription_mouse_facts(&self, _: ObjectId) -> Option<(bool, u32)> {
            self.live
        }
        fn character_name(&self) -> Option<&str> {
            Some("Aerin")
        }
    }
    fn with_context(view: &dyn GameView, run: impl FnOnce(&Context<'_>)) {
        run(&Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: view,
            pregame: &Default::default(),
            keyboard: &Default::default(),
            settings: &Default::default(),
            map_teleport_allowed: false,
            classic: &Default::default(),
        });
    }

    /// Behaviour: examine.inscription.live-object-gates-editing
    #[test]
    fn a_displayed_inscription_requires_the_live_object_before_ownership_or_privilege() {
        for (live, owned, privileged, scribe, allowed) in [
            (None, true, true, "Aerin", false),
            (Some((false, 0)), true, true, "Aerin", false),
            (Some((true, 0)), false, false, "", false),
            (Some((true, 0)), true, false, "Someone", false),
            (Some((true, 0)), true, false, "aErIn", true),
            (Some((true, 0)), true, false, "", true),
            (Some((true, 0)), false, true, "Someone", true),
        ] {
            let view = View {
                profile: AppraisalView {
                    inscribable: true,
                    owned_by_player: owned,
                    viewer_is_psr: privileged,
                    scribe_name: Some(scribe.into()),
                    inscription: Some("Original".into()),
                    ..Default::default()
                },
                live,
            };
            let frozen = GameSnapshot::from_view(&view);
            for game in [&view as &dyn GameView, &frozen] {
                with_context(game, |ctx| {
                    let mut panel = Examine::default();
                    panel.set_object(ObjectId(8));
                    let frame = panel.frame(ctx);
                    let editor = frame
                        .controls
                        .iter()
                        .find(|c| c.id == "inscription")
                        .unwrap();
                    assert_eq!(
                        editor.enabled, allowed,
                        "live={live:?}, owned={owned}, privileged={privileged}"
                    );
                    assert!(
                        matches!(&editor.kind, ControlKind::Edit { text, .. } if text == "Original")
                    );
                    panel.event(
                        ControlEvent::Edit {
                            id: "inscription".into(),
                            text: "New".into(),
                        },
                        ctx,
                    );
                    let sent = panel.event(
                        ControlEvent::Commit {
                            id: "inscription".into(),
                        },
                        ctx,
                    );
                    assert_eq!(
                        sent,
                        if allowed {
                            vec![PanelAction::Game(UiRequest::SetInscription {
                                object: ObjectId(8),
                                text: "New".into(),
                            })]
                        } else {
                            vec![]
                        }
                    );
                    assert!(panel
                        .event(
                            ControlEvent::Commit {
                                id: "inscription".into()
                            },
                            ctx
                        )
                        .is_empty());
                });
            }
        }
    }

    /// Behaviour: examine.pane.template-selects-character
    #[test]
    fn a_titleless_template_uses_character_content_in_direct_and_frozen_views() {
        for (creature, template, title, character) in [
            (true, true, false, true),
            (true, false, true, true),
            (true, false, false, false),
            (false, true, true, false),
        ] {
            let view = View {
                profile: AppraisalView {
                    creature,
                    template,
                    character_title: title,
                    profession: Some("Apprentice Explorer".into()),
                    creature_display_name: Some("Creature kind".into()),
                    ..Default::default()
                },
                live: None,
            };
            let frozen = GameSnapshot::from_view(&view);
            for game in [&view as &dyn GameView, &frozen] {
                with_context(game, |ctx| {
                    let panel = Examine::default();
                    let frame = panel.frame(ctx);
                    let texts: Vec<&str> = frame
                        .screen
                        .commands
                        .iter()
                        .filter_map(|command| match command {
                            crate::Command::Text { text, .. }
                            | crate::Command::TextBox { text, .. } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(texts.contains(&"Apprentice Explorer"), character);
                    assert_eq!(texts.contains(&"Non-Player Killer"), character);
                    assert_eq!(texts.contains(&"Creature kind"), creature && !character);
                });
            }
        }
    }
}

#[cfg(test)]
mod other_world_tests {
    use super::*;
    use dereth_client_contract::view::OtherWorldView;

    /// A player of another world, under an id of the block kept for them; something one holds,
    /// under an id of the block kept for what they hold; and a sword of this world.
    const PERSON: ObjectId = ObjectId(0x6000_0001);
    const STAFF: ObjectId = ObjectId(0x6F00_0001);
    const SWORD: ObjectId = ObjectId(0x8000_1234);
    const PERSON_ICON: u32 = 0x0600_1036;
    const STAFF_ICON: u32 = 0x0600_2000;
    const SWORD_ICON: u32 = 0x0600_3000;

    /// A game holding one appraisal for whatever is examined, and each object's name and icon.
    #[derive(Debug)]
    struct View(AppraisalView);
    impl GameView for View {
        fn appraisal(&self, _: ObjectId) -> Option<AppraisalView> {
            Some(self.0.clone())
        }
        fn name(&self, id: ObjectId) -> Option<&str> {
            Some(if id == PERSON {
                "Ann@frost"
            } else if id == STAFF {
                "Ebon Staff"
            } else {
                "Sword"
            })
        }
        fn icon(&self, id: ObjectId) -> Option<DataId> {
            Some(DataId(if id == PERSON {
                PERSON_ICON
            } else if id == STAFF {
                STAFF_ICON
            } else {
                SWORD_ICON
            }))
        }
    }

    /// The appraisal a world answers for a player of another world: an item's page for the
    /// retail client, titled with the character's name, its text two lines, with what its world
    /// shares where that page never reads it.
    fn answered(other_world: Option<OtherWorldView>) -> AppraisalView {
        AppraisalView {
            success: true,
            gear_plating_name: Some("Ann".into()),
            short_desc: Some("This player is on another world.\nWorld: Frostfell".into()),
            other_world,
            ..AppraisalView::default()
        }
    }

    fn shared(player: ObjectId) -> OtherWorldView {
        OtherWorldView {
            player,
            level: Some(42),
            heritage: Some("Aluvian".into()),
            gender: Some("Female".into()),
            title: Some("the Bloodletter".into()),
        }
    }

    /// `run` with the panel's context over `view`, with the faces of `faces` known.
    fn with_context<R>(view: &View, faces: &[ObjectId], run: impl FnOnce(&Context<'_>) -> R) -> R {
        let faces: Vec<_> = faces
            .iter()
            .map(|id| {
                (
                    *id,
                    ClassicPortrait {
                        textures: [1, 2, 3],
                        palettes: [4, 5, 6],
                    },
                )
            })
            .collect();
        with_portraits(view, &faces, run)
    }

    /// `run` with the panel's context over `view`, with the portraits of `faces` known.
    fn with_portraits<R>(
        view: &View,
        faces: &[(ObjectId, ClassicPortrait)],
        run: impl FnOnce(&Context<'_>) -> R,
    ) -> R {
        let mut classic = ClassicState::default();
        classic.portraits.extend(faces.iter().cloned());
        run(&Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: view,
            pregame: &Default::default(),
            keyboard: &Default::default(),
            settings: &Default::default(),
            map_teleport_allowed: false,
            classic: &classic,
        })
    }

    /// The panel's frame for `object`, with the faces of `faces` known.
    fn frame(view: &View, object: ObjectId, faces: &[ObjectId]) -> PanelFrame {
        with_context(view, faces, |ctx| {
            let mut panel = Examine::default();
            panel.set_object(object);
            panel.frame(ctx)
        })
    }

    /// The frame's texts, in drawn order.
    fn texts(f: &PanelFrame) -> Vec<&str> {
        f.screen
            .commands
            .iter()
            .filter_map(|c| match c {
                crate::Command::TextBox { text, .. } | crate::Command::Text { text, .. } => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect()
    }

    /// The icons of the frame's item pictures.
    fn icons(f: &PanelFrame) -> Vec<Option<u32>> {
        f.screen
            .commands
            .iter()
            .filter_map(|c| match c {
                crate::Command::ItemIcon { recipe, .. } => Some(recipe.icon),
                _ => None,
            })
            .collect()
    }

    fn has_rich_text(f: &PanelFrame) -> bool {
        f.screen
            .commands
            .iter()
            .any(|c| matches!(c, crate::Command::RichTextBox { .. }))
    }

    /// A player of another world, or something one holds, is examined on this client's own page
    /// in the classic window, whatever its appraisal would have opened: titled with the
    /// character's name, the line that the player is on another world under it, a row each for
    /// the world and, when shared, the level, race, gender and title, and the player's face (its
    /// holder's, for what one holds), or the player's icon while the face is not known. No level
    /// box, attribute cells, value, burden or text.
    ///
    /// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
    #[test]
    fn a_player_of_another_world_is_examined_on_the_classic_page_of_its_own() {
        let view = View(answered(Some(shared(PERSON))));
        let f = frame(&view, PERSON, &[]);
        assert_eq!(
            texts(&f),
            [
                "Ann",
                "This player is on another world.",
                "World:",
                "Frostfell",
                "Level:",
                "42",
                "Race:",
                "Aluvian",
                "Gender:",
                "Female",
                "Title:",
                "the Bloodletter",
            ],
            "the name alone, the line and the rows, and nothing else"
        );
        assert!(!has_rich_text(&f), "no text and no footnote");
        assert_eq!(icons(&f), [Some(PERSON_ICON)], "the player's icon");
        assert!(
            icons(&frame(&view, PERSON, &[PERSON])).is_empty(),
            "the player's face, once known, in its place"
        );

        // Its creature profile, were a world to send one, changes nothing.
        let view = View(AppraisalView {
            creature: true,
            template: true,
            ..answered(Some(shared(PERSON)))
        });
        assert_eq!(
            texts(&frame(&view, PERSON, &[]))[..2],
            ["Ann", "This player is on another world."]
        );

        // A row its world does not share is left out.
        let view = View(answered(Some(OtherWorldView {
            level: None,
            ..shared(PERSON)
        })));
        let f = frame(&view, PERSON, &[]);
        assert!(!texts(&f).contains(&"Level:"), "{:?}", texts(&f));
        assert!(texts(&f).contains(&"Race:"), "{:?}", texts(&f));

        // What one holds: the same page, its rows only what its world shares, and its holder's
        // figure, not its own.
        let view = View(answered(Some(OtherWorldView {
            player: PERSON,
            ..OtherWorldView::default()
        })));
        let f = frame(&view, STAFF, &[]);
        assert_eq!(
            texts(&f),
            [
                "Ann",
                "This player is on another world.",
                "World:",
                "Frostfell"
            ]
        );
        assert_eq!(icons(&f), [Some(PERSON_ICON)], "its holder's icon");
        assert!(
            icons(&frame(&view, STAFF, &[PERSON])).is_empty(),
            "its holder's face"
        );
        assert!(
            icons(&frame(&view, STAFF, &[STAFF])).is_empty(),
            "the face its own appraisal carries, which its world answers for its holder"
        );
    }

    /// The appraisal a world answers for a player of another world, carrying the face its world
    /// shares: data ids 9, 10 and 11 the textures of the eyes, nose and mouth, and 15, 16 and 17
    /// the palettes of the hair, eyes and skin.
    fn appraisal_with_face() -> dereth_protocol::types::AppraisalProfile {
        use dereth_protocol::types::appraisal::flags;
        dereth_protocol::types::AppraisalProfile {
            flags: flags::STRING | flags::DID,
            success_flag: 1,
            tables: dereth_protocol::types::PropertyTables {
                strings: Some(dereth_protocol::archive::PackedHash {
                    table_size: 8,
                    entries: vec![
                        (52, "Ann".to_owned()),
                        (
                            15,
                            "This player is on another world.\nWorld: Frostfell".to_owned(),
                        ),
                    ],
                }),
                dids: Some(dereth_protocol::archive::PackedHash {
                    table_size: 8,
                    entries: vec![
                        (16, 0x0400_04AE),
                        (9, 0x0500_106C),
                        (17, 0x0400_02BA),
                        (10, 0x0500_1080),
                        (11, 0x0500_10B5),
                        (15, 0x0400_1FD8),
                    ],
                }),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// A player of another world whose appraisal carries the face its world shares is shown
    /// with that face on the classic page, not the player's icon; the same appraisal without the
    /// face shows the icon.
    ///
    /// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
    #[test]
    fn a_player_of_another_world_s_appraisal_with_its_face_draws_the_face_not_the_icon() {
        let with_face = appraisal_with_face();
        let face = crate::runtime::portrait_of(None, Some(&with_face)).expect("a face");
        assert_eq!(
            (face.textures, face.palettes),
            (
                [0x0500_106C, 0x0500_1080, 0x0500_10B5],
                [0x0400_04AE, 0x0400_1FD8, 0x0400_02BA]
            ),
            "the eyes, nose and mouth, over the eyes', hair's and skin's palettes"
        );
        let view = View(answered(Some(shared(PERSON))));
        let page = |faces: &[(ObjectId, ClassicPortrait)]| {
            with_portraits(&view, faces, |ctx| {
                let mut panel = Examine::default();
                panel.set_object(PERSON);
                panel.frame(ctx)
            })
        };
        assert!(
            icons(&page(&[(PERSON, face)])).is_empty(),
            "the face, not the icon"
        );

        let mut without = with_face;
        without.tables.dids = None;
        assert!(
            crate::runtime::portrait_of(None, Some(&without)).is_none(),
            "no face carried"
        );
        assert_eq!(icons(&page(&[])), [Some(PERSON_ICON)], "the player's icon");
    }

    /// The page has no inscription: a press where the item page's inscription is says nothing,
    /// where the same appraisal of anything else says it cannot be written on.
    ///
    /// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
    #[test]
    fn a_press_on_the_classic_page_of_another_world_says_nothing_of_an_inscription() {
        let press = |view: &View, object: ObjectId| {
            with_context(view, &[], |ctx| {
                let dy = ctx.layout.side_height() as i32 - 362;
                let mut panel = Examine::default();
                panel.set_object(object);
                panel.event(
                    ControlEvent::Pointer {
                        x: 100,
                        y: 300 + dy,
                        pressed: true,
                    },
                    ctx,
                )
            })
        };
        assert_eq!(press(&View(answered(Some(shared(PERSON)))), PERSON), vec![]);
        assert_eq!(
            press(&View(answered(None)), SWORD),
            vec![PanelAction::Host(HostAction::LocalFeedback {
                severity: crate::panels::FeedbackSeverity::Information,
                text: "This item is not inscribable.".into(),
            })]
        );
    }

    /// The same appraisal of anything else keeps the classic window's own pages: the item page,
    /// under the object's name, with its value and burden lines, its picture and its text; and a
    /// creature's appraisal the character page with its level box.
    ///
    /// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
    #[test]
    fn the_same_appraisal_of_anything_else_keeps_the_classic_pages() {
        let f = frame(&View(answered(None)), SWORD, &[]);
        let t = texts(&f);
        assert_eq!(t[0], "Sword", "the object's name");
        assert!(t.contains(&"Value: ???"), "{t:?}");
        assert!(t.contains(&"Unknown Burden"), "{t:?}");
        assert!(!t.contains(&"This player is on another world."), "{t:?}");
        assert!(has_rich_text(&f), "the item's text");
        assert_eq!(icons(&f), [Some(SWORD_ICON)], "its own picture");

        let view = View(AppraisalView {
            creature: true,
            template: true,
            ..answered(None)
        });
        let f = frame(&view, SWORD, &[]);
        let t = texts(&f);
        assert!(t.contains(&"character") && t.contains(&"level"), "{t:?}");
        assert!(!t.contains(&"World:"), "{t:?}");
    }
}
