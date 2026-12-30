//! Changes to a level. Nothing here needs a window.

use super::entities::Types;
use crate::data::{
    Camera, Entity, LayerKind, Layers, Level, LevelId, Point, Rect, Result, Sprite, Tile, TileLayer,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::Path,
};

pub const CELL: i32 = 16;
pub const ALL_CORNERS: u8 = 15;
/// The same as in `tools/objects.py`.
const FORMAT: u32 = 2;
const LONGEST_NAME: usize = 24;

pub type Cell = [i32; 2];
pub type Sprites = HashMap<String, Sprite>;

/// What there is to build with. Written by `tools/jungle.py`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub grounds: Vec<Ground>,
    /// People, chests, save points, doors and objects.
    pub entities: Vec<Entity>,
    /// Single tiles that lie on top of the ground instead of taking its place, like a pool.
    pub on_top: Vec<String>,
    /// Tiles that the objects are made of. Nobody needs them by themselves.
    pub lifted: Vec<String>,
    /// What does not stay still, like the sea.
    pub moving: Vec<Moving>,
}

/// Tiles with more than one picture. The others are called like the first one, with `~2`, `~3` and so on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moving {
    /// A ground or a single tile.
    pub name: String,
    pub frames: usize,
    pub fps: f32,
}

/// Ground whose tiles know which of their corners are covered, so that edges draw themselves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ground {
    /// Also what its sprites start with.
    pub name: String,
    pub layer: LayerKind,
    /// What blocks the way in a tile, for each set of covered corners.
    pub solids: Vec<Vec<Rect>>,
    /// Tiles of the level that make room for it. Such ground goes below the level's own ground, so that it has
    /// an edge only where there is nothing yet.
    pub replaces: Vec<String>,
    /// After how many tiles its pattern starts over.
    pub span: i32,
    /// For walls, which can be as thin as the edges of two tiles.
    pub thin: bool,
    /// People can stand behind its upper edge.
    pub tall: bool,
    /// For walls: the tile for each set of covered corners. Where there are two, they take turns.
    pub tiles: Vec<Vec<String>>,
    /// For walls: tiles for the inside that depend on where the room is. Below, right, above, left, and then
    /// lower right, lower left, upper right, upper left.
    pub planks: Vec<Vec<String>>,
}

impl Ground {
    /// The tile for a set of covered corners.
    pub fn sprite(&self, corners: u8, [x, y]: Cell) -> String {
        if self.thin {
            let along = if [3, 12, ALL_CORNERS].contains(&corners) { x } else { y };
            return take_turns(&self.tiles[corners as usize], along).into();
        }
        let place = y.rem_euclid(self.span) * self.span + x.rem_euclid(self.span);
        return format!("{}_{corners}_{place}", self.name);
    }

    /// Whether a tile is one of this ground.
    fn owns(&self, sprite: &str) -> bool {
        if self.thin {
            return self.tiles.iter().chain(&self.planks).flatten().any(|t| t == sprite);
        }
        let place = sprite.strip_prefix(&self.name).and_then(|rest| rest.strip_prefix('_'));
        return place
            .and_then(|p| p.split_once('_'))
            .is_some_and(|(corners, place)| corners.parse::<u8>().is_ok() && place.parse::<u32>().is_ok());
    }

    fn corners_of(&self, sprite: &str) -> u8 {
        if !self.thin {
            return sprite.split('_').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        }
        // What is not at an edge is from the inside.
        return self
            .tiles
            .iter()
            .position(|t| t.iter().any(|t| t == sprite))
            .map_or(ALL_CORNERS, |c| c as u8);
    }
}

impl Catalog {
    pub fn load(assets: &Path) -> Result<Self> {
        let path = assets.join("data/editor.json");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(serde_json::from_str(&text)?);
    }

