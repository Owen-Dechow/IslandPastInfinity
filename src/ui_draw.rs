//! Lays out and draws the UI in the small picture, so boxes, bars, signs and text all stay on the art's pixel
//! grid. The font is in `assets/fonts` and has one size, see `pixel_font.rs`.

use crate::{
    arena::{Arena, Fighter, Side, Tone},
    battle::{badges, max_life},
    data::{Badge, BadgeKind, GameData},
    pixel_font::{CAPITAL, PixelFont},
    render::{STAGE_DOWN, Sprites},
    style::{
        CHECK, CRITICAL, DARK_RED, EDGE, FAINT, GOLD, GOOD, HEART, INSET, MORE, BACKGROUND, PINK, POINTER, RAISED,
        SELECTED, SIGN_WIDTH, Sign, UNUSED, badge_sign, life_color,
    },
    ui::{Body, Choice, Panel, Place, Ui},
    world::World,
};
use macroquad::prelude::*;

/// The height that levels show. The editor can show more, and then needs bigger letters.
const NORMAL_HEIGHT: f32 = 300.0;
const LINE_HEIGHT: f32 = 10.0;
/// Text baseline, measured from the top of its line.
pub const BASELINE: f32 = 8.0;
const TEXT_MARGIN: f32 = 5.0;
/// How far the frame of a window reaches past it.
const FRAME: f32 = 3.0;
const PANEL_GAP: f32 = 2.0 * FRAME + 1.0;
const OPTION_HEIGHT: f32 = 13.0;
/// A longer menu scrolls.
const MOST_OPTIONS: usize = 8;
/// A sign in a row of them, with the room around it.
const SIGN_BOX: f32 = 13.0;
const COLUMN_GAP: f32 = 3.0;
/// Between a menu's frame and its options.
const MENU_MARGIN: f32 = 2.0;
/// Between the left of an option and its text, with the pointer in it.
const POINTER_ROOM: f32 = 10.0;
const SIGN_ROOM: f32 = SIGN_WIDTH + 4.0;
const NOTE_GAP: f32 = 10.0;

/// Between a panel and the edge of the picture.
fn edge_gap(screen: Vec2) -> f32 {
    (screen.x / 40.0).round()
}

/// A panel with everything placed, in pixels of art.
struct Placed<'a> {
    id: u32,
    rect: Rect,
    /// Lines of text with the top left of each.
    lines: Vec<(Vec2, String)>,
    /// The name of the selected sign and its baseline, for options that are only signs.
    name: Option<(Vec2, String)>,
    /// Everything is typed, so a key goes on.
    read: bool,
    options: Vec<(Rect, &'a Choice, bool)>,
    /// How many rows of options are above the ones that show, how many do, and how many there are.
    rows: [usize; 3],
}

