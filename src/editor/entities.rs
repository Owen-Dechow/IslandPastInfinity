//! Entities (people, enemies, chests, save points, doors and objects): adding them to a level and setting them up.

use super::{
    level::{CELL, Sprites, cell_at, reach},
    select::Thing,
    steps::{self, Part, next},
};
use crate::data::{
    AnimationSet, Direction, Door, DoorLoad, EnemyMovementKind, EnemyType, Entity, GameData, Level, LevelId,
    Node, Npc, NpcMovement, Object, Point, Rect,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const MAX_TEXT: usize = 200;

/// The settings that all enemies of a type share, by the name of the type.
pub type Types = BTreeMap<String, EnemyType>;

/// What the settings are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    /// By its place in the level's list.
    Entity(usize),
    /// A type of enemy and not one in the level, by its place in `Types`.
    Type(usize),
    /// The level itself.
    Level,
}

/// What the entities of all levels need to know about each other.
pub struct Around<'a> {
    pub data: &'a GameData,
    /// Every door there is, also in other levels. Without a name it is the start of the level.
    pub doors: Vec<(LevelId, String)>,
    /// Ids that a new chest cannot have.
    pub chests: BTreeSet<i32>,
    /// Every checkpoint that somebody can reach.
    pub checkpoints: Vec<String>,
}

impl Around<'_> {
    pub fn start(&self, level: LevelId) -> Point {
        self.data.levels[&level].player_start
    }
}

/// Something about an entity that can be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    Name,
    Moves,
    Speed,
    Chase,
    Life,
    Gold,
    MostFriends,
    Friend(String),
    Talk,
    /// Opens the window with the steps.
    Steps,
    Escape,
    /// Makes a new type of enemy.
    Copy,
    Remove,
    /// A line in the window with the steps, which selects this step.
    Step(usize),
    AddStep,
    CloseSteps,
    /// One of the things that the selected step can do.
    Kind(usize),
    Part(usize, Part),
    Appears,
    Leaves,
    /// Gold, an item or a badge, for a chest.
    Holds,
    LeadsTo,
    Opening,
    Locked,
    LockedText,
    CameraMode,
    CameraEdge,
    /// Puts a camera that stays still where the editor looks.
    CameraHere,
    Darkness,
    /// Goes to another level.
    Open(LevelId),
    NewLevel,
}

impl Field {
    /// Typed on the keyboard. The others go to the next choice with every click.
    pub fn typed(&self) -> bool {
        use Field::*;
        match self {
            Part(_, part) => part.typed(),
            _ => self.is_number() || matches!(self, Name | LockedText | NewLevel),
        }
    }

    pub fn is_number(&self) -> bool {
        use Field::*;
        match self {
            Part(_, part) => part.is_number(),
            _ => matches!(self, Speed | Chase | Life | Gold | MostFriends | Escape | Darkness),
        }
    }

    /// Does something, instead of changing a value.
    pub fn is_button(&self) -> bool {
        use Field::*;
        matches!(
            self,
            AddStep
                | CloseSteps
                | Copy
                | Steps
                | CameraHere
                | Open(_)
                | NewLevel
                | Part(_, steps::Part::AddElse)
        )
    }

    pub fn removes(&self) -> bool {
        matches!(self, Self::Remove | Self::Part(_, Part::Remove))
    }

