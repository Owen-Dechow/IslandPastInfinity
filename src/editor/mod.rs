//! The level editor, behind the cargo feature `editor`. The `\` key opens it on the level being played and
//! goes back to the game, where the changes are there right away. Ctrl+S writes them to `assets/`.

mod entities;
mod level;
mod select;
mod steps;

use crate::{
    data::{DoorLoad, Enemy, Entity, GameData, INVISIBLE_WALL, LayerKind, Level, LevelId, Node, Npc, Result},
    game::Session,
    pixel_font::PixelFont,
    render::{Sprites, draw_level},
    screen::{self, Screen},
    ui_draw::{Canvas, shortened, wrap},
    world::World,
};
use entities::{Around, Field, Id, Typed, Types};
use level::{ALL_CORNERS, CELL, Catalog, Cell, cell_at, cell_rect, spots};
use macroquad::prelude::*;
use select::Select;
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};
use steps::Part;

const ASSETS: &str = "assets";
const TOGGLE: KeyCode = KeyCode::Backslash;
/// Pixels of art from top to bottom, near and far.
const HEIGHTS: [f32; 2] = [300.0, 600.0];
const PAN_SPEED: f32 = 260.0;
const UNDO_STEPS: usize = 100;
const BIGGEST_BRUSH: i32 = 7;

// Sizes of the UI, in units of a picture of 400 x 300.
const BAR: f32 = 15.0;
const PANEL: f32 = 132.0;
const GAP: f32 = 4.0;
/// Height of the name under a pattern of ground.
const NAME: f32 = 11.0;
/// The list of entities ends here when one is selected, to make room for its settings.
const SETTINGS: f32 = 112.0;
const ROW: f32 = 13.0;
/// From one line of the same text to the next.
const LINE: f32 = 10.0;
const MOST_LINES: usize = 5;
/// Long texts start this far to the right, below their name.
const INDENT: f32 = 8.0;
/// The window with the steps of a conversation, over everything between the bars.
const STEPS: Rect = Rect { x: 4.0, y: 19.0, w: 392.0, h: 262.0 };

const DARK: Color = Color::new(0.07, 0.06, 0.1, 1.0);
const LIT: Color = Color::new(0.24, 0.23, 0.36, 1.0);
const GOLD: Color = Color::new(1.0, 0.85, 0.3, 1.0);
const PINK: Color = Color::new(1.0, 0.45, 0.45, 1.0);
const RED: Color = Color::new(1.0, 0.2, 0.25, 0.4);
const GRID: Color = Color::new(1.0, 1.0, 1.0, 0.09);
const GHOST: Color = Color::new(1.0, 1.0, 1.0, 0.65);

const HELP: [&str; 17] = [
    "\\   back to the game",
    "1 to 6   pick a tool",
    "6 Level   new levels, other levels, camera, darkness",
    "Left mouse   paint, place or drag",
    "Right mouse   take away",
    "Delete or X   remove what is selected or under the mouse",
    "Settings of an entity   click to change, Enter when typed",
    "Mouse wheel   zoom, or scroll the list",
    "WASD, arrows, middle mouse   look around",
    "[ and ]   size of the brush",
    "- and =   how dark the level is",
    "L   layer for single tiles",
    "G   grid,   B   what blocks the way",
    "T   put the player at the mouse",
    "Ctrl+Z, Ctrl+Y   undo and redo",
    "Ctrl+S   save",
    "H   close this help",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Ground,
    Entities,
    Tiles,
    Move,
    Clear,
    Level,
}

const TOOLS: [(Tool, &str); 6] = [
    (Tool::Ground, "1 Ground"),
    (Tool::Entities, "2 Entities"),
    (Tool::Tiles, "3 Tiles"),
    (Tool::Move, "4 Move"),
    (Tool::Clear, "5 Clear"),
    (Tool::Level, "6 Level"),
];

/// Mouse and keyboard in one frame.
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// In window units.
    pub mouse: Vec2,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    pub wheel: f32,
    pub direction: Vec2,
    pub control: bool,
    /// Keys that went down.
    pub keys: Vec<KeyCode>,
    /// Letters typed, for names and texts.
    pub letters: String,
}

impl Input {
    pub fn read() -> Self {
        let control = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        return Self {
            mouse: mouse_position().into(),
            left: is_mouse_button_down(MouseButton::Left),
            right: is_mouse_button_down(MouseButton::Right),
            middle: is_mouse_button_down(MouseButton::Middle),
            wheel: mouse_wheel().1,
            direction: if control { Vec2::ZERO } else { crate::input::Input::read().direction },
            control,
            keys: get_keys_pressed().into_iter().collect(),
            letters: std::iter::from_fn(get_char_pressed).collect(),
        };
    }
}

/// What it was like before a change.
enum Change {
    Level(Box<Level>),
    Types(Types),
}

/// One level with its changes.
struct Work {
    level: Level,
    undo: Vec<Change>,
    redo: Vec<Change>,
    saved: bool,
    /// The running game has all changes.
    played: bool,
}

impl Work {
    fn new(level: Level) -> Self {
        Self { level, undo: Vec::new(), redo: Vec::new(), saved: true, played: true }
    }

    fn door_names(&self) -> Vec<String> {
        self.level.doors().map(|d| d.tag.clone()).collect()
    }

    /// Call before a change.
    fn remember(&mut self) {
        self.push(Change::Level(Box::new(self.level.clone())));
        self.saved = false;
    }

    /// Call before a change to the settings of enemies.
    fn remember_types(&mut self, types: &Types) {
        self.push(Change::Types(types.clone()));
    }

    fn push(&mut self, change: Change) {
        self.undo.push(change);
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.played = false;
    }

    /// Undoes or repeats one change. Returns whether it was one to the settings of enemies.
    fn step(&mut self, back: bool, types: &mut Types) -> bool {
        let (from, to) =
            if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(change) = from.pop() else { return false };
        self.played = false;
        return match change {
            Change::Level(mut level) => {
                std::mem::swap(&mut self.level, &mut level);
                to.push(Change::Level(level));
                self.saved = false;
                false
            }
            Change::Types(mut old) => {
                std::mem::swap(types, &mut old);
                to.push(Change::Types(old));
                true
            }
        };
    }
}

/// What the mouse button that is down does.
enum Stroke {
    /// Paints from cell to cell. Holds the last one.
    Paint { take_away: bool, last: Cell },
    /// Drags the spot with this index, grabbed this far from its position.
    Drag { spot: usize, offset: Vec2 },
    /// The same for an entity. It counts as a change only when it really `moved`.
    DragEntity { entity: usize, offset: Vec2, moved: bool },
    /// A click that is already done, or one that began on the panel.
    Done,
}

/// A setting that is on the screen, in units of the UI.
#[derive(Clone)]
struct Row {
    rect: Rect,
    field: Field,
    value: String,
    label: String,
    /// The value the way it is drawn, this far from the left.
    lines: Vec<String>,
    left: f32,
    /// The value starts below the label.
    own_line: bool,
}

/// Something that has to wait until the level is back in the list.
enum Wanted {
    Open(LevelId),
    New(String),
}

/// A door with a new name: its level, the old name and the new one.
type Renamed = (LevelId, String, String);

/// What the list of single tiles holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Single {
    Sprite(String),
    /// One shape of a ground, which is by its place in the catalog.
    Shape {
        ground: usize,
        corners: u8,
    },
}

