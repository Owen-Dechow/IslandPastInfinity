//! One frame of keyboard input, in game terms.

use macroquad::prelude::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    /// -1, 0 or 1 on each axis, y down.
    pub direction: Vec2,
    pub submit: Button,
    pub cancel: Button,
    pub menu: Button,
    /// The arrow pressed this frame.
    pub arrow: Option<Arrow>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Button {
    pub held: bool,
    /// Went down this frame.
    pub pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

const UP: &[KeyCode] = &[KeyCode::Up, KeyCode::W];
const DOWN: &[KeyCode] = &[KeyCode::Down, KeyCode::S];
const LEFT: &[KeyCode] = &[KeyCode::Left, KeyCode::A];
const RIGHT: &[KeyCode] = &[KeyCode::Right, KeyCode::D];

impl Input {
    pub fn read() -> Self {
        let button = |keys: &[KeyCode]| Button {
            held: keys.iter().any(|k| is_key_down(*k)),
            pressed: keys.iter().any(|k| is_key_pressed(*k)),
        };
        let axis =
            |positive, negative| f32::from(i8::from(button(positive).held) - i8::from(button(negative).held));
        let arrows = [(RIGHT, Arrow::Right), (LEFT, Arrow::Left), (UP, Arrow::Up), (DOWN, Arrow::Down)];
        return Self {
            direction: vec2(axis(RIGHT, LEFT), axis(DOWN, UP)),
            submit: button(&[KeyCode::Space, KeyCode::Enter, KeyCode::KpEnter]),
            cancel: button(&[KeyCode::Escape]),
            menu: button(&[KeyCode::Z]),
            arrow: arrows.into_iter().find(|(keys, _)| button(keys).pressed).map(|(_, arrow)| arrow),
        };
    }
}