    /// All pictures of a tile, and how many of them there are per second.
    fn frames(&self, sprite: String) -> (Vec<String>, f32) {
        let same =
            |m: &&Moving| sprite.strip_prefix(&m.name).is_some_and(|r| r.is_empty() || r.starts_with('_'));
        let Some(moving) = self.moving.iter().find(same) else { return (vec![sprite], 0.0) };
        let others = (2..=moving.frames).map(|i| format!("{sprite}~{i}"));
        return (std::iter::once(sprite.clone()).chain(others).collect(), moving.fps);
    }
}

pub fn cell_at([x, y]: Point) -> Cell {
    [(x / CELL as f32).floor() as i32, (y / CELL as f32).floor() as i32]
}

pub fn cell_rect([x, y]: Cell) -> Rect {
    [x * CELL, y * CELL, CELL, CELL].map(|v| v as f32)
}

// ---------- tiles ----------

fn layer_mut(layers: &mut Layers, kind: LayerKind) -> &mut TileLayer {
    match kind {
        LayerKind::Background => &mut layers.background,
        LayerKind::Wall => &mut layers.wall,
        LayerKind::Overlay => &mut layers.overlay,
    }
}

/// Which tiles go on top of others in the same place of a layer. Single tiles have 0.
fn rank(catalog: &Catalog, kind: LayerKind, sprite: &str) -> i32 {
    return match catalog.grounds.iter().position(|g| g.layer == kind && g.owns(sprite)) {
        Some(index) => {
            let ground = &catalog.grounds[index];
            if ground.replaces.is_empty() { 1 + index as i32 } else { -1 }
        }
        None if catalog.on_top.iter().any(|t| t == sprite) => 1 + catalog.grounds.len() as i32,
        None => 0,
    };
}

fn tile_index(layer: &mut TileLayer, tile: &Tile) -> i32 {
    let index = layer.tiles.iter().position(|t| t.frames == tile.frames).unwrap_or_else(|| {
        layer.tiles.push(tile.clone());
        return layer.tiles.len() - 1;
    });
    return index as i32;
}

/// Puts a tile where its rank belongs, instead of the one that has the same rank there.
fn put(level: &mut Level, catalog: &Catalog, kind: LayerKind, [x, y]: Cell, tile: &Tile) {
    let layer = layer_mut(&mut level.layers, kind);
    let index = tile_index(layer, tile);
    let new = rank(catalog, kind, &tile.frames[0]);
    let here = layer.cells.iter().enumerate().filter(|(_, c)| (c[0], c[1]) == (x, y));
    let mut ranks = here.map(|(i, c)| (i, rank(catalog, kind, &layer.tiles[c[2] as usize].frames[0])));
    match ranks.find(|(_, rank)| *rank >= new) {
        Some((i, rank)) if rank == new => layer.cells[i][2] = index,
        Some((i, _)) => layer.cells.insert(i, [x, y, index]),
        None => layer.cells.push([x, y, index]),
    }
}

/// Puts a single tile into this layer.
pub fn paint_tile(level: &mut Level, catalog: &Catalog, kind: LayerKind, sprite: &str, cell: Cell) {
    let mut known = LayerKind::ALL.into_iter().flat_map(|k| &level.layers.get(k).tiles);
    let tile = known.find(|t| t.frames[0] == sprite).cloned();
    let tile = tile.unwrap_or_else(|| {
        let (frames, fps) = catalog.frames(sprite.into());
        return Tile { frames, fps, front: false, solids: None };
    });
    put(level, catalog, kind, cell, &Tile { front: false, ..tile });
    reach(level, cell);
}

/// Takes away the tile that is on top.
pub fn erase_tile(level: &mut Level, catalog: &Catalog, [x, y]: Cell) {
    for kind in LayerKind::ALL.into_iter().rev() {
        let layer = layer_mut(&mut level.layers, kind);
        let Some(index) = layer.cells.iter().rposition(|c| (c[0], c[1]) == (x, y)) else { continue };
        let sprite = &layer.tiles[layer.cells[index][2] as usize].frames[0];
        match catalog.grounds.iter().position(|g| g.layer == kind && g.owns(sprite)) {
            Some(ground) => set_corners(level, catalog, ground, [x, y], 0),
            None => drop(layer.cells.remove(index)),
        }
        return;
    }
}

