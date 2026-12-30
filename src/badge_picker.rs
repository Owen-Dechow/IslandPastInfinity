//! Changing badges in the middle of a battle. It all happens on a copy, so going back undoes it.

use crate::{
    battle::{max_life, toggle_badge},
    data::{GameData, Unit},
    input::{Arrow, Input},
    menu::{badge_effect, scrolled},
    render::Sprites,
    style::{CRITICAL, EDGE, FAINT, GOLD, GOOD, HEART, INSET, PINK},
    ui_draw::{BASELINE, Canvas, wrap},
};
use macroquad::prelude::*;

const ROW: f32 = 24.0;
const LINE: f32 = 10.0;

pub enum Picked {
    /// Went back, or everything is as it was.
    Nothing,
    Changed(Unit),
}

pub struct BadgePicker {
    data: &'static GameData,
    before: Unit,
    unit: Unit,
    row: usize,
    /// The last badge did not fit. Goes away on the next key.
    full: bool,
}

impl BadgePicker {
    pub fn new(data: &'static GameData, unit: Unit) -> Self {
        Self { data, before: unit.clone(), unit, row: 0, full: false }
    }

    fn changed(&self) -> bool {
        let worn = |unit: &Unit| unit.badges.iter().map(|b| b.equipped).collect::<Vec<_>>();
        return worn(&self.unit) != worn(&self.before);
    }

    /// Returns something once the player is done.
    pub fn frame(&mut self, input: &Input) -> Option<Picked> {
        if input.cancel.pressed {
            return Some(Picked::Nothing);
        }
        if input.menu.pressed {
            return Some(if self.changed() { Picked::Changed(self.unit.clone()) } else { Picked::Nothing });
        }
        let count = self.unit.badges.len();
        if let Some(arrow) = input.arrow {
            self.full = false;
            match arrow {
                Arrow::Up => self.row = (self.row + count - 1) % count,
                Arrow::Down => self.row = (self.row + 1) % count,
                Arrow::Left | Arrow::Right => {}
            }
        } else if input.submit.pressed {
            self.full = !toggle_badge(self.data, &mut self.unit, self.row);
        }
        return None;
    }

    pub fn draw(&self, sprites: &Sprites, canvas: Canvas) {
        let window = Rect::new(8.0, 7.0, canvas.size.x - 16.0, canvas.size.y - 14.0);
        canvas.window(window);
        let (left, right) = (window.x + 5.0, window.right() - 5.0);

        let top = window.y + 3.0;
        canvas.text(
            &format!("Badges {}/{}", self.unit.worn(), Unit::MAX_WORN),
            vec2(left, top + BASELINE),
            GOLD,
        );
        let life = format!("{}/{}", self.unit.life, max_life(self.data, &self.unit));
        let at = right - canvas.measure(&life);
        canvas.pattern(&HEART, vec2(at - 9.0, top + 1.0), PINK);
        canvas.text(&life, vec2(at, top + BASELINE), WHITE);

        // As many as fit above the explanation and the keys.
        let most = ((window.h - 58.0) / ROW) as usize;
        let list = Rect::new(left, top + 13.0, right - left, most as f32 * ROW + 2.0);
        canvas.outlined(list, EDGE, INSET);
        let count = self.unit.badges.len();
        let skipped = scrolled(self.row, count, most);
        for (i, owned) in self.unit.badges.iter().enumerate().skip(skipped).take(most) {
            let y = list.y + 1.0 + (i - skipped) as f32 * ROW;
            let line = Rect::new(list.x + 1.0, y, list.w - 2.0, ROW);
            let badge = &self.data.badges[&owned.id];
            canvas.badge_row(badge, owned.equipped, i == self.row, line, sprites);
        }
        canvas.scroll_bar(list, skipped, most, count);

        let detail = Rect::new(left, list.bottom() + 4.0, right - left, 2.0 * LINE + 3.0);
        canvas.outlined(detail, EDGE, INSET);
        let (text, color) = if self.full {
            (format!("Only {} badges fit. Take one off first.", Unit::MAX_WORN), CRITICAL)
        } else {
            (badge_effect(&self.data.badges[&self.unit.badges[self.row].id]), WHITE)
        };
        for (i, line) in wrap(&text, detail.w - 6.0, |t| canvas.measure(t)).into_iter().enumerate() {
            canvas.text(line, vec2(detail.x + 4.0, detail.y + 1.0 + i as f32 * LINE + BASELINE), color);
        }

        let y = window.bottom() - 4.0;
        let (done, color) = if self.changed() { ("Z: use this turn", GOOD) } else { ("Z: back", FAINT) };
        let space = if self.unit.badges[self.row].equipped { "Space: take off" } else { "Space: put on" };
        canvas.text(space, vec2(left, y), FAINT);
        canvas.text(done, vec2(right - canvas.measure(done), y), color);
    }
}
