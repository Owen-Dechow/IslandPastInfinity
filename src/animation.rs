//! Picks the sprite for a character that walks and faces four ways.

use crate::data::{Animation, AnimationSet, Direction};
use macroquad::math::Vec2;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Animator {
    pub facing: Direction,
    moving: bool,
    time: f32,
    /// Runs instead of standing around.
    playing: Option<&'static str>,
}

impl Animator {
    pub fn new(facing: Direction) -> Self {
        Self { facing, moving: false, time: 0.0, playing: None }
    }

    pub fn play(&mut self, animation: Option<&'static str>) {
        (self.playing, self.time) = (animation, 0.0);
    }

    /// `speed` is the playback speed, 1 for normal.
    pub fn update(&mut self, velocity: Vec2, speed: f32, dt: f32) {
        let before = (self.moving, self.facing);
        self.moving = velocity != Vec2::ZERO;
        if self.moving {
            self.facing = direction_of(velocity);
            self.playing = None;
        }
        if (self.moving, self.facing) != before {
            self.time = 0.0;
        }
        self.time += dt * speed;
    }

    /// The current sprite, and whether to mirror it.
    pub fn sprite<'a>(&self, set: &AnimationSet, all: &'a HashMap<String, Animation>) -> (&'a str, bool) {
        if let Some(name) = self.playing {
            return (frame(&all[name], self.time), false);
        }
        let name = match (self.moving, self.facing) {
            (true, Direction::Up) => &set.move_up,
            (true, Direction::Down) => &set.move_down,
            (true, _) => &set.move_side,
            (false, Direction::Up) => &set.idle_up,
            (false, Direction::Down) => &set.idle_down,
            (false, _) => &set.idle_side,
        };
        return (frame(&all[name], self.time), self.facing == Direction::Left);
    }
}

fn frame(animation: &Animation, time: f32) -> &str {
    let count = animation.frames.len();
    if count == 1 || animation.seconds <= 0.0 {
        return &animation.frames[0];
    }
    return &animation.frames[(time / animation.seconds * count as f32) as usize % count];
}

/// Sideways wins on diagonals, as in Unity.
fn direction_of(v: Vec2) -> Direction {
    if v.x > v.y.abs() * 0.5 {
        Direction::Right
    } else if v.x < v.y.abs() * -0.5 {
        Direction::Left
    } else if v.y < 0.0 {
        Direction::Up
    } else {
        Direction::Down
    }
}
