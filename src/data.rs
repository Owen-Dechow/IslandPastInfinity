//! Types for the JSON written by `tools/export_unity.py`. See README.md for the units.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    error::Error,
    fmt, fs,
    path::Path,
    sync::Mutex,
};

pub type Rect = [f32; 4];
pub type Point = [f32; 2];
pub type Color = [f32; 3];
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, Clone)]
pub struct GameData {
    pub game: Game,
    pub levels: BTreeMap<LevelId, Level>,
    pub sprites: HashMap<String, Sprite>,
    pub animations: HashMap<String, Animation>,
    pub enemies: BTreeMap<String, EnemyType>,
    pub dialogue: HashMap<String, Vec<Node>>,
    pub items: HashMap<String, Item>,
    pub magic: HashMap<String, Spell>,
    pub badges: HashMap<String, Badge>,
    /// Length of each sound file in seconds.
    pub sounds: HashMap<String, f32>,
}

impl GameData {
    pub fn load(assets: &Path) -> Result<Self> {
        Self::load_with(assets, &assets.join("data/levels"))
    }

    fn load_with(assets: &Path, folder: &Path) -> Result<Self> {
        let data = assets.join("data");
        let mut levels = BTreeMap::new();
        for entry in fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let hint =
                "If the level is from an older version, run tools/export_unity.py to bring it up to date.";
            let level: Level = read(&path).map_err(|e| format!("{e}\n{hint}"))?;
            let id = LevelId::new(&level.name);
            if path.file_name().is_none_or(|n| n.to_string_lossy() != id.file()) {
                // Saving it would write to the other file.
                let (path, file) = (path.display(), id.file());
                return Err(format!("{path}: a level with the name \"{id}\" has to be in {file}").into());
            }
            levels.insert(id, level);
        }
        let data = Self {
            game: read(&data.join("game.json"))?,
            levels,
            sprites: read(&data.join("sprites.json"))?,
            animations: read(&data.join("animations.json"))?,
            enemies: read(&folder.with_file_name("enemies.json"))?,
            dialogue: read(&data.join("dialogue.json"))?,
            items: read(&data.join("items.json"))?,
            magic: read(&data.join("magic.json"))?,
            badges: read(&data.join("badges.json"))?,
            sounds: read(&data.join("sounds.json"))?,
        };
        data.check()?;
        return Ok(data);
    }

    /// Files of levels can be deleted, so what leads to them may be left over.
    fn check(&self) -> Result<()> {
        let known = |id: LevelId, place: &str| match self.levels.contains_key(&id) {
            true => Ok(()),
            false => Err(format!("{place} leads to the level \"{id}\", which does not exist")),
        };
        let steps = |tree: &[Node], place: &str| {
            tree.iter().try_for_each(|node| match node {
                Node::ChangeScene { level, .. } => known(*level, place),
                Node::GiveItem { item, .. } | Node::TakeItem { item, .. } | Node::HasItem { item, .. }
                    if !self.items.contains_key(item) =>
                {
                    Err(format!("{place} uses the item \"{item}\", which does not exist"))
                }
                Node::GiveBadge { badge, .. } if !self.badges.contains_key(badge) => {
                    Err(format!("{place} uses the badge \"{badge}\", which does not exist"))
                }
                Node::GivePower { power, .. } | Node::HasPower { power, .. }
                    if self.power_title(power).is_none() =>
                {
                    Err(format!("{place} uses the power \"{power}\", which does not exist"))
                }
                _ => Ok(()),
            })
        };
        known(self.game.start_level, "the start of the game")?;
        for (name, tree) in &self.dialogue {
            steps(tree, &format!("the dialogue {name}"))?;
        }
        for (id, level) in &self.levels {
            for entity in &level.entities {
                match entity {
                    Entity::Door(door) => known(door.to_level, &format!("{} in {id}", door.tag))?,
                    Entity::Npc(npc) => steps(&npc.steps, &format!("{} in {id}", npc.name))?,
                    Entity::Chest(Chest { badge: Some(badge), item, id: chest, .. }) => {
                        if !self.badges.contains_key(badge) {
                            return Err(format!(
                                "chest {chest} in {id} holds the badge \"{badge}\", which does not exist"
                            )
                            .into());
                        }
                        if item.is_some() {
                            return Err(format!("chest {chest} in {id} holds an item and a badge").into());
                        }
                    }
                    _ => {}
                }
            }
        }
        return Ok(());
    }

    /// The name of a badge or a spell.
    pub fn power_title(&self, power: &str) -> Option<&str> {
        let spell = self.magic.get(power).map(|s| s.title.as_str());
        return spell.or_else(|| self.badges.get(power).map(|b| b.title.as_str()));
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    return serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()).into());
}

