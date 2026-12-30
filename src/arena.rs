//! What a battle looks like at this moment. `fight.rs` changes it and `render.rs` and `ui_draw.rs` draw it.
//! Positions are in pixels of art from the center of the picture.

use crate::{
    animation::Animator,
    battle::max_life,
    data::{AnimationSet, Direction, GameData, Level, Tile, Unit},
};
use macroquad::{
    math::{Vec2, vec2},
    rand::gen_range,
};
use std::collections::HashMap;

const WALL_ROWS: usize = 4;
const BAR_SPEED: f32 = 6.0;
/// How quickly fighters move to where they lean.
const LEAN_SPEED: f32 = 10.0;
const FLASH_SECONDS: f32 = 0.15;
const SPARK_SECONDS: f32 = 0.4;
const POPUP_SECONDS: f32 = 0.9;
const GRAVITY: f32 = 260.0;
/// Fighters run in from this far away.
const ENTRANCE: f32 = 105.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Players,
    Enemies,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Players => Self::Enemies,
            Self::Enemies => Self::Players,
        }
    }

    /// 1 for whoever looks right.
    pub fn forward(self) -> f32 {
        match self {
            Self::Players => 1.0,
            Self::Enemies => -1.0,
        }
    }
}

pub struct Fighter {
    pub side: Side,
    pub unit: Unit,
    /// Defense badges count double until this fighter's next turn.
    pub on_defense: bool,
    /// Attack badges count double in the next attack.
    pub charged: bool,
    /// Between the feet, when standing still.
    pub feet: Vec2,
    pub offset: Vec2,
    /// Where `offset` is heading.
    pub lean: Vec2,
    pub height: f32,
    pub alpha: f32,
    /// Seconds left of the white flash after a hit.
    pub flash: f32,
    /// Life as shown, which follows the real value smoothly. 0 to 1.
    pub bar: f32,
    /// How much life fills the bar. Enemies start with a full one, whatever their badges allow.
    full: u8,
    animator: Animator,
    animations: Option<&'static AnimationSet>,
}

impl Fighter {
    /// The current sprite, and whether to mirror it.
    pub fn sprite(&self, data: &'static GameData) -> (&str, bool) {
        match self.animations {
            Some(set) => self.animator.sprite(set, &data.animations),
            None => (&self.unit.sprite, self.side == Side::Enemies),
        }
    }

    pub fn chest(&self) -> Vec2 {
        self.feet + self.offset - vec2(0.0, self.height * 0.4)
    }

    pub fn head(&self) -> Vec2 {
        self.feet + self.offset - vec2(0.0, self.height)
    }
}

/// A badge on its way to the target. Items and spells are balls of light.
pub struct Shot {
    pub sprite: Option<&'static str>,
    pub position: Vec2,
    /// Where it will hit.
    pub landing: Vec2,
    /// Twice as strong, after defending.
    pub charged: bool,
    /// How far the ring has closed, from 0 to 1, if the player can do something.
    pub ring: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Hurt,
    Heal,
    Great,
    Plain,
}

pub struct Popup {
    pub text: String,
    pub from: Vec2,
    pub tone: Tone,
    age: f32,
}

impl Popup {
    pub fn position(&self) -> Vec2 {
        self.from - vec2(0.0, 10.0 * (1.0 - (1.0 - self.age / POPUP_SECONDS).powi(3)))
    }

    pub fn alpha(&self) -> f32 {
        ((POPUP_SECONDS - self.age) * 4.0).clamp(0.0, 1.0)
    }
}

pub struct Spark {
    pub position: Vec2,
    velocity: Vec2,
    age: f32,
}

impl Spark {
    pub fn alpha(&self) -> f32 {
        1.0 - self.age / SPARK_SECONDS
    }
}