    pub fn label(&self) -> String {
        match self {
            Field::Name => "Name".into(),
            Field::Moves => "Moves".into(),
            Field::Speed => "Speed".into(),
            Field::Chase => "Chases from".into(),
            Field::Life => "Life".into(),
            Field::Gold => "Gold".into(),
            Field::MostFriends => "Most friends".into(),
            Field::Friend(name) => name.clone(),
            Field::Talk => "Talk".into(),
            Field::Steps => "Change".into(),
            Field::Escape => "Can flee %".into(),
            Field::Copy => "Make a new type".into(),
            Field::Remove => "Remove".into(),
            Field::Step(index) => format!("{}.", index + 1),
            Field::AddStep => "Add a step".into(),
            Field::CloseSteps => "Close".into(),
            Field::Part(_, part) => part.label(),
            Field::Appears => "Comes".into(),
            Field::Leaves => "Leaves".into(),
            Field::Holds => "Holds".into(),
            Field::LeadsTo => "To".into(),
            Field::Opening => "Step out".into(),
            Field::Kind(kind) => steps::kind_name(*kind).into(),
            Field::Locked => "Locked".into(),
            Field::LockedText => "Says".into(),
            Field::CameraMode => "Camera".into(),
            Field::CameraEdge => "At the edge".into(),
            Field::CameraHere => "Put the camera here".into(),
            Field::Darkness => "Darkness %".into(),
            Field::Open(level) => format!("Go to {level}"),
            Field::NewLevel => "Make a new level".into(),
        }
    }
}

// ---------- how they look ----------

/// The picture of an entity and the area it covers around its position. Some doors have no picture.
type Look<'a> = (Option<&'a str>, Rect);

fn centered<'a>(sprite: &'a str, sprites: &Sprites) -> Look<'a> {
    let [_, _, w, h] = sprites[sprite].rect;
    return (Some(sprite), [-w / 2.0, -h / 2.0, w, h]);
}

fn someone<'a>(animations: &AnimationSet, data: &'a GameData) -> Look<'a> {
    centered(&data.animations[&animations.idle_down].frames[0], &data.sprites)
}

fn door_look<'a>(door: &'a Door, sprites: &Sprites) -> Look<'a> {
    let Some(sprite) = &door.sprite else { return (None, door.collider) };
    let [_, _, w, h] = sprites[sprite].rect;
    let [x, y] = door.corner([w, h]);
    return (Some(sprite), [x - door.position[0], y - door.position[1], w, h]);
}

impl Entity {
    pub fn look<'a>(&'a self, data: &'a GameData, types: &Types) -> Look<'a> {
        match self {
            Self::Npc(npc) => someone(&npc.animations, data),
            Self::Enemy(enemy) => someone(&types[&enemy.name].animations, data),
            Self::Chest(chest) => centered(&chest.closed_sprite, &data.sprites),
            Self::SavePoint(point) => centered(&point.sprite, &data.sprites),
            Self::Door(door) => door_look(door, &data.sprites),
            Self::Object(object) => centered(&object.frames[0], &data.sprites),
        }
    }

    /// The area that it covers in the level.
    pub fn area(&self, data: &GameData, types: &Types) -> Rect {
        let ([x, y], (_, [left, top, w, h])) = (self.position(), self.look(data, types));
        return [x + left, y + top, w, h];
    }

    /// Where it blocks the way in the level. Most small things do not.
    pub fn blocks(&self, types: &Types) -> Option<Rect> {
        let [x, y, w, h] = match self {
            Self::Npc(npc) => npc.collider,
            Self::Enemy(enemy) => types[&enemy.name].collider,
            _ => self.solid()?,
        };
        let [left, top] = self.position();
        return Some([left + x, top + y, w, h]);
    }

    pub fn name(&self) -> String {
        match self {
            Self::Npc(npc) => npc.name.clone(),
            Self::Enemy(enemy) => enemy.name.clone(),
            Self::Chest(_) => "Chest".into(),
            Self::SavePoint(_) => "Save point".into(),
            Self::Door(door) if !door.tag.is_empty() => door.tag.clone(),
            Self::Door(door) if door.sprite.is_none() => "Door you cannot see".into(),
            Self::Door(_) => "Door".into(),
            Self::Object(object) => object.name.clone(),
        }
    }

    pub fn position_mut(&mut self) -> &mut Point {
        match self {
            Self::Npc(e) => &mut e.position,
            Self::Enemy(e) => &mut e.position,
            Self::Chest(e) => &mut e.position,
            Self::SavePoint(e) => &mut e.position,
            Self::Door(e) => &mut e.position,
            Self::Object(e) => &mut e.position,
        }
    }