pub struct Editor {
    catalog: Catalog,
    tiles: Vec<Single>,
    works: HashMap<LevelId, Work>,
    open: Option<LevelId>,
    tool: Tool,
    /// What is picked and how far the list is scrolled, for each tool.
    picks: [usize; 6],
    scrolls: [f32; 6],
    brush: i32,
    layer: Option<LayerKind>,
    grid: bool,
    /// Shows what blocks the way.
    blocks: bool,
    help: bool,
    far: bool,
    center: Vec2,
    stroke: Option<Stroke>,
    /// What the settings are shown of.
    selected: Option<Id>,
    typed: Option<Typed>,
    /// The step that is selected in the window with the steps, while that is open.
    step: Option<usize>,
    /// The list of everything that a step can do is open.
    picking: bool,
    /// The window to pick an item, a badge or a spell.
    selecting: Option<Select>,
    /// The settings as they were drawn last, so a click gets what the user saw.
    rows: Vec<Row>,
    /// There are more of them than fit.
    more: bool,
    wanted: Option<Wanted>,
    renamed: Vec<Renamed>,
    /// A click takes away instead of adding.
    removing: bool,
    /// Settings of enemies, which all levels share.
    types: Types,
    types_saved: bool,
    /// Everything that the list of entities holds.
    palette: Vec<Entity>,
    /// How many settings are scrolled away.
    skipped: usize,
    last_mouse: Vec2,
    /// Where the picture was in the window.
    area: Rect,
    message: String,
}

impl Editor {
    pub fn new(data: &GameData) -> Result<Self> {
        let catalog = Catalog::load(Path::new(ASSETS))?;
        let tiles = all_tiles(&catalog, data);
        let palette = palette(&catalog, &data.enemies);
        return Ok(Self {
            step: None,
            picking: false,
            selecting: None,
            rows: Vec::new(),
            more: false,
            wanted: None,
            renamed: Vec::new(),
            removing: false,
            types: data.enemies.clone(),
            types_saved: true,
            palette,
            catalog,
            tiles,
            works: HashMap::new(),
            open: None,
            tool: Tool::Ground,
            picks: [0; 6],
            scrolls: [0.0; 6],
            brush: 1,
            layer: None,
            grid: true,
            blocks: false,
            help: false,
            far: false,
            center: Vec2::ZERO,
            stroke: None,
            selected: None,
            typed: None,
            skipped: 0,
            last_mouse: Vec2::ZERO,
            area: Rect::default(),
            message: String::new(),
        });
    }

    /// Runs one frame of the editor. Returns false when it is closed and the game should go on.
    pub fn frame(&mut self, session: &mut Session, input: &Input, dt: f32) -> bool {
        if input.keys.contains(&TOGGLE) && self.typed.is_none() {
            if self.open.is_some() { self.close(session) } else { self.open(session) }
        }
        let Some(id) = self.open else { return false };
        // The level is out of the list while it changes, so the rest of the editor stays free to use.
        let mut work = self.works.remove(&id).expect("made when the editor opens");
        if let Some(select) = &mut self.selecting {
            if input.wheel != 0.0 {
                select.scroll(input.wheel > 0.0);
            }
            if input.keys.contains(&KeyCode::Escape) {
                self.selecting = None;
            }
        } else if self.typed.is_some() {
            self.type_in(&mut work, input);
        } else {
            self.keys(&mut work, id, session, input);
            self.look_around(input, dt);
        }
        self.scrolls[self.tool as usize] = self.scroll(session.game.data);
        self.mouse(&mut work, session, input);
        self.last_mouse = input.mouse;
        self.works.insert(id, work);
        self.follow_doors(session.game.data);
        match self.wanted.take() {
            Some(Wanted::Open(level)) => self.go(session, level),
            Some(Wanted::New(name)) => self.create(session, &name),
            None => {}
        }
        if input.control && input.keys.contains(&KeyCode::S) {
            self.save();
        }
        return true;
    }

    /// Not in the middle of a text, a fade or a battle.
    fn open(&mut self, session: &Session) {
        if session.game.script.player_held() {
            return;
        }
        let world = session.game.world();
        let level = world.level;
        let id = world.level_id;
        self.open = Some(id);
        self.works.entry(id).or_insert_with(|| Work::new(level.clone()));
        self.center = world.camera.center;
        self.stroke = Some(Stroke::Done);
        self.select(None);
        self.message = "H shows all keys".into();
    }

    fn close(&mut self, session: &mut Session) {
        self.open = None;
        self.put_in_game(session, None);
    }

    /// The game gets all changes, and goes on in this level or another one.
    fn put_in_game(&mut self, session: &mut Session, other: Option<LevelId>) {
        let mut levels = Vec::new();
        for (id, work) in &mut self.works {
            if !std::mem::replace(&mut work.played, true) {
                levels.push((*id, work.level.clone()));
            }
        }
        if !levels.is_empty() || other.is_some() {
            session.change_levels(levels, self.types.clone(), other);
        }
    }

    /// Goes to another level. The player comes along.
    fn go(&mut self, session: &mut Session, to: LevelId) {
        self.close(session);
        self.put_in_game(session, Some(to));
        self.open(session);
        self.message = format!("This is {to}");
    }

    /// Makes an empty level. It has a file right away, so saves and doors can count on it.
    fn create(&mut self, session: &mut Session, name: &str) {
        let data = session.game.data;
        let id = match level::new_name(name, &data.levels) {
            Ok(id) => id,
            Err(problem) => {
                self.message = problem;
                return;
            }
        };
        let level = level::empty(&id.to_string(), &data.levels[&session.game.world().level_id]);
        if let Err(error) = level::save(&level, id, Path::new(ASSETS)) {
            self.message = format!("NOT MADE: {error}");
            return;
        }
        session.change_levels([(id, level)], self.types.clone(), None);
        self.go(session, id);
        self.tool = Tool::Ground;
        self.message = "Paint it, then lead a door here".into();
    }

    /// Doors in other levels keep leading to a door when it gets another name.
    fn follow_doors(&mut self, data: &GameData) {
        for (here, old, new) in std::mem::take(&mut self.renamed) {
            for id in data.levels.keys().filter(|id| **id != here) {
                let level = self.works.get(id).map_or(&data.levels[id], |w| &w.level);
                if !level.doors().any(|d| d.to_level == here && d.to_door == old) {
                    continue;
                }
                let work = self.works.entry(*id).or_insert_with(|| Work::new(data.levels[id].clone()));
                work.remember();
                entities::repoint(&mut work.level, here, &old, &new);
            }
        }
    }

    /// Notices new names of doors, also when they come from undoing.
    fn note_names(&mut self, before: &[String], level: &Level) {
        if before.len() == level.doors().count() {
            let here = LevelId::new(&level.name);
            let pairs = before.iter().zip(level.doors()).filter(|(old, door)| **old != door.tag);
            self.renamed.extend(pairs.map(|(old, door)| (here, old.clone(), door.tag.clone())));
        }
    }

    fn save(&mut self) {
        let mut names = Vec::new();
        if !self.types_saved {
            if let Err(error) = level::save_types(&self.types, Path::new(ASSETS)) {
                self.message = format!("NOT SAVED: {error}");
                return;
            }
            self.types_saved = true;
            names.push("enemies".to_string());
        }
        for (id, work) in self.works.iter_mut().filter(|(_, w)| !w.saved) {
            if let Err(error) = level::save(&work.level, *id, Path::new(ASSETS)) {
                self.message = format!("NOT SAVED: {error}");
                return;
            }
            work.saved = true;
            names.push(work.level.name.clone());
        }
        self.message =
            if names.is_empty() { "Nothing to save".into() } else { format!("Saved {}", names.join(", ")) };
    }

    fn height(&self) -> f32 {
        HEIGHTS[usize::from(self.far)]
    }

