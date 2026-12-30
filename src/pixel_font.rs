//! Letters on the pixel grid: one pixel of a letter is one pixel of art.
//! macroquad's own text follows the display scaling, so it cannot promise that.

use fontdue::{Font, FontSettings};
use macroquad::prelude::*;
use std::{collections::HashMap, path::Path};

/// At this size one pixel of the font's design is exactly one pixel.
const SIZE: f32 = 10.0;
/// Height of a capital.
pub const CAPITAL: f32 = 7.0;
const SHEET_WIDTH: usize = 256;
/// Drawn for a letter that the font does not have.
const UNKNOWN: char = '?';

struct Glyph {
    /// In the sheet.
    source: Rect,
    /// From the left end of the baseline to the top left of the picture.
    offset: Vec2,
    advance: f32,
}

/// Where every letter is, without the picture.
struct Glyphs(HashMap<char, Glyph>);

impl Glyphs {
    fn get(&self, letter: char) -> &Glyph {
        self.0.get(&letter).unwrap_or_else(|| &self.0[&UNKNOWN])
    }

    fn measure(&self, text: &str) -> f32 {
        text.chars().map(|c| self.get(c).advance).sum()
    }
}

pub struct PixelFont {
    glyphs: Glyphs,
    sheet: Texture2D,
}

impl PixelFont {
    pub fn load(path: &Path) -> crate::data::Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (glyphs, image) = rasterize(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let sheet = Texture2D::from_image(&image);
        sheet.set_filter(FilterMode::Nearest);
        return Ok(Self { glyphs, sheet });
    }

    pub fn measure(&self, text: &str) -> f32 {
        self.glyphs.measure(text)
    }

    /// `at` is the left end of the baseline. `scale` is a whole number.
    pub fn draw(&self, text: &str, at: Vec2, scale: f32, color: Color) {
        let mut at = at.round();
        for letter in text.chars() {
            let glyph = self.glyphs.get(letter);
            let corner = at + glyph.offset * scale;
            let params = DrawTextureParams {
                source: Some(glyph.source),
                dest_size: Some(glyph.source.size() * scale),
                ..Default::default()
            };
            draw_texture_ex(&self.sheet, corner.x, corner.y, color, params);
            at.x += glyph.advance * scale;
        }
    }
}

/// Draws every letter of the font next to each other, without soft edges.
fn rasterize(bytes: &[u8]) -> Result<(Glyphs, Image), &'static str> {
    let font = Font::from_bytes(bytes, FontSettings::default())?;
    let mut letters: Vec<char> = font.chars().keys().copied().collect();
    letters.sort_unstable();
    if !letters.contains(&UNKNOWN) {
        return Err("has no question mark");
    }
    let (mut glyphs, mut rows) = (HashMap::new(), Vec::<[u8; 4]>::new());
    let (mut x, mut y, mut tall) = (0, 0, 0);
    for letter in letters {
        let (metrics, coverage) = font.rasterize(letter, SIZE);
        let (w, h) = (metrics.width, metrics.height);
        if w > SHEET_WIDTH {
            continue;
        }
        if x + w > SHEET_WIDTH {
            (x, y, tall) = (0, y + tall + 1, 0);
        }
        tall = tall.max(h);
        rows.resize(rows.len().max((y + h) * SHEET_WIDTH), [255, 255, 255, 0]);
        for (i, part) in coverage.into_iter().enumerate() {
            rows[(y + i / w) * SHEET_WIDTH + x + i % w][3] = if part > 127 { 255 } else { 0 };
        }
        let glyph = Glyph {
            source: Rect::new(x as f32, y as f32, w as f32, h as f32),
            offset: vec2(metrics.xmin as f32, -(metrics.ymin as f32) - h as f32),
            advance: metrics.advance_width.round(),
        };
        glyphs.insert(letter, glyph);
        x += w + 1;
    }
    let height = rows.len() / SHEET_WIDTH;
    let image = Image { width: SHEET_WIDTH as u16, height: height as u16, bytes: rows.concat() };
    return Ok((Glyphs(glyphs), image));
}
