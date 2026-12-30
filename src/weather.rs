//! What a level sounds like, plus its rain and lightning.

use crate::data::{GameData, Level, Rain};
use macroquad::{
    math::{Vec2, vec2},
    rand::gen_range,
};
use std::iter;

const BOLT_SECONDS: f32 = 0.25;
/// Lightning and rain start this far above the center of the picture.
const SKY: f32 = -200.0;

/// One lightning bolt, drawn from the top down.
pub struct Bolt {
    /// From the center of the picture.
    pub points: Vec<Vec2>,
    pub width: f32,
    age: f32,
}

impl Bolt {
    fn new() -> Self {
        let mut at = vec2(gen_range(-218.0, 218.0), SKY);
        let mut points = vec![at];
        while at.y < -SKY {
            at += vec2(gen_range(-28.0, 28.0), gen_range(12.0, 34.0));
            points.push(at);
        }
        return Self { points, width: gen_range(1.0, 5.0), age: 0.0 };
    }

    /// How much of it has come down so far, from 0 to 1.
    pub fn progress(&self) -> f32 {
        (self.age / BOLT_SECONDS).min(1.0)
    }
}

/// A thunderclap that just started.
pub struct Thunder {
    pub seconds: f32,
    pub shake: f32,
}

pub struct Weather {
    data: &'static GameData,
    level: &'static Level,
    pub bolts: Vec<Bolt>,
    seconds_to_thunder: f32,
    seconds_to_clip: f32,
}

impl Weather {
    pub fn new(data: &'static GameData, level: &'static Level) -> Self {
        let seconds_to_thunder = level.rain.as_ref().map_or(0.0, gap);
        return Self { data, level, bolts: Vec::new(), seconds_to_thunder, seconds_to_clip: 0.0 };
    }

    /// Adds the sounds that start now to `sounds`.
    pub fn update(&mut self, sounds: &mut Vec<&'static str>, dt: f32) -> Option<Thunder> {
        self.bolts.iter_mut().for_each(|b| b.age += dt);
        self.bolts.retain(|b| b.age < BOLT_SECONDS);

        if let Some(ambience) = self.level.ambience.as_ref().filter(|a| !a.clips.is_empty()) {
            self.seconds_to_clip -= dt;
            if self.seconds_to_clip <= 0.0 {
                let clip = &ambience.clips[gen_range(0, ambience.clips.len())];
                sounds.push(clip);
                self.seconds_to_clip = self.data.sounds[clip];
            }
        }

        let rain = self.level.rain.as_ref().filter(|r| !r.thunder.is_empty())?;
        self.seconds_to_thunder -= dt;
        if self.seconds_to_thunder > 0.0 {
            return None;
        }
        let clap = &rain.thunder[gen_range(0, rain.thunder.len())];
        sounds.push(clap);
        let seconds = self.data.sounds[clap];
        self.seconds_to_thunder = seconds + gap(rain);
        if !rain.sound_only {
            self.bolts = (0..gen_range(2, 6)).map(|_| Bolt::new()).collect();
        }
        return Some(Thunder { seconds, shake: rain.thunder_shake });
    }
}

fn gap(rain: &Rain) -> f32 {
    gen_range(0.0, rain.thunder_max_gap)
}

/// Sounds that repeat for as long as someone is in the level.
pub fn loops(level: &'static Level) -> impl Iterator<Item = &'static str> {
    let ambience = level.ambience.iter().flat_map(|a| iter::once(&a.music).chain(&a.background));
    return ambience.map(String::as_str).chain(level.rain.iter().map(|r| r.sound.as_str()));
}

pub const DROPS: usize = 250;
const DROP_SECONDS: f32 = 0.5;

/// Where a raindrop is, from the center of the picture, and its speed in pixels per second.
/// Follows from the time alone, so nothing needs to be kept between frames.
pub fn drop(index: usize, time: f32) -> (Vec2, Vec2) {
    let fall = time / DROP_SECONDS + index as f32 / DROPS as f32;
    let random = |salt: u32| scramble(index as u32, fall as u32, salt);
    let speed = vec2(-400.0 + 200.0 * random(1), 700.0 + 800.0 * random(2));
    let from = vec2(-326.0 + 652.0 * random(3), SKY);
    return (from + speed * fall.fract() * DROP_SECONDS, speed);
}

/// A number from 0 to 1 that looks random but is always the same for the same input.
fn scramble(a: u32, b: u32, c: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    return (x ^ (x >> 15)) as f32 / u32::MAX as f32;
}