fn layout<'a>(panels: &'a [Panel], screen: Vec2, measure: impl Fn(&str) -> f32) -> Vec<Placed<'a>> {
    let gap = edge_gap(screen);
    let mut placed: Vec<Placed> = Vec::new();
    for panel in panels {
        // Measured from the panel's own corner at first.
        let mut new = Placed {
            id: panel.id,
            rect: Rect::default(),
            lines: Vec::new(),
            name: None,
            read: false,
            options: Vec::new(),
            rows: [0; 3],
        };
        let size = match &panel.body {
            Body::Text { text, shown } => {
                let width = screen.x / 2.0;
                let wrapped = wrap(text, width - 2.0 * TEXT_MARGIN, &measure);
                let at = |row: usize| vec2(TEXT_MARGIN, TEXT_MARGIN + row as f32 * LINE_HEIGHT);
                let lines = reveal(&wrapped, *shown).into_iter().enumerate();
                new.lines = lines.map(|(row, line)| (at(row), line)).collect();
                new.read = *shown >= text.chars().count();
                vec2(width, wrapped.len() as f32 * LINE_HEIGHT + 2.0 * TEXT_MARGIN)
            }
            Body::Menu { options, selected, strip: true, .. } => {
                for (i, option) in options.iter().enumerate() {
                    let x = MENU_MARGIN + i as f32 * (SIGN_BOX + 1.0);
                    let rect = Rect::new(x, MENU_MARGIN, SIGN_BOX, SIGN_BOX);
                    new.options.push((rect, option, i == *selected));
                }
                let x = MENU_MARGIN + options.len() as f32 * (SIGN_BOX + 1.0) + 4.0;
                new.name = Some((vec2(x, MENU_MARGIN + 10.0), options[*selected].text.clone()));
                // As wide as the longest name, so the window keeps its size.
                let widest = options.iter().map(|o| measure(&o.text)).fold(0.0, f32::max);
                vec2(x + widest + 4.0, SIGN_BOX + 2.0 * MENU_MARGIN)
            }
            Body::Menu { options, columns, selected, .. } => {
                let columns = (*columns).clamp(1, options.len());
                let rows = options.len().div_ceil(columns);
                let shown = rows.min(MOST_OPTIONS);
                // The selected option stays in the middle of a list that is too long.
                let skipped = (selected / columns).saturating_sub(shown / 2).min(rows - shown);
                new.rows = [skipped, shown, rows];
                let mut x = MENU_MARGIN;
                for column in 0..columns {
                    let items = || options.iter().enumerate().skip(column).step_by(columns);
                    let width = items().map(|(_, o)| option_width(o, &measure)).fold(0.0, f32::max);
                    for (index, option) in items() {
                        let row = index / columns;
                        if (skipped..skipped + shown).contains(&row) {
                            let y = MENU_MARGIN + (row - skipped) as f32 * OPTION_HEIGHT;
                            let rect = Rect::new(x, y, width, OPTION_HEIGHT);
                            new.options.push((rect, option, index == *selected));
                        }
                    }
                    x += width + COLUMN_GAP;
                }
                vec2(x - COLUMN_GAP + MENU_MARGIN, shown as f32 * OPTION_HEIGHT + 2.0 * MENU_MARGIN)
            }
        };

        let other = |id| placed.iter().find(|p| p.id == id).expect("panels are placed in order").rect;
        let last = (screen - size - gap).max(Vec2::splat(gap));
        // Beside the other one, or partly over it when there is not enough room.
        let right_of = |r: Rect| vec2((r.right() + PANEL_GAP).min(last.x), gap);
        let at = match panel.place {
            Place::Corner => Vec2::splat(gap),
            Place::After(id) if other(id).bottom() + PANEL_GAP <= last.y => {
                vec2(gap, other(id).bottom() + PANEL_GAP)
            }
            Place::After(id) => right_of(other(id)),
        };
        new.rect = Rect::new(at.x, at.y, size.x, size.y);
        new.lines.iter_mut().for_each(|(p, _)| *p += at);
        new.name.iter_mut().for_each(|(p, _)| *p += at);
        new.options.iter_mut().for_each(|(rect, ..)| *rect = rect.offset(at));
        placed.push(new);
    }
    return placed;
}

fn option_width(option: &Choice, measure: impl Fn(&str) -> f32) -> f32 {
    let sign = if option.sign.is_some() { SIGN_ROOM } else { 0.0 };
    let note = if option.note.is_empty() { 0.0 } else { NOTE_GAP + measure(&option.note) };
    return POINTER_ROOM + sign + measure(&option.text) + note + 5.0;
}

/// Breaks text into lines at spaces. A word wider than a line sticks out.
pub fn wrap(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<&str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut start = 0;
        let mut end = 0; // end of the last word that fits
        for (space, _) in paragraph.match_indices(' ').chain([(paragraph.len(), "")]) {
            if end > start && measure(&paragraph[start..space]) > width {
                lines.push(&paragraph[start..end]);
                start = end + 1;
            }
            end = space;
        }
        lines.push(&paragraph[start..]);
    }
    return lines;
}

