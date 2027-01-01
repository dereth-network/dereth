//! The small pictures of the editor, drawn from lines so that they are sharp at any scale.

use egui::emath::GuiRounding as _;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::theme::Mark;

/// A small picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// New here.
    Plus,
    /// Changed here.
    Dot,
    /// Taken out here.
    Minus,
    /// Comes later.
    Ahead,
    /// Needs an answer.
    Ask,
    /// Chosen, or done.
    Check,
    /// Closes, or empties.
    Cross,
    /// Opens downward; sorted from the last to the first.
    Down,
    /// Closes upward; sorted from the first to the last.
    Up,
    /// Goes back.
    Left,
    /// Goes on, or opens to the side.
    Right,
    /// Looks for something.
    Find,
    /// Puts back what was.
    Back,
    /// Leads to the thing that is named.
    Go,
    /// Stands still while the rest moves.
    Pin,
    /// Holds nothing out of the ordinary.
    Ring,
}

impl Icon {
    /// The shape that says a mark without its color.
    #[must_use]
    pub fn of(mark: Mark) -> Icon {
        match mark {
            Mark::New => Icon::Plus,
            Mark::Changed => Icon::Dot,
            Mark::Gone => Icon::Minus,
            Mark::Later => Icon::Ahead,
            Mark::Ask => Icon::Ask,
        }
    }

    /// Draws it in a square of `size` around `center`.
    pub fn paint(self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let ppp = painter.pixels_per_point();
        // Every picture is drawn on a grid of 12 by 12.
        let u = size / 12.0;
        let at = |x: f32, y: f32| center + vec2(x - 6.0, y - 6.0) * u;
        let line = Stroke::new((1.4 * u).max(1.0), color);
        // A bar of whole pixels, so that a straight edge is never a blurred one.
        let bar = |size: Vec2, middle: Pos2| {
            let px = 1.0 / ppp;
            let size = vec2(
                size.x.round_to_pixels(ppp).max(px),
                size.y.round_to_pixels(ppp).max(px),
            );
            let min = (middle - size / 2.0).round_to_pixels(ppp);
            Rect::from_min_size(min, size)
        };
        match self {
            Icon::Plus | Icon::Minus => {
                // The bars cross in the middle of both, so each has as many pixels on one side of
                // the other as on the other side.
                let thick = (1.8 * u * ppp).round().max(1.0);
                let arm = ((8.0 * u * ppp - thick) / 2.0).round().max(1.0);
                let across = bar(vec2(thick + 2.0 * arm, thick) / ppp, center);
                painter.rect_filled(across, 0.0, color);
                if self == Icon::Plus {
                    let down = across.expand2(vec2(-arm, arm) / ppp).round_to_pixels(ppp);
                    painter.rect_filled(down, 0.0, color);
                }
            }
            Icon::Dot => {
                painter.circle_filled(center, 3.1 * u, color);
            }
            Icon::Ring => {
                painter.circle_stroke(center, 3.0 * u, line);
            }
            Icon::Ahead => {
                let points = vec![at(4.0, 2.4), at(9.6, 6.0), at(4.0, 9.6)];
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            }
            Icon::Ask => {
                let stem = bar(vec2(2.0, 5.6) * u, at(6.0, 4.3));
                painter.rect_filled(stem, 0.0, color);
                let point = Rect::from_min_size(
                    pos2(stem.min.x, stem.max.y + (1.4 * u).round_to_pixels(ppp)),
                    Vec2::splat(stem.width()),
                );
                painter.rect_filled(point, 0.0, color);
            }
            Icon::Check => {
                painter.line(vec![at(2.4, 6.4), at(5.0, 9.0), at(9.8, 3.4)], line);
            }
            Icon::Cross => {
                painter.line_segment([at(3.0, 3.0), at(9.0, 9.0)], line);
                painter.line_segment([at(9.0, 3.0), at(3.0, 9.0)], line);
            }
            Icon::Down => {
                painter.line(vec![at(3.0, 4.6), at(6.0, 7.6), at(9.0, 4.6)], line);
            }
            Icon::Up => {
                painter.line(vec![at(3.0, 7.4), at(6.0, 4.4), at(9.0, 7.4)], line);
            }
            Icon::Left => {
                painter.line(vec![at(7.4, 3.0), at(4.4, 6.0), at(7.4, 9.0)], line);
            }
            Icon::Right => {
                painter.line(vec![at(4.6, 3.0), at(7.6, 6.0), at(4.6, 9.0)], line);
            }
            Icon::Find => {
                painter.circle_stroke(at(5.2, 5.2), 3.3 * u, line);
                painter.line_segment([at(7.7, 7.7), at(10.4, 10.4)], line);
            }
            Icon::Back => {
                // An arrow that turns around to where it came from.
                let mut turn = vec![at(3.0, 4.4), at(7.2, 4.4)];
                turn.extend([
                    at(8.7, 4.8),
                    at(9.7, 5.8),
                    at(10.0, 7.0),
                    at(9.7, 8.2),
                    at(8.7, 9.2),
                    at(7.2, 9.6),
                    at(4.6, 9.6),
                ]);
                painter.line(turn, line);
                painter.line(vec![at(5.2, 2.0), at(2.6, 4.4), at(5.2, 6.8)], line);
            }
            Icon::Go => {
                painter.line_segment([at(2.2, 6.0), at(9.6, 6.0)], line);
                painter.line(vec![at(6.6, 3.0), at(9.6, 6.0), at(6.6, 9.0)], line);
            }
            Icon::Pin => {
                painter.line_segment([at(3.2, 2.6), at(8.8, 2.6)], line);
                painter.line(
                    vec![
                        at(4.4, 2.6),
                        at(4.4, 5.8),
                        at(3.0, 7.4),
                        at(9.0, 7.4),
                        at(7.6, 5.8),
                        at(7.6, 2.6),
                    ],
                    line,
                );
                painter.line_segment([at(6.0, 7.4), at(6.0, 10.6)], line);
            }
        }
    }
}