    /// People and enemies can stand anywhere. Objects fill whole tiles, and the rest is in the middle of one.
    pub fn settle(&self, at: Point, sprites: &Sprites) -> Point {
        match self {
            Self::Npc(_) | Self::Enemy(_) => at.map(f32::round),
            Self::Object(object) => {
                let cell = CELL as f32;
                let (half, up) = object_middle(object, sprites);
                let left = ((at[0] - half) / cell).round() * cell;
                let bottom = ((at[1] + up) / cell).round() * cell;
                return [left + half, bottom - up];
            }
            _ => cell_at(at).map(|c| (c * CELL + CELL / 2) as f32),
        }
    }

    /// Where it goes with a click here. Objects have their lowest tile at the mouse.
    pub fn placed(&self, at: Point, sprites: &Sprites) -> Point {
        let up = match self {
            Self::Object(object) => object_middle(object, sprites).1 - CELL as f32 / 2.0,
            _ => 0.0,
        };
        return self.settle([at[0], at[1] - up], sprites);
    }
}

/// How far the position of an object is from the left edge of its tiles, and from the lower one.
fn object_middle(object: &Object, sprites: &Sprites) -> (f32, f32) {
    let [_, _, w, h] = sprites[&object.frames[0]].rect;
    // Statues are a little wider than their one tile.
    let tiles = (w as i32 / CELL).max(1);
    return ((tiles * CELL) as f32 / 2.0, (h / 2.0).floor());
}

/// The entity under a point. The lowest one on the screen is in front.
/// With `whole` turned off, objects count only where they stand, so another one fits behind them.
pub fn at(level: &Level, data: &GameData, types: &Types, [px, py]: Point, whole: bool) -> Option<usize> {
    let areas = level.entities.iter().enumerate().map(|(i, entity)| {
        let [x, y, w, h] = entity.area(data, types);
        let hidden =
            if !whole && matches!(entity, Entity::Object(_)) { (h - CELL as f32).max(0.0) } else { 0.0 };
        return (i, [x, y + hidden, w, h - hidden]);
    });
    let under = areas.filter(|(_, [x, y, w, h])| (*x..x + w).contains(&px) && (*y..y + h).contains(&py));
    return under.max_by(|(_, a), (_, b)| (a[1] + a[3]).total_cmp(&(b[1] + b[3]))).map(|(i, _)| i);
}

// ---------- adding and removing ----------

/// The name itself, or with the first number that makes it a new one.
fn free_name(name: &str, taken: &HashSet<&str>) -> String {
    let numbered = (2..).map(|n| format!("{name} {n}"));
    return std::iter::once(name.to_string())
        .chain(numbered)
        .find(|n| !taken.contains(n.as_str()))
        .expect("no end");
}

pub fn add(level: &mut Level, template: &Entity, at: Point, here: LevelId, around: &Around) -> Id {
    let mut new = template.clone();
    match &mut new {
        // The game finds people by their name.
        Entity::Npc(npc) => npc.name = free_name(&npc.name, &level.npcs().map(|n| n.name.as_str()).collect()),
        Entity::Chest(chest) => {
            chest.id = (1..).find(|id| !around.chests.contains(id)).expect("no end");
        }
        Entity::Door(door) => {
            door.tag = free_name("Door", &level.doors().map(|d| d.tag.as_str()).collect());
            // Leads back to itself until it is told where to go.
            (door.to_level, door.to_door) = (here, door.tag.clone());
        }
        Entity::Object(_) => reach(level, cell_at(at)),
        Entity::Enemy(_) | Entity::SavePoint(_) => {}
    }
    *new.position_mut() = new.placed(at, &around.data.sprites);
    level.entities.push(new);
    return Id::Entity(level.entities.len() - 1);
}