/// The first `shown` characters, spread over lines that already have their final breaks,
/// so a word never jumps to the next line while it is being typed.
fn reveal(lines: &[&str], shown: usize) -> Vec<String> {
    let mut left = shown;
    let mut out = Vec::new();
    for line in lines {
        if left == 0 {
            break;
        }
        out.push(line.chars().take(left).collect());
        left = left.saturating_sub(line.chars().count() + 1); // and the space or newline at the break
    }
    return out;
}

/// The small picture, measured in pixels of art from its top left.
#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub size: Vec2,
    font: &'a PixelFont,
}

impl<'a> Canvas<'a> {
    /// `height` is that of the picture.
    pub fn new(height: f32, font: &'a PixelFont) -> Self {
        Self { size: vec2(height * 4.0 / 3.0, height), font }
    }

    /// Pixels of art in one pixel of a letter: 1, unless the editor shows more than the game ever does.
    fn letters(&self) -> f32 {
        (self.size.y / NORMAL_HEIGHT).round().max(1.0)
    }

    /// Fills whole pixels.
    pub fn fill(&self, rect: Rect, color: Color) {
        let min = rect.point().round();
        let size = (rect.point() + rect.size()).round() - min;
        draw_rectangle(min.x, min.y, size.x, size.y, color);
    }

    #[cfg(feature = "editor")]
    pub fn art(&self, sprites: &Sprites, name: &str, at: Vec2, size: Vec2) {
        sprites.draw_sized(name, at.round(), size);
    }

    pub fn cover(&self, color: Color) {
        draw_rectangle(0.0, 0.0, self.size.x, self.size.y, color);
    }

    pub fn outlined(&self, r: Rect, outline: Color, color: Color) {
        let (min, max) = (r.point().round(), (r.point() + r.size()).round());
        let size = max - min;
        self.fill(Rect::new(min.x - 1.0, min.y - 1.0, size.x + 2.0, size.y + 2.0), outline);
        self.fill(r, color);
    }

    /// The gold frame and the dark blue that every window has. The frame goes around `rect`.
    pub fn window(&self, rect: Rect) {
        self.outlined(Rect::new(rect.x - 2.0, rect.y - 2.0, rect.w + 4.0, rect.h + 4.0), GOLD, BLACK);
        self.fill(rect, BACKGROUND);
    }

    /// The line that keys go to. It has a pointer at its left end.
    pub fn selection(&self, line: Rect) {
        self.fill(line, SELECTED);
        self.pattern(&POINTER, vec2(line.x + 3.0, line.center().y.floor() - 2.0), GOLD);
    }

    /// Where a list is, when there is more than fits.
    pub fn scroll_bar(&self, list: Rect, skipped: usize, shown: usize, count: usize) {
        if count > shown {
            let part = list.h / count as f32;
            let y = list.y + part * skipped as f32;
            self.fill(Rect::new(list.right() - 2.0, y, 2.0, part * shown as f32), EDGE);
        }
    }

    /// A badge with its picture, its name and whether it is worn.
    pub fn badge_row(&self, badge: &Badge, worn: bool, selected: bool, line: Rect, sprites: &Sprites) {
        if selected {
            self.selection(line);
        }
        let middle = line.center().y.floor();
        let x = line.x + 10.0;
        let color = if worn { WHITE } else { Color { a: 0.45, ..WHITE } };
        sprites.draw(&badge.sprite, vec2(x, line.y + 2.0), color, false);
        self.text(&badge.title, vec2(x + 26.0, middle + 4.0), if worn { WHITE } else { FAINT });
        let (sign, color) = badge_sign(badge.kind);
        let end = line.right() - 4.0;
        self.pattern(sign, vec2(end - 7.0, middle - 3.0), if worn { color } else { UNUSED });
        if worn {
            self.pattern(&CHECK, vec2(end - 20.0, middle - 3.0), GOOD);
        }
    }

