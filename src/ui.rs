//! Text boxes, menus and the black fade: their state and how scripts drive them.
//! Drawing lives in `ui_draw.rs`.

use crate::{badge_picker::BadgePicker, input::Arrow, menu::Menu, script::Script, style::Sign};
use macroquad::color::Color;

const SECONDS_BEFORE_TYPING: f32 = 0.1;
const SECONDS_PER_LETTER: f32 = 0.05;
const FADE_SECONDS: f32 = 1.0;

pub struct Ui {
    pub panels: Vec<Panel>,
    /// The party menu, while it is open.
    pub menu: Option<Menu>,
    /// The badges of whoever has a turn in a battle, while they are changed.
    pub badges: Option<BadgePicker>,
    next_id: u32,
    /// 0 is clear, 1 is black. Panels stay visible on top of it.
    pub black: f32,
    /// Master volume for every sound.
    pub volume: f32,
    /// Set when a letter was typed. The main loop plays the sound and clears it.
    pub typed: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            panels: Vec::new(),
            menu: None,
            badges: None,
            next_id: 0,
            black: 0.0,
            volume: 1.0,
            typed: false,
        }
    }
}

#[derive(Debug)]
pub struct Panel {
    pub id: u32,
    pub place: Place,
    pub body: Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Top left of the screen.
    Corner,
    /// Under this panel, or to its right when it is tall.
    After(u32),
}

#[derive(Debug)]
pub enum Body {
    Text {
        text: String,
        /// How many characters are typed so far.
        shown: usize,
    },
    Menu {
        options: Vec<Choice>,
        columns: usize,
        selected: usize,
        /// Only the signs, side by side, and the name of the selected one.
        strip: bool,
    },
}

/// One line of a menu.
#[derive(Debug, Clone, Default)]
pub struct Choice {
    pub text: String,
    pub sign: Option<(Sign, Color)>,
    /// At the right end, like a price.
    pub note: String,
    /// Looks like it does not work now. It can still be picked.
    pub faint: bool,
}

impl From<&String> for Choice {
    fn from(text: &String) -> Self {
        Self { text: text.clone(), ..Self::default() }
    }
}

impl Ui {
    fn body(&mut self, id: u32) -> &mut Body {
        &mut self.panels.iter_mut().find(|p| p.id == id).expect("panel is open").body
    }
}

/// An open panel. It closes when this is dropped.
struct Open {
    script: Script,
    id: u32,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.script.ui_mut().panels.retain(|p| p.id != self.id);
    }
}

impl Script {
    fn open(&self, place: Place, body: Body) -> Open {
        let mut ui = self.ui_mut();
        let id = ui.next_id;
        ui.next_id += 1;
        ui.panels.push(Panel { id, place, body });
        return Open { script: self.clone(), id };
    }

    /// Types out a text and waits for the player to dismiss it.
    pub async fn say(&self, text: &str) {
        let _hold = self.hold_player();
        let _panel = self.type_out(text).await;
    }

    /// Types out a text and waits for a key. The panel stays open until the result is dropped.
    async fn type_out(&self, text: &str) -> Open {
        let text = text.trim();
        let length = text.chars().count();
        let panel = self.open(Place::Corner, Body::Text { text: text.into(), shown: 0 });
        let show = |count: usize| {
            let mut ui = self.ui_mut();
            if let Body::Text { shown, .. } = ui.body(panel.id)
                && *shown != count
            {
                *shown = count;
                ui.typed = true;
            }
        };

        self.wait(SECONDS_BEFORE_TYPING).await;
        // The key that opened this text must not skip it.
        self.wait_until(|i| !i.submit.held).await;

        let mut time = 0.0;
        loop {
            let count = 1 + (time / SECONDS_PER_LETTER) as usize;
            if count > length {
                break;
            }
            show(count);
            self.frame().await;
            time += self.dt();
            if self.input().submit.pressed {
                show(length);
                self.wait_until(|i| !i.submit.held).await;
                self.frame().await;
                break;
            }
        }

        self.wait_until(|i| i.submit.pressed || i.cancel.pressed).await;
        self.frame().await;
        self.wait_until(|i| !i.submit.held && !i.cancel.held).await;
        return panel;
    }

