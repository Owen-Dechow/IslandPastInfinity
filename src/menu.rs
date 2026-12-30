//! The party menu on Z: who is in the party, what they carry, and using it outside of battles.

use crate::{
    battle::{heal, max_life, roll, toggle_badge},
    data::{Badge, BadgeKind, EffectKind, GameData, Item, Spell, Unit},
    input::{Arrow, Input},
    render::Sprites,
    style::{
        COIN, CRITICAL, EDGE, FAINT, GOLD, GOOD, HEART, INSET, PINK, RAISED, SELECTED, STAR, Sign, UNUSED,
        badge_sign, effect_sign, life_color,
    },
    ui_draw::{BASELINE, Canvas, wrap},
};
use macroquad::prelude::*;

const OPEN_SECONDS: f32 = 0.15;
const POPUP_SECONDS: f32 = 1.2;
/// Parts of a full life bar per second.
const BAR_SPEED: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Items,
    Magic,
    Badges,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Items, Self::Magic, Self::Badges];

    fn title(self) -> &'static str {
        match self {
            Self::Items => "Items",
            Self::Magic => "Magic",
            Self::Badges => "Badges",
        }
    }

    fn empty(self) -> &'static str {
        match self {
            Self::Items => "The bag is empty.",
            Self::Magic => "No spells learned yet.",
            Self::Badges => "No badges yet.",
        }
    }

    fn row_height(self) -> f32 {
        if self == Self::Badges { 24.0 } else { 13.0 }
    }
}

/// What the arrow keys move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Person,
    List,
    /// Who the selected item or spell is for.
    Target,
}

