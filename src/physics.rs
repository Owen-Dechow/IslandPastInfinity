//! Box collision. The game has no other physics.

use macroquad::math::{Rect, Vec2, vec2};

/// Ignores the tiny overlaps that rounding leaves between touching boxes.
const SKIN: f32 = 0.01;

pub fn rect(r: crate::data::Rect) -> Rect {
    Rect::new(r[0], r[1], r[2], r[3])
}

/// A collider placed in the level.
pub fn place(collider: crate::data::Rect, position: Vec2) -> Rect {
    rect(collider).offset(position)
}

pub fn overlaps(a: Rect, b: Rect) -> bool {
    a.right() - SKIN > b.x && b.right() - SKIN > a.x && a.bottom() - SKIN > b.y && b.bottom() - SKIN > a.y
}

/// How far `body` gets when it tries to move by `delta`. Each axis is handled on its own,
/// so a body pushing diagonally into a wall slides along it.
/// Solids that already overlap the body are ignored, so it can always walk out of them.
pub fn slide(body: Rect, delta: Vec2, solids: &[Rect]) -> Vec2 {
    let blocking = |at: Rect| solids.iter().filter(move |s| overlaps(at, **s) && !overlaps(body, **s));

    let mut x = delta.x;
    for s in blocking(body.offset(vec2(delta.x, 0.0))) {
        x = if delta.x > 0.0 { x.min(s.x - body.right()) } else { x.max(s.right() - body.x) };
    }
    let mut y = delta.y;
    for s in blocking(body.offset(vec2(x, delta.y))) {
        y = if delta.y > 0.0 { y.min(s.y - body.bottom()) } else { y.max(s.bottom() - body.y) };
    }
    return vec2(x, y);
}
