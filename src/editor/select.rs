//! The window that shows every item, badge or spell there is, to pick one with a click.

use super::{
    BAR, DARK, GAP, GOLD, HEIGHTS, LIT,
    entities::{Field, Id},
    steps::sorted,
};
use crate::{data::GameData, render::Sprites, ui_draw::Canvas};
use macroquad::prelude::*;

const WINDOW: Rect = Rect { x: 4.0, y: 19.0, w: 392.0, h: 262.0 };
const COLUMNS: usize = 3;
const ROW: f32 = 26.0;
const ROWS: usize = 9;
/// A badge has a picture this big.
const PICTURE: f32 = 22.0;

/// Something that a step or a chest can hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    Gold,
    Item(String),
    Spell(String),
    Badge(String),
}

impl Thing {
    pub fn items(data: &GameData) -> Vec<Self> {
        sorted(&data.items, |i| i.title.clone()).into_iter().map(Self::Item).collect()
    }

    pub fn spells(data: &GameData) -> Vec<Self> {
        sorted(&data.magic, |s| s.title.clone()).into_iter().map(Self::Spell).collect()
    }

    /// The kinds after each other, each by name.
    pub fn badges(data: &GameData) -> Vec<Self> {
        let order = |b: &crate::data::Badge| (format!("{:?}", b.kind), b.title.clone());
        sorted(&data.badges, order).into_iter().map(Self::Badge).collect()
    }

    /// Its name, and what it is good for.
    fn texts(&self, data: &GameData) -> [String; 2] {
        let range = |[low, high]: [u8; 2]| {
            if low == high { low.to_string() } else { format!("{low} to {high}") }
        };
        match self {
            Self::Gold => ["Gold".into(), "an amount".into()],
            Self::Item(id) => {
                let item = &data.items[id];
                [item.title.clone(), format!("item, {:?} {}", item.kind, range(item.power)).to_lowercase()]
            }
            Self::Spell(id) => {
                let spell = &data.magic[id];
                [
                    spell.title.clone(),
                    format!("magic, {:?} {}", spell.kind, range(spell.power)).to_lowercase(),
                ]
            }
            Self::Badge(id) => {
                let badge = &data.badges[id];
                [badge.title.clone(), format!("{:?} {}", badge.kind, badge.power).to_lowercase()]
            }
        }
    }
}

/// The open window.
pub struct Select {
    pub id: Id,
    pub field: Field,
    things: Vec<Thing>,
    now: Option<Thing>,
    /// Rows that are scrolled away.
    skipped: usize,
}

impl Select {
    pub fn new(id: Id, field: Field, things: Vec<Thing>, now: Option<Thing>) -> Self {
        let place = things.iter().position(|t| Some(t) == now.as_ref()).unwrap_or(0);
        let mut select = Self { id, field, things, now, skipped: 0 };
        select.skipped = (place / COLUMNS).saturating_sub(ROWS / 2).min(select.most());
        return select;
    }

    fn rows(&self) -> usize {
        self.things.len().div_ceil(COLUMNS)
    }

    /// How many rows can be scrolled away.
    fn most(&self) -> usize {
        self.rows().saturating_sub(ROWS)
    }

    pub fn scroll(&mut self, up: bool) {
        self.skipped = if up { self.skipped.saturating_sub(1) } else { (self.skipped + 1).min(self.most()) };
    }

    /// Everything that shows and where, in units of the UI.
    fn places(&self) -> impl Iterator<Item = (Rect, &Thing)> {
        let width = ((WINDOW.w - 2.0 * GAP - 4.0) / COLUMNS as f32).floor();
        let shown = self.things.iter().skip(self.skipped * COLUMNS).take(ROWS * COLUMNS);
        return shown.enumerate().map(move |(i, thing)| {
            let (x, y) = ((i % COLUMNS) as f32 * width, (i / COLUMNS) as f32 * ROW);
            return (Rect::new(WINDOW.x + GAP + x, WINDOW.y + BAR + 2.0 + y, width, ROW), thing);
        });
    }

    pub fn at(&self, at: Vec2) -> Option<Thing> {
        self.places().find(|(place, _)| place.contains(at)).map(|(_, thing)| thing.clone())
    }

    /// `mouse` is in units of the UI.
    pub fn draw(&self, data: &GameData, sprites: &Sprites, canvas: Canvas, mouse: Vec2) {
        let unit = canvas.size.y / HEIGHTS[0];
        let scaled = |r: Rect| Rect::new(r.x * unit, r.y * unit, r.w * unit, r.h * unit);
        let write = |text: &str, x: f32, y: f32, color| canvas.text(text, vec2(x, y) * unit, color);
        canvas.outlined(scaled(WINDOW), GOLD, DARK);
        write(&format!("{}: click one", self.field.label()), WINDOW.x + GAP + 2.0, WINDOW.y + 11.0, GOLD);
        let hint = if self.most() > 0 { "scroll for more    Escape: back" } else { "Escape: back" };
        write(hint, WINDOW.right() - GAP - canvas.measure(hint) / unit, WINDOW.y + 11.0, GRAY);
        for (place, thing) in self.places() {
            let now = self.now.as_ref() == Some(thing);
            if now || place.contains(mouse) {
                canvas.fill(scaled(place), LIT);
            }
            let mut x = place.x + 3.0;
            if let Thing::Badge(id) = thing {
                let at = vec2(x, place.y + 2.0) * unit;
                canvas.art(sprites, &data.badges[id].sprite, at, Vec2::splat(PICTURE * unit));
                x += PICTURE + 4.0;
            }
            let [name, detail] = thing.texts(data);
            let room = (place.right() - x) * unit;
            write(&canvas.shortened(&name, room), x, place.y + 11.0, if now { GOLD } else { WHITE });
            write(&canvas.shortened(&detail, room), x, place.y + 21.0, GRAY);
        }
        if self.most() > 0 {
            let track = ROWS as f32 * ROW;
            let part = track / self.rows() as f32;
            let y = WINDOW.y + BAR + 2.0 + part * self.skipped as f32;
            canvas.fill(scaled(Rect::new(WINDOW.right() - 3.0, y, 2.0, part * ROWS as f32)), GRAY);
        }
    }
}