#[derive(Debug, Clone, Copy)]
enum Thing {
    Item(&'static Item),
    Spell(&'static Spell),
    Badge(&'static Badge),
}

/// A line of the list. Equal items share one.
#[derive(Debug)]
struct Row {
    thing: Thing,
    /// Of the last one, in the unit's own list. Using that one up keeps the rows in their order.
    index: usize,
    count: usize,
}

struct Popup {
    person: usize,
    text: String,
    age: f32,
}

pub struct Menu {
    data: &'static GameData,
    person: usize,
    target: usize,
    tab: Tab,
    row: usize,
    focus: Focus,
    /// What just happened, and whether it worked. Goes away on the next key.
    message: Option<(String, bool)>,
    popups: Vec<Popup>,
    /// How full each life bar looks, from 0 to 1.
    bars: Vec<f32>,
    /// From 0 to 1 while it slides in.
    open: f32,
}

impl Menu {
    pub fn new(data: &'static GameData, party: &[Unit]) -> Self {
        return Self {
            data,
            person: 0,
            target: 0,
            tab: Tab::Items,
            row: 0,
            focus: if party.len() > 1 { Focus::Person } else { Focus::List },
            message: None,
            popups: Vec::new(),
            bars: party.iter().map(|u| life_part(data, u)).collect(),
            open: 0.0,
        };
    }

    /// Returns true when the player closes it.
    pub fn frame(&mut self, input: &Input, party: &mut [Unit], dt: f32) -> bool {
        self.open = (self.open + dt / OPEN_SECONDS).min(1.0);
        self.popups.iter_mut().for_each(|p| p.age += dt);
        self.popups.retain(|p| p.age < POPUP_SECONDS);
        for (bar, unit) in self.bars.iter_mut().zip(party.iter()) {
            let goal = life_part(self.data, unit);
            *bar += (goal - *bar).clamp(-BAR_SPEED * dt, BAR_SPEED * dt);
        }

        if input.menu.pressed {
            return true;
        }
        if input.arrow.is_some() || input.submit.pressed || input.cancel.pressed {
            self.message = None;
        }
        if let Some(arrow) = input.arrow {
            self.step(arrow, party);
        } else if input.submit.pressed {
            self.submit(party);
        } else if input.cancel.pressed {
            match self.focus {
                Focus::Target => self.focus = Focus::List,
                Focus::List if party.len() > 1 => self.focus = Focus::Person,
                Focus::List | Focus::Person => return true,
            }
        }
        return false;
    }

    fn step(&mut self, arrow: Arrow, party: &[Unit]) {
        let around = |at: usize, count: usize| match arrow {
            Arrow::Up => (at + count - 1) % count,
            _ => (at + 1) % count,
        };
        match (self.focus, arrow) {
            (Focus::Person, Arrow::Up | Arrow::Down) => {
                self.person = around(self.person, party.len());
                self.row = 0;
            }
            (Focus::Person, Arrow::Right) => self.focus = Focus::List,
            (Focus::Person, Arrow::Left) => {}
            (Focus::Target, Arrow::Up | Arrow::Down) => self.target = around(self.target, party.len()),
            (Focus::Target, _) => {}
            (Focus::List, Arrow::Up | Arrow::Down) => {
                let count = self.rows(&party[self.person]).len();
                if count > 0 {
                    self.row = around(self.row, count);
                }
            }
            (Focus::List, Arrow::Left) if self.tab == Tab::Items => {
                if party.len() > 1 {
                    self.focus = Focus::Person;
                }
            }
            (Focus::List, _) => {
                let at = self.tab as usize;
                let to = if arrow == Arrow::Left { at - 1 } else { (at + 1).min(Tab::ALL.len() - 1) };
                if to != at {
                    (self.tab, self.row) = (Tab::ALL[to], 0);
                }
            }
        }
    }

    fn submit(&mut self, party: &mut [Unit]) {
        if self.focus == Focus::Person {
            self.focus = Focus::List;
            return;
        }
        let rows = self.rows(&party[self.person]);
        let Some(row) = rows.get(self.row) else { return };
        if let Thing::Badge(_) = row.thing {
            let unit = &mut party[self.person];
            if !toggle_badge(self.data, unit, row.index) {
                let text = format!("Only {} badges fit. Take one off first.", Unit::MAX_WORN);
                self.message = Some((text, false));
            }
            return;
        }
        if let Some(reason) = row.thing.blocked(&party[self.person]) {
            self.message = Some((reason.into(), false));
            return;
        }
        let everyone = matches!(row.thing, Thing::Spell(spell) if spell.affects_all);
        let targets = match self.focus {
            _ if everyone => (0..party.len()).collect(),
            Focus::Target => vec![self.target],
            _ if party.len() == 1 => vec![0],
            _ => {
                (self.focus, self.target) = (Focus::Target, self.person);
                return;
            }
        };
        self.apply(row, party, &targets);

        // Stay on the targets for as long as there is more to give.
        let rows = self.rows(&party[self.person]);
        let same = rows.get(self.row).is_some_and(|r| r.thing.title() == row.thing.title());
        if !same || rows[self.row].thing.blocked(&party[self.person]).is_some() {
            self.focus = Focus::List;
        }
        self.row = self.row.min(rows.len().saturating_sub(1));
    }

    /// Uses up the item or the magic, and heals. Nothing is wasted on people who are fine.
    fn apply(&mut self, row: &Row, party: &mut [Unit], targets: &[usize]) {
        let hurt = |unit: &Unit| unit.life < max_life(self.data, unit);
        if !targets.iter().any(|t| hurt(&party[*t])) {
            let text = match targets {
                [only] => format!("{} is already at full life.", party[*only].title),
                _ => "Everyone is already at full life.".into(),
            };
            self.message = Some((text, false));
            return;
        }
        let user = &mut party[self.person];
        let power = match row.thing {
            Thing::Item(item) => {
                user.items.remove(row.index);
                item.power
            }
            Thing::Spell(spell) => {
                user.magic -= spell.price;
                spell.power
            }
            Thing::Badge(_) => return,
        };
        let mut text = String::new();
        for &person in targets {
            let unit = &mut party[person];
            let before = unit.life;
            let full = heal(self.data, unit, roll(power));
            let gained = unit.life.saturating_sub(before);
            text = format!("{} gained {gained} life.", unit.title);
            if full {
                text += " All better!";
            }
            self.popups.push(Popup { person, text: format!("+{gained}"), age: 0.0 });
        }
        if targets.len() > 1 {
            text = "Everyone feels better.".into();
        }
        self.message = Some((text, true));
    }

    fn rows(&self, unit: &Unit) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        match self.tab {
            Tab::Items => {
                for (index, id) in unit.items.iter().enumerate() {
                    let item = &self.data.items[id];
                    let same = |r: &&mut Row| matches!(r.thing, Thing::Item(i) if std::ptr::eq(i, item));
                    match rows.iter_mut().find(same) {
                        Some(row) => (row.index, row.count) = (index, row.count + 1),
                        None => rows.push(Row { thing: Thing::Item(item), index, count: 1 }),
                    }
                }
            }
            Tab::Magic => {
                let spells = unit.spells.iter().map(|id| Thing::Spell(&self.data.magic[id]));
                rows.extend(spells.enumerate().map(|(index, thing)| Row { thing, index, count: 1 }));
            }
            Tab::Badges => {
                let badges = unit.badges.iter().enumerate();
                rows.extend(badges.map(|(index, b)| Row {
                    thing: Thing::Badge(&self.data.badges[&b.id]),
                    index,
                    count: 1,
                }));
            }
        }
        return rows;
    }
}

impl Thing {
    fn title(&self) -> &'static str {
        match self {
            Self::Item(item) => &item.title,
            Self::Spell(spell) => &spell.title,
            Self::Badge(badge) => &badge.title,
        }
    }

    /// Why this unit cannot use it right now, if so.
    fn blocked(&self, user: &Unit) -> Option<&'static str> {
        let (kind, outside, price) = match self {
            Self::Item(item) => (item.kind, item.outside_battle, 0),
            Self::Spell(spell) => (spell.kind, spell.outside_battle, spell.price),
            Self::Badge(_) => return None,
        };
        return match kind {
            _ if !outside => Some("Only works in battle."),
            _ if user.magic < price => Some("Not enough magic."),
            EffectKind::Heal => None,
            EffectKind::Attack | EffectKind::Special => Some("There is nothing to use it on here."),
        };
    }