/// The name of a level. The editor can make new ones, so any name is possible.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LevelId(&'static str);

impl LevelId {
    /// Each name is kept once, until the program ends.
    pub fn new(name: &str) -> Self {
        static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
        let mut names = NAMES.lock().expect("nothing in here can panic");
        if let Some(known) = names.get(name) {
            return Self(known);
        }
        let name: &'static str = Box::leak(name.into());
        names.insert(name);
        return Self(name);
    }

    /// "ShipTop" and "Ship Top" are both in `ship_top.json`.
    pub fn file(self) -> String {
        let mut file = String::new();
        let mut small = false;
        for c in self.0.chars() {
            if c.is_alphanumeric() {
                if c.is_uppercase() && small {
                    file.push('_');
                }
                file.extend(c.to_lowercase());
            } else if !file.ends_with('_') {
                file.push('_');
            }
            small = c.is_lowercase() || c.is_ascii_digit();
        }
        return file + ".json";
    }
}

impl fmt::Display for LevelId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Debug for LevelId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for LevelId {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for LevelId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        String::deserialize(deserializer).map(|name| Self::new(&name))
    }
}

// ---------- shared assets ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sprite {
    pub texture: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub frames: Vec<String>,
    /// Length of one loop. Can be 0 for a single frame.
    pub seconds: f32,
}

/// Animation names. Side animations face right and are flipped for left.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationSet {
    pub move_up: String,
    pub move_down: String,
    pub move_side: String,
    pub idle_up: String,
    pub idle_down: String,
    pub idle_side: String,
}

// ---------- game.json ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub start_level: LevelId,
    pub start_position: Point,
    pub view_height: f32,
    pub cell: f32,
    pub checkpoints: Vec<String>,
    pub player: Player,
    pub shadow: Shadow,
    pub battle: Battle,
    pub type_sound: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Player {
    pub walk_speed: f32,
    pub dash_speed: f32,
    pub collider: Rect,
    /// Touching something with this rect lets the player interact with it.
    pub interaction: Rect,
    pub animations: AnimationSet,
    pub unit: Unit,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub sprite: String,
    /// For the player. Everything else has its own `shadow` offset.
    pub offset: Point,
    pub alpha: f32,
}

/// In the texts, "Player" is the acting unit and "Enemy" its opponent.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Battle {
    pub attack_text: Vec<String>,
    pub defend_text: Vec<String>,
    pub run_text: Vec<String>,
    pub badges_text: Vec<String>,
    pub hit_sound: String,
}

// ---------- battle units ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sex {
    Male,
    Female,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub title: String,
    pub sex: Sex,
    pub sprite: String,
    pub life: u8,
    /// Went away with health badges that were taken off. The next one that is put on gives it back.
    #[serde(default)]
    pub life_put_away: u8,
    pub magic: u8,
    pub gold: u32,
    pub escape_percent: u8,
    pub ai: Ai,
    pub badges: Vec<OwnedBadge>,
    pub spells: Vec<String>,
    pub items: Vec<String>,
}

impl Unit {
    /// How many items one person can carry.
    pub const MAX_ITEMS: usize = 20;
    /// How many badges one person can wear. The others only do something once they are put on.
    pub const MAX_WORN: usize = 4;

