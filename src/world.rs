//! The level being played: who is in it and how they move.

use crate::{
    animation::Animator,
    arena::Arena,
    battle::limit_badges,
    camera::FollowCamera,
    data::{Direction, Entity, GameData, Level, LevelId},
    dialogue::PLAYER,
    foe::Foe,
    npc::Npc,
    physics::{overlaps, place, rect, slide},
    state::{Save, State},
    weather::Weather,
};
use macroquad::{
    math::{Rect, Vec2, vec2},
    rand::gen_range,
};

/// Walk animations play faster while dashing.
const DASH_ANIMATION_SPEED: f32 = 1.75;
/// How close still counts as touching.
const TOUCH: f32 = 1.0;

/// How the player walks this frame. The default is standing still.
#[derive(Debug, Clone, Copy, Default)]
pub struct Walk {
    /// -1, 0 or 1 on each axis, y down.
    pub direction: Vec2,
    pub dash: bool,
}

/// Something that reacts to being walked into. Holds an index into the level's entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bump {
    Door(usize),
    SavePoint(usize),
    /// Index into `World::foes`.
    Foe(usize),
}

/// Something that reacts to the confirm key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// By name, because NPCs can leave.
    Npc(String),
    /// Index into the level's entities.
    Chest(usize),
}

/// Where the player appears in a level.
#[derive(Debug, Clone)]
pub enum Arrival<'a> {
    At(Vec2),
    /// Steps out of the door with this tag.
    Door(&'a str),
}

struct Shake {
    left: f32,
    seconds: f32,
    /// Farthest offset on each axis.
    intensity: f32,
    decay: bool,
}

pub struct World {
    pub data: &'static GameData,
    pub state: State,
    pub level_id: LevelId,
    pub level: &'static Level,
    pub player: Vec2,
    pub animator: Animator,
    pub npcs: Vec<Npc>,
    pub foes: Vec<Foe>,
    /// The battle going on, if any.
    pub arena: Option<Arena>,
    pub weather: Weather,
    /// Seconds left in which enemies leave the player alone.
    pub grace: f32,
    /// Sound files to play. The main loop plays them and clears this.
    pub sounds: Vec<&'static str>,
    pub camera: FollowCamera,
    shake: Option<Shake>,
    /// Everything that never moves.
    solids: Vec<Rect>,
    /// What the player bumped into and has not stepped away from yet.
    bumped: Vec<Bump>,
}

impl World {
    pub fn new(data: &'static GameData, state: State, id: LevelId, arrival: Arrival) -> Self {
        let level = &data.levels[&id];
        let (player, facing) = match arrival {
            Arrival::At(position) => (position, Direction::Down),
            Arrival::Door(tag) => {
                let door = level.doors().find(|d| d.tag == tag);
                // The editor can take away the door that another one leads to.
                door.map_or((level.player_start.into(), Direction::Down), |door| {
                    (Vec2::from(door.position) + step_out(door.opening), door.opening)
                })
            }
        };

        let mut solids: Vec<Rect> = level.blocks(data.game.cell).map(rect).collect();
        solids.extend(level.entities.iter().filter_map(|e| Some(place(e.solid()?, e.position().into()))));

        let view = vec2(data.game.view_height * 4.0 / 3.0, data.game.view_height);
        let mut world = Self {
            data,
            level_id: id,
            level,
            player,
            animator: Animator::new(facing),
            npcs: Vec::new(),
            foes: level.enemies().map(|e| Foe::new(e, &data.enemies)).collect(),
            arena: None,
            weather: Weather::new(data, level),
            grace: 0.0,
            sounds: Vec::new(),
            camera: FollowCamera::new(&level.camera, level.area(data.game.cell), view, player),
            shake: None,
            solids,
            bumped: Vec::new(),
            state,
        };
        world.npcs = level.npcs().filter(|n| world.belongs(n)).map(Npc::new).collect();
        // A loaded game starts right at the save point, which should not ask to save again.
        world.bumped = world.bumps(world.near()).collect();
        return world;
    }