    fn sign(&self) -> (Sign, Color) {
        match self {
            Self::Item(item) => effect_sign(item.kind),
            Self::Spell(spell) => effect_sign(spell.kind),
            Self::Badge(badge) => badge_sign(badge.kind),
        }
    }

    fn description(&self) -> String {
        let range =
            |[low, high]: [u8; 2]| if low == high { low.to_string() } else { format!("{low} to {high}") };
        let effect = |kind, power, all: bool| match kind {
            EffectKind::Heal if all => format!("Gives everyone {} life.", range(power)),
            EffectKind::Heal => format!("Gives back {} life.", range(power)),
            EffectKind::Attack if all => format!("Hits all enemies for {}.", range(power)),
            EffectKind::Attack => format!("Hits one enemy for {}.", range(power)),
            EffectKind::Special => "Nobody knows what it does.".into(),
        };
        return match self {
            Self::Item(item) => effect(item.kind, item.power, false),
            Self::Spell(spell) => {
                format!("{} Costs {} magic.", effect(spell.kind, spell.power, spell.affects_all), spell.price)
            }
            Self::Badge(badge) => badge_effect(badge),
        };
    }
}

/// What a badge is good for.
pub fn badge_effect(badge: &Badge) -> String {
    match badge.kind {
        BadgeKind::Attack => format!("Adds a strike of {} to every attack.", 1 + u32::from(badge.power)),
        BadgeKind::Defense => format!("Takes {} off an enemy's strike.", badge.power),
        BadgeKind::Health => format!("Good for {} life.", badge.power),
        BadgeKind::Magic | BadgeKind::Special => "It glows softly.".into(),
    }
}

fn life_part(data: &'static GameData, unit: &Unit) -> f32 {
    f32::from(unit.life) / f32::from(max_life(data, unit))
}

// ---------- drawing ----------

const WINDOW: Rect = Rect::new(24.0, 22.0, 352.0, 256.0);
const MARGIN: f32 = 8.0;
/// From the top of the window to the cards and the list.
const TOP: f32 = 27.0;
const LEFT_WIDTH: f32 = 122.0;
const CARD_HEIGHT: f32 = 46.0;
const CARD_GAP: f32 = 4.0;
const CARDS: usize = 4;
const LIST_HEIGHT: f32 = 138.0;
const DETAIL_HEIGHT: f32 = 54.0;
const LINE: f32 = 11.0;