// ---------- ground ----------

/// Which corners of a tile are covered: upper left 1, upper right 2, lower left 4, lower right 8.
fn corners(level: &Level, ground: &Ground, [x, y]: Cell) -> u8 {
    let layer = level.layers.get(ground.layer);
    let here = layer.cells.iter().filter(|c| (c[0], c[1]) == (x, y));
    let mut sprites = here.map(|c| layer.tiles[c[2] as usize].frames[0].as_str());
    return sprites.find(|s| ground.owns(s)).map_or(0, |s| ground.corners_of(s));
}

/// The four tiles that share a corner, each with the bit that this corner has there.
fn around([x, y]: Cell) -> [(Cell, u8); 4] {
    [([x, y], 1), ([x - 1, y], 2), ([x, y - 1], 4), ([x - 1, y - 1], 8)]
}

/// The four corners of a tile, in the order of their bits.
fn corners_of([x, y]: Cell) -> [Cell; 4] {
    [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]]
}

/// Covers a whole tile, or clears it. The tiles around it get the edges that fit.
/// Walls are thinner: they only cover the upper left corner of the tile.
pub fn paint_ground(level: &mut Level, catalog: &Catalog, index: usize, cell: Cell, cover: bool) {
    let open = if catalog.grounds[index].thin { vec![cell] } else { corners_of(cell).to_vec() };
    cover_corners(level, catalog, index, open, cover);
    if cover {
        reach(level, cell);
    }
}

fn cover_corners(level: &mut Level, catalog: &Catalog, index: usize, mut open: Vec<Cell>, cover: bool) {
    let ground = &catalog.grounds[index];
    let mut masks: BTreeMap<Cell, u8> = BTreeMap::new();
    while !open.is_empty() {
        for (cell, bit) in open.drain(..).flat_map(around) {
            let mask = masks.entry(cell).or_insert_with(|| corners(level, ground, cell));
            *mask = if cover { *mask | bit } else { *mask & !bit };
        }
        // There are no tiles for two walls that only touch at a corner, so those grow together or go away.
        for (cell, mask) in masks.iter().filter(|(_, mask)| ground.thin && [6, 9].contains(*mask)) {
            let wrong = if cover { !mask } else { *mask };
            open.extend((0..4).filter(|i| wrong >> i & 1 == 1).map(|i| corners_of(*cell)[i]));
        }
    }
    let changed: Vec<_> =
        masks.into_iter().filter(|(cell, after)| corners(level, ground, *cell) != *after).collect();
    for (cell, after) in &changed {
        set_corners(level, catalog, index, *cell, *after);
    }
    if !ground.planks.is_empty() {
        turn_planks(level, catalog, ground, &changed);
    }
}

/// Changes one tile of a ground. The tiles around it stay as they are.
pub fn set_corners(level: &mut Level, catalog: &Catalog, index: usize, cell: Cell, after: u8) {
    let ground = &catalog.grounds[index];
    let before = corners(level, ground, cell);
    if after & !before != 0 && !ground.replaces.is_empty() {
        make_room(level, catalog, ground, cell, after == ALL_CORNERS);
    }
    if after == 0 {
        let TileLayer { tiles, cells } = layer_mut(&mut level.layers, ground.layer);
        cells.retain(|c| [c[0], c[1]] != cell || !ground.owns(&tiles[c[2] as usize].frames[0]));
    } else {
        // The upper edge has covered corners only below.
        let front = ground.tall && (after >> 2 & !after & 3) != 0;
        let solids = (ground.layer == LayerKind::Wall).then(|| ground.solids[after as usize].clone());
        let (frames, fps) = catalog.frames(ground.sprite(after, cell));
        let tile = Tile { frames, fps, front, solids };
        put(level, catalog, ground.layer, cell, &tile);
    }
}