    /// Shows a menu, with an optional question above it. Returns the picked index, or None if cancelled.
    pub async fn choose(
        &self,
        prompt: Option<&str>,
        options: &[String],
        columns: usize,
        allow_cancel: bool,
    ) -> Option<usize> {
        let options = options.iter().map(Choice::from).collect();
        return self.choose_from(prompt, options, columns, allow_cancel).await;
    }

    /// The same, for lines with more than text.
    pub async fn choose_from(
        &self,
        prompt: Option<&str>,
        options: Vec<Choice>,
        columns: usize,
        allow_cancel: bool,
    ) -> Option<usize> {
        let _hold = self.hold_player();
        let question = match prompt {
            Some(prompt) => Some(self.type_out(prompt).await),
            None => None,
        };
        let place = question.as_ref().map_or(Place::Corner, |q| Place::After(q.id));
        let menu = self.open_menu(place, options, columns);
        return self.pick(&menu, allow_cancel).await;
    }

    /// Shows options as a row of signs, which leaves more of the picture free. It cannot be cancelled.
    pub async fn choose_sign(&self, options: Vec<Choice>) -> usize {
        let _hold = self.hold_player();
        let columns = options.len();
        let menu = self.open(Place::Corner, Body::Menu { options, columns, selected: 0, strip: true });
        return self.pick(&menu, false).await.expect("it cannot be cancelled");
    }

    pub async fn ask_yes_no(&self, prompt: &str) -> bool {
        self.choose(Some(prompt), &["Yes".into(), "No".into()], 1, false).await == Some(0)
    }

    fn open_menu(&self, place: Place, options: Vec<Choice>, columns: usize) -> Open {
        assert!(!options.is_empty() && columns > 0, "a menu needs something to pick");
        return self.open(place, Body::Menu { options, columns, selected: 0, strip: false });
    }

    async fn pick(&self, menu: &Open, allow_cancel: bool) -> Option<usize> {
        // The key that opened the menu must not pick from it.
        self.frame().await;
        loop {
            let input = self.input();
            if let Body::Menu { options, columns, selected, strip } = self.ui_mut().body(menu.id) {
                // There is nothing above or below a single row.
                let arrow = input.arrow.filter(|a| !*strip || matches!(a, Arrow::Left | Arrow::Right));
                if let Some(arrow) = arrow {
                    *selected = step(*selected, options.len(), *columns, arrow);
                } else if input.submit.pressed {
                    return Some(*selected);
                } else if input.cancel.pressed && allow_cancel {
                    return None;
                }
            }
            self.frame().await;
        }
    }

    /// Switches to black or back at once.
    pub fn cut(&self, to_black: bool, with_volume: bool) {
        let mut ui = self.ui_mut();
        ui.black = if to_black { 1.0 } else { 0.0 };
        if with_volume {
            ui.volume = 1.0 - ui.black;
        }
    }

    /// Fades to black or back, along with the volume if asked.
    pub async fn fade(&self, to_black: bool, with_volume: bool) {
        let target = if to_black { 1.0 } else { 0.0 };
        while self.ui().black != target {
            self.frame().await;
            let change = self.dt() / FADE_SECONDS;
            let mut ui = self.ui_mut();
            ui.black = if to_black { (ui.black + change).min(1.0) } else { (ui.black - change).max(0.0) };
            if with_volume {
                ui.volume = 1.0 - ui.black;
            }
        }
    }
}

/// Where an arrow key moves the selection, wrapping around the ends like the Unity menu.
fn step(selected: usize, count: usize, columns: usize, arrow: Arrow) -> usize {
    let last = count - 1;
    return match arrow {
        Arrow::Left => selected.checked_sub(1).unwrap_or(last),
        Arrow::Right => (selected + 1) % count,
        Arrow::Up if selected >= columns => selected - columns,
        Arrow::Up if selected == 0 => last,
        Arrow::Up => 0,
        Arrow::Down if selected + columns < count => selected + columns,
        Arrow::Down if selected == last => 0,
        Arrow::Down => last,
    };
}

/// Columns that suit a number of options.
pub fn columns_for(count: usize) -> usize {
    match count {
        0..=3 => 1,
        4..=6 => 2,
        _ => 3,
    }
}