impl Menu {
    pub fn draw(&self, party: &[Unit], sprites: &Sprites, canvas: Canvas) {
        let open = 1.0 - (1.0 - self.open).powi(3);
        canvas.cover(Color::new(0.0, 0.0, 0.0, 0.6 * open));
        let window = Rect { y: (WINDOW.y + (1.0 - open) * canvas.size.y).round(), ..WINDOW };
        canvas.window(window);

        let left = Rect::new(window.x + MARGIN, window.y + TOP, LEFT_WIDTH, 0.0);
        canvas.text("Party", vec2(left.x, window.y + 18.0), GOLD);
        let skipped = scrolled(self.pointed_person(), party.len(), CARDS);
        for (i, unit) in party.iter().enumerate().skip(skipped).take(CARDS) {
            let y = left.y + (i - skipped) as f32 * (CARD_HEIGHT + CARD_GAP);
            self.draw_card(i, unit, Rect { y, h: CARD_HEIGHT, ..left }, sprites, canvas);
        }

        let gold: u32 = party.iter().map(|u| u.gold).sum();
        let bottom = window.bottom() - MARGIN;
        canvas.pattern(&COIN, vec2(left.x, bottom - 7.0), GOLD);
        canvas.text(&format!("{gold} gold"), vec2(left.x + 11.0, bottom), GOLD);

        let x = left.right() + MARGIN;
        let right = Rect::new(x, window.y + TOP, window.right() - MARGIN - x, LIST_HEIGHT);
        self.draw_tabs(right, window.y + MARGIN, canvas);
        let unit = &party[self.person];
        let rows = self.rows(unit);
        self.draw_list(&rows, unit, right, sprites, canvas);
        let detail = Rect { y: right.bottom() + CARD_GAP, h: DETAIL_HEIGHT, ..right };
        self.draw_detail(rows.get(self.row), unit, detail, canvas);

        let hint = match self.focus {
            Focus::Person => "Space: look inside    Z: close",
            Focus::List if rows.is_empty() => "Arrows: look around    Z: close",
            Focus::List if self.tab == Tab::Badges => match rows.get(self.row) {
                Some(row) if unit.badges[row.index].equipped => "Space: take off    Z: close",
                _ => "Space: put on    Z: close",
            },
            Focus::List => "Space: use    Arrows: look around    Z: close",
            Focus::Target => "Space: give    Escape: back",
        };
        canvas.text(hint, vec2(right.right() - canvas.measure(hint), bottom), FAINT);

        for popup in &self.popups {
            if (skipped..skipped + CARDS).contains(&popup.person) {
                let row = (popup.person - skipped) as f32;
                let card = left.y + row * (CARD_HEIGHT + CARD_GAP);
                let part = popup.age / POPUP_SECONDS;
                let color = Color { a: (2.0 - 2.0 * part).min(1.0), ..GOOD };
                canvas.bordered_text(&popup.text, vec2(left.x + 17.0, card + 14.0 - 12.0 * part), color);
            }
        }
    }

    fn pointed_person(&self) -> usize {
        if self.focus == Focus::Target { self.target } else { self.person }
    }

    fn draw_card(&self, index: usize, unit: &Unit, card: Rect, sprites: &Sprites, canvas: Canvas) {
        let current = index == self.pointed_person();
        let choosing = current && self.focus != Focus::List;
        let edge = if choosing { GOLD } else { EDGE };
        canvas.outlined(card, edge, if current { SELECTED } else { RAISED });

        let portrait = Rect::new(card.x + 4.0, card.y + 4.0, 26.0, card.h - 8.0);
        canvas.fill(portrait, FAINT);
        sprites.draw_standing(&unit.sprite, vec2(portrait.center().x, portrait.bottom() - 2.0), WHITE, false);

        let x = portrait.right() + 6.0;
        let room = card.right() - 5.0 - x;
        canvas.text(&canvas.shortened(&unit.title, room), vec2(x, card.y + 13.0), WHITE);
        let bar = Rect::new(x, card.y + 18.0, room, 4.0);
        let part = self.bars.get(index).copied().unwrap_or(1.0);
        canvas.fill(bar, INSET);
        canvas.fill(Rect { w: bar.w * part, ..bar }, life_color(part));
        let line = card.y + 35.0;
        canvas.pattern(&HEART, vec2(x, line - 7.0), PINK);
        let life = format!("{}/{}", unit.life, max_life(self.data, unit));
        canvas.text(&life, vec2(x + 10.0, line), WHITE);
        if unit.magic > 0 || !unit.spells.is_empty() {
            let magic = unit.magic.to_string();
            let end = card.right() - 4.0 - canvas.measure(&magic);
            canvas.pattern(&STAR, vec2(end - 10.0, line - 7.0), SKYBLUE);
            canvas.text(&magic, vec2(end, line), WHITE);
        }
    }