/// How far planks look for the room that they surround.
const PLANK_VIEW: i32 = 3;

/// Planks inside a wall run along the edge that is closest to them.
fn turn_planks(level: &mut Level, catalog: &Catalog, ground: &Ground, changed: &[(Cell, u8)]) {
    let layer = level.layers.get(ground.layer);
    let sprites = layer.cells.iter().map(|c| ([c[0], c[1]], &layer.tiles[c[2] as usize].frames[0]));
    let masks: HashMap<Cell, u8> =
        sprites.filter(|(_, s)| ground.owns(s)).map(|(cell, s)| (cell, ground.corners_of(s))).collect();
    let view = || (-PLANK_VIEW..=PLANK_VIEW).flat_map(|j| (-PLANK_VIEW..=PLANK_VIEW).map(move |i| (i, j)));
    let near: BTreeSet<Cell> =
        changed.iter().flat_map(|([x, y], _)| view().map(move |(i, j)| [x + i, y + j])).collect();
    for [x, y] in near.into_iter().filter(|cell| masks.get(cell) == Some(&ALL_CORNERS)) {
        let edges = view().filter(|(i, j)| masks.get(&[x + i, y + j]).is_some_and(|m| *m != ALL_CORNERS));
        let (i, j) = edges.min_by_key(|(i, j)| i * i + j * j).unwrap_or((0, 1));
        let (tiles, place) = match (i.abs() - j.abs()).signum() {
            -1 => (if j > 0 { 0 } else { 2 }, x),
            1 => (if i > 0 { 1 } else { 3 }, y),
            _ => (4 + usize::from(i < 0) + 2 * usize::from(j < 0), 0),
        };
        let frames = vec![take_turns(&ground.planks[tiles], place).into()];
        put(level, catalog, ground.layer, [x, y], &Tile { frames, fps: 0.0, front: false, solids: None });
    }
}

/// The first tile is for odd places, the second for even ones.
fn take_turns(tiles: &[String], place: i32) -> &str {
    &tiles[if place % 2 == 0 { tiles.len() - 1 } else { 0 }]
}

fn make_room(level: &mut Level, catalog: &Catalog, ground: &Ground, cell: Cell, whole: bool) {
    for kind in LayerKind::ALL {
        let TileLayer { tiles, cells } = layer_mut(&mut level.layers, kind);
        cells.retain(|c| {
            let sprite = &tiles[c[2] as usize].frames[0];
            // Only single tiles make room, never another ground.
            if [c[0], c[1]] != cell || rank(catalog, kind, sprite) != 0 {
                return true;
            }
            return !ground.replaces.contains(sprite) && !(whole && kind == ground.layer);
        });
    }
}

/// Leaves nothing in a tile.
pub fn clear(level: &mut Level, catalog: &Catalog, cell: Cell) {
    for index in 0..catalog.grounds.len() {
        if catalog.grounds[index].thin {
            set_corners(level, catalog, index, cell, 0);
        } else {
            paint_ground(level, catalog, index, cell, false);
        }
    }
    for kind in LayerKind::ALL {
        layer_mut(&mut level.layers, kind).cells.retain(|c| [c[0], c[1]] != cell);
    }
}

// ---------- the whole level ----------

/// Lets the camera go to a tile that is outside of where it could go before.
pub fn reach(level: &mut Level, cell: Cell) {
    if level.camera.follow_player {
        let ([x, y, w, h], [left, top, cw, ch]) = (level.camera.bounds, cell_rect(cell));
        let (right, bottom) = ((x + w).max(left + cw), (y + h).max(top + ch));
        let (x, y) = (x.min(left), y.min(top));
        level.camera.bounds = [x, y, right - x, bottom - y];
    }
}