    /// Starts where the story does, or at the start of the given level.
    pub fn new_game(data: &'static GameData, id: u32, name: &str, level: Option<LevelId>) -> Self {
        let mut state = State::new(data, id);
        state.party[0].title = name.into();
        let start = level.map_or(data.game.start_position, |l| data.levels[&l].player_start);
        return Self::new(data, state, level.unwrap_or(data.game.start_level), Arrival::At(start.into()));
    }

    pub fn load(data: &'static GameData, mut save: Save) -> Self {
        save.state.party.iter_mut().for_each(|unit| limit_badges(data, unit));
        Self::new(data, save.state, save.level, Arrival::At(save.position.into()))
    }

    pub fn enter(&mut self, id: LevelId, arrival: Arrival) {
        *self = Self::new(self.data, self.state.clone(), id, arrival);
    }

    pub fn save(&self) -> Save {
        Save { level: self.level_id, position: self.player.into(), state: self.state.clone() }
    }

    /// Whether the checkpoints reached so far allow this NPC to be here.
    pub fn belongs(&self, npc: &crate::data::Npc) -> bool {
        let reached = |c: &String| self.state.checkpoints.contains(c);
        return npc.appears_after.as_ref().is_none_or(reached)
            && !npc.gone_after.as_ref().is_some_and(reached);
    }

    pub fn npc(&mut self, name: &str) -> Option<&mut Npc> {
        self.npcs.iter_mut().find(|n| n.data.name == name)
    }

    /// Plays an animation on someone until they walk or until it is taken back with None. Enemies go by their type.
    pub fn play_animation(&mut self, name: &str, animation: Option<&'static str>) {
        if name == PLAYER {
            self.animator.play(animation);
        }
        self.npcs.iter_mut().filter(|n| n.data.name == name).for_each(|n| n.animator.play(animation));
        self.foes.iter_mut().filter(|f| f.name == name).for_each(|f| f.animator.play(animation));
    }

    pub fn shake(&mut self, seconds: f32, intensity: f32, decay: bool) {
        self.shake = Some(Shake { left: seconds, seconds, intensity, decay });
    }

    /// Where the shake pushes the camera this frame.
    pub fn shake_offset(&self) -> Vec2 {
        let Some(shake) = &self.shake else { return Vec2::ZERO };
        let strength = if shake.decay { shake.left / shake.seconds } else { 1.0 };
        return vec2(gen_range(-1.0, 1.0), gen_range(-1.0, 1.0)) * shake.intensity * strength;
    }

    /// Moves everyone, or nobody when `walk` is None. Returns what the player just walked into.
    pub fn update(&mut self, walk: Option<Walk>, dt: f32) -> Option<Bump> {
        let bump = match walk {
            Some(walk) => {
                let bump = self.move_player(walk, dt);
                self.move_npcs(dt);
                self.grace = (self.grace - dt).max(0.0);
                if self.grace == 0.0 {
                    self.move_foes(walk.direction != Vec2::ZERO, dt);
                }
                bump.or_else(|| self.touching_foe())
            }
            None => {
                self.animator.update(Vec2::ZERO, 1.0, dt);
                self.npcs.iter_mut().for_each(|n| n.animator.update(Vec2::ZERO, 1.0, dt));
                self.foes.iter_mut().for_each(|f| f.animator.update(Vec2::ZERO, 1.0, dt));
                None
            }
        };
        if let Some(arena) = &mut self.arena {
            arena.update(dt);
        }
        // A shake that belongs to a script goes on.
        if let Some(thunder) = self.weather.update(&mut self.sounds, dt)
            && self.shake.is_none()
        {
            self.shake(thunder.seconds, thunder.shake, true);
        }
        self.camera.update(self.player, dt);
        self.shake = self.shake.take().map(|s| Shake { left: s.left - dt, ..s }).filter(|s| s.left > 0.0);
        return bump;
    }

    fn body(&self) -> Rect {
        place(self.data.game.player.collider, self.player)
    }