    fn draw_tabs(&self, list: Rect, top: f32, canvas: Canvas) {
        let width = ((list.w + 3.0) / Tab::ALL.len() as f32).floor();
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            let on = tab == self.tab;
            let rect = Rect::new(list.x + i as f32 * width, top, width - 3.0, list.y - top - 3.0);
            canvas.fill(rect, if on { SELECTED } else { RAISED });
            let color = if on { WHITE } else { FAINT };
            canvas.centered_text(tab.title(), rect.center(), color);
            if on {
                let color = if self.focus == Focus::List { GOLD } else { EDGE };
                canvas.fill(Rect { y: rect.bottom(), h: 2.0, ..rect }, color);
            }
        }
    }

    fn draw_list(&self, rows: &[Row], unit: &Unit, list: Rect, sprites: &Sprites, canvas: Canvas) {
        canvas.outlined(list, EDGE, INSET);
        if rows.is_empty() {
            canvas.centered_text(self.tab.empty(), list.center(), FAINT);
            return;
        }
        let height = self.tab.row_height();
        let most = ((list.h - 4.0) / height) as usize;
        let skipped = scrolled(self.row, rows.len(), most);
        for (i, row) in rows.iter().enumerate().skip(skipped).take(most) {
            let line =
                Rect::new(list.x + 2.0, list.y + 2.0 + (i - skipped) as f32 * height, list.w - 4.0, height);
            let middle = line.center().y.floor();
            let selected = i == self.row && self.focus != Focus::Person;
            if let Thing::Badge(badge) = row.thing {
                canvas.badge_row(badge, unit.badges[row.index].equipped, selected, line, sprites);
                continue;
            }
            if selected {
                canvas.selection(line);
            }
            let usable = row.thing.blocked(unit).is_none();
            let x = line.x + 10.0;
            let (sign, color) = row.thing.sign();
            canvas.pattern(sign, vec2(x, middle - 3.0), if usable { color } else { UNUSED });
            let text = x + 12.0;
            let front = if usable { WHITE } else { FAINT };
            canvas.text(row.thing.title(), vec2(text, middle + 4.0), front);
            let end = line.right() - 4.0;
            match row.thing {
                Thing::Item(_) if row.count > 1 => {
                    let count = format!("x{}", row.count);
                    canvas.text(&count, vec2(end - canvas.measure(&count), middle + 4.0), front);
                }
                Thing::Item(_) => {}
                Thing::Spell(spell) => {
                    let price = spell.price.to_string();
                    let at = end - canvas.measure(&price);
                    canvas.pattern(
                        &STAR,
                        vec2(at - 10.0, middle - 3.0),
                        if usable { SKYBLUE } else { UNUSED },
                    );
                    canvas.text(&price, vec2(at, middle + 4.0), front);
                }
                Thing::Badge(_) => {}
            }
        }
        canvas.scroll_bar(list, skipped, most, rows.len());
    }

    fn draw_detail(&self, row: Option<&Row>, unit: &Unit, detail: Rect, canvas: Canvas) {
        canvas.outlined(detail, EDGE, INSET);
        let mut y = detail.y + 4.0 + BASELINE;
        let mut print = |text: &str, color| {
            for line in wrap(text, detail.w - 12.0, |t| canvas.measure(t)) {
                canvas.text(line, vec2(detail.x + 6.0, y), color);
                y += LINE;
            }
        };
        if let Some(row) = row {
            print(row.thing.title(), GOLD);
            print(&row.thing.description(), WHITE);
        }
        // An item that was just used up may have been the last one.
        if let Some((text, worked)) = &self.message {
            print(text, if *worked { GOOD } else { CRITICAL });
        } else if self.focus == Focus::Target {
            print("Who is it for?", GOLD);
        } else if let Some(row) = row {
            match row.thing.blocked(unit) {
                Some(reason) => print(reason, FAINT),
                None if matches!(row.thing, Thing::Badge(_)) => {
                    let worn = unit.badges[row.index].equipped;
                    let count = format!("{} of {} badges on.", unit.worn(), Unit::MAX_WORN);
                    let text = if worn { "On. " } else { "Off. " };
                    print(&(text.to_string() + &count), if worn { GOOD } else { FAINT });
                }
                None => print("Can be used now.", GOOD),
            }
        }
    }
}

/// How many entries to skip so that the selected one stays in the middle of a long list.
pub fn scrolled(selected: usize, count: usize, most: usize) -> usize {
    selected.saturating_sub(most / 2).min(count.saturating_sub(most))
}