    fn option(&self, option: &Choice, selected: bool, line: Rect) {
        if selected {
            self.selection(line);
        }
        let middle = line.center().y.floor();
        let mut x = line.x + POINTER_ROOM;
        if let Some((sign, color)) = option.sign {
            self.pattern(sign, vec2(x, middle - 3.0), if option.faint { UNUSED } else { color });
            x += SIGN_ROOM;
        }
        let color = if option.faint { FAINT } else { WHITE };
        self.text(&option.text, vec2(x, middle + 4.0), color);
        let end = line.right() - 4.0;
        self.text(&option.note, vec2(end - self.measure(&option.note), middle + 4.0), color);
    }

    fn sign_box(&self, option: &Choice, selected: bool, area: Rect) {
        if selected {
            let inside = Rect::new(area.x + 1.0, area.y + 1.0, area.w - 2.0, area.h - 2.0);
            self.outlined(inside, GOLD, SELECTED);
        }
        if let Some((sign, color)) = option.sign {
            self.pattern(sign, area.point() + 3.0, color);
        }
    }

    pub fn measure(&self, text: &str) -> f32 {
        self.font.measure(text) * self.letters()
    }

    /// As much of a text as there is room for.
    pub fn shortened(&self, text: &str, width: f32) -> String {
        shortened(text, width, |text| self.measure(text))
    }

    /// `at` is the left end of the baseline.
    pub fn text(&self, text: &str, at: Vec2, color: Color) {
        self.font.draw(text, at, self.letters(), color);
    }

    /// Centers the text around a point.
    pub fn centered_text(&self, text: &str, center: Vec2, color: Color) {
        // The last column of a letter is the empty one before the next.
        let half = vec2(1.0 - self.measure(text), CAPITAL * self.letters()) / 2.0;
        self.text(text, (center + half).floor(), color);
    }

    /// For text over a picture.
    pub fn bordered_text(&self, text: &str, center: Vec2, color: Color) {
        let border = Color { a: color.a, ..BLACK };
        for (x, y) in [
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
            (-1.0, 0.0),
            (1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
        ] {
            self.centered_text(text, center + vec2(x, y), border);
        }
        self.centered_text(text, center, color);
    }

    /// Centered lines in a box as wide as they need. `top` is where the box starts.
    pub fn banner(&self, text: &str, top: f32, color: Color) {
        let most = self.size.x - 2.0 * (edge_gap(self.size) + TEXT_MARGIN);
        let lines = wrap(text, most, |text| self.measure(text));
        let widest = lines.iter().map(|l| self.measure(l)).fold(0.0, f32::max);
        let size = vec2(widest, lines.len() as f32 * LINE_HEIGHT) + 2.0 * TEXT_MARGIN;
        let rect = Rect::new(((self.size.x - size.x) / 2.0).floor(), top, size.x, size.y);
        self.window(rect);
        for (row, line) in lines.into_iter().enumerate() {
            let y = top + TEXT_MARGIN + (row as f32 + 0.5) * LINE_HEIGHT;
            self.centered_text(line, vec2(rect.center().x, y), color);
        }
    }

    /// Fills a pixel of art for every `#`.
    pub fn pattern(&self, rows: &[&str], at: Vec2, color: Color) {
        for (y, row) in rows.iter().enumerate() {
            for (x, _) in row.match_indices('#') {
                let at = at.round() + vec2(x as f32, y as f32);
                self.fill(Rect::new(at.x, at.y, 1.0, 1.0), color);
            }
        }
    }
}

pub fn shortened(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.into();
    }
    let mut short = text.to_string();
    while short.pop().is_some() && measure(&format!("{short}...")) > width {}
    return format!("{}...", short.trim_end());
}

/// The plate with a player's name and life is at least this wide, unless many have to share the room.
const PLATE_WIDTH: f32 = 76.0;
const PLATE_HEIGHT: f32 = 29.0;
const PLATE_GAP: f32 = 3.0;
const PLATE_MARGIN: f32 = 3.0;
/// Between two texts on a plate.
const WORD_GAP: f32 = 4.0;
/// For the heart before someone's life.
const HEART_ROOM: f32 = SIGN_WIDTH + 2.0;
/// Between the plates and the edge of the picture.
const PLATE_EDGE: f32 = 4.0;
const BUMP: f32 = 2.0;

