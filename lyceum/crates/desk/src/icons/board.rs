//! The icons that were made, on one texture: as many as a window can show, those seen last.

use std::collections::HashMap;

use egui::{pos2, vec2, Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions};
use lyceum_widgets::Image;

use super::source::{Tile, SIDE};
use super::Looks;

/// The texture's side, in points, and how far apart the icons on it are: a border of nothing
/// around each keeps the ones beside it out of it where it is drawn smaller.
const TEXTURE: usize = 1024;
const APART: usize = SIDE + 2;
const ACROSS: usize = TEXTURE / APART;
/// How many there is room for.
const ROOM: usize = ACROSS * ACROSS;
/// How many that there are none of are remembered.
const NONE: usize = 4096;

/// What is known of an icon.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// Its place on the texture; nothing when the files have no such.
    place: Option<usize>,
    /// The files it was made of, by their number.
    of: u32,
}

/// What there is of an icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Got {
    /// It, when there is one.
    pub image: Option<Image>,
    /// The files it was made of, by their number.
    pub of: u32,
}

#[derive(Default)]
pub(super) struct Board {
    texture: Option<TextureHandle>,
    held: HashMap<Looks, Held>,
    /// What is in each place, and the frame it was last seen in.
    places: Vec<(Looks, u64)>,
}

impl Board {
    /// What there is of `key`, which is looked at in the frame `at`.
    pub fn get(&mut self, key: Looks, at: u64) -> Option<Got> {
        let held = *self.held.get(&key)?;
        let image = held.place.and_then(|n| {
            self.places[n].1 = at;
            Some(Image::of(self.texture.as_ref()?.id(), part(n)))
        });
        Some(Got { image, of: held.of })
    }

    /// Puts down what was made for `key` of the files `of`, in the frame `at`: in the place it has,
    /// one that is free, or that of the icon that was seen longest ago. What was seen in this frame
    /// stays; without room for it, it is left out.
    pub fn put(&mut self, ctx: &Context, key: Looks, tile: Option<&Tile>, of: u32, at: u64) {
        let before = self.held.get(&key).and_then(|h| h.place);
        let Some(tile) = tile else {
            if self.held.len() >= ROOM + NONE {
                self.held.retain(|_, h| h.place.is_some());
            }
            // Its place is anyone's.
            if let Some(n) = before {
                self.places[n].1 = 0;
            }
            self.held.insert(key, Held { place: None, of });
            return;
        };
        let Some(n) = before.or_else(|| self.room(at)) else {
            return;
        };
        match self.places.get_mut(n) {
            Some(place) => {
                let was = std::mem::replace(place, (key, at));
                if was.0 != key && self.held.get(&was.0).is_some_and(|h| h.place == Some(n)) {
                    self.held.remove(&was.0);
                }
            }
            None => self.places.push((key, at)),
        }
        self.held.insert(key, Held { place: Some(n), of });
        let texture = self.texture.get_or_insert_with(|| {
            let nothing = ColorImage::filled([TEXTURE, TEXTURE], Color32::TRANSPARENT);
            ctx.load_texture("icons", nothing, TextureOptions::LINEAR)
        });
        let image = ColorImage::from_rgba_unmultiplied([SIDE, SIDE], tile);
        texture.set_partial(corner(n), image, TextureOptions::LINEAR);
    }

    /// A place for another.
    fn room(&self, at: u64) -> Option<usize> {
        if self.places.len() < ROOM {
            return Some(self.places.len());
        }
        let seen = self.places.iter().enumerate().map(|(n, p)| (p.1, n));
        seen.min().filter(|s| s.0 < at).map(|s| s.1)
    }
}

/// Where on the texture the place `n` is.
const fn corner(n: usize) -> [usize; 2] {
    [n % ACROSS * APART + 1, n / ACROSS * APART + 1]
}

#[allow(clippy::cast_precision_loss)] // a place on a texture
fn part(n: usize) -> Rect {
    let [x, y] = corner(n).map(|v| v as f32 / TEXTURE as f32);
    let side = SIDE as f32 / TEXTURE as f32;
    Rect::from_min_size(pos2(x, y), vec2(side, side))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's icons)
    use super::*;

    #[test]
    fn the_icon_seen_longest_ago_makes_room_and_none_that_is_seen_now() {
        let ctx = Context::default();
        let tile: Tile = vec![255; SIDE * SIDE * 4];
        let key = |n: usize| Looks::Spell(u32::try_from(n).unwrap());
        let mut board = Board::default();
        for n in 0..ROOM {
            board.put(&ctx, key(n), Some(&tile), 1, 1);
        }
        // All but one are seen in the next frame.
        let all = (0..ROOM).filter(|n| *n != 7);
        for n in all {
            assert!(board.get(key(n), 2).unwrap().image.is_some());
        }
        let was = board.held[&key(7)].place;
        board.put(&ctx, key(ROOM), Some(&tile), 1, 2);
        assert_eq!(board.held[&key(ROOM)].place, was);
        assert_eq!(board.get(key(7), 2), None);
        // Now there is no room for any other until the next frame.
        board.put(&ctx, key(ROOM + 1), Some(&tile), 1, 2);
        assert_eq!(board.get(key(ROOM + 1), 2), None);
        board.put(&ctx, key(ROOM + 1), Some(&tile), 1, 3);
        assert!(board.get(key(ROOM + 1), 3).unwrap().image.is_some());
        assert_eq!(board.places.len(), ROOM);
    }

    #[test]
    fn an_icon_made_again_keeps_its_place_and_one_that_is_no_more_gives_it_up() {
        let ctx = Context::default();
        let tile: Tile = vec![255; SIDE * SIDE * 4];
        let mut board = Board::default();
        let (a, b) = (Looks::Picture(1), Looks::Picture(2));
        board.put(&ctx, a, Some(&tile), 1, 1);
        let was = board.get(a, 1).unwrap();
        board.put(&ctx, a, Some(&tile), 2, 2);
        let is = board.get(a, 2).unwrap();
        assert_eq!((is.image, is.of), (was.image, 2));
        board.put(&ctx, a, None, 3, 3);
        let gone = board.get(a, 3).unwrap();
        assert_eq!((gone.image, gone.of), (None, 3));
        // It comes back in another place, and what has its old one stays there.
        board.put(&ctx, b, Some(&tile), 3, 3);
        board.put(&ctx, a, Some(&tile), 4, 4);
        let (a, b) = (board.get(a, 4).unwrap(), board.get(b, 4).unwrap());
        assert!(a.image.is_some() && b.image.is_some() && a.image != b.image);
    }
}