    /// From the window to the level.
    fn to_level(&self, mouse: Vec2) -> Vec2 {
        let view = vec2(self.height() * 4.0 / 3.0, self.height());
        return self.center - (view / 2.0).floor() + self.to_picture(mouse);
    }

    /// From the window to pixels of art in the picture.
    fn to_picture(&self, mouse: Vec2) -> Vec2 {
        (mouse - self.area.point()) * self.height() / self.area.h.max(1.0)
    }

    /// From the window to units of the UI.
    fn to_ui(&self, mouse: Vec2) -> Vec2 {
        self.to_picture(mouse) * HEIGHTS[0] / self.height()
    }

    fn over_map(&self, mouse: Vec2) -> bool {
        let at = self.to_ui(mouse);
        let right = if self.has_panel() { 400.0 - PANEL } else { 400.0 };
        return self.selecting.is_none()
            && !(self.step.is_some() && STEPS.contains(at))
            && (0.0..right).contains(&at.x)
            && (BAR..300.0 - BAR).contains(&at.y);
    }

    fn has_panel(&self) -> bool {
        !matches!(self.tool, Tool::Move | Tool::Clear)
    }

    fn keys(&mut self, work: &mut Work, id: LevelId, session: &mut Session, input: &Input) {
        let tool_before = self.tool;
        for key in &input.keys {
            match key {
                KeyCode::Z | KeyCode::Y if input.control => {
                    let names = work.door_names();
                    let types = work.step(*key == KeyCode::Z, &mut self.types);
                    self.note_names(&names, &work.level);
                    if types {
                        self.types_saved = false;
                        self.palette = palette(&self.catalog, &self.types);
                        self.picks[Tool::Entities as usize] = 0;
                    }
                }
                _ if input.control => {}
                KeyCode::Key1 => self.tool = Tool::Ground,
                KeyCode::Key2 => self.tool = Tool::Entities,
                KeyCode::Key3 => self.tool = Tool::Tiles,
                KeyCode::Key4 => self.tool = Tool::Move,
                KeyCode::Key5 => self.tool = Tool::Clear,
                KeyCode::Key6 => self.tool = Tool::Level,
                KeyCode::Escape if self.picking => self.picking = false,
                KeyCode::Escape => (self.step, self.removing) = (None, false),
                KeyCode::Delete | KeyCode::X => {
                    if let Some(Id::Entity(entity)) = self.selected
                        && self.tool == Tool::Entities
                        && self.step.is_none()
                    {
                        work.remember();
                        work.level.entities.remove(entity);
                        self.select(None);
                    } else if self.over_map(input.mouse) {
                        self.remove_at(work, session.game.data, self.to_level(input.mouse));
                    }
                }
                KeyCode::LeftBracket => self.brush = (self.brush - 1).max(1),
                KeyCode::RightBracket => self.brush = (self.brush + 1).min(BIGGEST_BRUSH),
                KeyCode::Minus | KeyCode::Equal => {
                    let step = if *key == KeyCode::Minus { -0.05 } else { 0.05 };
                    work.remember();
                    let darkness = (work.level.darkness + step).clamp(0.0, 0.95);
                    work.level.darkness = (darkness * 100.0).round() / 100.0;
                    self.message = format!("Darkness {}%", (work.level.darkness * 100.0).round());
                }
                KeyCode::L => {
                    self.layer = Some(match self.layer {
                        Some(LayerKind::Background) => LayerKind::Wall,
                        Some(LayerKind::Wall) => LayerKind::Overlay,
                        Some(LayerKind::Overlay) | None => LayerKind::Background,
                    });
                }
                KeyCode::G => self.grid = !self.grid,
                KeyCode::B => self.blocks = !self.blocks,
                KeyCode::H => self.help = !self.help,
                KeyCode::T if self.over_map(input.mouse) => {
                    session.game.world_mut().player = self.to_level(input.mouse).round();
                    self.message = "The player starts here when you go back".into();
                }
                _ => {}
            }
        }
        if self.tool != tool_before {
            self.tool_changed();
        }
        if input.control && input.keys.iter().any(|k| [KeyCode::Z, KeyCode::Y].contains(k)) {
            self.stroke = None;
            self.select(None);
        }
        debug_assert_eq!(session.game.world().level_id, id);
    }

    fn tool_changed(&mut self) {
        (self.step, self.removing, self.picking, self.skipped) = (None, false, false, 0);
        self.selecting = None;
        self.message.clear();
    }

    fn look_around(&mut self, input: &Input, dt: f32) {
        let zoom = self.height() / HEIGHTS[0];
        self.center += input.direction.normalize_or_zero() * PAN_SPEED * zoom * dt;
        if input.middle {
            self.center -= (input.mouse - self.last_mouse) * self.height() / self.area.h.max(1.0);
        }
        if input.wheel == 0.0 {
            return;
        }
        if let Some(step) = &mut self.step {
            // The end of the list is checked when it is drawn.
            *step = if input.wheel > 0.0 { step.saturating_sub(1) } else { *step + 1 };
            return;
        }
        if self.chosen().is_some()
            && self.to_ui(input.mouse).y > self.list_bottom()
            && !self.over_map(input.mouse)
        {
            let up = input.wheel > 0.0;
            self.skipped = if up { self.skipped.saturating_sub(1) } else { self.skipped + 1 };
            return;
        }
        if self.over_map(input.mouse) {
            // The point under the mouse stays where it is.
            let before = self.to_level(input.mouse);
            self.far = input.wheel < 0.0;
            self.center += before - self.to_level(input.mouse);
        } else {
            let scroll = &mut self.scrolls[self.tool as usize];
            *scroll = (*scroll - input.wheel.signum() * 30.0).max(0.0);
        }
    }

    fn mouse(&mut self, work: &mut Work, session: &Session, input: &Input) {
        if !input.left && !input.right {
            self.stroke = None;
            return;
        }
        let at = self.to_level(input.mouse);
        if self.stroke.is_none() {
            self.stroke = Some(self.press(work, session, input, at));
        }
        match self.stroke {
            Some(Stroke::Paint { take_away, last }) => {
                let cell = self.aim(at);
                if cell != last {
                    // A fast mouse skips tiles.
                    let steps = (cell[0] - last[0]).abs().max((cell[1] - last[1]).abs());
                    for i in 1..=steps {
                        let part = |axis: usize| {
                            last[axis]
                                + ((cell[axis] - last[axis]) as f32 * i as f32 / steps as f32).round() as i32
                        };
                        self.paint(&mut work.level, session, [part(0), part(1)], take_away);
                    }
                    self.stroke = Some(Stroke::Paint { take_away, last: cell });
                }
            }
            Some(Stroke::Drag { spot, offset }) => {
                if let Some(position) = level::spot_mut(&mut work.level, spot) {
                    *position = (at - offset).round().into();
                }
            }
            Some(Stroke::DragEntity { entity, offset, moved }) => {
                let Some(dragged) = work.level.entities.get(entity) else { return };
                let now = dragged.position();
                let to = dragged.settle((at - offset).into(), &session.game.data.sprites);
                // A click alone must not put someone on whole pixels.
                if now != to && (moved || Vec2::from(now).distance(at - offset) >= 1.0) {
                    if !moved {
                        work.remember();
                        self.stroke = Some(Stroke::DragEntity { entity, offset, moved: true });
                    }
                    *work.level.entities[entity].position_mut() = to;
                }
            }
            Some(Stroke::Done) | None => {}
        }
    }