    pub fn worn(&self) -> usize {
        self.badges.iter().filter(|b| b.equipped).count()
    }
}

/// Percent chance of each action.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ai {
    pub attack: u8,
    pub defend: u8,
    pub item: u8,
    pub magic: u8,
    pub run: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedBadge {
    pub id: String,
    pub equipped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum EffectKind {
    Heal,
    Attack,
    Special,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub title: String,
    pub kind: EffectKind,
    pub outside_battle: bool,
    pub power: [u8; 2],
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spell {
    pub title: String,
    pub kind: EffectKind,
    pub outside_battle: bool,
    pub price: u8,
    pub power: [u8; 2],
    pub affects_all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum BadgeKind {
    Attack,
    Defense,
    Health,
    Magic,
    Special,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Badge {
    pub title: String,
    pub kind: BadgeKind,
    pub power: u8,
    pub sprite: String,
}

// ---------- dialogue.json ----------

/// One dialogue step. Links are indexes into the same tree, which starts at 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub enum Node {
    Say {
        text: String,
        next: Option<usize>,
    },
    Ask {
        prompt: String,
        choices: Vec<String>,
        allow_cancel: bool,
        next: Option<usize>,
    },
    FulfillCheckpoint {
        checkpoint: String,
        next: Option<usize>,
    },
    ShakeCamera {
        seconds: f32,
        intensity: f32,
        decay: bool,
        next: Option<usize>,
    },
    ToggleOverlay {
        on: bool,
        shake: f32,
        fade_volume: bool,
        instant: bool,
        next: Option<usize>,
    },
    Wait {
        seconds: f32,
        next: Option<usize>,
    },
    ChangeScene {
        level: LevelId,
        position: Point,
        save: bool,
        next: Option<usize>,
    },
    GetObject {
        object: String,
        key: String,
        next: Option<usize>,
    },
    AnimateObject {
        key: String,
        animation: Option<String>,
        next: Option<usize>,
    },
    CheckpointFulfilled {
        checkpoint: String,
        then: Option<usize>,
        r#else: Option<usize>,
    },
    AnswerIndexIs {
        answers: Vec<usize>,
        then: Option<usize>,
        r#else: Option<usize>,
    },
    /// Goes to `else` when nobody has room for it.
    GiveItem {
        item: String,
        then: Option<usize>,
        r#else: Option<usize>,
    },
    /// Goes to `else` when nobody has one.
    TakeItem {
        item: String,
        then: Option<usize>,
        r#else: Option<usize>,
    },
    HasItem {
        item: String,
        then: Option<usize>,
        r#else: Option<usize>,
    },
    /// The player puts it on when there is room.
    GiveBadge {
        badge: String,
        next: Option<usize>,
    },
    /// A power is a badge or a spell.
    GivePower {
        power: String,
        next: Option<usize>,
    },
    HasPower {
        power: String,
        then: Option<usize>,
        r#else: Option<usize>,
    },
}

// ---------- levels ----------

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub name: String,
    /// Changed in the editor, so the export must leave it alone.
    #[serde(default)]
    pub edited: bool,
    /// Tells the export what a level that was changed in the editor still lacks.
    #[serde(default)]
    pub format: u32,
    pub darkness: f32,
    pub camera: Camera,
    pub player_start: Point,
    pub layers: Layers,
    /// Everything in the level that is not a tile.
    pub entities: Vec<Entity>,
    pub rain: Option<Rain>,
    pub ambience: Option<Ambience>,
}

impl Level {
    /// The area with tiles. `cell` is the size of one.
    pub fn area(&self, cell: f32) -> Rect {
        let cells = || LayerKind::ALL.into_iter().flat_map(|kind| &self.layers.get(kind).cells);
        let range = |axis: usize| {
            let (low, high) = (cells().map(|c| c[axis]).min(), cells().map(|c| c[axis] + 1).max());
            return (low.unwrap_or(0) as f32 * cell, high.unwrap_or(0) as f32 * cell);
        };
        let ((left, right), (top, bottom)) = (range(0), range(1));
        return [left, top, right - left, bottom - top];
    }

    /// What blocks the way, which is only the wall layer. Entities have their own colliders.
    pub fn blocks(&self, cell: f32) -> impl Iterator<Item = Rect> {
        let wall = &self.layers.wall;
        return wall.cells.iter().flat_map(move |&[column, row, tile]| {
            let (left, top) = (column as f32 * cell, row as f32 * cell);
            let solids = wall.tiles[tile as usize].solids.clone();
            let solids = solids.unwrap_or_else(|| vec![[0.0, 0.0, cell, cell]]);
            return solids.into_iter().map(move |[x, y, w, h]| [left + x, top + y, w, h]);
        });
    }

    pub fn doors(&self) -> impl Iterator<Item = &Door> {
        self.entities.iter().filter_map(|e| if let Entity::Door(door) = e { Some(door) } else { None })
    }

    pub fn npcs(&self) -> impl Iterator<Item = &Npc> {
        self.entities.iter().filter_map(|e| if let Entity::Npc(npc) = e { Some(npc) } else { None })
    }

    pub fn enemies(&self) -> impl Iterator<Item = &Enemy> {
        self.entities.iter().filter_map(|e| if let Entity::Enemy(enemy) = e { Some(enemy) } else { None })
    }
}

/// Everything in a level that is not a tile.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum Entity {
    Npc(Npc),
    Enemy(Enemy),
    Chest(Chest),
    SavePoint(SavePoint),
    Door(Door),
    Object(Object),
}

impl Entity {
    pub fn position(&self) -> Point {
        match self {
            Self::Npc(e) => e.position,
            Self::Enemy(e) => e.position,
            Self::Chest(e) => e.position,
            Self::SavePoint(e) => e.position,
            Self::Door(e) => e.position,
            Self::Object(e) => e.position,
        }
    }

    /// What blocks the way, for everything that never moves.
    pub fn solid(&self) -> Option<Rect> {
        match self {
            Self::Npc(_) | Self::Enemy(_) => None,
            Self::Chest(e) => Some(e.collider),
            Self::SavePoint(e) => Some(e.collider),
            Self::Door(e) => Some(e.collider),
            // Without a width it only says where the object touches the ground.
            Self::Object(e) => Some(e.collider).filter(|c| c[2] > 0.0),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub follow_player: bool,
    /// Where the camera center may go when it follows the player.
    pub bounds: Rect,
    /// Never shows what is outside of the map, instead of keeping to the `bounds`.
    #[serde(default)]
    pub stays_inside: bool,
    /// What it looks at when it does not follow the player.
    #[serde(default)]
    pub center: Point,
}

/// The three layers of tiles that every level has. Only the wall blocks the way. The entities are between the wall and the overlay.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Layers {
    pub background: TileLayer,
    pub wall: TileLayer,
    pub overlay: TileLayer,
}

impl Layers {
    pub fn get(&self, kind: LayerKind) -> &TileLayer {
        match kind {
            LayerKind::Background => &self.background,
            LayerKind::Wall => &self.wall,
            LayerKind::Overlay => &self.overlay,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum LayerKind {
    Background,
    Wall,
    Overlay,
}

impl LayerKind {
    /// In draw order.
    pub const ALL: [Self; 3] = [Self::Background, Self::Wall, Self::Overlay];
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TileLayer {
    pub tiles: Vec<Tile>,
    /// Column, row, index into `tiles`. In draw order: tiles in the same place are on top of each other.
    pub cells: Vec<[i32; 3]>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    pub frames: Vec<String>,
    pub fps: f32,
    /// Covers whoever stands behind it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub front: bool,
    /// The parts of the tile that block the way when it is in the wall layer. All of it when there are none here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solids: Option<Vec<Rect>>,
}

/// The tile that blocks the way without being seen. Only the editor draws it.
pub const INVISIBLE_WALL: &str = "InvisibleWall";

impl Tile {
    pub fn visible(&self) -> bool {
        self.frames[0] != INVISIBLE_WALL
    }

    pub fn frame(&self, time: f32) -> &str {
        &self.frames[(time * self.fps) as usize % self.frames.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum DoorLoad {
    DoorToDoor,
    DoorToSpawnPoint,
    NoEnter,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Door {
    pub tag: String,
    pub position: Point,
    pub collider: Rect,
    /// The side a player arriving here steps out of.
    pub opening: Direction,
    pub load: DoorLoad,
    pub to_level: LevelId,
    pub to_door: String,
    pub blocked_text: String,
    /// Not there for a door that is part of the map.
    #[serde(default)]
    pub sprite: Option<String>,
}

impl Door {
    /// The top left corner of its picture, which stands on the lower edge of the door's tile. A door that is entered
    /// from above starts at the upper edge instead and goes down from there.
    pub fn corner(&self, [width, height]: [f32; 2]) -> Point {
        let top = if self.opening == Direction::Up { -8.0 } else { 8.0 - height };
        [self.position[0] - width / 2.0, self.position[1] + top]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum NpcMovement {
    FaceDown,
    FaceUp,
    FaceLeft,
    FaceRight,
    FacePlayer,
    XOnly,
    YOnly,
    XAndY,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Npc {
    pub name: String,
    pub position: Point,
    pub collider: Rect,
    pub shadow: Option<Point>,
    pub animations: AnimationSet,
    pub movement: NpcMovement,
    pub dialogue: String,
    /// Steps of their own that run instead of the dialogue, if there are any.
    #[serde(default)]
    pub steps: Vec<Node>,
    /// Checkpoint that makes the NPC appear.
    pub appears_after: Option<String>,
    /// Checkpoint that makes the NPC leave.
    pub gone_after: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum EnemyMovementKind {
    None,
    RegularPolygon,
    FigureEight,
    Random,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyMovement {
    pub kind: EnemyMovementKind,
    pub only_when_player_moves: bool,
    pub speed: f32,
    /// Degrees of sway to each side of the heading: `sin(time * 10) * wobble`.
    pub wobble: f32,
    pub turn_points: u32,
    pub max_seconds_in_direction: f32,
    /// Degrees clockwise from up.
    pub direction: f32,
    pub chase_radius: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Enemy {
    /// The name of its type.
    pub name: String,
    pub position: Point,
}

/// What all enemies with the same name share.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyType {
    /// Changed in the editor, so the export must leave it alone.
    #[serde(default)]
    pub edited: bool,
    pub collider: Rect,
    pub shadow: Option<Point>,
    pub animations: AnimationSet,
    pub movement: EnemyMovement,
    pub unit: Unit,
    pub max_cohorts: u32,
    /// Types that can join the fight when one of them is in the same level.
    pub cohorts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Chest {
    pub id: i32,
    pub position: Point,
    pub collider: Rect,
    pub closed_sprite: String,
    pub open_sprite: String,
    /// A chest holds one thing. This only counts without an item or a badge.
    pub gold: u32,
    pub item: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SavePoint {
    pub position: Point,
    pub collider: Rect,
    pub sprite: String,
    pub glow: [Color; 2],
    pub glow_speed: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub name: String,
    pub position: Point,
    pub frames: Vec<String>,
    pub fps: f32,
    pub flip_x: bool,
    /// Its lower edge is where the object touches the ground. Blocks nothing when it has no width.
    pub collider: Rect,
    pub shadow: Option<Point>,
}

impl Object {
    pub fn frame(&self, time: f32) -> &str {
        &self.frames[(time * self.fps) as usize % self.frames.len()]
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rain {
    pub sound_only: bool,
    pub sound: String,
    pub thunder: Vec<String>,
    pub thunder_max_gap: f32,
    pub thunder_shake: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ambience {
    pub music: String,
    /// Repeats under the music, like birds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    pub clips: Vec<String>,
}