pub fn entity(level: &Level, id: Id) -> Option<&Entity> {
    if let Id::Entity(i) = id { level.entities.get(i) } else { None }
}

/// The person with this place in the list of entities.
pub fn npc_mut(level: &mut Level, index: usize) -> Option<&mut Npc> {
    if let Some(Entity::Npc(npc)) = level.entities.get_mut(index) { Some(npc) } else { None }
}

/// The type of an enemy, or the type itself.
pub fn type_name(level: &Level, types: &Types, id: Id) -> Option<String> {
    match (id, entity(level, id)) {
        (_, Some(Entity::Enemy(enemy))) => Some(enemy.name.clone()),
        (Id::Type(i), _) => types.keys().nth(i).cloned(),
        _ => None,
    }
}

/// Makes a type that starts out the same. Returns its name.
pub fn copy_type(types: &mut Types, name: &str) -> Option<String> {
    let copy = types.get(name)?.clone();
    let new = free_name(name, &types.keys().map(String::as_str).collect());
    types.insert(new.clone(), EnemyType { edited: true, ..copy });
    return Some(new);
}

// ---------- setting up ----------

/// "FacePlayer" becomes "face player".
fn words(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    return out;
}

/// "green_man_188964" becomes "green man 188964".
fn plain(name: &str) -> String {
    name.replace('_', " ")
}

pub fn title(level: &Level, types: &Types, id: Id) -> String {
    if let Some(name) = type_name(level, types, id) {
        return format!("Every {name}");
    }
    return match (id, entity(level, id)) {
        (Id::Level, _) => format!("Level {}", level.name),
        (_, Some(Entity::Npc(_))) => "Person".into(),
        (_, Some(Entity::Door(_))) => "Door".into(),
        (_, Some(entity)) => entity.name(),
        _ => String::new(),
    };
}

/// Where a door leads, in words.
pub fn goal(door: &Door) -> String {
    match door.to_door.as_str() {
        "" => format!("{}, the start", door.to_level),
        to_door => format!("{}, {to_door}", door.to_level),
    }
}