    /// A mouse button went down.
    fn press(&mut self, work: &mut Work, session: &Session, input: &Input, at: Vec2) -> Stroke {
        self.finish_typing(work);
        if let Some(select) = self.selecting.take() {
            // A click beside everything only closes the window.
            if let Some(thing) = select.at(self.to_ui(input.mouse)) {
                work.remember();
                entities::pick(&mut work.level, select.id, &select.field, thing);
            }
            return Stroke::Done;
        }
        if !self.over_map(input.mouse) {
            self.press_ui(work, session, input);
            return Stroke::Done;
        }
        let take_away = input.right && !input.left;
        if self.tool == Tool::Entities && (take_away || self.removing) {
            self.remove_at(work, session.game.data, at);
            return Stroke::Done;
        }
        return match self.tool {
            Tool::Move => {
                let grabbed =
                    spots(&work.level).into_iter().enumerate().filter(|(_, (_, _, [x, y, w, h]))| {
                        Rect::new(x - 4.0, y - 4.0, w + 8.0, h + 8.0).contains(at)
                    });
                let distance = |p: [f32; 2]| Vec2::from(p).distance(at);
                match grabbed.min_by(|a, b| distance(a.1.1).total_cmp(&distance(b.1.1))) {
                    Some((spot, (name, position, _))) if !take_away => {
                        work.remember();
                        self.message = name;
                        Stroke::Drag { spot, offset: at - Vec2::from(position) }
                    }
                    _ => Stroke::Done,
                }
            }
            Tool::Entities => {
                let data = session.game.data;
                if let Some(entity) = entities::at(&work.level, data, &self.types, at.into(), false) {
                    self.select(Some(Id::Entity(entity)));
                    let position = Vec2::from(work.level.entities[entity].position());
                    return Stroke::DragEntity { entity, offset: at - position, moved: false };
                }
                let here = session.game.world().level_id;
                let around = self.around(work, session);
                let template = self.palette[self.picks[Tool::Entities as usize]].clone();
                work.remember();
                let id = entities::add(&mut work.level, &template, at.into(), here, &around);
                // Objects have nothing to set up, so the list stays open for the next one.
                self.select(Some(id).filter(|_| !matches!(template, Entity::Object(_))));
                Stroke::Done
            }
            Tool::Level => Stroke::Done,
            _ => {
                work.remember();
                let cell = self.aim(at);
                self.paint(&mut work.level, session, cell, take_away);
                Stroke::Paint { take_away, last: cell }
            }
        };
    }

    /// The tile to paint. Walls are around the corner that is closest to the mouse.
    fn aim(&self, at: Vec2) -> Cell {
        cell_at((if self.paints_walls() { at + CELL as f32 / 2.0 } else { at }).into())
    }

    fn paints_walls(&self) -> bool {
        self.tool == Tool::Ground && self.catalog.grounds[self.picks[Tool::Ground as usize]].thin
    }

    fn select(&mut self, id: Option<Id>) {
        (self.selected, self.typed, self.skipped, self.step, self.picking) = (id, None, 0, None, false);
        self.selecting = None;
    }

    /// Takes away the entity at this place.
    fn remove_at(&mut self, work: &mut Work, data: &GameData, at: Vec2) {
        let Some(entity) = entities::at(&work.level, data, &self.types, at.into(), true) else { return };
        work.remember();
        work.level.entities.remove(entity);
        self.select(None);
    }

