//! Behaviour: none (classic front-end adapter; no retail behaviour claim).
use super::*;
#[derive(Debug)]
pub(super) struct EmptyView;
impl GameView for EmptyView {}
pub(super) fn context(f: impl FnOnce(&Context<'_>)) {
    let game = EmptyView;
    let pregame = dereth_client_contract::pregame::PregameView::default();
    let keyboard = KeyboardState::default();
    let settings = ClassicSettings::default();
    let classic = ClassicState::default();
    f(&Context {
        resources: &crate::resources::Resources::default(),
        layout: crate::panels::Layout::default(),
        now: dereth_primitives::LocalTime(0.0),
        game: &game,
        pregame: &pregame,
        keyboard: &keyboard,
        settings: &settings,
        map_teleport_allowed: false,
        classic: &classic,
    });
}
pub(super) fn tables() -> dereth_chargen::CreationTables {
    use dereth_assets::tables::*;
    use std::collections::BTreeMap;
    use std::rc::Rc;
    let desc = ObjDesc {
        version: 0x11,
        palette: None,
        subpalettes: vec![],
        texture_changes: vec![],
        anim_part_changes: vec![],
    };
    let clothes = vec![
        GearItem {
            name: "First".into(),
            clothing_table: DataId(0x10000001),
            weenie_default: 0,
        },
        GearItem {
            name: "Last".into(),
            clothing_table: DataId(0x10000002),
            weenie_default: 0,
        },
    ];
    let sex = SexCg {
        naming_help: None,
        name: "Female".into(),
        scale: 100,
        setup: DataId(0x2000001),
        sound_table: DataId(0),
        icon: 0,
        base_palette: DataId(0),
        skin_palset: DataId(0),
        physics_table: DataId(0),
        motion_table: DataId(0),
        combat_table: DataId(0),
        base_objdesc: desc.clone(),
        hair_colors: vec![],
        hair_styles: vec![],
        eye_colors: vec![],
        eye_strips: vec![],
        nose_strips: vec![],
        mouth_strips: vec![],
        headgear: clothes.clone(),
        shirts: clothes,
        pants: vec![],
        footwear: vec![],
        clothing_colors: vec![1, 2, 3, 4, 5, 6],
    };
    let heritage = HeritageGroup {
        description: None,
        name: "Aluvian".into(),
        icon: 0,
        setup: DataId(0),
        environment_setup: DataId(0),
        attribute_credits: 330,
        skill_credits: 100,
        primary_start_areas: vec![0, 1],
        secondary_start_areas: vec![],
        skills: vec![],
        templates: vec![CharGenTemplate {
            name: "Adventurer".into(),
            icon: 0,
            title: 0,
            attributes: [50; 6],
            normal_skills: vec![],
            primary_skills: vec![],
        }],
        sex_table_marker: 0,
        sex_order: vec![2],
        sexes: BTreeMap::from([(2, sex)]),
        template_presentations: BTreeMap::new(),
    };
    let skills = BTreeMap::from([
        (1, ("Unused", 0, 0, 0)),
        (7, ("First skill", 1, 4, 8)),
        (8, ("Second skill", 1, 6, 12)),
    ])
    .into_iter()
    .map(
        |(id, (name, chargen_use, trained_cost, specialized_cost))| {
            (
                id,
                SkillBase {
                    description: String::new(),
                    name: name.into(),
                    icon: 0,
                    trained_cost,
                    specialized_cost,
                    category: 0,
                    chargen_use,
                    min_level: 1,
                    formula: SkillFormula {
                        w: 0,
                        x: 1,
                        y: 1,
                        z: 4,
                        attr1: 1,
                        attr2: 4,
                    },
                    upper_bound: 0.0,
                    lower_bound: 0.0,
                    learn_mod: 0.0,
                },
            )
        },
    )
    .collect();
    let clothing = (1..=2)
        .map(|n| {
            let id = DataId(0x10000000 + n);
            (
                id,
                dereth_assets::motion::ClothingTable {
                    id,
                    clothing_base_buckets: 0,
                    clothing_bases: BTreeMap::new(),
                    palette_template_buckets: 1,
                    palette_templates: if n == 1 {
                        (1..=6)
                            .map(|i| {
                                (
                                    i,
                                    dereth_assets::motion::PaletteTemplate {
                                        icon: DataId(0),
                                        subpalette_effects: vec![
                                            dereth_assets::motion::PaletteEffect {
                                                ranges: vec![],
                                                palette_set: DataId(0),
                                            },
                                        ],
                                    },
                                )
                            })
                            .collect()
                    } else {
                        BTreeMap::new()
                    },
                },
            )
        })
        .collect();
    dereth_chargen::CreationTables {
        chargen: CharGen {
            help_strings: vec![],
            id: DataId(0),
            second_data_id: DataId(0),
            starter_areas: vec![
                StarterArea {
                    name: "North".into(),
                    locations: vec![],
                },
                StarterArea {
                    name: "South".into(),
                    locations: vec![],
                },
            ],
            hg_table_marker: 0,
            heritage_order: vec![1],
            heritage_groups: BTreeMap::from([(1, heritage)]),
        },
        skills: SkillTable {
            id: DataId(0),
            buckets: 0,
            skills,
            order: Vec::new(),
        },
        clothing: Rc::new(clothing),
    }
}
pub(super) fn data() -> CreationData {
    CreationData::from_tables(std::rc::Rc::new(tables()))
}
#[test]
fn credits_use_constructor_and_reentry_times_for_scroll_and_completion() {
    use dereth_primitives::LocalTime;
    context(|base| {
        let mut data = data();
        data.help_text
            .insert(0x31000022u32.to_string(), "credits".into());
        data.text_heights.insert(0x31000022u32.to_string(), 40);
        let mut panel = Pregame::new("credits", Ok(std::rc::Rc::new(data)), LocalTime(100.0));
        for (time, photo_y, text_y) in [(100.0, 100, 10), (101.0, 68, -15), (99.0, 100, 10)] {
            let context = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: LocalTime(time),
                ..*base
            };
            let frame = panel.frame(&context);
            assert!(frame.screen.commands.iter().any(|command| matches!(command,
                crate::Command::Image { did, y, .. } if did == "06001A98" && *y == photo_y
            )));
            assert!(frame.screen.commands.iter().any(|command| matches!(command,
                crate::Command::TextBox { text, rect, .. } if text == "credits" && rect[1] == text_y
            )));
        }
        panel.event(
            ControlEvent::Tick,
            &Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: LocalTime(101.99),
                ..*base
            },
        );
        assert_eq!(panel.page, "credits");
        panel.event(
            ControlEvent::Tick,
            &Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: LocalTime(102.0),
                ..*base
            },
        );
        assert_eq!(panel.page, "login");
        panel.event(
            ControlEvent::Activate("credits".into()),
            &Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: LocalTime(200.0),
                ..*base
            },
        );
        assert_eq!(panel.page, "credits");
        assert_eq!(panel.credits_started, LocalTime(200.0));
        assert!(panel
            .frame(&Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: LocalTime(201.0),
                ..*base
            })
            .screen
            .commands
            .iter()
            .any(|command| matches!(command,
                crate::Command::Image { did, y: 68, .. } if did == "06001A98"
            )));
    });
}
#[test]
fn choosing_heritage_and_sex_enables_normal_next_navigation() {
    context(|c| {
        let mut p = Pregame::new(
            "heritage",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        assert!(
            !p.frame(c)
                .controls
                .iter()
                .find(|v| v.id == "next")
                .unwrap()
                .enabled
        );
        p.event(
            ControlEvent::Select {
                id: "heritage".into(),
                index: 0,
            },
            c,
        );
        assert!(
            p.frame(c)
                .controls
                .iter()
                .find(|v| v.id == "next")
                .unwrap()
                .enabled
        );
        p.event(ControlEvent::Activate("next".into()), c);
        assert_eq!(p.page, "sex");
        p.event(
            ControlEvent::Select {
                id: "sex".into(),
                index: 0,
            },
            c,
        );
        assert!(
            p.frame(c)
                .controls
                .iter()
                .find(|v| v.id == "next")
                .unwrap()
                .enabled
        );
        p.event(ControlEvent::Activate("next".into()), c);
        assert_eq!(p.page, "appearance");
    });
}
#[test]
fn headgear_choice_includes_none_and_the_last_style_and_clamps_colour() {
    context(|c| {
        let mut p = Pregame::new(
            "clothing",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.state.headgear_color = 99;
        p.event(
            ControlEvent::Select {
                id: "style-0".into(),
                index: 1,
            },
            c,
        );
        assert_eq!(p.state.headgear_style, 0);
        assert_eq!(p.state.headgear_color, 5);
        p.event(
            ControlEvent::Select {
                id: "style-0".into(),
                index: 2,
            },
            c,
        );
        assert_eq!(p.state.headgear_style, 1);
        p.event(
            ControlEvent::Select {
                id: "style-0".into(),
                index: 0,
            },
            c,
        );
        assert_eq!(p.state.headgear_style, -1);
        p.event(
            ControlEvent::Select {
                id: "style-1".into(),
                index: 1,
            },
            c,
        );
        assert_eq!(p.state.shirt_style, 1);
    });
}
#[test]
fn attribute_slider_and_numeric_editor_have_distinct_routing_ids() {
    context(|c| {
        let mut p = Pregame::new(
            "attributes",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let f = p.frame(c);
        let mut ids = std::collections::BTreeSet::new();
        for control in &f.controls {
            assert!(ids.insert(&control.id), "duplicate {}", control.id);
        }
        assert!(ids.contains(&"attr-0".to_owned()));
        assert!(ids.contains(&"attr-value-0".to_owned()));
        p.event(
            ControlEvent::Value {
                id: "attr-0".into(),
                value: 60,
            },
            c,
        );
        assert_eq!(p.state.get(Attr::Strength), 60);
        p.event(
            ControlEvent::Edit {
                id: "attr-value-0".into(),
                text: "75".into(),
            },
            c,
        );
        assert_eq!(p.state.get(Attr::Strength), 75);
    });
}
#[test]
fn selected_skill_uses_original_table_index_across_hidden_rows_and_regrouping() {
    context(|c| {
        let mut p = Pregame::new(
            "skills",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let row =
            presentation::skill_rows(p.data.as_ref().unwrap(), &p.view(p.data.as_ref().unwrap()))
                .iter()
                .position(|r| r.skill == Some(1))
                .unwrap();
        p.event(
            ControlEvent::Select {
                id: "skills".into(),
                index: row,
            },
            c,
        );
        p.event(ControlEvent::Activate("train".into()), c);
        assert_eq!(p.state.skill_levels.get(7).map(|v| *v as i32), Some(2));
        assert_eq!(p.state.skill_levels.get(8).map(|v| *v as i32), Some(1));
        assert_eq!(p.selected_skill, Some(1));
        p.event(ControlEvent::Activate("specialize".into()), c);
        assert_eq!(p.state.skill_levels.get(7).map(|v| *v as i32), Some(3));
    });
}

#[test]
fn deletion_waits_only_after_confirmation_and_releases_on_character_set_notice() {
    context(|base| {
        use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
        let mut view = base.pregame.clone();
        view.character_set = Some(CharacterSet {
            set: vec![CharacterIdentity {
                id: ObjectId(42),
                name: "Test Character".into(),
                seconds_grace_period: 0,
            }],
            ..Default::default()
        });
        let mut c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.selected = Some(0);
        p.delete_name = "Test Character".into();
        let actions = p.event(ControlEvent::Activate("delete".into()), &c);
        assert!(!p.waiting);
        let [PanelAction::Confirm { accept, .. }] = actions.as_slice() else {
            panic!("confirmation")
        };
        let [PanelAction::Control(confirm)] = accept.as_slice() else {
            panic!("confirmation callback")
        };
        let actions = p.event(confirm.clone(), &c);
        assert!(matches!(
            actions.as_slice(),
            [PanelAction::Game(UiRequest::CharacterAction(
                CharacterAction::Delete(ObjectId(42))
            ))]
        ));
        assert!(p.waiting);
        assert_eq!(p.delete_name, super::DELETE_PLACEHOLDER);
        assert!(p
            .event(ControlEvent::Activate("enter".into()), &c)
            .is_empty());
        let mut next = view.clone();
        next.character_set_notices += 1;
        c.pregame = &next;
        p.event(ControlEvent::Tick, &c);
        assert!(!p.waiting);
    });
}

/// The message box shows why a plugin logged the character out, under the plugin's name and above
/// the world's own message.
#[test]
fn a_plugins_notice_stands_above_the_worlds_message_in_the_box() {
    context(|base| {
        let mut view = base.pregame.clone();
        view.character_screen_message = Some("Welcome to Frostfell.".into());
        view.plugin_notice = Some(dereth_client_contract::pregame::PluginNotice {
            plugin: "Tank".into(),
            text: "Stopped: died 5 times.".into(),
        });
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let boxes: Vec<String> = p
            .frame(&c)
            .screen
            .commands
            .into_iter()
            .filter_map(|cmd| match cmd {
                Command::TextBox { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            boxes.last().map(String::as_str),
            Some("Plugin Notice (Tank): Stopped: died 5 times.\n\nWelcome to Frostfell.")
        );
    });
}

#[test]
fn more_characters_than_the_six_slots_scroll_in_the_six() {
    context(|base| {
        use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
        let mut view = base.pregame.clone();
        let names = ["Ann", "Bea", "Cid", "Dot", "Eve", "Fay", "Gus", "Hal"];
        view.character_set = Some(CharacterSet {
            set: names
                .iter()
                .zip(1..)
                .map(|(name, id)| CharacterIdentity {
                    id: ObjectId(id),
                    name: (*name).into(),
                    seconds_grace_period: 0,
                })
                .collect(),
            num_allowed_characters: 8,
            ..Default::default()
        });
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let shown = |p: &Pregame| {
            let f = p.frame(&c);
            let list = f
                .controls
                .iter()
                .find(|k| k.id == "characters")
                .map(|k| k.rect);
            let names: Vec<String> = f
                .screen
                .commands
                .iter()
                .filter_map(|cmd| match cmd {
                    Command::Text { text, y, .. } if (136..232).contains(y) => Some(text.clone()),
                    _ => None,
                })
                .filter(|t| names.contains(&t.as_str()))
                .collect();
            let scroll = f.controls.iter().any(|k| k.id == "characters-scroll");
            (list.map(|r| r.h), names, scroll)
        };
        let (h, first, scroll) = shown(&p);
        assert_eq!(h, Some(96), "six slots, every one the art frames");
        assert_eq!(first, ["Ann", "Bea", "Cid", "Dot", "Eve", "Fay"]);
        assert!(scroll);
        // The bar is the message box's width, and nothing is drawn over it.
        let f = p.frame(&c);
        let rect_of = |id: &str| f.controls.iter().find(|k| k.id == id).map(|k| k.rect);
        let bar = rect_of("characters-scroll").unwrap();
        let enter = rect_of("enter").unwrap();
        assert_eq!(bar.w, rect_of("message-scroll").map_or(20, |r| r.w));
        assert!(bar.x + bar.w <= enter.x, "{bar:?} under {enter:?}");
        p.event(
            ControlEvent::Scroll {
                id: "characters-scroll".into(),
                value: 32,
            },
            &c,
        );
        assert_eq!(shown(&p).1, ["Cid", "Dot", "Eve", "Fay", "Gus", "Hal"]);
    });
}

#[test]
fn character_list_refresh_keeps_wire_slot_when_display_sort_order_changes() {
    context(|base| {
        use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
        let mut view = base.pregame.clone();
        let char_at = |id, name: &str| CharacterIdentity {
            id: ObjectId(id),
            name: name.into(),
            seconds_grace_period: 0,
        };
        view.character_set = Some(CharacterSet {
            set: vec![char_at(1, "Zed"), char_at(2, "Amy")],
            ..Default::default()
        });
        let mut c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.event(
            ControlEvent::Select {
                id: "characters".into(),
                index: 1,
            },
            &c,
        );
        assert_eq!(p.selected_slot, Some(0));
        let mut next = view.clone();
        next.character_set.as_mut().unwrap().set[1].name = "Zoe".into();
        next.character_set_notices += 1;
        c.pregame = &next;
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.selected, Some(0));
        assert_eq!(p.selected_slot, Some(0));
        let actions = p.event(ControlEvent::Activate("enter".into()), &c);
        assert!(matches!(
            actions.as_slice(),
            [PanelAction::Game(UiRequest::CharacterAction(
                CharacterAction::LogOn(ObjectId(1))
            ))]
        ));
    });
}

#[test]
fn successful_creation_enters_from_verification_identity_without_new_list_notice() {
    context(|base| {
        use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
        for delayed_identity in [false, true] {
            let mut view = base.pregame.clone();
            view.character_set = Some(CharacterSet::default());
            view.chargen_response = Some(1);
            view.chargen_response_notices = 1;
            let identity = CharacterIdentity {
                id: ObjectId(42),
                name: "New Character".into(),
                seconds_grace_period: 0,
            };
            if !delayed_identity {
                view.character_set
                    .as_mut()
                    .unwrap()
                    .set
                    .push(identity.clone());
            }
            let mut c = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: dereth_primitives::LocalTime(0.0),
                game: base.game,
                pregame: &view,
                keyboard: base.keyboard,
                settings: base.settings,
                map_teleport_allowed: base.map_teleport_allowed,
                classic: base.classic,
            };
            let mut p = Pregame::new(
                "name-summary",
                Ok(std::rc::Rc::new(data())),
                dereth_primitives::LocalTime(0.0),
            );
            p.created_name = Some("New Character".into());
            p.waiting = true;
            let mut actions = p.event(ControlEvent::Tick, &c);
            assert!(p.waiting);
            let mut updated = view.clone();
            if delayed_identity {
                assert!(actions.is_empty());
                updated.character_set.as_mut().unwrap().set.push(identity);
                c.pregame = &updated;
                actions = p.event(ControlEvent::Tick, &c);
            }
            assert_eq!(c.pregame.character_set_notices, 0);
            assert!(matches!(
                actions.as_slice(),
                [PanelAction::Game(UiRequest::CharGenAction(
                    CharGenAction::LogOn(ObjectId(42))
                ))]
            ));
            assert!(p.created_name.is_none());
            assert!(p.event(ControlEvent::Tick, &c).is_empty());
        }
    });
}

#[test]
fn successful_creation_enters_when_the_server_prefixes_a_privileged_name() {
    context(|base| {
        use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
        let mut view = base.pregame.clone();
        view.character_set = Some(CharacterSet {
            set: vec![CharacterIdentity {
                id: ObjectId(43),
                name: "+New Character".into(),
                seconds_grace_period: 0,
            }],
            ..Default::default()
        });
        view.chargen_response = Some(1);
        view.chargen_response_notices = 1;
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "name-summary",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.created_name = Some("New Character".into());
        p.waiting = true;
        assert!(matches!(
            p.event(ControlEvent::Tick, &c).as_slice(),
            [PanelAction::Game(UiRequest::CharGenAction(
                CharGenAction::LogOn(ObjectId(43))
            ))]
        ));
    });
}

#[test]
fn successful_restore_clears_waiting_without_creation_status_or_logon() {
    context(|base| {
        let mut view = base.pregame.clone();
        view.chargen_response = Some(1);
        view.chargen_response_notices = 1;
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: base.map_teleport_allowed,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.waiting = true;
        assert!(p.event(ControlEvent::Tick, &c).is_empty());
        assert!(!p.waiting);
        assert!(p.status.is_empty());
    });
}

#[test]
fn confirmed_login_quit_requests_process_exit_without_dropping_only_the_panel() {
    context(|c| {
        let mut p = Pregame::new(
            "login",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let actions = p.event(ControlEvent::Activate("quit".into()), c);
        let [PanelAction::Confirm { accept, .. }] = actions.as_slice() else {
            panic!("quit must confirm first")
        };
        assert_eq!(accept, &[PanelAction::Host(HostAction::Quit)]);
        assert_eq!(p.page, "login");
    });
}

#[test]
fn startup_cancel_exits_immediately_without_creation_abandon_prompt() {
    context(|c| {
        let mut p = Pregame::new(
            "startup",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        assert_eq!(
            p.event(ControlEvent::Activate("cancel".into()), c),
            vec![PanelAction::Host(HostAction::Quit)]
        );
    });
}
#[test]
fn enter_confirmation_initializes_the_current_character_selection() {
    use dereth_client_contract::persist::{CharacterIdentity, CharacterSet};
    context(|base| {
        let mut view = base.pregame.clone();
        view.character_set = Some(CharacterSet {
            set: vec![CharacterIdentity {
                id: ObjectId(17),
                name: "Probe".into(),
                seconds_grace_period: 0,
            }],
            ..Default::default()
        });
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: false,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "enter-confirmation",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.selected, Some(0));
        assert!(p
            .frame(&c)
            .controls
            .iter()
            .any(|v| v.id == "enter" && v.enabled));
    });
}

#[test]
fn startup_error_blocks_advance_and_acknowledgement_exits_once() {
    context(|base| {
        let mut view = base.pregame.clone();
        view.error = Some("Connection failed".into());
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: &view,
            keyboard: base.keyboard,
            settings: base.settings,
            map_teleport_allowed: false,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "startup",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let actions = p.event(ControlEvent::Tick, &c);
        assert!(
            matches!(actions.as_slice(),[PanelAction::Message {id,accept,..}]
            if id=="startup-error" && *accept==vec![PanelAction::Host(HostAction::Quit)])
        );
        assert_eq!(p.page, "startup");
        assert!(p.event(ControlEvent::Tick, &c).is_empty());
    });
}

#[test]
fn save_as_existing_name_only_emits_overwrite_after_confirmation() {
    context(|base| {
        let mut keyboard = base.keyboard.clone();
        keyboard.schemes = vec!["Default".into(), "Existing".into()];
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: base.pregame,
            keyboard: &keyboard,
            settings: base.settings,
            map_teleport_allowed: false,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "keyboard",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.save_scheme = Some("existing".into());
        let actions = p.event(ControlEvent::Activate("key-save-confirm".into()), &c);
        assert!(
            matches!(actions.as_slice(),[PanelAction::Question {id,accept,..}]
            if id=="overwrite-key-scheme" && *accept==vec![PanelAction::Host(HostAction::OverwriteKeyMap{name:"existing".into()})])
        );
    });
}

#[test]
fn dirty_keyboard_exit_and_switch_offer_save_and_preserve_pending_transition_until_saved() {
    context(|base| {
        let mut keyboard = base.keyboard.clone();
        keyboard.dirty = true;
        keyboard.schemes = vec!["Default".into(), "Named".into()];
        keyboard.scheme = 1;
        let mut c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: base.pregame,
            keyboard: &keyboard,
            settings: base.settings,
            map_teleport_allowed: false,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "keyboard",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let ask = p.event(ControlEvent::Activate("key-done".into()), &c);
        let [PanelAction::Question { accept, reject, .. }] = ask.as_slice() else {
            panic!("dirty exit asks")
        };
        assert!(matches!(
            reject.as_slice(),
            [
                PanelAction::Host(HostAction::RestoreBindings),
                PanelAction::Control(_)
            ]
        ));
        let PanelAction::Control(save) = &accept[0] else {
            panic!("save opens naming dialog")
        };
        p.event(save.clone(), &c);
        assert_eq!(p.save_scheme.as_deref(), Some("Named"));
        p.save_scheme = Some("New".into());
        assert!(matches!(
            p.event(ControlEvent::Activate("key-save-confirm".into()), &c)
                .as_slice(),
            [PanelAction::Host(HostAction::SaveKeyMapAs { .. })]
        ));
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.page, "keyboard");
        let mut saved = keyboard.clone();
        saved.dirty = false;
        c.keyboard = &saved;
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.page, "login");
        p.page = "keyboard";
        c.keyboard = &keyboard;
        let ask = p.event(
            ControlEvent::Select {
                id: "scheme".into(),
                index: 0,
            },
            &c,
        );
        assert!(
            matches!(ask.as_slice(),[PanelAction::Question{reject,..}] if matches!(reject.first(),Some(PanelAction::Host(HostAction::KeyboardScheme(0)))))
        );
    });
}

#[test]
fn same_key_or_cancel_completion_closes_capture_without_requiring_changed_labels() {
    context(|base| {
        let mut keyboard = base.keyboard.clone();
        keyboard.bindings = vec![KeyBinding {
            action: 5,
            map: 0,
            label: "Walk Forward".into(),
            keys: vec!["W".into()],
        }];
        keyboard.schemes = vec!["Default".into(), "Named".into()];
        keyboard.scheme = 1;
        let mut c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: base.game,
            pregame: base.pregame,
            keyboard: &keyboard,
            settings: base.settings,
            map_teleport_allowed: false,
            classic: base.classic,
        };
        let mut p = Pregame::new(
            "keyboard",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.event(ControlEvent::Activate("key-save".into()), &c);
        assert_eq!(p.save_scheme.as_deref(), Some("Named"));
        assert!(matches!(
            p.keyboard(&c)
                .controls
                .iter()
                .find(|v| v.id == "scheme")
                .unwrap()
                .kind,
            ControlKind::Choice { .. }
        ));
        p.event(
            ControlEvent::Select {
                id: "scheme-saved-name".into(),
                index: 0,
            },
            &c,
        );
        assert_eq!(p.save_scheme.as_deref(), Some("Default"));
        p.event(ControlEvent::Activate("key-save-cancel".into()), &c);
        p.event(ControlEvent::Activate("binding-0-0".into()), &c);
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.page, "key-edit");
        let mut completed = keyboard.clone();
        completed.capture_revision += 1;
        c.keyboard = &completed;
        p.event(ControlEvent::Tick, &c);
        assert_eq!(p.page, "keyboard");
        assert_eq!(c.keyboard.bindings[0].keys, ["W"]);
    });
}
#[test]
fn credit_vial_shows_the_share_of_credits_left_above_the_attribute_minimums() {
    assert_eq!(vial_height(270, 330), 108);
    assert_eq!(vial_height(135, 330), 54);
    assert_eq!(vial_height(3, 330), 1);
    assert_eq!(vial_height(2, 330), 0);
    assert_eq!(vial_height(0, 330), 0);
    assert_eq!(vial_height(-5, 330), 0);
    assert_eq!(vial_height(10, 60), 0);
}
#[test]
fn attributes_page_draws_the_vial_from_the_bottom_with_no_balance_toggle() {
    context(|c| {
        let p = Pregame::new(
            "attributes",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let f = p.frame(c);
        assert!(!f.controls.iter().any(|v| v.id == "balance"));
        // 330 credits, 300 spent: 30 of the 270 spendable left fill 12 of the 108 rows.
        assert!(f.screen.commands.iter().any(|v| matches!(
            v,
            crate::Command::Image { did, x: 379, y: 141, clip: Some(clip), .. }
                if did == "060002CA" && *clip == [379, 237, 507, 249]
        )));
    });
}
/// The Create button begins a character with only the heritages the world offers on the
/// heritage page, in the world's order; a world that names none offers every one its files define.
///
/// Behaviour: presentation.era.classic-creation-shows-only-the-offered-heritages
#[test]
fn creation_shows_only_the_heritages_the_world_offers() {
    let mut t = tables();
    let aluvian = t.chargen.heritage_groups[&1].clone();
    for (key, name) in [(4, "Viamontian"), (9, "Empyrean")] {
        let mut h = aluvian.clone();
        h.name = name.into();
        t.chargen.heritage_groups.insert(key, h);
    }
    t.chargen.heritage_order = vec![1, 4, 9];
    let data = std::rc::Rc::new(CreationData::from_tables(std::rc::Rc::new(t)));
    let offered = |heritages: Option<Vec<u32>>| {
        let game = EmptyView;
        let pregame = PregameView {
            character_set: Some(dereth_client_contract::persist::CharacterSet {
                num_allowed_characters: 5,
                ..Default::default()
            }),
            creation_heritages: heritages,
            ..Default::default()
        };
        let keyboard = KeyboardState::default();
        let settings = ClassicSettings::default();
        let classic = ClassicState::default();
        let resources = crate::resources::Resources {
            creation: Ok(std::rc::Rc::clone(&data)),
            ..Default::default()
        };
        let c = Context {
            resources: &resources,
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: &game,
            pregame: &pregame,
            keyboard: &keyboard,
            settings: &settings,
            map_teleport_allowed: false,
            classic: &classic,
        };
        let mut p = Pregame::new(
            "login",
            // Made before the world's files were patched: creation reads them as they are now.
            Err("not read yet".into()),
            dereth_primitives::LocalTime(0.0),
        );
        p.event(ControlEvent::Activate("create".into()), &c);
        assert_eq!(p.page, "heritage");
        // The heritage list's rows, and the name each shows.
        let rows = p
            .frame(&c)
            .controls
            .iter()
            .find_map(|v| match v.kind {
                ControlKind::HitList { row_count, .. } if v.id == "heritage" => Some(row_count),
                _ => None,
            })
            .expect("the heritage list");
        let d = p.data.as_ref().unwrap();
        let shown: Vec<String> = d.heritages.iter().map(|h| h.name.clone()).collect();
        assert_eq!(rows, shown.len());
        let keys: Vec<u32> = d.heritages.iter().map(|h| h.key).collect();
        assert_eq!(d.tables.heritage_keys(), keys);
        assert!(keys.contains(&p.state.heritage_group), "{keys:?}");
        p.event(
            ControlEvent::Select {
                id: "heritage".into(),
                index: keys.len() - 1,
            },
            &c,
        );
        assert_eq!(p.state.heritage_group, *keys.last().unwrap());
        (keys, shown)
    };
    let (keys, shown) = offered(Some(vec![1, 9]));
    assert_eq!(keys, [1, 9]);
    assert_eq!(shown, ["Aluvian", "Empyrean"]);
    let (keys, shown) = offered(None);
    assert_eq!(keys, [1, 4, 9]);
    assert_eq!(shown, ["Aluvian", "Viamontian", "Empyrean"]);
    // A list naming none the files define keeps them all: creation is never empty.
    assert_eq!(offered(Some(vec![12])).0, [1, 4, 9]);
}
#[test]
fn preview_rotate_and_zoom_controls_exist_before_there_is_a_model() {
    context(|c| {
        let p = Pregame::new(
            "heritage",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let f = p.frame(c);
        assert!(f.previews.is_empty());
        for id in ["rotate-left", "rotate-right", "zoom-face"] {
            assert!(f.controls.iter().any(|v| v.id == id), "{id}");
        }
    });
}
#[test]
fn clothing_and_town_dropdowns_use_the_art_face_at_their_screen_places() {
    context(|c| {
        let mut p = Pregame::new(
            "clothing",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        let f = p.frame(c);
        let style = f.controls.iter().find(|v| v.id == "style-1").unwrap();
        assert!(style.choice_art);
        assert_eq!(style.rect, rect(368, 293, 143, 26));
        p.page = "name-summary";
        let f = p.frame(c);
        let area = f.controls.iter().find(|v| v.id == "area").unwrap();
        assert!(area.choice_art);
        assert_eq!((area.rect.x, area.rect.y), (616, 182));
    });
}

#[test]
fn a_refused_new_character_is_told_why_and_a_taken_name_is_named() {
    assert_eq!(
        creation_refusal(3, "Asheron"),
        "The name you have chosen for your character, Asheron, is already in use by another character.  Please choose another name."
    );
    assert_eq!(
        creation_refusal(4, "Asheron"),
        "Sorry, but that name is not permitted."
    );
    assert_eq!(
        creation_refusal(6, "Asheron"),
        "The server cannot create your new character at this time. Please try again later."
    );
    assert_eq!(
        creation_refusal(99, "Asheron"),
        "The character database is unavailable."
    );
}
#[test]
#[cfg(windows)]
fn the_trademark_sign_sits_after_the_title_not_over_it() {
    use dereth_classic_gdi::fonts::{rasterize, FontSpec};
    let p = Pregame::new(
        "login",
        Ok(std::rc::Rc::new(data())),
        dereth_primitives::LocalTime(0.0),
    );
    let mut boxes = vec![];
    context(|c| {
        for command in p.login(c).screen.commands {
            if let crate::Command::TextBox {
                text,
                rect,
                font,
                align,
                ..
            } = command
            {
                if text == "Asheron's Call" || text == "TM" {
                    boxes.push((text, rect, font, align));
                }
            }
        }
    });
    // Where the text's ink starts and ends in its box, measured with the font's own advances.
    let span = |(text, rect, font, align): &(String, [i32; 4], String, TextAlign)| {
        let (_, height, width, weight, face) = crate::art::FONTS
            .into_iter()
            .find(|f| f.0 == font.as_str())
            .unwrap();
        let spec = FontSpec {
            height,
            width,
            weight,
            italic: false,
            face: face.into(),
        };
        let atlas = rasterize(&spec).unwrap();
        let w: i32 = text
            .chars()
            .map(|c| atlas.glyphs[&(c as u32)].advance)
            .sum();
        let left = match align {
            TextAlign::Center => rect[0] + (rect[2] - w) / 2,
            TextAlign::Right => rect[0] + rect[2] - w,
            _ => rect[0],
        };
        (left, left + w)
    };
    let [title, tm] = boxes.as_slice() else {
        panic!("{boxes:?}")
    };
    assert!(
        span(tm).0 >= span(title).1,
        "title {:?}, sign {:?}",
        span(title),
        span(tm)
    );
}

/// Behaviour: chargen.tables.world-keys-and-costs-remain-authoritative
#[test]
fn allocated_credits_and_raw_name_edits_reach_the_real_finish_action() {
    context(|base| {
        let mut view = base.pregame.clone();
        view.connected = true;
        view.character_set = Some(dereth_client_contract::persist::CharacterSet::default());
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            pregame: &view,
            ..*base
        };
        let mut p = Pregame::new(
            "name-summary",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.attribute(0, 80);
        assert_eq!(p.state.remaining_atrb_credits, 0);
        assert_eq!(
            p.view(p.data.as_ref().unwrap())
                .remaining_attributes(p.data.as_ref().unwrap()),
            0
        );
        p.event(
            ControlEvent::Edit {
                id: "name".into(),
                text: "probe ".into(),
            },
            &c,
        );
        assert_eq!(p.name_edit, "probe ");
        p.event(
            ControlEvent::Edit {
                id: "name".into(),
                text: "probe walker".into(),
            },
            &c,
        );
        assert_eq!(p.name_edit, "probe walker");
        let actions = p.event(ControlEvent::Activate("create-submit".into()), &c);
        assert!(
            matches!(
                actions.as_slice(),
                [PanelAction::Game(UiRequest::CharGenAction(
                    CharGenAction::SendCharGenResult(_)
                ))]
            ),
            "{actions:?}"
        );
        p.waiting = false;
        p.event(
            ControlEvent::Edit {
                id: "name".into(),
                text: String::new(),
            },
            &c,
        );
        assert!(p.name_edit.is_empty());
        assert!(
            !p.frame(&c)
                .controls
                .iter()
                .find(|v| v.id == "create-submit")
                .unwrap()
                .enabled
        );
        assert!(p
            .event(ControlEvent::Activate("create-confirmed".into()), &c)
            .is_empty());
        assert_eq!(p.status, "Enter a character name.");
    });
}

/// With nothing chosen, a Launch world's list reads as its own client's did.
#[test]
fn with_no_character_chosen_a_launch_world_reads_delete_and_a_later_one_restore() {
    context(|base| {
        let says = |features| {
            let mut view = base.pregame.clone();
            view.connected = true;
            view.character_set = Some(dereth_client_contract::persist::CharacterSet::default());
            view.era_features = features;
            let c = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: dereth_primitives::LocalTime(0.0),
                pregame: &view,
                ..*base
            };
            let p = Pregame::new(
                "login",
                Ok(std::rc::Rc::new(data())),
                dereth_primitives::LocalTime(0.0),
            );
            let text = format!("{:?}", p.login(&c));
            (
                text.contains("Delete Character"),
                text.contains("Restore Character"),
            )
        };
        assert_eq!(says(dereth_primitives::EraFeatures::LAUNCH), (true, false));
        assert_eq!(says(dereth_primitives::EraFeatures::ALL), (false, true));
    });
}

/// Behaviour: presentation.era.unspent-skill-credits-warn-where-they-are-lost
/// Finishing with skill credits left asks first on a world that loses them, in the words of the
/// world's own client; answered yes, the character goes.
#[test]
fn finishing_with_skill_credits_left_asks_first_where_they_are_lost() {
    context(|base| {
        let mut view = base.pregame.clone();
        view.connected = true;
        view.character_set = Some(dereth_client_contract::persist::CharacterSet::default());
        view.era_features.creation_credit_carry_over = false;
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            pregame: &view,
            ..*base
        };
        let mut p = Pregame::new(
            "name-summary",
            Ok(std::rc::Rc::new(data())),
            dereth_primitives::LocalTime(0.0),
        );
        p.attribute(0, 80);
        p.state.remaining_skill_credits = 4;
        p.event(
            ControlEvent::Edit {
                id: "name".into(),
                text: "probe walker".into(),
            },
            &c,
        );
        let asked = p.event(ControlEvent::Activate("create-submit".into()), &c);
        assert!(
            matches!(
                asked.as_slice(),
                [PanelAction::Confirm { text, .. }]
                    if text == dereth_client_contract::era::LOST_SKILL_CREDITS_WARNING
            ),
            "{asked:?}"
        );
        let sent = p.event(ControlEvent::Activate("create-skills-confirmed".into()), &c);
        assert!(
            matches!(
                sent.as_slice(),
                [PanelAction::Game(UiRequest::CharGenAction(
                    CharGenAction::SendCharGenResult(_)
                ))]
            ),
            "{sent:?}"
        );
    });
}

/// Behaviour: chargen.tables.world-keys-and-costs-remain-authoritative
#[test]
fn later_appearance_choices_and_clothing_palette_order_are_reachable() {
    context(|c| {
        let mut t = tables();
        let sx = t
            .chargen
            .heritage_groups
            .get_mut(&1)
            .unwrap()
            .sexes
            .get_mut(&2)
            .unwrap();
        sx.hair_colors = (0..9).collect();
        sx.hair_styles = (0..14)
            .map(|_| dereth_assets::tables::HairStyle {
                icon: 0,
                bald: 0,
                alternate_setup: DataId(0),
                objdesc: sx.base_objdesc.clone(),
            })
            .collect();
        sx.clothing_colors.reverse();
        let mut p = Pregame::new(
            "appearance",
            Ok(std::rc::Rc::new(CreationData::from_tables(
                std::rc::Rc::new(t),
            ))),
            dereth_primitives::LocalTime(0.0),
        );
        p.event(
            ControlEvent::Value {
                id: "hair-color".into(),
                value: 8,
            },
            c,
        );
        assert_eq!(p.state.hair_color, 8);
        assert!(p
            .frame(c)
            .controls
            .iter()
            .any(|v| v.id == "hair-color-pick-8"));
        p.event(
            ControlEvent::Scroll {
                id: "hairstyles-scroll".into(),
                value: 96,
            },
            c,
        );
        let f = p.frame(c);
        let last = f
            .controls
            .iter()
            .find(|v| v.id == "hair-style-pick-13")
            .expect("last style");
        assert!(last.rect.y + last.rect.h <= 503);
        p.event(ControlEvent::Activate("hair-style-pick-13".into()), c);
        assert_eq!(p.state.hair_style, 13);
        p.page = "clothing";
        p.event(
            ControlEvent::Select {
                id: "style-1".into(),
                index: 0,
            },
            c,
        );
        let projected = p
            .view(p.data.as_ref().unwrap())
            .clothing_colors(p.data.as_ref().unwrap(), 1);
        assert_eq!(
            projected.iter().map(|v| v.key).collect::<Vec<_>>(),
            p.state.shirt_palette_template_ids
        );
        assert_eq!(projected.first().unwrap().key, 1);
        p.event(ControlEvent::Activate("color-pick-1-0".into()), c);
        assert_eq!(p.state.get_char_gen_result().shirt_color, 1);
    });
}

/// Behaviour: chargen.classic.pages-show-world-choices-and-bounded-help
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs installed world and interface data"
)]
fn both_worlds_project_real_keys_face_pixels_preview_resources_and_results() {
    use dereth_assets::{
        tables::{CharGen, SkillTable},
        Decode,
    };
    use dereth_primitives::AssetSource;
    use std::{collections::BTreeMap, rc::Rc, sync::Arc};
    struct Fonts;
    impl dereth_classic_dat::fonts::FontSource for Fonts {
        fn rasterize(
            &self,
            _: &dereth_classic_dat::fonts::FontSpec,
        ) -> Result<dereth_classic_dat::fonts::FontAtlas, String> {
            Ok(Default::default())
        }
    }
    let portal = std::path::PathBuf::from(
        std::env::var_os("DERETH_CLASSIC_PORTAL").expect("interface portal"),
    );
    let art = Arc::new(
        crate::art::ClassicArt::new(
            dereth_classic_dat::ClassicPortal::open(&portal).unwrap(),
            &Fonts,
        )
        .unwrap(),
    );
    for old in [true, false] {
        let store = if old {
            dereth_dat::testing::open_classic_store_or_fail()
        } else {
            dereth_dat::testing::open_store_or_fail()
        };
        let id = DataId(0x0e000002);
        let cg =
            CharGen::decode_payload_in(store.container_era_of(id), id, &store.read(id).unwrap())
                .unwrap();
        let id = DataId(0x0e000004);
        let skills =
            SkillTable::decode_payload_in(store.container_era_of(id), id, &store.read(id).unwrap())
                .unwrap();
        let mut clothing = BTreeMap::new();
        for sx in cg.heritage_groups.values().flat_map(|h| h.sexes.values()) {
            for item in sx
                .headgear
                .iter()
                .chain(&sx.shirts)
                .chain(&sx.pants)
                .chain(&sx.footwear)
            {
                let id = item.clothing_table;
                clothing.entry(id).or_insert_with(|| {
                    dereth_assets::motion::ClothingTable::decode_payload_in(
                        store.container_era_of(id),
                        id,
                        &store.read(id).unwrap(),
                    )
                    .unwrap()
                });
            }
        }
        let t = Rc::new(dereth_chargen::CreationTables {
            chargen: cg,
            skills,
            clothing: Rc::new(clothing),
        });
        let mut data = CreationData::load(Rc::clone(&t), &store);
        let mut canvas = crate::renderer::Canvas::new(Arc::clone(&art), (800, 600)).unwrap();
        data.read_chrome(&art, &canvas.font_metrics());
        for id in [0x31000020u32, 0x31000022] {
            assert!(!data.help_text[&id.to_string()].is_empty());
        }
        assert_eq!(
            data.heritages.iter().map(|h| h.key).collect::<Vec<_>>(),
            t.heritage_keys()
        );
        let mut screen = crate::Screen {
            width: 800,
            height: 600,
            commands: vec![],
        };
        for h in &data.heritages {
            eprintln!(
                "world_old={old} heritage={} {} sexes={:?} towns={:?}",
                h.key,
                h.name,
                h.sexes.iter().map(|s| s.key).collect::<Vec<_>>(),
                h.primary_areas
            );
            for sx in &h.sexes {
                eprintln!(
                    "  sex={} hair_colors={} styles={}",
                    sx.key,
                    sx.hair_colors.len(),
                    sx.hair_styles.len()
                );
                for strip in sx.eyes.iter().chain(&sx.noses).chain(&sx.mouths) {
                    for did in [&strip.texture, &strip.bald_texture]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                    {
                        screen.commands.push(crate::Command::IndexedImage {
                            did: did.clone(),
                            palette: data.appearance.palettes[&format!("{:08X}", sx.base_palette)]
                                .clone(),
                            x: 0,
                            y: 0,
                            width: 64,
                            height: 48,
                            clip: None,
                            flip_x: false,
                        });
                    }
                }
                assert!(!store.read(DataId(h.animation)).unwrap().is_empty());
            }
        }
        canvas
            .load_runtime_images(&screen, &store)
            .expect("every face strip decodes through Canvas");
        canvas
            .compose(
                &mut dereth_client_runtime::present::NullPresentation::new(800, 600),
                &screen,
                &|_| None,
            )
            .expect("every face strip uploads with its complete palette");
        context(|base| {
            let mut view = base.pregame.clone();
            view.connected = true;
            view.character_set = Some(dereth_client_contract::persist::CharacterSet::default());
            let c = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: dereth_primitives::LocalTime(0.0),
                pregame: &view,
                ..*base
            };
            let data = Rc::new(data);
            let mut p = Pregame::new(
                "heritage",
                Ok(Rc::clone(&data)),
                dereth_primitives::LocalTime(0.0),
            );
            // Exercise the visible controls before summary has completed unset choices.
            p.event(
                ControlEvent::Select {
                    id: "heritage".into(),
                    index: 0,
                },
                &c,
            );
            p.event(
                ControlEvent::Select {
                    id: "sex".into(),
                    index: 0,
                },
                &c,
            );
            p.enter_page("clothing");
            assert!(
                p.state.shirt_style >= 0
                    && p.state.trousers_style >= 0
                    && p.state.footwear_style >= 0
            );
            let before = p.state.get_char_gen_result();
            let next_draw = p.state.rng.crt.clone().next_u16();
            p.enter_page("appearance");
            p.enter_page("clothing");
            assert_eq!(p.state.get_char_gen_result(), before);
            assert_eq!(p.state.rng.crt.clone().next_u16(), next_draw);
            let colors = p.view(&data).clothing_colors(&data, 1);
            assert!(colors.len() > 1);
            let descriptor = |p: &Pregame| {
                let a = p.frame(&c).previews[0].appearance.clone().unwrap();
                let mut palettes = dereth_scene::preview::PaletteSetCache::default();
                dereth_scene::preview::chargen_objdesc(
                    &a.tables.chargen,
                    &a.state,
                    &a.tables.clothing,
                    a.state.get_setup_id(&a.tables.chargen),
                    &mut |id| palettes.palettes(&store, id),
                )
                .0
            };
            p.event(ControlEvent::Activate("color-pick-1-0".into()), &c);
            let first = descriptor(&p);
            p.event(ControlEvent::Activate("color-pick-1-1".into()), &c);
            assert_eq!(p.state.shirt_color, 1);
            assert_ne!(
                first,
                descriptor(&p),
                "a clothing color changes the actual preview descriptor"
            );
            p.enter_page("appearance");
            let frame = p.frame(&c);
            let eyes: std::collections::BTreeSet<_> = frame
                .screen
                .commands
                .iter()
                .filter_map(|cmd| match cmd {
                    crate::Command::Fill { y: 339, color, .. } => Some(*color),
                    _ => None,
                })
                .collect();
            assert!(
                eyes.len() >= 4,
                "visible eye choices keep different world colors"
            );
            let repeated_icons = {
                let mut icons = std::collections::BTreeSet::new();
                p.view(&data)
                    .sex(&data)
                    .hair_styles
                    .iter()
                    .any(|s| !icons.insert(s.icon))
            };
            if repeated_icons {
                assert!(frame.screen.commands.iter().any(|cmd| matches!(cmd,
                    crate::Command::TextBox { text, rect: [586, 407, _, _], .. } if text == "1")));
            }
            for page in [
                "heritage",
                "sex",
                "appearance",
                "clothing",
                "profession",
                "attributes",
                "skills",
                "name-summary",
            ] {
                p.enter_page(page);
                let frame = p.frame(&c);
                let scroll = frame
                    .controls
                    .iter()
                    .find(|v| v.id == "help-scroll")
                    .expect(page);
                let ControlKind::ScrollBar {
                    max, page: height, ..
                } = scroll.kind
                else {
                    panic!("help scrollbar")
                };
                assert!((0..1200).contains(&max), "{old} {page}: {max}");
                let help = frame
                    .screen
                    .commands
                    .iter()
                    .find_map(|cmd| match cmd {
                        crate::Command::TextBox {
                            text,
                            clip: Some([383, 64, 784, _]),
                            ..
                        } => Some(text),
                        _ => None,
                    })
                    .expect("help text");
                let measured = canvas
                    .font_metrics()
                    .text_height("16-7", help, 401)
                    .unwrap();
                assert_eq!(
                    max,
                    (measured - height).max(0),
                    "{old} {page}: measured content"
                );
                p.help_scroll = i32::MAX;
                let bottom = p.frame(&c);
                let scroll = bottom
                    .controls
                    .iter()
                    .find(|v| v.id == "help-scroll")
                    .unwrap();
                assert!(matches!(scroll.kind,ControlKind::ScrollBar {value,..} if value == max));
                assert!(height == 70 || height == 98);
                p.help_scroll = 0;
            }
            p.enter_page("profession");
            let frame = p.frame(&c);
            assert_eq!(data.separate_custom, old);
            let upper_name = if old {
                "Custom Character"
            } else {
                "Adventurer"
            };
            assert!(frame
                .screen
                .commands
                .iter()
                .any(|cmd| matches!(cmd, crate::Command::TextBox {text,..} if text == upper_name)));
            p.event(
                ControlEvent::Select {
                    id: "profession".into(),
                    index: 0,
                },
                &c,
            );
            assert_eq!(p.state.template, i32::from(!old));
            p.event(
                ControlEvent::Select {
                    id: "custom".into(),
                    index: 0,
                },
                &c,
            );
            assert_eq!(p.state.template, 0);
            p.enter_page("attributes");
            let frame = p.frame(&c);
            assert!(frame.screen.commands.iter().any(|cmd| matches!(cmd, crate::Command::Image {did,color_key:Some([0,0,0]),..} if did=="060002C8")));
            p.enter_page("name-summary");
            assert!(p.frame(&c).screen.commands.iter().any(
                |cmd| matches!(cmd, crate::Command::Image {did,x:383,y:180,..} if did=="060002B7")
            ));
            for (hi, h) in data.heritages.iter().enumerate() {
                p.event(
                    ControlEvent::Select {
                        id: "heritage".into(),
                        index: hi,
                    },
                    &c,
                );
                for (si, sx) in h.sexes.iter().enumerate() {
                    p.event(
                        ControlEvent::Select {
                            id: "sex".into(),
                            index: si,
                        },
                        &c,
                    );
                    p.enter_page("name-summary");
                    let f = p.frame(&c);
                    let a = f.previews[0].appearance.as_ref().unwrap();
                    assert_eq!((a.state.heritage_group, a.state.gender), (h.key, sx.key));
                    assert_eq!(a.animation.0, h.animation);
                    assert!(!store
                        .read(a.state.get_setup_id(&t.chargen))
                        .unwrap()
                        .is_empty());
                    p.event(
                        ControlEvent::Edit {
                            id: "name".into(),
                            text: "World Tester".into(),
                        },
                        &c,
                    );
                    p.creation_slot = Some(6);
                    let out = p.event(ControlEvent::Activate("create-confirmed".into()), &c);
                    let [PanelAction::Game(UiRequest::CharGenAction(
                        CharGenAction::SendCharGenResult(result),
                    ))] = out.as_slice()
                    else {
                        panic!("missing result: {out:?}")
                    };
                    assert_eq!((result.heritage_group, result.gender), (h.key, sx.key));
                    assert_eq!(result.slot, 6);
                    p.waiting = false;
                }
            }
        });
    }
}