pub struct Arena {
    /// Tiles for the ground and for what is behind it, taken from the level.
    pub ground: Option<&'static Tile>,
    /// From the ground up.
    pub back: Vec<&'static Tile>,
    /// How black the picture is, up to 1. Covers the level at first, then the stage.
    pub dark: f32,
    /// The stage shows instead of the level.
    pub open: bool,
    /// Players first, then enemies.
    pub fighters: Vec<Fighter>,
    /// Whose turn it is.
    pub acting: Option<usize>,
    /// Who the player is about to pick.
    pub aimed: Option<usize>,
    /// What is happening, in a line that goes away by itself.
    pub caption: String,
    pub hint: bool,
    pub shot: Option<Shot>,
    /// Defense badges held up against a shot, and where.
    pub shields: Vec<(&'static str, Vec2)>,
    pub popups: Vec<Popup>,
    pub sparks: Vec<Spark>,
}

impl Arena {
    pub fn new(
        data: &'static GameData,
        level: &'static Level,
        ground_at: Vec2,
        players: Vec<Unit>,
        enemies: Vec<Unit>,
    ) -> Self {
        let line_up = |side: Side, units: Vec<Unit>| {
            let count = units.len();
            return units.into_iter().enumerate().map(move |(i, unit)| {
                let foe = data.enemies.values().find(|e| e.unit.sprite == unit.sprite);
                let animations = match side {
                    Side::Enemies => foe.map(|e| &e.animations),
                    // Companions have no walking sprites of their own yet.
                    Side::Players => (i == 0).then_some(&data.game.player.animations),
                };
                let entrance = vec2(-side.forward() * ENTRANCE, 0.0);
                return Fighter {
                    side,
                    on_defense: false,
                    charged: false,
                    feet: place(side, i, count),
                    offset: entrance,
                    lean: Vec2::ZERO,
                    height: data.sprites[&unit.sprite].rect[3],
                    alpha: 1.0,
                    flash: 0.0,
                    bar: 1.0,
                    full: if side == Side::Players { max_life(data, &unit) } else { unit.life },
                    animator: Animator::new(if side == Side::Players {
                        Direction::Right
                    } else {
                        Direction::Left
                    }),
                    animations,
                    unit,
                };
            });
        };
        let fighters = line_up(Side::Players, players).chain(line_up(Side::Enemies, enemies)).collect();
        return Self {
            ground: tile_under(level, ground_at / data.game.cell),
            back: wall(level),
            dark: 0.0,
            open: false,
            fighters,
            acting: None,
            aimed: None,
            caption: String::new(),
            hint: true,
            shot: None,
            shields: Vec::new(),
            popups: Vec::new(),
            sparks: Vec::new(),
        };
    }

    pub fn update(&mut self, dt: f32) {
        for sparks in &mut self.sparks {
            sparks.age += dt;
            sparks.velocity.y += GRAVITY * dt;
            sparks.position += sparks.velocity * dt;
        }
        self.sparks.retain(|s| s.age < SPARK_SECONDS);
        self.popups.iter_mut().for_each(|p| p.age += dt);
        self.popups.retain(|p| p.age < POPUP_SECONDS);
        if !self.open {
            return;
        }
        for fighter in &mut self.fighters {
            let real = f32::from(fighter.unit.life) / f32::from(fighter.full.max(1));
            fighter.bar += (real.min(1.0) - fighter.bar) * (dt * BAR_SPEED).min(1.0);
            fighter.flash = (fighter.flash - dt).max(0.0);
            let step = (fighter.lean - fighter.offset) * (dt * LEAN_SPEED).min(1.0);
            fighter.offset += step;
            let walking = step.length() > 12.0 * dt && step.x * fighter.side.forward() > 0.0;
            fighter.animator.update(if walking { step } else { Vec2::ZERO }, 1.5, dt);
        }
    }

    /// Someone changed their badges, so their life bar can be another length.
    pub fn change_badges(&mut self, index: usize, data: &'static GameData, unit: Unit) {
        self.fighters[index].full = max_life(data, &unit);
        self.fighters[index].unit = unit;
    }

