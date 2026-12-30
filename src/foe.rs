//! How enemies move around a level.

use crate::{
    animation::Animator,
    data::{self, Direction, EnemyMovementKind},
    physics::{place, slide},
};
use std::collections::BTreeMap;

use macroquad::{
    math::{Rect, Vec2, vec2},
    rand::gen_range,
};

const SWAYS_PER_SECOND: f32 = 10.0; // in radians

pub struct Foe {
    /// The name of its type.
    pub name: &'static str,
    pub data: &'static data::EnemyType,
    pub position: Vec2,
    pub animator: Animator,
    /// Degrees clockwise from up.
    heading: f32,
    seconds_in_heading: f32,
    /// Something was in the way, or it has been long enough.
    turn: bool,
    turns: u32,
    clockwise: bool,
    clock: f32,
}

impl Foe {
    pub fn new(enemy: &'static data::Enemy, types: &'static BTreeMap<String, data::EnemyType>) -> Self {
        let data = &types[&enemy.name];
        return Self {
            name: &enemy.name,
            data,
            position: enemy.position.into(),
            animator: Animator::new(Direction::Down),
            heading: data.movement.direction,
            seconds_in_heading: 0.0,
            turn: false,
            turns: 0,
            clockwise: gen_range(0, 2) == 0,
            clock: 0.0,
        };
    }

    pub fn body(&self) -> Rect {
        place(self.data.collider, self.position)
    }

    pub fn update(&mut self, player: Vec2, player_moves: bool, solids: &[Rect], dt: f32) {
        self.clock += dt;
        let step = self.velocity(player, player_moves, dt) * dt;
        let moved = slide(self.body(), step, solids);
        self.position += moved;
        self.turn |= moved != step;
        self.animator.update(moved, 1.0, dt);
    }

    fn velocity(&mut self, player: Vec2, player_moves: bool, dt: f32) -> Vec2 {
        let movement = &self.data.movement;
        if movement.only_when_player_moves && !player_moves {
            return Vec2::ZERO;
        }
        let to_player = player - self.position;
        if to_player.length() <= movement.chase_radius {
            self.heading = to_player.x.atan2(-to_player.y).to_degrees();
            self.seconds_in_heading = 0.0;
            self.turn = false;
        } else if movement.kind == EnemyMovementKind::None {
            return Vec2::ZERO;
        } else {
            self.seconds_in_heading += dt;
            if self.turn || self.seconds_in_heading >= movement.max_seconds_in_direction {
                self.choose_heading();
            }
        }
        let sway = (self.clock * SWAYS_PER_SECOND).sin() * movement.wobble;
        let angle = (self.heading - sway).to_radians();
        return vec2(angle.sin(), -angle.cos()) * movement.speed;
    }

    fn choose_heading(&mut self) {
        let movement = &self.data.movement;
        self.turn = false;
        self.seconds_in_heading = 0.0;
        self.turns += 1;
        let last = self.turns >= movement.turn_points;
        if last {
            self.turns = 0;
        }
        let corner = 360.0 / movement.turn_points.max(1) as f32;
        let change = match movement.kind {
            EnemyMovementKind::None => 0.0,
            EnemyMovementKind::Random => gen_range(0.0, 360.0),
            // Goes straight on once, then draws the other loop.
            EnemyMovementKind::FigureEight if last => {
                self.clockwise = !self.clockwise;
                0.0
            }
            EnemyMovementKind::RegularPolygon | EnemyMovementKind::FigureEight => {
                if self.clockwise {
                    corner
                } else {
                    -corner
                }
            }
        };
        self.heading = (self.heading + change) % 360.0;
    }
}
