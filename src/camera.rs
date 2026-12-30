//! Decides which point of the level is in the middle of the picture.

use crate::{data, physics::rect};
use macroquad::prelude::*;

const FOLLOW_SPEED: f32 = 1.5;
/// The camera rests when the player is this close to its center.
const DEAD_ZONE: f32 = 5.0;

pub struct FollowCamera {
    follow: bool,
    bounds: Rect,
    pub center: Vec2,
}

impl FollowCamera {
    /// `map` is the area with tiles, and `view` the size of the picture.
    pub fn new(settings: &data::Camera, map: data::Rect, view: Vec2, player: Vec2) -> Self {
        let bounds = if settings.stays_inside { inside(rect(map), view) } else { rect(settings.bounds) };
        let mut camera = Self { follow: settings.follow_player, bounds, center: settings.center.into() };
        if camera.follow {
            camera.center = camera.clamp(player);
        }
        return camera;
    }

    pub fn update(&mut self, player: Vec2, dt: f32) {
        if self.follow && self.center.distance(player) > DEAD_ZONE {
            self.center = self.clamp(self.center.lerp(player, (dt * FOLLOW_SPEED).min(1.0)));
        }
    }

    fn clamp(&self, p: Vec2) -> Vec2 {
        p.clamp(self.bounds.point(), self.bounds.point() + self.bounds.size())
    }
}

/// Where the center can go without showing what is around the map. A small map stays in the middle.
pub fn inside(map: Rect, view: Vec2) -> Rect {
    let room = (map.size() - view).max(Vec2::ZERO);
    let corner = map.center() - room / 2.0;
    return Rect::new(corner.x, corner.y, room.x, room.y);
}