    /// What the levels hold right now, with all changes.
    fn around(&self, work: &Work, session: &Session) -> Around<'static> {
        let (data, here) = (session.game.data, session.game.world().level_id);
        let mut around = Around { data, doors: Vec::new(), chests: BTreeSet::new(), checkpoints: Vec::new() };
        let mut checkpoints: BTreeSet<String> = data.game.checkpoints.iter().cloned().collect();
        for &id in data.levels.keys() {
            let changed = if id == here { Some(work) } else { self.works.get(&id) };
            let level = changed.map_or(&data.levels[&id], |w| &w.level);
            around.doors.push((id, String::new()));
            around.doors.extend(level.doors().map(|d| (id, d.tag.clone())));
            around.chests.extend(level.entities.iter().filter_map(|e| match e {
                Entity::Chest(chest) => Some(chest.id),
                _ => None,
            }));
            checkpoints.extend(level.npcs().flat_map(|n| &n.steps).filter_map(|step| match step {
                Node::FulfillCheckpoint { checkpoint, .. } => Some(checkpoint.clone()),
                _ => None,
            }));
        }
        // A chest that was opened and then removed must not leave its id to a new one.
        around.chests.extend(&session.game.world().state.opened_chests);
        around.checkpoints = checkpoints.into_iter().collect();
        return around;
    }

    /// The keyboard writes a name, a text or a number.
    fn type_in(&mut self, work: &mut Work, input: &Input) {
        let Some(typed) = &mut self.typed else { return };
        let pressed = |keys: &[KeyCode]| input.keys.iter().any(|k| keys.contains(k));
        if pressed(&[KeyCode::Escape]) {
            self.typed = None;
        } else if input.control || pressed(&[KeyCode::Enter, KeyCode::KpEnter]) {
            self.finish_typing(work);
        } else {
            typed.push(&input.letters);
            if pressed(&[KeyCode::Backspace]) {
                typed.text.pop();
            }
        }
    }

    fn finish_typing(&mut self, work: &mut Work) {
        if let Some(Typed { id, field, text, before }) = self.typed.take()
            && text != before
        {
            if field == Field::NewLevel {
                self.wanted = Some(Wanted::New(text));
                return;
            }
            let names = work.door_names();
            self.remember(work, id);
            entities::write(&mut work.level, &mut self.types, id, &field, &text);
            self.note_names(&names, &work.level);
        }
    }

    /// Call before a change to a setting. Those of enemies belong to all levels.
    fn remember(&mut self, work: &mut Work, id: Id) {
        if entities::type_name(&work.level, &self.types, id).is_some() {
            work.remember_types(&self.types);
            self.types_saved = false;
        } else {
            work.remember();
        }
    }

    /// Places the settings that are shown, in units of the UI. Text that is too long for one line gets more.
    fn lay_out(&mut self, level: &Level, data: &GameData, font: &PixelFont) {
        (self.rows, self.more) = (Vec::new(), false);
        let Some(id) = self.chosen() else { return };
        if let (Id::Entity(person), Some(step)) = (id, self.step) {
            // The list on the left, the settings on the right, so nothing moves when a step changes.
            let width = STEPS.w / 2.0 - 1.5 * GAP;
            let column = |right: bool| {
                let x = STEPS.x + GAP + if right { width + GAP } else { 0.0 };
                return Rect::new(x, STEPS.y + 3.0, width, STEPS.h - 6.0);
            };
            let below = |r: Rect| Rect::new(r.x, r.y + ROW, r.w, r.h - ROW);
            let (list, parts) = entities::step_rows(level, person, step, data);
            let button = |field| vec![(field, String::new())];
            let left = if self.picking {
                steps::kinds().enumerate().map(|(i, _)| (Field::Kind(i), String::new())).collect()
            } else {
                self.place(button(Field::AddStep), column(false), 0, font);
                list
            };
            // The selected step stays in the middle of a long list.
            let first = if self.picking { 0 } else { step.saturating_sub(5) };
            self.place(left, below(column(false)), first, font);
            self.place(button(Field::CloseSteps), column(true), 0, font);
            self.place(parts, below(column(true)), 0, font);
            return;
        }
        let top = self.list_bottom() + GAP + ROW;
        let area = Rect::new(400.0 - PANEL + GAP, top, PANEL - 2.0 * GAP, 300.0 - BAR - top);
        self.skipped = self.place(entities::fields(level, &self.types, id, data), area, self.skipped, font);
    }

    /// Puts settings below each other, from the `first` one on or an earlier one when there is room.
    /// Returns which one it is.
    fn place(&mut self, all: entities::Rows, area: Rect, first: usize, font: &PixelFont) -> usize {
        let mut rows: Vec<Row> =
            all.into_iter().map(|(field, value)| self.row(field, value, area, font)).collect();
        let mut first = first.min(rows.len().saturating_sub(1));
        let room = |rows: &[Row]| area.h - rows.iter().map(|r| r.rect.h).sum::<f32>();
        while first > 0 && room(&rows[first - 1..]) >= 0.0 {
            first -= 1;
        }
        self.more |= first > 0;
        let mut y = area.y;
        for mut row in rows.drain(first..) {
            if y + row.rect.h > area.bottom() {
                self.more = true;
                break;
            }
            row.rect.y = y;
            y += row.rect.h;
            self.rows.push(row);
        }
        return first;
    }

    /// One setting, with its text broken into lines.
    fn row(&self, field: Field, value: String, area: Rect, font: &PixelFont) -> Row {
        let measure = |text: &str| font.measure(text);
        let label = field.label();
        let shown = match self.typed.as_ref().filter(|t| t.field == field) {
            Some(typed) => format!("{}_", typed.text),
            None => value.clone(),
        };
        let shown = shown.replace('\n', " ");
        let beside = measure(&label) + 6.0;
        // Steps keep their number to the left of all lines. Other long texts start below their name.
        let step = matches!(field, Field::Step(_));
        let fits = beside + measure(&shown) <= area.w - 2.0;
        let left = if step || fits { beside } else { INDENT };
        let width = area.w - left - 2.0;
        let mut lines: Vec<String> =
            wrap(&shown, width, measure).into_iter().map(|l| shortened(l, width, measure)).collect();
        let typing = self.typed.as_ref().is_some_and(|t| t.field == field);
        if typing {
            // The end is where the typing happens.
            lines.drain(..lines.len().saturating_sub(MOST_LINES));
        } else if lines.len() > MOST_LINES {
            lines.truncate(MOST_LINES);
            lines[MOST_LINES - 1] += "...";
        }
        let own_line = !step && !fits;
        let count = (lines.len() + usize::from(own_line)).max(1);
        let rect = Rect::new(area.x, 0.0, area.w, ROW + (count - 1) as f32 * LINE);
        return Row { rect, field, value, label, lines, left, own_line };
    }

    /// What the settings are about.
    fn chosen(&self) -> Option<Id> {
        match self.tool {
            Tool::Level => Some(Id::Level),
            Tool::Entities => self.selected,
            _ => None,
        }
    }

    fn list_bottom(&self) -> f32 {
        match self.tool {
            Tool::Level => BAR,
            Tool::Entities if self.selected.is_some() => SETTINGS,
            _ => 300.0 - BAR,
        }
    }

    fn brush_cells(&self, [x, y]: Cell) -> impl Iterator<Item = Cell> + use<> {
        // Single tiles go down one at a time.
        let size = if self.tool == Tool::Tiles { 1 } else { self.brush };
        let from = -(size - 1) / 2;
        return (from..from + size).flat_map(move |j| (from..from + size).map(move |i| [x + i, y + j]));
    }

    fn paint(&self, level: &mut Level, session: &Session, center: Cell, take_away: bool) {
        let pick = self.picks[self.tool as usize];
        for cell in self.brush_cells(center) {
            match self.tool {
                Tool::Ground => level::paint_ground(level, &self.catalog, pick, cell, !take_away),
                Tool::Tiles if take_away => level::erase_tile(level, &self.catalog, cell),
                Tool::Tiles => match &self.tiles[pick] {
                    Single::Sprite(sprite) => {
                        let layer = self.tile_layer(session.game.data);
                        level::paint_tile(level, &self.catalog, layer, sprite, cell);
                    }
                    Single::Shape { ground, corners } => {
                        level::set_corners(level, &self.catalog, *ground, cell, *corners);
                    }
                },
                Tool::Clear => {
                    let [x, y, w, h] = cell_rect(cell);
                    let (data, middle) = (session.game.data, [x + w / 2.0, y + h / 2.0]);
                    while let Some(entity) = entities::at(level, data, &self.types, middle, true) {
                        level.entities.remove(entity);
                    }
                    level::clear(level, &self.catalog, cell);
                }
                Tool::Move | Tool::Entities | Tool::Level => {}
            }
        }
    }

    /// The layer picked with L, or else the one that the picked tile is in elsewhere in the game.
    fn tile_layer(&self, data: &GameData) -> LayerKind {
        let sprite = match &self.tiles[self.picks[Tool::Tiles as usize]] {
            Single::Sprite(sprite) => sprite,
            // Belongs to its ground, wherever that is.
            Single::Shape { ground, .. } => return self.catalog.grounds[*ground].layer,
        };
        if sprite == INVISIBLE_WALL {
            return LayerKind::Wall; // it would do nothing in another one
        }
        if let Some(layer) = self.layer {
            return layer;
        }
        let has =
            |level: &Level, kind| level.layers.get(kind).tiles.iter().any(|t| t.frames.contains(sprite));
        let mut used = data.levels.values().filter_map(|l| LayerKind::ALL.into_iter().find(|k| has(l, *k)));
        return used.next().unwrap_or_else(|| {
            let mut walls = self.catalog.grounds.iter().flat_map(|g| &g.tiles).flatten();
            return if walls.any(|w| w == sprite) { LayerKind::Wall } else { LayerKind::Background };
        });
    }

    /// The picture of a single tile when it is at this place.
    fn single(&self, index: usize, cell: Cell) -> String {
        match &self.tiles[index] {
            Single::Sprite(sprite) => sprite.clone(),
            Single::Shape { ground, corners } => self.catalog.grounds[*ground].sprite(*corners, cell),
        }
    }

    // ---------- the panel ----------

    /// How long the list is.
    fn entries(&self) -> usize {
        match self.tool {
            Tool::Ground => self.catalog.grounds.len(),
            Tool::Tiles => self.tiles.len(),
            Tool::Entities => self.palette.len(),
            _ => 0,
        }
    }

    /// The button above the list that turns clicks into taking away.
    fn button(&self) -> Option<Rect> {
        let shown = self.tool == Tool::Entities;
        return shown.then(|| Rect::new(400.0 - PANEL + GAP, BAR + GAP, PANEL - 2.0 * GAP, ROW + 1.0));
    }

    fn button_height(&self) -> f32 {
        self.button().map_or(0.0, |b| b.h + GAP)
    }

    /// The places of all entries in pixels of art, before scrolling.
    fn slots(&self, data: &GameData) -> Vec<Rect> {
        let unit = self.height() / HEIGHTS[0];
        let left = self.height() * 4.0 / 3.0 - (PANEL - GAP) * unit;
        let (width, mut at, mut tall) = ((PANEL - 2.0 * GAP) * unit, Vec2::ZERO, 0.0f32);
        let mut slots = Vec::new();
        for index in 0..self.entries() {
            let size = match self.tool {
                Tool::Ground => vec2(((PANEL - 3.0 * GAP) / 2.0).floor() * unit, 32.0 + NAME * unit),
                Tool::Entities => {
                    let [_, _, w, h] = self.palette[index].look(data, &self.types).1;
                    vec2(w, h)
                }
                _ => vec2(16.0, 16.0),
            };
            if at.x > 0.0 && at.x + size.x > width {
                at = vec2(0.0, at.y + tall + GAP);
                tall = 0.0;
            }
            slots.push(Rect::new(
                left + at.x,
                (BAR + GAP + self.button_height()) * unit + at.y,
                size.x,
                size.y,
            ));
            at.x += size.x + if self.tool == Tool::Tiles { 0.0 } else { GAP };
            tall = tall.max(size.y);
            if self.tool == Tool::Tiles {
                tall = size.y - GAP;
            }
        }
        return slots;
    }

    /// How far the list is scrolled, but never beyond its end.
    fn scroll(&self, data: &GameData) -> f32 {
        let slots = self.slots(data);
        let bottom = slots.iter().map(|s| s.bottom()).fold(0.0, f32::max);
        let visible = self.height() * (self.list_bottom() - GAP) / HEIGHTS[0];
        return self.scrolls[self.tool as usize].min((bottom - visible).max(0.0));
    }

    fn scrolled(&self, data: &GameData) -> Vec<Rect> {
        let scroll = self.scroll(data);
        return self.slots(data).into_iter().map(|s| s.offset(vec2(0.0, -scroll))).collect();
    }

    fn press_ui(&mut self, work: &mut Work, session: &Session, input: &Input) {
        let (mouse, data) = (input.mouse, session.game.data);
        let at = self.to_ui(mouse);
        let row = self.rows.iter().find(|r| r.rect.contains(at)).cloned();
        if let (Some(id), Some(row)) = (self.chosen(), row) {
            return self.press_field(work, session, input.left, id, row.field, row.value);
        }
        if self.step.is_some() && STEPS.contains(at) {
            return;
        }
        if self.button().is_some_and(|b| b.contains(at)) {
            self.removing = !self.removing;
            self.select(None);
            return;
        }
        if (0.0..BAR).contains(&at.y) {
            let index = (at.x / (400.0 / TOOLS.len() as f32)).floor() as usize;
            if let Some((tool, _)) = TOOLS.get(index) {
                self.tool = *tool;
                self.tool_changed();
            }
        } else if self.has_panel() && at.y < self.list_bottom() {
            let at = self.to_picture(mouse);
            if let Some(index) = self.scrolled(data).iter().position(|s| s.contains(at)) {
                self.picks[self.tool as usize] = index;
                self.removing = false;
                if self.tool == Tool::Entities {
                    // Enemies have settings before there is one in the level.
                    let kind = match &self.palette[index] {
                        Entity::Enemy(enemy) => self.types.keys().position(|n| *n == enemy.name),
                        _ => None,
                    };
                    self.select(kind.map(Id::Type));
                }
                self.message = match self.tool {
                    Tool::Entities => self.palette[index].name(),
                    _ => String::new(),
                };
                self.layer = None;
            }
        }
    }

    /// One of the settings was clicked.
    fn press_field(
        &mut self,
        work: &mut Work,
        session: &Session,
        forward: bool,
        id: Id,
        field: Field,
        value: String,
    ) {
        let data = session.game.data;
        let (things, now) = entities::things(&work.level, id, &field, data);
        if !things.is_empty() {
            self.selecting = Some(Select::new(id, field, things, now));
            return;
        }
        match (&field, id) {
            _ if field.typed() => {
                self.typed = Some(Typed { id, field, text: value.clone(), before: value });
            }
            (Field::Remove, _) => {
                work.remember();
                if let Id::Entity(entity) = id {
                    work.level.entities.remove(entity);
                }
                self.select(None);
            }
            (Field::Copy, _) => {
                let Some(name) = entities::type_name(&work.level, &self.types, id) else { return };
                self.remember(work, id);
                let Some(new) = entities::copy_type(&mut self.types, &name) else { return };
                self.palette = palette(&self.catalog, &self.types);
                let is_new = |t: &Entity| matches!(t, Entity::Enemy(e) if e.name == new);
                self.picks[Tool::Entities as usize] = self.palette.iter().position(is_new).unwrap_or(0);
                self.select(self.types.keys().position(|n| *n == new).map(Id::Type));
                self.message = format!("Click the map to add {new}");
            }
            (Field::Steps, Id::Entity(person)) => {
                if entities::npc_mut(&mut work.level, person).is_some_and(|n| n.steps.is_empty()) {
                    work.remember();
                    entities::own_steps(&mut work.level, person, data);
                }
                self.step = Some(0);
            }
            (Field::Open(level), _) => self.wanted = Some(Wanted::Open(*level)),
            (Field::CameraHere, _) => {
                work.remember();
                work.level.camera.center = self.center.round().into();
            }
            (Field::CameraMode, _) => {
                work.remember();
                let camera = &mut work.level.camera;
                camera.follow_player = !camera.follow_player;
                if !camera.follow_player {
                    // Stays where the picture is now.
                    camera.center = self.center.round().into();
                }
            }
            (Field::Part(_, Part::Kind), _) => self.picking = !self.picking,
            (Field::Kind(kind), Id::Entity(person)) => {
                let around = self.around(work, session);
                work.remember();
                let Some(Npc { steps, .. }) = entities::npc_mut(&mut work.level, person) else { return };
                let step = self.step.unwrap_or(0).min(steps.len() - 1);
                steps::set_kind(steps, step, *kind, &around);
                self.picking = false;
            }
            (Field::Part(step, Part::AddElse), Id::Entity(person)) => {
                work.remember();
                let Some(Npc { steps, .. }) = entities::npc_mut(&mut work.level, person) else { return };
                self.step = Some(steps::add_else(steps, *step));
                self.picking = true;
            }
            (Field::Step(step), _) => self.step = Some(*step),
            (Field::CloseSteps, _) => (self.step, self.picking) = (None, false),
            (Field::AddStep, Id::Entity(person)) => {
                work.remember();
                let Some(Npc { steps, .. }) = entities::npc_mut(&mut work.level, person) else { return };
                let after = self.step.unwrap_or(0).min(steps.len() - 1);
                steps::add(steps, after);
                (self.step, self.picking) = (Some(after + 1), true);
            }
            _ => {
                let around = self.around(work, session);
                self.remember(work, id);
                entities::turn(&mut work.level, &mut self.types, id, &field, forward, &around);
                if let (Some(step), Id::Entity(person)) = (&mut self.step, id)
                    && let Some(npc) = entities::npc_mut(&mut work.level, person)
                {
                    *step = (*step).min(npc.steps.len() - 1);
                }
            }
        }
    }

    // ---------- drawing ----------

    pub fn draw(
        &mut self,
        screen: &mut Screen,
        world: &World,
        sprites: &Sprites,
        font: &PixelFont,
        mouse: Vec2,
    ) {
        // Out of the list for a moment, so that the settings can be placed.
        let Some((id, mut work)) = self.open.and_then(|id| self.works.remove_entry(&id)) else { return };
        if let (Some(step), Some(Id::Entity(person))) = (&mut self.step, self.selected) {
            let count = entities::npc_mut(&mut work.level, person).map_or(0, |n| n.steps.len());
            *step = (*step).min(count.saturating_sub(1));
        }

        self.lay_out(&work.level, world.data, font);
        let (level, height) = (&work.level, self.height());
        let hover = self.over_map(mouse).then(|| self.to_level(mouse));
        let draw_map = || {
            let view = screen::view(height, self.center);
            draw_level(world, level, sprites, self.center, view, get_time() as f32, Some(&self.types));
            self.draw_marks(world, level, sprites, hover);
        };

        let draw_ui = || {
            let canvas = Canvas::new(height, font);
            self.draw_ui(&work, world.data, sprites, canvas, hover);
            if let Some(select) = &self.selecting {
                select.draw(world.data, sprites, canvas, self.to_ui(mouse));
            }
        };
        self.area = screen.draw(height, self.center, PURPLE, true, draw_map, draw_ui);
        self.works.insert(id, work);
    }

    /// Lines and boxes over the level.
    fn draw_marks(&self, world: &World, level: &Level, sprites: &Sprites, hover: Option<Vec2>) {
        let fill = |[x, y, w, h]: [f32; 4], color| draw_rectangle(x, y, w, h, color);
        let frame = |[x, y, w, h]: [f32; 4], color| {
            fill([x, y, w, 1.0], color);
            fill([x, y + h - 1.0, w, 1.0], color);
            fill([x, y + 1.0, 1.0, h - 2.0], color);
            fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], color);
        };
        if self.grid {
            let half = vec2(self.height() * 4.0 / 3.0, self.height()) / 2.0;
            let [left, top] = cell_at((self.center - half).into());
            let [right, bottom] = cell_at((self.center + half).into());
            let size = [(right - left + 1) * CELL, (bottom - top + 1) * CELL].map(|v| v as f32);
            for x in left..=right {
                fill([(x * CELL) as f32, (top * CELL) as f32, 1.0, size[1]], GRID);
            }
            for y in top..=bottom {
                fill([(left * CELL) as f32, (y * CELL) as f32, size[0], 1.0], GRID);
            }
        }
        if self.blocks {
            let entities = level.entities.iter().filter_map(|e| e.blocks(&self.types));
            level.blocks(CELL as f32).chain(entities).for_each(|s| fill(s, RED));
        }
        if self.tool == Tool::Move {
            // Gold is what blocks the way. The rest can be dragged too, and shows where when the mouse is there.
            level.entities.iter().filter_map(|e| e.blocks(&self.types)).for_each(|area| frame(area, GOLD));
            for (i, (_, _, area)) in spots(level).into_iter().enumerate() {
                let blocks = i > 0 && level.entities[i - 1].blocks(&self.types).is_some();
                let pointed = hover.is_some_and(|at| crate::physics::rect(area).contains(at));
                if i == 0 || (pointed && !blocks) {
                    frame(area, WHITE);
                }
            }
        }
        if self.tool == Tool::Entities {
            for (i, entity) in level.entities.iter().enumerate() {
                // Doors without a picture would be hard to find.
                let hidden = entity.look(world.data, &self.types).0.is_none();
                let selected = self.selected == Some(Id::Entity(i));
                if hidden || selected {
                    frame(entity.area(world.data, &self.types), if selected { WHITE } else { GOLD });
                }
            }
        }
        if self.tool == Tool::Level {
            let (camera, half) = (&level.camera, vec2(200.0, 150.0));
            let bounds = crate::physics::rect(camera.bounds);
            // Everything that can be seen while playing.
            let [corner, end] = match (camera.follow_player, camera.stays_inside) {
                (true, true) => {
                    let area = crate::physics::rect(level.area(CELL as f32));
                    [area.point(), area.point() + area.size()]
                }
                (true, false) => [bounds.point() - half, bounds.point() + bounds.size() + half],
                (false, _) => [Vec2::from(camera.center) - half, Vec2::from(camera.center) + half],
            };
            let size = end - corner;
            frame([corner.x, corner.y, size.x, size.y], GOLD);
            let [x, y] = level.player_start;
            frame([x - 8.0, y - 16.0, 16.0, 32.0], WHITE);
            return;
        }
        let Some(at) = hover else { return };
        if self.removing {
            if let Some(entity) = entities::at(level, world.data, &self.types, at.into(), true) {
                let area = level.entities[entity].area(world.data, &self.types);
                fill(area, RED);
                frame(area, PINK);
            }
            return;
        }
        match self.tool {
            Tool::Move => {}
            Tool::Entities => {
                if let Some(entity) = entities::at(level, world.data, &self.types, at.into(), false) {
                    return frame(level.entities[entity].area(world.data, &self.types), GOLD);
                }
                let template = &self.palette[self.picks[Tool::Entities as usize]];
                let [x, y] = template.placed(at.into(), &world.data.sprites);
                let (sprite, [left, top, w, h]) = template.look(world.data, &self.types);
                match sprite {
                    Some(sprite) => sprites.draw(sprite, vec2(x + left, y + top), GHOST, false),
                    None => frame([x + left, y + top, w, h], GOLD),
                }
            }
            _ => {
                let cells: Vec<Cell> = self.brush_cells(self.aim(at)).collect();
                if self.tool == Tool::Tiles {
                    let [x, y, ..] = cell_rect(cells[0]);
                    let sprite = self.single(self.picks[Tool::Tiles as usize], cells[0]);
                    sprites.draw(&sprite, vec2(x, y), GHOST, false);
                }
                let ([mut x, mut y, ..], mut size) =
                    (cell_rect(cells[0]), (cells.len() as f32).sqrt() * CELL as f32);
                if self.paints_walls() {
                    (x, y, size) = (x - CELL as f32, y - CELL as f32, size + CELL as f32);
                }
                frame([x, y, size, size], if self.tool == Tool::Clear { RED } else { GOLD });
            }
        }
    }

    fn draw_ui(&self, work: &Work, data: &GameData, sprites: &Sprites, canvas: Canvas, hover: Option<Vec2>) {
        let unit = self.height() / HEIGHTS[0];
        let (width, height) = (self.height() * 4.0 / 3.0, self.height());
        let text = |text: &str, x: f32, y: f32, color| canvas.text(text, vec2(x, y) * unit, color);
        self.draw_names(&work.level, canvas);
        if self.has_panel() {
            canvas.fill(Rect::new(width - PANEL * unit, 0.0, PANEL * unit, height), DARK);
            let pick = self.picks[self.tool as usize];
            for (index, slot) in self.scrolled(data).into_iter().enumerate() {
                if slot.y < (BAR + self.button_height()) * unit - slot.h / 2.0
                    || slot.bottom() > self.list_bottom() * unit
                {
                    continue;
                }
                if index == pick && !self.removing {
                    canvas.outlined(slot, GOLD, LIT);
                }
                match self.tool {
                    Tool::Ground => {
                        let ground = &self.catalog.grounds[index];
                        let left = ((slot.w - 48.0) / 2.0).floor();
                        // Three by two tiles from the middle of the pattern, or one end of a wall.
                        for (i, j) in (0..2).flat_map(|j| (0..3).map(move |i| (i, j))) {
                            let corners = [[8, 12, 4], [2, 3, 1]][j as usize][i as usize];
                            let sprite =
                                ground.sprite(if ground.thin { corners } else { ALL_CORNERS }, [i, j]);
                            let at = slot.point() + vec2(left, 0.0) + vec2(i as f32, j as f32) * CELL as f32;
                            canvas.art(sprites, &sprite, at, vec2(16.0, 16.0));
                        }
                        canvas.text(
                            &ground.name,
                            slot.point() + vec2(1.0, 32.0 + 9.0 * unit),
                            if index == pick { GOLD } else { WHITE },
                        );
                    }
                    Tool::Entities => match self.palette[index].look(data, &self.types).0 {
                        Some(sprite) => canvas.art(sprites, sprite, slot.point(), slot.size()),
                        None => canvas.outlined(slot, GOLD, DARK),
                    },
                    _ => canvas.art(sprites, &self.single(index, [0, 0]), slot.point(), slot.size()),
                }
            }
        }

        if let Some(b) = self.button() {
            // Covers what is scrolled away.
            canvas.fill(
                Rect::new(width - PANEL * unit, BAR * unit, PANEL * unit, self.button_height() * unit),
                DARK,
            );
            let area = Rect::new(b.x * unit, b.y * unit, b.w * unit, b.h * unit);
            canvas.outlined(
                area,
                if self.removing { GOLD } else { PINK },
                if self.removing { LIT } else { DARK },
            );
            let label = if self.removing { "Click what should go" } else { "Remove" };
            text(label, b.x + 4.0, b.y + 10.5, if self.removing { GOLD } else { PINK });
        }
        self.draw_settings(&work.level, canvas);

        canvas.fill(Rect::new(0.0, 0.0, width, BAR * unit), DARK);
        let tab = 400.0 / TOOLS.len() as f32;
        for (i, (tool, name)) in TOOLS.iter().enumerate() {
            let x = i as f32 * tab;
            if *tool == self.tool {
                canvas.fill(Rect::new(x * unit, 0.0, tab * unit, BAR * unit), LIT);
            }
            text(name, x + 3.0, 11.0, if *tool == self.tool { GOLD } else { WHITE });
        }

        canvas.fill(Rect::new(0.0, height - BAR * unit, width, BAR * unit), DARK);
        let place = hover.map_or(String::new(), |at| {
            let [x, y] = cell_at(at.into());
            return format!("  {x}, {y}");
        });
        let place = format!("{}{place}", work.level.name);
        text(&place, 5.0, 296.0, WHITE);
        // Moves only when a long name needs the room.
        let next =
            |start: f32, text: &str, usual: f32| (start + canvas.measure(text) / unit + 10.0).max(usual);
        let middle = next(5.0, &place, 110.0);
        let detail = match self.tool {
            Tool::Tiles => format!("Layer {:?}", self.tile_layer(data)),
            Tool::Ground | Tool::Clear => format!("Brush {}", self.brush),
            _ => String::new(),
        };
        text(&detail, middle, 296.0, WHITE);
        let unsaved = !work.saved || !self.types_saved || self.works.values().any(|w| !w.saved);
        let mut right = 396.0;
        if unsaved {
            right -= canvas.measure("not saved") / unit;
            text("not saved", right, 296.0, Color { a: 1.0, ..RED });
        }
        let left = if detail.is_empty() { middle } else { next(middle, &detail, 180.0) };
        text(&canvas.shortened(&self.message, (right - left - 4.0) * unit), left, 296.0, GOLD);
        if self.help {
            canvas.outlined(Rect::new(30.0 * unit, 22.0 * unit, 340.0 * unit, 250.0 * unit), GOLD, DARK);
            for (i, line) in HELP.iter().enumerate() {
                text(line, 38.0, 38.0 + i as f32 * 14.0, WHITE);
            }
        }
    }
}