/// Behaviour: chargen.tables.world-keys-and-costs-remain-authoritative
#[test]
fn special_heritage_skip_route_starts_with_body_framing_and_keeps_explicit_zoom() {
    context(|c| {
        let mut t = tables();
        let heritage = t.chargen.heritage_groups[&1].clone();
        for key in [12, 13] {
            t.chargen.heritage_groups.insert(key, heritage.clone());
            t.chargen.heritage_order.push(key);
        }
        let data = std::rc::Rc::new(CreationData::from_tables(std::rc::Rc::new(t)));
        for (index, key) in [(1, 12), (2, 13)] {
            let mut p = Pregame::new(
                "heritage",
                Ok(std::rc::Rc::clone(&data)),
                dereth_primitives::LocalTime(0.0),
            );
            assert!(p.zoom_face, "ordinary initial framing");
            p.event(
                ControlEvent::Select {
                    id: "heritage".into(),
                    index,
                },
                c,
            );
            assert_eq!(p.state.heritage_group, key);
            p.event(ControlEvent::Activate("next".into()), c);
            assert_eq!(p.page, "sex");
            p.event(
                ControlEvent::Select {
                    id: "sex".into(),
                    index: 0,
                },
                c,
            );
            assert!(
                !p.frame(c).previews[0]
                    .appearance
                    .as_ref()
                    .unwrap()
                    .zoom_face
            );
            p.event(ControlEvent::Activate("next".into()), c);
            assert_eq!(p.page, "name-summary");
            assert!(
                !p.frame(c).previews[0]
                    .appearance
                    .as_ref()
                    .unwrap()
                    .zoom_face
            );
            p.event(
                ControlEvent::Check {
                    id: "zoom-face".into(),
                    checked: true,
                },
                c,
            );
            p.event(ControlEvent::Activate("back".into()), c);
            assert_eq!(p.page, "sex");
            p.event(
                ControlEvent::Select {
                    id: "sex".into(),
                    index: 0,
                },
                c,
            );
            p.event(ControlEvent::Activate("next".into()), c);
            assert!(
                p.frame(c).previews[0]
                    .appearance
                    .as_ref()
                    .unwrap()
                    .zoom_face,
                "explicit zoom survives skipped route"
            );
        }
    });
}

