//! The movable windows' places, read off the screen and put back on it.

use dereth_ui::region::Box2D;
use dereth_ui::{ElemHandle, ElementId, UiSystem};

use super::{window, GamePlayScreen};
use crate::chat::mainchat::main_chat;
use crate::hud::floaty::{WindowPlacements, FLOATY_CHAT_WINDOWS, GAMEPLAY_WINDOWS};
use crate::hud::places::{ChatGrowth, WindowPlaces};

impl GamePlayScreen {
    /// The windows the player places: all sixteen while they float, and the floating chats beside
    /// the fixed panels, which stand where the others leave them.
    fn placed_windows(&self, ui: &UiSystem) -> Vec<(ElementId, ElemHandle)> {
        let Some(root) = self.root() else {
            return Vec::new();
        };
        GAMEPLAY_WINDOWS
            .iter()
            .map(|w| w.element)
            .filter(|w| self.fixed.is_none() || FLOATY_CHAT_WINDOWS.contains(w))
            .filter_map(|w| Some((w, ui.get_child_recursive(root, w)?)))
            .collect()
    }

    /// The windows whose size is their page's, with the page each has up.
    fn page_windows(&self) -> [(ElementId, Option<ElementId>); 2] {
        [
            (window::ENV_PANEL, self.env_panel.current),
            (window::COMBAT_PANEL, self.combat_panel.current),
        ]
    }

    /// Where the windows are now.
    #[must_use]
    pub fn window_places(&self, ui: &UiSystem) -> WindowPlaces {
        WindowPlaces {
            screen: ui.display(),
            windows: self
                .placed_windows(ui)
                .into_iter()
                .filter_map(|(w, h)| Some((w, ui.node(h)?.region.box_)))
                .collect(),
            chat: ChatGrowth {
                maximized: self.main_chat.maximized,
                old_y: self.main_chat.old_y,
                old_height: self.main_chat.old_height,
            },
            pages: self
                .page_windows()
                .into_iter()
                .filter_map(|(w, page)| Some((w, page?)))
                .collect(),
            from_file: self.layout_from_file,
        }
    }

    /// Where the windows are on a new screen of `screen` before the player has moved any.
    #[must_use]
    pub fn first_window_places(&self, ui: &UiSystem, screen: (i32, i32)) -> WindowPlaces {
        WindowPlaces {
            screen,
            windows: self
                .placed_windows(ui)
                .into_iter()
                .filter_map(|(w, h)| Some((w, ui.authored_box(h, screen)?)))
                .collect(),
            ..WindowPlaces::default()
        }
    }

    /// The windows the character's own record places, where it has them on a screen of `screen`.
    #[must_use]
    pub fn recorded_window_places(
        &self,
        ui: &UiSystem,
        rows: &WindowPlacements,
        screen: (i32, i32),
    ) -> WindowPlaces {
        let mut out = self.first_window_places(ui, screen);
        out.windows = std::mem::take(&mut out.windows)
            .into_iter()
            .filter_map(|(w, b)| {
                let row = rows
                    .get(self.window_id_of(w))
                    .filter(|_| self.window_id_of(w) != 0)?;
                (row.x.is_some() || row.w.is_some()).then(|| {
                    let at = row.x.zip(row.y).unwrap_or((b.x0, b.y0));
                    let size = row.w.zip(row.h).unwrap_or((b.width(), b.height()));
                    (w, Box2D::from_xywh(at.0, at.1, size.0, size.1))
                })
            })
            .collect();
        out
    }

    /// The window of the character's record numbered `window_id`.
    #[must_use]
    pub fn window_numbered(&self, window_id: u32) -> Option<ElementId> {
        self.window_ids
            .iter()
            .find(|(_, id)| *id == window_id && window_id != 0)
            .map(|(w, _)| *w)
    }

    /// Put the windows where `places` has them: each sized first and moved second, as a layout
    /// file's are. A window whose size is its page's keeps the size it has when it shows another
    /// page than it did there.
    pub fn put_window_places(&mut self, ui: &mut UiSystem, places: &WindowPlaces) {
        let pages = self.page_windows();
        for (w, h) in self.placed_windows(ui) {
            let Some(to) = places.windows.get(&w) else {
                continue;
            };
            let paged = pages.iter().find(|(p, _)| *p == w).and_then(|(_, up)| *up);
            if paged.is_none_or(|up| places.pages.get(&w) == Some(&up)) {
                if w == window::MAIN_CHAT {
                    let chat = self.chat_windows.first().copied().unwrap_or_default();
                    chat.resize_to(ui, h, to.width(), to.height());
                } else {
                    ui.resize_to(h, to.width(), to.height());
                }
            }
            ui.move_to(h, to.x0, to.y0);
        }
        // The radar notices a move by its next update, and this one is not the player's.
        if self.radar.last_origin.is_some() {
            let radar = self.live_radar(ui).and_then(|h| ui.node(h));
            self.radar.last_origin = radar.map(|n| (n.region.box_.x0, n.region.box_.y0));
        }
        if places.windows.contains_key(&window::MAIN_CHAT) {
            let growth = places.chat;
            if self.main_chat.maximized != growth.maximized {
                if let Some(button) = self.main_chat.maximize {
                    ui.set_state(
                        button,
                        if growth.maximized {
                            main_chat::MAXIMIZE_MAXIMIZED
                        } else {
                            main_chat::MAXIMIZE_RESTORED
                        },
                    );
                }
            }
            self.main_chat.maximized = growth.maximized;
            self.main_chat.old_y = growth.old_y;
            self.main_chat.old_height = growth.old_height;
        }
        self.layout_from_file = places.from_file;
    }
}