impl Editor {
    /// Doors and people have their name above them, and doors where they lead.
    fn draw_names(&self, level: &Level, canvas: Canvas) {
        if !matches!(self.tool, Tool::Entities | Tool::Move | Tool::Level) || self.step.is_some() {
            return;
        }
        let unit = self.height() / HEIGHTS[0];
        let corner = self.center - (vec2(self.height() * 4.0 / 3.0, self.height()) / 2.0).floor();
        let line = LINE * unit;
        let write = |text: &str, [x, y]: [f32; 2], up: f32, color| {
            let at = vec2(x, y) - corner - vec2(0.0, up);
            canvas.bordered_text(text, at, color);
        };
        for npc in level.npcs() {
            // People from Unity have a number at the end that says nothing.
            write(
                npc.name.split('(').next().unwrap_or_default().trim(),
                npc.position,
                18.0 + line / 2.0,
                WHITE,
            );
        }
        for door in level.doors() {
            let locked = door.load == DoorLoad::NoEnter;
            let goal = if locked { "locked".into() } else { format!("to {}", entities::goal(door)) };
            write(&door.tag, door.position, 16.0 + line * 1.5, GOLD);
            write(&goal, door.position, 16.0 + line * 0.5, WHITE);
        }
        write("start", level.player_start, -18.0 - line / 2.0, GOLD);
    }