/// Behaviour: options.key-bindings.classic-wheel-covers-binding-columns
#[test]
fn the_real_keyboard_list_scrolls_over_names_and_each_binding_column() {
    context(|base| {
        let mut keyboard = base.keyboard.clone();
        keyboard.bindings = (0..50)
            .map(|i| KeyBinding {
                action: 5,
                map: 4,
                label: format!("Action {i}"),
                keys: vec!["W".into()],
            })
            .collect();
        let c = Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            keyboard: &keyboard,
            ..*base
        };
        for x in [150, 340, 490, 650] {
            let mut panel = Pregame::new(
                "keyboard",
                Ok(std::rc::Rc::new(data())),
                dereth_primitives::LocalTime(0.0),
            );
            let mut host = crate::control_host::ControlHost::default();
            host.sync(&panel.frame(&c));
            let events = host.handle(
                crate::widgets::Input::Wheel {
                    x,
                    y: 300,
                    delta: 2,
                },
                c.now,
            );
            assert!(!events.is_empty(), "column {x}");
            for e in events {
                panel.event(e, &c);
            }
            assert_eq!(panel.keyboard_scroll, 34, "column {x}");
            host.sync(&panel.frame(&c));
            host.handle(crate::widgets::Input::PointerDown { x: 340, y: 210 }, c.now);
            for e in host.handle(crate::widgets::Input::PointerUp { x: 340, y: 210 }, c.now) {
                panel.event(e, &c);
            }
            assert_eq!(
                panel.page, "key-edit",
                "scrolling did not disable slot capture"
            );
        }
    });
}