/// Everything that can be changed about an entity, with what it is now.
pub fn fields(level: &Level, types: &Types, id: Id, data: &GameData) -> Vec<(Field, String)> {
    let checkpoint = |c: &Option<String>, none: &str| {
        c.as_ref().map_or(none.to_string(), |c| format!("after {}", c.to_lowercase()))
    };
    let mut all = match (id, entity(level, id)) {
        (Id::Entity(_), None) => return Vec::new(),
        (_, Some(Entity::Npc(npc))) => {
            let mut all = vec![
                (Field::Name, npc.name.clone()),
                (Field::Moves, words(&format!("{:?}", npc.movement))),
                (Field::Appears, checkpoint(&npc.appears_after, "always there")),
                (Field::Leaves, checkpoint(&npc.gone_after, "never")),
            ];
            let own = !npc.steps.is_empty();
            all.push((Field::Talk, if own { "own steps".into() } else { plain(&npc.dialogue) }));
            let count = if own { npc.steps.len() } else { data.dialogue[&npc.dialogue].len() };
            all.push((Field::Steps, if count == 1 { "1 step".into() } else { format!("{count} steps") }));
            all
        }
        (_, Some(Entity::Enemy(_))) | (Id::Type(_), _) => {
            let Some(kind) = type_name(level, types, id).and_then(|n| types.get(&n)) else {
                return Vec::new();
            };
            let mut all = vec![
                (Field::Name, kind.unit.title.clone()),
                (Field::Life, kind.unit.life.to_string()),
                (Field::Gold, kind.unit.gold.to_string()),
                (Field::Escape, kind.unit.escape_percent.to_string()),
                (Field::Moves, words(&format!("{:?}", kind.movement.kind))),
                (Field::Speed, kind.movement.speed.to_string()),
                (Field::Chase, kind.movement.chase_radius.to_string()),
                (Field::MostFriends, kind.max_cohorts.to_string()),
            ];
            all.extend(types.keys().map(|name| {
                let fights = if kind.cohorts.contains(name) { "helps" } else { "no help" };
                return (Field::Friend(name.clone()), fights.into());
            }));
            all.push((Field::Copy, String::new()));
            all
        }
        (_, Some(Entity::Chest(chest))) => match (&chest.badge, &chest.item) {
            (Some(badge), _) => vec![(Field::Holds, steps::badge_text(data, badge))],
            (None, Some(item)) => vec![(Field::Holds, data.items[item].title.clone())],
            (None, None) => vec![(Field::Holds, "gold".into()), (Field::Gold, chest.gold.to_string())],
        },
        (_, Some(Entity::SavePoint(_) | Entity::Object(_))) => Vec::new(),
        (_, Some(Entity::Door(door))) => {
            let locked = door.load == DoorLoad::NoEnter;
            let mut all = vec![
                (Field::Name, door.tag.clone()),
                (Field::Locked, if locked { "yes" } else { "no" }.into()),
            ];
            if locked {
                all.push((Field::LockedText, door.blocked_text.clone()));
            } else {
                all.push((Field::LeadsTo, goal(door)));
            }
            all.push((Field::Opening, words(&format!("{:?}", door.opening))));
            all
        }
        (Id::Level, _) => {
            let camera = &level.camera;
            let mode = if camera.follow_player { "follows the player" } else { "stays still" };
            let mut all = vec![(Field::CameraMode, mode.into())];
            if camera.follow_player {
                let edge = if camera.stays_inside { "stops" } else { "goes on" };
                all.push((Field::CameraEdge, edge.into()));
            } else {
                all.push((Field::CameraHere, String::new()));
            }
            all.push((Field::Darkness, (level.darkness * 100.0).round().to_string()));

            all.push((Field::NewLevel, String::new()));
            let others = data.levels.keys().filter(|id| **id != LevelId::new(&level.name));
            all.extend(others.map(|id| (Field::Open(*id), String::new())));

            all
        }
    };
    if matches!(id, Id::Entity(_)) {
        all.insert(0, (Field::Remove, "this one".into()));
    }

    return all;
}

/// The lines of the window with the steps of a person, and the settings of the selected step.
pub type Rows = Vec<(Field, String)>;

pub fn step_rows(level: &Level, person: usize, selected: usize, data: &GameData) -> (Rows, Rows) {
    let Some(Entity::Npc(npc)) = level.entities.get(person) else { return Default::default() };
    let list = (0..npc.steps.len()).map(|i| (Field::Step(i), steps::summary(&npc.steps, i, data))).collect();
    let parts = steps::parts(&npc.steps, selected, data);
    return (list, parts.into_iter().map(|(part, value)| (Field::Part(selected, part), value)).collect());
}

/// Gives a person their own copy of the dialogue from Unity. Returns whether there was anything to do.
pub fn own_steps(level: &mut Level, person: usize, data: &GameData) -> bool {
    match npc_mut(level, person) {
        Some(npc) if npc.steps.is_empty() => {
            npc.steps = data.dialogue[&npc.dialogue].clone();
            true
        }
        _ => false,
    }
}