/// Everything that can be dragged: a name, where it is, and the area to grab it by.
pub fn spots(level: &Level) -> Vec<(String, Point, Rect)> {
    let mut all = vec![("start".to_string(), level.player_start, [-8.0, -16.0, 16.0, 32.0])];
    all.extend(level.entities.iter().map(|entity| {
        let area = match entity {
            Entity::Npc(npc) => npc.collider,
            _ => entity.solid().unwrap_or([-8.0, -8.0, 16.0, 16.0]),
        };
        return (entity.name(), entity.position(), area);
    }));
    return all
        .into_iter()
        .map(|(name, at, [x, y, w, h])| (name, at, [at[0] + x, at[1] + y, w, h]))
        .collect();
}

/// The position of the spot with this index in `spots`.
pub fn spot_mut(level: &mut Level, index: usize) -> Option<&mut Point> {
    return match index {
        0 => Some(&mut level.player_start),
        _ => level.entities.get_mut(index - 1).map(Entity::position_mut),
    };
}

/// Forgets tiles that are no longer used.
fn tidy(level: &mut Level) {
    for kind in LayerKind::ALL {
        let layer = layer_mut(&mut level.layers, kind);
        let mut new_index = HashMap::new();
        let mut tiles = Vec::new();
        for cell in &mut layer.cells {
            cell[2] = *new_index.entry(cell[2]).or_insert_with(|| {
                tiles.push(layer.tiles[cell[2] as usize].clone());
                return tiles.len() as i32 - 1;
            });
        }
        layer.tiles = tiles;
    }
}

/// A level with nothing in it yet, in the colors of another one.
pub fn empty(name: &str, like: &Level) -> Level {
    let camera = Camera {
        follow_player: true,
        bounds: [0.0; 4],
        stays_inside: true,
        center: [0.0; 2],
        ..like.camera.clone()
    };
    return Level {
        name: name.into(),
        edited: true,
        format: FORMAT,
        darkness: 0.0,
        camera,
        player_start: [0.0; 2],
        layers: Layers::default(),
        entities: Vec::new(),
        rain: None,
        ambience: None,
    };
}

/// The name for a new level, or what is wrong with it.
pub fn new_name(typed: &str, levels: &BTreeMap<LevelId, Level>) -> std::result::Result<LevelId, String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || " -_'".contains(c))
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
    {
        return Err("Names of levels are letters and numbers".into());
    }
    if name.len() > LONGEST_NAME {
        return Err("That name is too long".into());
    }
    let id = LevelId::new(&name);
    return match levels.keys().find(|other| other.file() == id.file()) {
        Some(other) => Err(format!("There already is a level {other}")),
        None => Ok(id),
    };
}

/// Writes the level where the game loads it from. The export leaves it alone from then on.
pub fn save(level: &Level, id: LevelId, assets: &Path) -> Result<()> {
    let mut level = level.clone();
    (level.edited, level.format) = (true, FORMAT);
    tidy(&mut level);
    return write(&level, &assets.join("data/levels").join(id.file()));
}

/// Writes the settings of all enemies.
pub fn save_types(types: &Types, assets: &Path) -> Result<()> {
    write(types, &assets.join("data/enemies.json"))
}

fn write(data: &impl Serialize, path: &Path) -> Result<()> {
    // Written next to it first, so a crash cannot leave half a file.
    let unfinished = path.with_extension("json.new");
    fs::write(&unfinished, one_line_numbers(&serde_json::to_string_pretty(data)?) + "\n")?;
    fs::rename(&unfinished, path)?;
    return Ok(());
}

/// Puts short lists of numbers on one line, like the export does.
fn one_line_numbers(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut rest = json;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..=start]);
        rest = &rest[start + 1..];
        let end = rest.find(|c: char| !c.is_ascii_digit() && !c.is_whitespace() && !"-.,e".contains(c));
        if let Some(end) = end.filter(|&e| rest[e..].starts_with(']')) {
            out.push_str(&rest[..end].split_whitespace().collect::<Vec<_>>().join(" "));
            rest = &rest[end..];
        }
    }
    return out + rest;
}