#[test]
fn factories_keep_creation_and_help_content_with_their_resource_bundle() {
    use std::{rc::Rc, sync::Arc};
    let make_resources = |name: &str| {
        let mut tables = tables();
        tables
            .chargen
            .heritage_groups
            .values_mut()
            .next()
            .unwrap()
            .name = name.into();
        let data = CreationData::from_tables(Rc::new(tables));
        let page = |width| crate::help::Page {
            title: name.into(),
            screen: crate::Screen {
                width,
                height: 120,
                commands: vec![crate::Command::Text {
                    text: name.into(),
                    x: 1,
                    y: 1,
                    font: "16-7".into(),
                    color: 0xffffffff,
                    clip: None,
                }],
            },
            fixed_height: 0,
            links: vec![],
        };
        crate::resources::Resources {
            creation: Ok(Rc::new(data)),
            help: Some(Arc::new(crate::help::Book {
                schema: 1,
                contexts: std::collections::BTreeMap::from([
                    (
                        50,
                        std::collections::BTreeMap::from([(0xCCCB685E, page(273))]),
                    ),
                    (
                        51,
                        std::collections::BTreeMap::from([(0xA5D680F2, page(290))]),
                    ),
                ]),
            })),
            ..Default::default()
        }
    };
    let a = make_resources("Amber");
    let b = make_resources("Birch");
    context(|base| {
        for (resources, name, other) in [
            (&a, "Amber", "Birch"),
            (&b, "Birch", "Amber"),
            (&a, "Amber", "Birch"),
        ] {
            let c = Context { resources, ..*base };
            for id in ["create-heritage", "help-game"] {
                let mut panel = crate::panels::factory(id, c.now, resources).unwrap();
                panel.event(ControlEvent::Tick, &c);
                let commands = format!("{:?}", panel.frame(&c).screen.commands);
                assert!(commands.contains(name), "{id}: {commands}");
                assert!(!commands.contains(other));
            }
        }
        let missing = crate::resources::Resources::default();
        assert!(crate::panels::factory("help-game", base.now, &missing).is_none());
        let panel = crate::panels::factory("create-heritage", base.now, &missing).unwrap();
        let c = Context {
            resources: &missing,
            ..*base
        };
        assert!(format!("{:?}", panel.frame(&c)).contains("World creation tables unavailable"));
        assert_eq!(a.creation.as_ref().unwrap().heritages[0].name, "Amber");
    });
}