    fn draw_settings(&self, level: &Level, canvas: Canvas) {
        let Some(id) = self.chosen() else { return };
        let unit = self.height() / HEIGHTS[0];
        let scaled = |r: Rect| Rect::new(r.x * unit, r.y * unit, r.w * unit, r.h * unit);
        let write = |text: &str, x: f32, y: f32, color| canvas.text(text, vec2(x, y) * unit, color);
        if self.step.is_some() {
            canvas.outlined(scaled(STEPS), GOLD, DARK);
            canvas.fill(scaled(Rect::new(STEPS.x + STEPS.w / 2.0, STEPS.y, 1.0, STEPS.h)), LIT);
        } else {
            let (left, top) = (400.0 - PANEL, self.list_bottom());
            canvas.fill(scaled(Rect::new(left, top, PANEL, 300.0 - top)), DARK);
            canvas.fill(scaled(Rect::new(left, top, PANEL, 1.0)), LIT);
            let hint = if self.more { "scroll" } else { "" };
            let wide = canvas.measure(hint) / unit;
            write(hint, 400.0 - GAP - wide, top + GAP + 9.0, GRAY);
            let title =
                canvas.shortened(&entities::title(level, &self.types, id), (PANEL - 3.0 * GAP - wide) * unit);
            write(&title, left + GAP, top + GAP + 9.0, GOLD);
        }
        for row in &self.rows {
            let Row { rect, field, .. } = row;
            let typing = self.typed.as_ref().is_some_and(|t| t.field == *field);
            let now = match field {
                Field::Step(step) => self.step == Some(*step),
                Field::Part(_, Part::Kind) => self.picking,
                _ => typing,
            };
            if now {
                canvas.fill(scaled(*rect), LIT);
            }
            let color = if field.removes() {
                PINK
            } else if field.is_button() || matches!(field, Field::Kind(_)) {
                GOLD
            } else {
                GRAY
            };
            write(&row.label, rect.x + 1.0, rect.y + 9.5, color);
            for (i, line) in row.lines.iter().enumerate() {
                let y = rect.y + 9.5 + (i + usize::from(row.own_line)) as f32 * LINE;
                write(line, rect.x + row.left, y, WHITE);
            }
        }
    }
}