/// A sword for every attack badge and a shield for every defense badge, gold when they count double.
fn signs(data: &'static GameData, fighter: &Fighter) -> Vec<(Sign, Color)> {
    let signs = |kind, doubled| {
        let (sign, color) = badge_sign(kind);
        return badges(data, &fighter.unit, kind).map(move |_| (sign, if doubled { GOLD } else { color }));
    };
    return signs(BadgeKind::Attack, fighter.charged)
        .chain(signs(BadgeKind::Defense, fighter.on_defense))
        .collect();
}

fn draw_signs(signs: &[(Sign, Color)], at: Vec2, canvas: Canvas) {
    for (i, (sign, color)) in signs.iter().enumerate() {
        let at = at.round() + vec2(i as f32 * (SIGN_WIDTH + 1.0), 0.0);
        canvas.pattern(&sign[..], at + 1.0, BLACK);
        canvas.pattern(&sign[..], at, *color);
    }
}

/// Everything in a battle that is text or a bar.
fn draw_battle(arena: &Arena, data: &'static GameData, canvas: Canvas) {
    if !arena.open {
        return;
    }
    let place = |p: Vec2| (canvas.size / 2.0).floor() + vec2(0.0, STAGE_DOWN) + p;

    let life = |f: &Fighter| format!("{}/{}", f.unit.life, max_life(data, &f.unit));
    let wanted = arena.side(Side::Players).map(|f| {
        let texts = canvas.measure(&f.unit.title) + WORD_GAP + HEART_ROOM + canvas.measure(&life(f));
        return (texts + 2.0 * PLATE_MARGIN).max(PLATE_WIDTH);
    });
    let widths = plate_widths(&wanted.collect::<Vec<_>>(), canvas.size.x - 2.0 * PLATE_EDGE);
    let mut x = PLATE_EDGE;
    for (i, (fighter, width)) in arena.side(Side::Players).zip(widths).enumerate() {
        // Players come first, so `i` is also their place among the fighters.
        let acting = arena.acting == Some(i);
        let unit = &fighter.unit;
        let y = canvas.size.y - PLATE_EDGE - PLATE_HEIGHT - if acting { BUMP } else { 0.0 };
        let plate = Rect::new(x, y, width, PLATE_HEIGHT);
        let color = match acting {
            _ if unit.life == 0 => DARK_RED,
            true => SELECTED,
            false => RAISED,
        };
        canvas.outlined(plate, if acting { GOLD } else { EDGE }, color);
        let (left, room) = (x + PLATE_MARGIN, width - 2.0 * PLATE_MARGIN);
        // The letters end with an empty column, which may stick out.
        let right = |text: &str, line: f32, color| {
            canvas.text(text, vec2(left + room + 1.0 - canvas.measure(text), y + line), color);
        };
        let narrow = width < PLATE_WIDTH;
        let life = if narrow { unit.life.to_string() } else { life(fighter) };
        right(&life, 10.0, WHITE);
        let mut taken = canvas.measure(&life);
        if !narrow {
            taken += HEART_ROOM;
            canvas.pattern(&HEART, vec2(left + room + 1.0 - taken, y + 3.0), PINK);
        }
        let name = canvas.shortened(&unit.title, room - WORD_GAP - taken);
        canvas.text(&name, vec2(left, y + 10.0), WHITE);
        let bar = Rect::new(left, y + 13.0, room, 3.0);
        canvas.fill(bar, INSET);
        canvas.fill(Rect { w: bar.w * fighter.bar, ..bar }, life_color(fighter.bar));
        let signs = signs(data, fighter);
        draw_signs(&signs, vec2(left, y + 19.0), canvas);
        let room = room - signs.len() as f32 * (SIGN_WIDTH + 1.0) - WORD_GAP;
        let (texts, color) = if !unit.spells.is_empty() {
            (vec![format!("Magic {}", unit.magic), unit.magic.to_string()], SKYBLUE)
        } else if fighter.charged {
            (vec!["Charged".to_string()], GOLD)
        } else {
            (Vec::new(), WHITE)
        };
        // The longest one that fits beside the signs.
        if let Some(text) = texts.iter().find(|t| canvas.measure(t) <= room) {
            right(text, 26.0, color);
        }
        x += width + PLATE_GAP;
    }

    for fighter in arena.side(Side::Enemies).filter(|f| f.unit.life > 0) {
        let feet = place(fighter.feet + fighter.offset).round();
        let bar = Rect::new(feet.x - 9.0, feet.y + 3.0, 18.0, 2.0);
        canvas.outlined(bar, BLACK, INSET);
        canvas.fill(Rect { w: bar.w * fighter.bar, ..bar }, life_color(fighter.bar));
        let signs = signs(data, fighter);
        let width = signs.len() as f32 * (SIGN_WIDTH + 1.0) - 1.0;
        draw_signs(&signs, vec2(feet.x - width / 2.0, bar.bottom() + 2.0), canvas);
    }

    if arena.hint && arena.shot.as_ref().is_some_and(|s| s.ring.is_some()) {
        canvas.banner("Press Space as the ring closes!", edge_gap(canvas.size), GOLD);
    } else if !arena.caption.is_empty() {
        canvas.banner(&arena.caption, edge_gap(canvas.size), WHITE);
    }

    for popup in &arena.popups {
        let color = match popup.tone {
            Tone::Hurt => CRITICAL,
            Tone::Heal => GOOD,
            Tone::Great => GOLD,
            Tone::Plain => WHITE,
        };
        let mut at = place(popup.position());
        let room = canvas.measure(&popup.text) / 2.0 + 1.0;
        at.x = at.x.clamp(room, canvas.size.x - room);
        canvas.bordered_text(&popup.text, at, Color { a: popup.alpha(), ..color });
    }
}