    pub fn side(&self, side: Side) -> impl Iterator<Item = &Fighter> {
        self.fighters.iter().filter(move |f| f.side == side)
    }

    /// Indexes of everyone on this side who can still fight.
    pub fn alive(&self, side: Side) -> Vec<usize> {
        let all = self.fighters.iter().enumerate();
        return all.filter(|(_, f)| f.side == side && f.unit.life > 0).map(|(i, _)| i).collect();
    }

    pub fn popup(&mut self, text: impl Into<String>, from: Vec2, tone: Tone) {
        self.popups.push(Popup { text: text.into(), from, tone, age: 0.0 });
    }

    /// Knocks a fighter back a little and lets sparks fly.
    pub fn hit(&mut self, target: usize, at: Vec2, sparks: usize) {
        let fighter = &mut self.fighters[target];
        fighter.offset.x -= fighter.side.forward() * 6.0;
        fighter.flash = FLASH_SECONDS;
        self.spark(at, sparks);
    }

    pub fn spark(&mut self, at: Vec2, count: usize) {
        self.sparks.extend((0..count).map(|_| Spark {
            position: at,
            velocity: vec2(gen_range(-75.0, 75.0), gen_range(-115.0, 15.0)),
            age: gen_range(0.0, SPARK_SECONDS / 2.0),
        }));
    }
}

/// Where someone stands. Groups spread out over two rows.
fn place(side: Side, index: usize, count: usize) -> Vec2 {
    let spots: &[(f32, f32)] = match (side, count) {
        (_, 1) => &[(34.0, 14.0)],
        (Side::Players, 2) => &[(28.0, 2.0), (54.0, 16.0)],
        (Side::Players, _) => &[(24.0, 0.0), (52.0, 2.0), (38.0, 18.0), (66.0, 18.0)],
        (Side::Enemies, 2) => &[(28.0, 0.0), (58.0, 14.0)],
        (Side::Enemies, 3) => &[(24.0, -2.0), (66.0, -2.0), (45.0, 15.0)],
        (Side::Enemies, _) => &[(18.0, -11.0), (43.0, -13.0), (68.0, -11.0), (30.0, 15.0), (56.0, 15.0)],
    };
    let (x, y) = spots[index % spots.len()];
    return vec2(-side.forward() * x, y + 5.0);
}

/// The highest visible tile in this cell.
fn tile_under(level: &'static Level, cell: Vec2) -> Option<&'static Tile> {
    let cell = [cell.x.floor() as i32, cell.y.floor() as i32];
    return [&level.layers.wall, &level.layers.background].into_iter().find_map(|layer| {
        let here = layer.cells.iter().rev().filter(|[x, y, _]| [*x, *y] == cell);
        return here.map(|[_, _, tile]| &layer.tiles[*tile as usize]).find(|tile| tile.visible());
    });
}

/// A strip of the level's wall, from the ground up: the wall's most common tile and what is above it.
fn wall(level: &'static Level) -> Vec<&'static Tile> {
    let mut places: HashMap<&str, Vec<Vec2>> = HashMap::new();
    let layer = &level.layers.wall;
    for [x, y, tile] in layer.cells.iter().filter(|c| layer.tiles[c[2] as usize].visible()) {
        let name = layer.tiles[*tile as usize].frames[0].as_str();
        places.entry(name).or_default().push(vec2(*x as f32, *y as f32));
    }
    let Some((_, cells)) = places.into_iter().max_by_key(|(name, cells)| (cells.len(), *name)) else {
        return Vec::new();
    };
    // The highest one, because above that there is only darkness.
    let top = cells.into_iter().min_by(|a, b| a.y.total_cmp(&b.y)).expect("every tile has a cell");
    return (0..WALL_ROWS).map_while(|up| tile_under(level, top - vec2(0.0, up as f32))).collect();
}