/// Everything there is to add: people first, then every type of enemy, then the rest.
fn palette(catalog: &Catalog, types: &Types) -> Vec<Entity> {
    let (people, rest): (Vec<_>, Vec<_>) =
        catalog.entities.iter().cloned().partition(|t| matches!(t, Entity::Npc(_)));
    let enemies = types.keys().map(|name| Enemy { name: name.clone(), position: [0.0, 0.0] });
    return people.into_iter().chain(enemies.map(Entity::Enemy)).chain(rest).collect();
}

/// Every tile there is, apart from the parts of entities.
fn all_tiles(catalog: &Catalog, data: &GameData) -> Vec<Single> {
    let sheets = ["beach.png", "ship.png", "objects.png"];
    let walls: Vec<_> = catalog.grounds.iter().flat_map(|g| &g.tiles).flatten().collect();
    let mut found = Vec::new();
    for (name, sprite) in &data.sprites {
        let Some(sheet) = sheets.iter().position(|s| *s == sprite.texture) else { continue };
        let [x, y, w, h] = sprite.rect;
        // The sheet with the objects also has corners of walls.
        let part = catalog.lifted.contains(name)
            || (sheet == 2 && !walls.contains(&name) && !catalog.on_top.contains(name));
        if [w, h] == [CELL as f32; 2] && !part {
            found.push((sheet, y as i32, x as i32, name));
        }
    }
    found.sort();
    // The same picture can have two names.
    found.dedup_by_key(|(sheet, y, x, _)| (*sheet, *y, *x));
    let singles = found.into_iter().map(|(.., name)| Single::Sprite(name.clone()));
    let grounds = catalog.grounds.iter().enumerate().filter(|(_, g)| !g.thin);
    let shapes = grounds
        .flat_map(|(ground, _)| (1..=ALL_CORNERS).map(move |corners| Single::Shape { ground, corners }));
    let first = std::iter::once(Single::Sprite(INVISIBLE_WALL.into()));
    return first.chain(singles).chain(shapes).collect();
}