/// Goes to the next choice, or the one before.
pub fn turn(level: &mut Level, types: &mut Types, id: Id, field: &Field, forward: bool, around: &Around) {
    let data = around.data;
    if let (Id::Entity(i), Field::Part(step, part)) = (id, field) {
        let Some(mut own) = npc_mut(level, i).map(|n| std::mem::take(&mut n.steps)) else { return };
        if *step < own.len() {
            steps::turn(&mut own, level, *step, *part, forward, around);
        }
        npc_mut(level, i).expect("it was there").steps = own;
        return;
    }
    let with_none = |names: Vec<String>| -> Vec<Option<String>> {
        std::iter::once(None).chain(names.into_iter().map(Some)).collect()
    };
    let checkpoints = || with_none(around.checkpoints.clone());
    if let Some(name) = type_name(level, types, id) {
        let Some(enemy) = types.get_mut(&name) else { return };
        enemy.edited = true;
        match field {
            Field::Moves => {
                use EnemyMovementKind::*;
                let all = [None, Random, RegularPolygon, FigureEight];
                enemy.movement.kind = next(&all, &enemy.movement.kind, forward);
            }
            Field::Friend(name) => {
                if enemy.cohorts.contains(name) {
                    enemy.cohorts.retain(|c| c != name);
                } else {
                    enemy.cohorts.push(name.clone());
                    enemy.max_cohorts = enemy.max_cohorts.max(1);
                }
            }
            _ => {}
        }
        return;
    }
    let Id::Entity(index) = id else {
        match field {
            Field::CameraMode => level.camera.follow_player = !level.camera.follow_player,
            Field::CameraEdge => level.camera.stays_inside = !level.camera.stays_inside,
            _ => {}
        }
        return;
    };
    match level.entities.get_mut(index) {
        Some(Entity::Npc(npc)) => match field {
            Field::Moves => {
                use NpcMovement::*;
                let all = [FacePlayer, FaceDown, FaceUp, FaceLeft, FaceRight, XOnly, YOnly, XAndY];
                npc.movement = next(&all, &npc.movement, forward);
            }
            Field::Talk => {
                let mut trees: Vec<String> = data.dialogue.keys().cloned().collect();
                trees.sort();
                let now = npc.steps.is_empty().then(|| npc.dialogue.clone());
                match next(&with_none(trees), &now, forward) {
                    Some(tree) => (npc.dialogue, npc.steps) = (tree, Vec::new()),
                    None => npc.steps = vec![Node::Say { text: "Hello.".into(), next: None }],
                }
            }
            Field::Appears => npc.appears_after = next(&checkpoints(), &npc.appears_after, forward),
            Field::Leaves => npc.gone_after = next(&checkpoints(), &npc.gone_after, forward),
            _ => {}
        },
        Some(Entity::Door(door)) => match field {
            Field::Opening => {
                use Direction::*;
                door.opening = next(&[Down, Left, Up, Right], &door.opening, forward);
            }
            Field::LeadsTo => {
                let now = (door.to_level, door.to_door.clone());
                (door.to_level, door.to_door) = next(&around.doors, &now, forward);
            }
            Field::Locked if door.load == DoorLoad::NoEnter => door.load = DoorLoad::DoorToDoor,
            Field::Locked => {
                door.load = DoorLoad::NoEnter;
                if door.blocked_text.is_empty() {
                    door.blocked_text = "It is locked.".into();
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// Everything that can be picked for a setting, and what is picked now. Empty for settings without such a list.
pub fn things(level: &Level, id: Id, field: &Field, data: &GameData) -> (Vec<Thing>, Option<Thing>) {
    let nothing = (Vec::new(), None);
    let Id::Entity(index) = id else { return nothing };
    return match (level.entities.get(index), field) {
        (Some(Entity::Chest(chest)), Field::Holds) => {
            let mut all = vec![Thing::Gold];
            all.extend(Thing::items(data));
            all.extend(Thing::badges(data));
            let badge = chest.badge.clone().map(Thing::Badge);
            (all, badge.or(chest.item.clone().map(Thing::Item)).or(Some(Thing::Gold)))
        }
        (Some(Entity::Npc(npc)), Field::Part(step, part)) => match npc.steps.get(*step) {
            Some(node) => (steps::things(node, *part, data), steps::picked(node, data)),
            None => nothing,
        },
        _ => nothing,
    };
}

pub fn pick(level: &mut Level, id: Id, field: &Field, thing: Thing) {
    let Id::Entity(index) = id else { return };
    match (level.entities.get_mut(index), field) {
        (Some(Entity::Chest(chest)), Field::Holds) => {
            (chest.item, chest.badge) = match thing {
                Thing::Item(item) => (Some(item), None),
                Thing::Badge(badge) => (None, Some(badge)),
                Thing::Gold | Thing::Spell(_) => (None, None),
            };
        }
        (Some(Entity::Npc(npc)), Field::Part(step, part)) => {
            if let Some(node) = npc.steps.get_mut(*step) {
                steps::pick(node, *part, thing);
            }
        }
        _ => {}
    }
}

/// The other name for a door in this level, for every door that led to the old one.
pub fn repoint(level: &mut Level, to: LevelId, old: &str, new: &str) -> bool {
    let mut found = false;
    for entity in &mut level.entities {
        if let Entity::Door(door) = entity
            && door.to_level == to
            && door.to_door == old
        {
            door.to_door = new.into();
            found = true;
        }
    }
    return found;
}

/// Sets what was typed. Text that makes no sense there changes nothing.
pub fn write(level: &mut Level, types: &mut Types, id: Id, field: &Field, text: &str) {
    let text = text.trim();
    let number = text.parse::<u32>().ok();
    if let Some(name) = type_name(level, types, id) {
        let Some(enemy) = types.get_mut(&name) else { return };
        enemy.edited = true;
        if *field == Field::Name && !text.is_empty() {
            enemy.unit.title = text.into();
        }
        let Some(number) = number else { return };
        match field {
            Field::Life => enemy.unit.life = number.clamp(1, 255) as u8,
            Field::Gold => enemy.unit.gold = number.min(99_999),
            Field::Escape => enemy.unit.escape_percent = number.min(100) as u8,
            Field::Speed => enemy.movement.speed = number.min(500) as f32,
            Field::Chase => enemy.movement.chase_radius = number.min(1000) as f32,
            Field::MostFriends => enemy.max_cohorts = number.min(9),
            _ => {}
        }
        return;
    }
    let Id::Entity(index) = id else {
        if *field == Field::Darkness {
            level.darkness = number.map_or(level.darkness, |n| n.min(95) as f32 / 100.0);
        }
        return;
    };
    let taken: Vec<String> = level
        .entities
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .filter_map(|(_, entity)| match (entity, level.entities.get(index)?) {
            (Entity::Npc(npc), Entity::Npc(_)) => Some(npc.name.clone()),
            (Entity::Door(door), Entity::Door(_)) => Some(door.tag.clone()),
            _ => None,
        })
        .collect();
    let new_name = || free_name(text, &taken.iter().map(String::as_str).collect());
    match (level.entities.get_mut(index), field) {
        (Some(Entity::Npc(npc)), Field::Name) if !text.is_empty() => npc.name = new_name(),
        (Some(Entity::Npc(npc)), Field::Part(step, part)) => {
            steps::write(&mut npc.steps, *step, *part, text);
        }
        (Some(Entity::Door(door)), Field::Name) if !text.is_empty() => {
            let name = new_name();
            let old = std::mem::replace(&mut door.tag, name.clone());
            repoint(level, LevelId::new(&level.name), &old, &name);
        }
        (Some(Entity::Door(door)), Field::LockedText) if !text.is_empty() => door.blocked_text = text.into(),
        (Some(Entity::Chest(chest)), Field::Gold) => {
            chest.gold = number.map_or(chest.gold, |n| n.min(99_999));
        }
        _ => {}
    }
}

/// Text while it is typed.
#[derive(Debug, Clone)]
pub struct Typed {
    pub id: Id,
    pub field: Field,
    pub text: String,
    pub before: String,
}

impl Typed {
    pub fn push(&mut self, letters: &str) {
        // Only steps have numbers with these.
        let signs = matches!(self.field, Field::Part(..));
        let fits = |c: &char| {
            !c.is_control() && (!self.field.is_number() || c.is_ascii_digit() || (signs && "-.".contains(*c)))
        };
        let room = MAX_TEXT.saturating_sub(self.text.chars().count());
        self.text.extend(letters.chars().filter(fits).take(room));
    }
}