/// Behaviour: none (this client's classic creation screens: the wheel scrolls every list there).
#[test]
fn the_wheel_scrolls_the_hair_grid_the_help_text_and_the_colour_strips_on_the_creation_pages() {
    context(|c| {
        let mut t = tables();
        let sx = t
            .chargen
            .heritage_groups
            .get_mut(&1)
            .unwrap()
            .sexes
            .get_mut(&2)
            .unwrap();
        sx.hair_styles = (0..14)
            .map(|_| dereth_assets::tables::HairStyle {
                icon: 0,
                bald: 0,
                alternate_setup: DataId(0),
                objdesc: sx.base_objdesc.clone(),
            })
            .collect();
        let mut d = CreationData::from_tables(std::rc::Rc::new(t));
        d.help_ids = vec![0x2300_0001, 0x2300_0002];
        let help = d.help_ids[1].to_string();
        d.help_text.insert(help.clone(), "long help".into());
        d.text_heights.insert(help, 400);
        let d = std::rc::Rc::new(d);
        let wheel = |p: &mut Pregame, x, y| {
            let mut host = crate::control_host::ControlHost::default();
            host.sync(&p.frame(c));
            for e in host.handle(crate::widgets::Input::Wheel { x, y, delta: 1 }, c.now) {
                p.event(e, c);
            }
        };
        let mut p = Pregame::new(
            "appearance",
            Ok(d.clone()),
            dereth_primitives::LocalTime(0.0),
        );
        let pick = p
            .frame(c)
            .controls
            .iter()
            .find(|v| v.id == "hair-style-pick-0")
            .map(|v| (v.rect.x + 4, v.rect.y + 4))
            .expect("a style");
        // Over a style: the grid moves one row.
        wheel(&mut p, pick.0, pick.1);
        assert_eq!(p.hair_scroll, 48);
        // Over the help text: three of its 16-pixel lines, not one pixel.
        wheel(&mut p, 500, 100);
        assert_eq!(p.help_scroll, 48);
        let mut p = Pregame::new("clothing", Ok(d.clone()), dereth_primitives::LocalTime(0.0));
        p.state.set_shirt_style(&d.tables.chargen, 0);
        let frame = p.frame(c);
        let swatch = frame
            .controls
            .iter()
            .find(|v| v.id == "color-pick-1-0")
            .map(|v| (v.rect.x + 4, v.rect.y + 4))
            .expect("a swatch");
        assert!(
            frame
                .controls
                .iter()
                .any(|v| v.id == "color-scroll-1" && v.enabled),
            "the test data's shirt has more colours than the strip shows"
        );
        // Over a swatch: the strip moves one swatch.
        wheel(&mut p, swatch.0, swatch.1);
        assert_eq!(p.color_scroll[1], 32);
    });
}

#[cfg(test)]
mod character_limit_tests {
    use super::super::presentation::{characters, first_empty_slot};
    use super::super::*;

    fn view(held: u32) -> PregameView {
        PregameView {
            character_set: Some(dereth_client_contract::persist::CharacterSet {
                set: (1..=held)
                    .map(|id| dereth_client_contract::persist::CharacterIdentity {
                        id: ObjectId(id),
                        name: format!("C{id}"),
                        seconds_grace_period: 0,
                    })
                    .collect(),
                num_allowed_characters: 5,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// Behaviour: none (the rows the screen lays out for a world's character limit)
    #[test]
    fn five_allowed_characters_fill_five_rows_and_more_than_that_all_stay_listed() {
        let few = view(2);
        assert_eq!(characters(&few).len(), 5, "two characters and three blanks");
        assert_eq!(first_empty_slot(&few), Some(2));

        let full = view(5);
        assert_eq!(characters(&full).len(), 5);
        assert_eq!(first_empty_slot(&full), None, "no room for a new one");

        let over = view(7);
        assert_eq!(characters(&over).len(), 7, "every one can still be played");
        assert_eq!(first_empty_slot(&over), None);
    }
}
