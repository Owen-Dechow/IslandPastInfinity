//! How NPCs stand, turn and wander.

use crate::{
    animation::Animator,
    data::{self, Direction, NpcMovement},
    physics::{place, slide},
};
use macroquad::{
    math::{Rect, Vec2, vec2},
    rand::gen_range,
};

/// How far they stray from where they started, and how close the player must be to get noticed.
const RADIUS: f32 = 100.0;
const SPEED: f32 = 40.0;
/// Someone who stays stuck turns around this often.
const SECONDS_STUCK: f32 = 0.1;

pub struct Npc {
    pub data: &'static data::Npc,
    pub position: Vec2,
    pub animator: Animator,
    pub alpha: f32,
    heading: Vec2,
    seconds_to_turn: f32,
    stuck: f32,
}

impl Npc {
    pub fn new(data: &'static data::Npc) -> Self {
        use Direction::*;
        let facing = match data.movement {
            NpcMovement::FaceUp => Up,
            NpcMovement::FaceDown => Down,
            NpcMovement::FaceLeft => Left,
            NpcMovement::FaceRight => Right,
            NpcMovement::XOnly => pick(&[Left, Right]),
            NpcMovement::YOnly => pick(&[Up, Down]),
            NpcMovement::FacePlayer | NpcMovement::XAndY => pick(&[Up, Down, Left, Right]),
        };
        return Self {
            data,
            position: data.position.into(),
            animator: Animator::new(facing),
            alpha: 1.0,
            heading: Vec2::ZERO,
            seconds_to_turn: 3.0,
            stuck: 0.0,
        };
    }

    pub fn body(&self) -> Rect {
        place(self.data.collider, self.position)
    }

    pub fn face(&mut self, target: Vec2) {
        let d = target - self.position;
        self.animator.facing = match d.x.abs() > d.y.abs() {
            true if d.x < 0.0 => Direction::Left,
            true => Direction::Right,
            false if d.y < 0.0 => Direction::Up,
            false => Direction::Down,
        };
    }

    pub fn update(&mut self, player: Vec2, solids: &[Rect], dt: f32) {
        let mut moved = Vec2::ZERO;
        match self.data.movement {
            NpcMovement::FaceUp => self.animator.facing = Direction::Up,
            NpcMovement::FaceDown => self.animator.facing = Direction::Down,
            NpcMovement::FaceLeft => self.animator.facing = Direction::Left,
            NpcMovement::FaceRight => self.animator.facing = Direction::Right,
            NpcMovement::FacePlayer if self.position.distance(player) <= RADIUS => self.face(player),
            NpcMovement::FacePlayer => {}
            NpcMovement::XOnly | NpcMovement::YOnly | NpcMovement::XAndY => {
                self.choose_heading(dt);
                let step = self.heading.normalize_or_zero() * SPEED * dt;
                moved = slide(self.body(), step, solids);
                self.position += moved;
                self.turn_around_if_stuck(moved != step, dt);
            }
        }
        self.animator.update(moved, 1.0, dt);
    }

    fn choose_heading(&mut self, dt: f32) {
        let away = self.position - Vec2::from(self.data.position);
        let back = (away.length() > RADIUS).then(|| -away.signum());
        match self.data.movement {
            NpcMovement::XOnly => {
                if self.heading.x == 0.0 {
                    self.heading = vec2(pick(&[-1.0, 1.0]), 0.0);
                }
                self.heading.x = back.map_or(self.heading.x, |b| b.x);
            }
            NpcMovement::YOnly => {
                if self.heading.y == 0.0 {
                    self.heading = vec2(0.0, pick(&[-1.0, 1.0]));
                }
                self.heading.y = back.map_or(self.heading.y, |b| b.y);
            }
            _ => {
                self.seconds_to_turn -= dt;
                if self.seconds_to_turn <= 0.0 {
                    self.heading = Vec2::ZERO;
                    self.seconds_to_turn = gen_range(0.0, 5.0);
                }
                while self.heading == Vec2::ZERO {
                    self.heading = vec2(pick(&[-1.0, 0.0, 1.0]), pick(&[-1.0, 0.0, 1.0]));
                }
                self.heading = back.unwrap_or(self.heading);
            }
        }
    }

    fn turn_around_if_stuck(&mut self, blocked: bool, dt: f32) {
        self.stuck = if blocked { self.stuck - dt } else { 0.0 };
        if blocked && self.stuck <= 0.0 {
            self.heading = -self.heading;
            self.stuck = SECONDS_STUCK;
        }
    }
}

pub fn pick<T: Copy>(options: &[T]) -> T {
    options[gen_range(0, options.len())]
}