    fn move_player(&mut self, walk: Walk, dt: f32) -> Option<Bump> {
        let stats = &self.data.game.player;
        let speed = if walk.dash { stats.dash_speed } else { stats.walk_speed };
        let velocity = walk.direction.normalize_or_zero() * speed;
        let solids: Vec<Rect> = self.solids.iter().copied().chain(self.people()).collect();
        let pushed_into = self.body().offset(velocity * dt);
        self.player += slide(self.body(), velocity * dt, &solids);
        self.animator.update(velocity, if walk.dash { DASH_ANIMATION_SPEED } else { 1.0 }, dt);

        let near: Vec<Bump> = self.bumps(self.near()).collect();
        self.bumped.retain(|b| near.contains(b));
        let bump = self.bumps(pushed_into).find(|b| !self.bumped.contains(b));
        self.bumped.extend(bump);
        return bump;
    }

    fn move_npcs(&mut self, dt: f32) {
        for i in 0..self.npcs.len() {
            let others = self.npcs.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, n)| n.body());
            let others = others.chain(self.foes.iter().map(Foe::body));
            let solids: Vec<Rect> = self.solids.iter().copied().chain(others).chain([self.body()]).collect();
            self.npcs[i].update(self.player, &solids, dt);
        }
    }

    fn move_foes(&mut self, player_moves: bool, dt: f32) {
        for i in 0..self.foes.len() {
            let npcs = self.npcs.iter().map(Npc::body);
            let others = self.foes.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.body());
            let moving = npcs.chain(others).chain([self.body()]);
            let solids: Vec<Rect> = self.solids.iter().copied().chain(moving).collect();
            self.foes[i].update(self.player, player_moves, &solids, dt);
        }
    }

    fn touching_foe(&self) -> Option<Bump> {
        let near = self.near();
        let touching = self.foes.iter().position(|f| overlaps(near, f.body()));
        return touching.filter(|_| self.grace == 0.0).map(Bump::Foe);
    }

    /// Everyone but the player.
    fn people(&self) -> impl Iterator<Item = Rect> {
        self.npcs.iter().map(Npc::body).chain(self.foes.iter().map(Foe::body))
    }

    /// The player's body with a little room around it.
    fn near(&self) -> Rect {
        let b = self.body();
        return Rect::new(b.x - TOUCH, b.y - TOUCH, b.w + 2.0 * TOUCH, b.h + 2.0 * TOUCH);
    }

    fn bumps(&self, area: Rect) -> impl Iterator<Item = Bump> + use<> {
        let level = self.level;
        return level.entities.iter().enumerate().filter_map(move |(i, entity)| {
            let bump = match entity {
                Entity::Door(_) => Bump::Door(i),
                Entity::SavePoint(_) => Bump::SavePoint(i),
                _ => return None,
            };
            let body = place(entity.solid()?, entity.position().into());
            return overlaps(area, body).then_some(bump);
        });
    }

    /// The closest thing the player can talk to or open.
    pub fn target(&self) -> Option<Target> {
        let reach = place(self.data.game.player.interaction, self.player);
        let npcs = self.npcs.iter().map(|n| (n.body(), Target::Npc(n.data.name.clone())));
        let chests = self.level.entities.iter().enumerate().filter_map(|(i, entity)| match entity {
            Entity::Chest(c) if !self.state.opened_chests.contains(&c.id) => {
                Some((place(c.collider, c.position.into()), Target::Chest(i)))
            }
            _ => None,
        });
        let center = self.body().center();
        return npcs
            .chain(chests)
            .filter(|(body, _)| overlaps(reach, *body))
            .min_by(|(a, _), (b, _)| a.center().distance(center).total_cmp(&b.center().distance(center)))
            .map(|(_, target)| target);
    }
}

/// From the center of a door to where someone leaving it stands.
fn step_out(opening: Direction) -> Vec2 {
    match opening {
        Direction::Up => vec2(0.0, -26.0),
        Direction::Down => vec2(0.0, 16.0),
        Direction::Left => vec2(-17.0, -8.0),
        Direction::Right => vec2(17.0, -8.0),
    }
}
