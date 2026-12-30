//! The title screen: pick a saved game, delete one, or name a new one.

use crate::{
    data::GameData,
    input::{Arrow, Input},
    state::Save,
    style::{CRITICAL, EDGE, FAINT, GOLD, INSET, RAISED, SELECTED, STAR},
    ui_draw::Canvas,
};
use macroquad::prelude::*;
use std::path::PathBuf;

const MAX_SAVES: usize = 8;
const MAX_NAME: usize = 12;
const FADE_SECONDS: f32 = 1.0;
/// Pixels of art from top to bottom.
pub const HEIGHT: f32 = 150.0;

/// What the player picked.
#[derive(Debug)]
pub enum Start {
    New(String),
    Load(Save),
}

/// Keys for typing a name, where Space and the letters are just letters.
#[derive(Debug, Clone, Default)]
pub struct Typing {
    pub letters: String,
    pub erase: bool,
    pub enter: bool,
}

impl Typing {
    pub fn read() -> Self {
        Self {
            letters: std::iter::from_fn(get_char_pressed).filter(|c| !c.is_control()).collect(),
            erase: is_key_pressed(KeyCode::Backspace),
            enter: is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Popup {
    Name(String),
    /// Asks about the selected save. True when Delete is selected instead of Cancel.
    Delete(bool),
}

pub struct Title {
    data: &'static GameData,
    path: PathBuf,
    saves: Vec<Save>,
    /// New Game comes after the saves, unless there is no room for more.
    selected: usize,
    /// The Delete button of the selected save, instead of the save itself.
    on_delete: bool,
    popup: Option<Popup>,
    message: String,
    /// Set while fading out.
    start: Option<Start>,
    pub black: f32,
}

impl Title {
    pub fn new(data: &'static GameData, path: PathBuf) -> Self {
        let (saves, message) = match Save::all(&path) {
            Ok(saves) => (saves, String::new()),
            Err(error) => (Vec::new(), format!("Could not read the saved games: {error}")),
        };
        let selected = saves.len().min(MAX_SAVES - 1);
        return Self {
            data,
            path,
            saves,
            selected,
            on_delete: false,
            popup: None,
            message,
            start: None,
            black: 0.0,
        };
    }

    /// Returns the choice once the screen has faded to black.
    pub fn frame(&mut self, input: &Input, typing: &Typing, dt: f32) -> Option<Start> {
        if self.start.is_some() {
            self.black = (self.black + dt / FADE_SECONDS).min(1.0);
            return if self.black == 1.0 { self.start.take() } else { None };
        }
        match &mut self.popup {
            None => self.list(input),
            Some(Popup::Name(name)) => {
                name.extend(typing.letters.chars().filter(|c| *c != ' '));
                *name = name.chars().take(MAX_NAME).collect();
                if typing.erase {
                    name.pop();
                }
                if input.cancel.pressed {
                    self.popup = None;
                } else if typing.enter && !name.is_empty() {
                    self.start = Some(Start::New(capitalized(name)));
                }
            }
            Some(Popup::Delete(yes)) => {
                if matches!(input.arrow, Some(Arrow::Left | Arrow::Right)) {
                    *yes = !*yes;
                }
                if input.cancel.pressed || (input.submit.pressed && !*yes) {
                    self.popup = None;
                } else if input.submit.pressed {
                    self.popup = None;
                    self.delete();
                }
            }
        }
        return None;
    }

    fn rows(&self) -> usize {
        self.saves.len() + usize::from(self.saves.len() < MAX_SAVES)
    }

    fn list(&mut self, input: &Input) {
        let on_save = self.selected < self.saves.len();
        match input.arrow {
            Some(Arrow::Up) => self.selected = (self.selected + self.rows() - 1) % self.rows(),
            Some(Arrow::Down) => self.selected = (self.selected + 1) % self.rows(),
            Some(Arrow::Left | Arrow::Right) => self.on_delete = on_save && !self.on_delete,
            None => {}
        }
        self.on_delete &= self.selected < self.saves.len();
        if input.arrow.is_some() || !input.submit.pressed {
            return;
        }
        self.message.clear();
        match self.saves.get(self.selected) {
            None => self.popup = Some(Popup::Name(String::new())),
            Some(_) if self.on_delete => self.popup = Some(Popup::Delete(false)),
            Some(save) => match save.clone().checked(self.data) {
                Ok(save) => self.start = Some(Start::Load(save)),
                Err(error) => self.message = format!("Could not load this game: {error}"),
            },
        }
    }

    fn delete(&mut self) {
        let removed = Save::delete(&self.path, self.saves[self.selected].state.id);
        match removed.and_then(|()| Save::all(&self.path)) {
            Ok(saves) => {
                self.saves = saves;
                self.selected = self.rows() - 1;
                self.on_delete = false;
            }
            Err(error) => self.message = format!("Could not delete it: {error}"),
        }
    }

    pub fn draw(&self, canvas: Canvas) {
        const SEA: Color = Color::new(0.045, 0.125, 0.19, 1.0);
        canvas.cover(SEA);
        canvas.bordered_text("Island Past Infinity", vec2(100.0, 8.0), GOLD);
        canvas.window(Rect::new(20.0, 18.0, 160.0, 116.0));

        for row in 0..self.rows() {
            let y = 21.0 + row as f32 * 15.0;
            let selected = self.popup.is_none() && row == self.selected;
            match self.saves.get(row) {
                Some(save) => {
                    let load = Rect::new(24.0, y, 111.0, 12.0);
                    line(canvas, load, save.state.player_name(), selected && !self.on_delete);
                    let delete = Rect::new(138.0, y, 38.0, 12.0);
                    button(canvas, delete, "Delete", selected && self.on_delete);
                }
                None => {
                    let new = Rect::new(24.0, y, 152.0, 12.0);
                    line(canvas, new, "New Game", selected);
                    canvas.pattern(&STAR, vec2(new.right() - 11.0, y + 2.0), GOLD);
                }
            }
        }
        let hint = match self.saves.get(self.selected) {
            None => "Space: start a new game",
            Some(_) if self.on_delete => "Space: delete this game",
            Some(_) => "Space: play    Right: delete",
        };
        canvas.centered_text(hint, vec2(100.0, 143.0), FAINT);
        if !self.message.is_empty() {
            canvas.banner(&self.message, 60.0, WHITE);
        }

        if let Some(popup) = &self.popup {
            canvas.cover(Color::new(0.0, 0.0, 0.0, 0.6));
            canvas.window(Rect::new(18.0, 48.0, 164.0, 54.0));
            match popup {
                Popup::Name(name) => {
                    canvas.centered_text("Enter Name", vec2(100.0, 57.0), GOLD);
                    canvas.outlined(Rect::new(50.0, 67.0, 100.0, 13.0), EDGE, INSET);
                    canvas.text(&format!("{name}_"), vec2(54.0, 77.0), WHITE);
                    canvas.centered_text("Enter: start    Escape: back", vec2(100.0, 91.0), FAINT);
                }
                Popup::Delete(yes) => {
                    let name = self.saves[self.selected].state.player_name();
                    canvas.centered_text(&format!("Delete {name}?"), vec2(100.0, 57.0), GOLD);
                    canvas.centered_text("This action cannot be undone!", vec2(100.0, 69.0), CRITICAL);
                    button(canvas, Rect::new(24.0, 82.0, 75.0, 14.0), "Cancel", !yes);
                    button(canvas, Rect::new(102.0, 82.0, 74.0, 14.0), "Delete", *yes);
                }
            }
        }
        canvas.cover(Color { a: self.black, ..BLACK });
    }
}

fn button(canvas: Canvas, rect: Rect, text: &str, selected: bool) {
    canvas.outlined(rect, if selected { GOLD } else { EDGE }, if selected { SELECTED } else { RAISED });
    canvas.centered_text(text, rect.center(), if selected { WHITE } else { FAINT });
}

/// A button with its text at the left, and a pointer when it is selected.
fn line(canvas: Canvas, rect: Rect, text: &str, selected: bool) {
    canvas.outlined(rect, if selected { GOLD } else { EDGE }, RAISED);
    if selected {
        canvas.selection(rect);
    }
    canvas.text(text, vec2(rect.x + 10.0, rect.center().y.floor() + 4.0), WHITE);
}

/// oWEN becomes Owen.
fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    return first.chain(letters.flat_map(char::to_lowercase)).collect();
}
