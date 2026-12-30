//! The look that every window of the game shares: its colors and its small signs.

use crate::data::{BadgeKind, EffectKind};
use macroquad::prelude::*;

pub const BACKGROUND: Color = Color::new(0.150, 0.115, 0.125, 1.0);
pub const INSET: Color = Color::new(0.105, 0.080, 0.090, 1.0);
pub const RAISED: Color = Color::new(0.215, 0.165, 0.160, 1.0);
pub const SELECTED: Color = Color::new(0.310, 0.230, 0.195, 1.0);
pub const EDGE: Color = Color::new(0.430, 0.330, 0.255, 1.0);
pub const FAINT: Color = Color::new(0.660, 0.590, 0.520, 1.0);

pub const UNUSED: Color = Color::new(0.5, 0.5, 0.5, 1.0);
pub const GOLD: Color = Color::new(1.0, 0.85, 0.3, 1.0);
pub const PINK: Color = Color::new(1.0, 0.45, 0.55, 1.0);
pub const RED: Color = Color::new(0.95, 0.45, 0.35, 1.0);
pub const PURPLE: Color = Color::new(0.7, 0.45, 1.0, 1.0);
pub const DARK_RED: Color = Color::new(0.24, 0.05, 0.09, 1.0);
pub const GOOD: Color = Color::new(0.4, 0.85, 0.35, 1.0);
pub const LOW: Color = Color::new(0.95, 0.7, 0.2, 1.0);
pub const CRITICAL: Color = Color::new(0.9, 0.25, 0.2, 1.0);

/// A picture with a `#` for every pixel.
pub type Sign = &'static [&'static str; 7];
pub const SIGN_WIDTH: f32 = 7.0;

pub const POINTER: [&str; 5] = ["#  ", "## ", "###", "## ", "#  "];
/// There is more to read.
pub const MORE: [&str; 3] = ["#####", " ### ", "  #  "];
pub const SWORD: [&str; 7] = ["     ##", "    ###", "   ### ", "# ###  ", " ###   ", " ##    ", "#  #   "];
pub const SHIELD: [&str; 7] = ["#######", "#######", "#######", "#######", " ##### ", "  ###  ", "   #   "];
pub const HEART: [&str; 7] = [" ## ## ", "#######", "#######", "#######", " ##### ", "  ###  ", "   #   "];
pub const FLAME: [&str; 7] = ["   #   ", "   ##  ", "  ###  ", " #### #", " ######", " ##### ", "  ###  "];
pub const STAR: [&str; 7] = ["   #   ", "   #   ", "  ###  ", "#######", "  ###  ", "   #   ", "   #   "];
pub const COIN: [&str; 7] = ["  ###  ", " #   # ", "#  #  #", "#  #  #", "#  #  #", " #   # ", "  ###  "];
pub const CHECK: [&str; 7] = ["       ", "      #", "     ##", "#   ## ", "## ##  ", " ###   ", "  #    "];
pub const BAG: [&str; 7] = ["  ###  ", "  # #  ", " ##### ", "#######", "#######", "#######", " ##### "];
pub const BADGE: [&str; 7] = ["#######", "#     #", "# ### #", "# ### #", " # # # ", "  # #  ", "   #   "];
pub const FEET: [&str; 7] = ["  ##   ", "  ##   ", "  ##   ", "  ###  ", "  #####", "  #####", "       "];

pub fn effect_sign(kind: EffectKind) -> (Sign, Color) {
    match kind {
        EffectKind::Heal => (&HEART, PINK),
        EffectKind::Attack => (&FLAME, ORANGE),
        EffectKind::Special => (&STAR, SKYBLUE),
    }
}

pub fn badge_sign(kind: BadgeKind) -> (Sign, Color) {
    match kind {
        BadgeKind::Attack => (&SWORD, RED),
        BadgeKind::Defense => (&SHIELD, PURPLE),
        BadgeKind::Health => (&HEART, PINK),
        BadgeKind::Magic | BadgeKind::Special => (&STAR, SKYBLUE),
    }
}

/// For a life bar that is this full, from 0 to 1.
pub fn life_color(part: f32) -> Color {
    match part {
        p if p > 0.5 => GOOD,
        p if p > 0.25 => LOW,
        _ => CRITICAL,
    }
}