/// Everyone gets what they want, or the same share when there is not enough room.
fn plate_widths(wanted: &[f32], room: f32) -> Vec<f32> {
    let count = wanted.len() as f32;
    let room = room - (count - 1.0) * PLATE_GAP;
    if wanted.iter().sum::<f32>() <= room {
        return wanted.to_vec();
    }
    return vec![(room / count).floor(); wanted.len()];
}

/// Draws the battle's numbers, the fade and the panels over the picture.
pub fn draw_ui(ui: &Ui, world: &World, sprites: &Sprites, canvas: Canvas) {
    if let Some(arena) = &world.arena {
        draw_battle(arena, world.data, canvas);
    }
    canvas.cover(Color { a: ui.black, ..BLACK });
    if let Some(menu) = &ui.menu {
        menu.draw(&world.state.party, sprites, canvas);
    }

    if let Some(badges) = &ui.badges {
        badges.draw(sprites, canvas);
    }

    let last = ui.panels.last().map(|p| p.id);
    for panel in layout(&ui.panels, canvas.size, |text| canvas.measure(text)) {
        canvas.window(panel.rect);
        for (at, line) in &panel.lines {
            canvas.text(line, *at + vec2(0.0, BASELINE), WHITE);
        }
        for (rect, option, selected) in &panel.options {
            match panel.name {
                Some(_) => canvas.sign_box(option, *selected, *rect),
                None => canvas.option(option, *selected, *rect),
            }
        }
        if let Some((at, name)) = &panel.name {
            canvas.text(name, *at, WHITE);
        }
        let [skipped, shown, count] = panel.rows;
        canvas.scroll_bar(panel.rect, skipped, shown, count);
        // Blinks on the frame, but not when a question already has its choices open.
        if panel.read && last == Some(panel.id) && get_time() % 1.0 < 0.6 {
            canvas.pattern(&MORE, vec2(panel.rect.right() - 11.0, panel.rect.bottom() - 1.0), GOLD);
        }
    }
}
