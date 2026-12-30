//! Draws a `World`. Expects the camera to be set already, with one unit for each pixel of art.
//! Sprites always go on whole pixels at their own size: see `screen.rs`.

use crate::{
    animation::Animator,
    arena::Arena,
    battle,
    data::{BadgeKind, Direction, EnemyType, Entity, GameData, Level, Tile, TileLayer},
    weather::{self, DROPS, Weather},
    world::World,
};
use macroquad::prelude::*;
use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::FRAC_PI_2,
    path::Path,
};

/// Battles have a closer camera: this many pixels of art from top to bottom.
/// Levels show 300, so everything is twice as big in a battle.
pub const BATTLE_HEIGHT: f32 = 200.0;
/// The fighters stand this far below the middle of the picture, so the menu does not cover them.
pub const STAGE_DOWN: f32 = 12.0;
const BLINKS_PER_SECOND: f32 = 8.0;
const RAIN: Color = Color::new(0.65, 0.75, 0.95, 0.7);
const RAIN_TAIL: Color = Color { a: 0.0, ..RAIN };
const DROP_LENGTH: f32 = 14.0;
const LIGHTNING: Color = Color::new(1.0, 1.0, 0.81, 0.98);

pub struct Sprites(HashMap<String, (Texture2D, Rect)>);

impl Sprites {
    pub async fn load(data: &GameData, assets: &Path) -> crate::data::Result<Self> {
        let mut textures: HashMap<&str, Texture2D> = HashMap::new();
        let mut sprites = HashMap::new();
        for (name, sprite) in &data.sprites {
            let file = sprite.texture.as_str();
            if !textures.contains_key(file) {
                let path = assets.join("textures").join(file);
                let texture = load_texture(&path.to_string_lossy()).await?;
                texture.set_filter(FilterMode::Nearest);
                textures.insert(file, texture);
            }
            sprites.insert(name.clone(), (textures[file].clone(), crate::physics::rect(sprite.rect)));
        }
        return Ok(Self(sprites));
    }

    pub fn draw(&self, name: &str, top_left: Vec2, color: Color, flip_x: bool) {
        self.draw_with(name, top_left, color, DrawTextureParams { flip_x, ..Default::default() });
    }

    fn draw_with(&self, name: &str, top_left: Vec2, color: Color, params: DrawTextureParams) {
        let (texture, source) = &self.0[name];
        let params = DrawTextureParams { source: Some(*source), ..params };
        draw_texture_ex(texture, top_left.x.round(), top_left.y.round(), color, params);
    }

    /// At a given size, for the lists of the editor.
    #[cfg(feature = "editor")]
    pub fn draw_sized(&self, name: &str, top_left: Vec2, size: Vec2) {
        let (texture, source) = &self.0[name];
        let params = DrawTextureParams { source: Some(*source), dest_size: Some(size), ..Default::default() };
        draw_texture_ex(texture, top_left.x, top_left.y, WHITE, params);
    }

    /// Not on whole pixels of art, or whoever walks would shake in front of a smooth camera.
    fn draw_moving(&self, name: &str, center: Vec2, color: Color, flip_x: bool) {
        let (texture, source) = &self.0[name];
        let at = center - source.size() / 2.0;
        let params = DrawTextureParams { source: Some(*source), flip_x, ..Default::default() };
        draw_texture_ex(texture, at.x, at.y, color, params);
    }

    fn draw_centered(&self, name: &str, center: Vec2, color: Color, flip_x: bool) {
        self.draw(name, center - self.0[name].1.size() / 2.0, color, flip_x);
    }

    /// `feet` is the middle of the bottom edge.
    pub fn draw_standing(&self, name: &str, feet: Vec2, color: Color, flip_x: bool) {
        let size = self.0[name].1.size();
        self.draw(name, feet - vec2(size.x / 2.0, size.y), color, flip_x);
    }
}

type Types = BTreeMap<String, EnemyType>;

/// Something that stands in the level and hides behind whatever is lower on the screen.
struct Standing<'a> {
    position: Vec2,
    sprite: &'a str,
    flip_x: bool,
    shadow: Option<Vec2>,
    depth: f32,
    color: Color,
}

/// `view` is the area that is on screen.
pub fn draw_world(world: &World, sprites: &Sprites, view: Rect, time: f32) {
    // Battles stay on whole pixels of art. Levels move smoothly.
    let smooth = world.camera.center;
    let center = smooth.round();

    if let Some(arena) = world.arena.as_ref().filter(|a| a.open) {
        let center = center + vec2(0.0, STAGE_DOWN);
        draw_stage(arena, sprites, center, world.data.game.cell, time);
        draw_fighters(arena, sprites, world.data, center, time);
        draw_clash(arena, sprites, center, time);

        // As dark as the level around it. Signs and text stay bright.
        darken(smooth, world.level.darkness);
    } else {
        draw_level(world, world.level, sprites, smooth, view, time, None);
    }

    if let Some(arena) = &world.arena {
        darken(smooth, arena.dark);
    }
}

/// Covers the whole view in black, from 0 (not at all) to 1 (fully).
fn darken(center: Vec2, amount: f32) {
    draw_rectangle(center.x - 402.0, center.y - 302.0, 804.0, 604.0, Color { a: amount, ..BLACK });
}

/// The `level` is the world's own, or a changed copy of it. In the editor everybody is `posing` at the place where
/// they start, with these types of enemies.
pub fn draw_level(
    world: &World,
    level: &Level,
    sprites: &Sprites,
    center: Vec2,
    view: Rect,
    time: f32,
    posing: Option<&Types>,
) {
    let game = &world.data.game;
    let mut standing = standing(world, level, view, time, posing);
    standing.sort_by(|a, b| a.depth.total_cmp(&b.depth));

    draw_layer(&level.layers.background, sprites, view, game.cell, time);

    for s in &standing {
        if let Some(shadow) = s.shadow {
            let color = WHITE.with_alpha(game.shadow.alpha * s.color.a);
            sprites.draw_moving(&game.shadow.sprite, s.position + shadow, color, false);
        }

        sprites.draw_moving(s.sprite, s.position, s.color, s.flip_x);
    }

    draw_layer(&level.layers.overlay, sprites, view, game.cell, time);
    if level.rain.as_ref().is_some_and(|r| !r.sound_only) {
        draw_storm(&world.weather, center, time);
    }

    darken(center, level.darkness);
}

fn draw_storm(weather: &Weather, center: Vec2, time: f32) {
    for bolt in &weather.bolts {
        let shown = (bolt.progress() * bolt.points.len() as f32).ceil() as usize;
        for ends in bolt.points[..shown].windows(2) {
            let (a, b) = (ends[0], ends[1]);
            let width = bolt.width.round().max(1.0);
            streak(center, [(a, LIGHTNING), (b, LIGHTNING)], width);
        }
    }
    for (at, speed) in (0..DROPS).map(|i| weather::drop(i, time)) {
        streak(center, [(at, RAIN), (at - speed.normalize() * DROP_LENGTH, RAIN_TAIL)], 1.0);
    }
}

/// A steep line that is exactly `width` pixels of art wide in every row. Its ends are measured from `center`.
fn streak(center: Vec2, mut ends: [(Vec2, Color); 2], width: f32) {
    ends.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    let [(top, first), (bottom, last)] = ends;
    for row in top.y.round() as i32..bottom.y.round() as i32 {
        let part = ((row as f32 + 0.5 - top.y) / (bottom.y - top.y)).clamp(0.0, 1.0);
        let x = (top.x + (bottom.x - top.x) * part - width / 2.0).round();
        let color = Color::from_vec(first.to_vec().lerp(last.to_vec(), part));
        draw_rectangle(center.x + x, center.y + row as f32, width, 1.0, color);
    }
}

/// Where the ground of the battle stage starts, below the center of the picture.
const HORIZON: f32 = -18.0;
/// The ring starts this wide and has closed when it is as wide as a badge.
const RING_START: f32 = 27.0;
const RING_END: f32 = 11.0;

/// The level's own ground and walls, darker towards the back so the fighters stand out.
fn draw_stage(arena: &Arena, sprites: &Sprites, center: Vec2, cell: f32, time: f32) {
    // Reaches past the picture, so a shaking camera shows no edge.
    for row in -7..8 {
        let Some(tile) = (if row < 0 {
            arena.back.get((-1 - row) as usize).or(arena.back.last()).copied()
        } else {
            arena.ground
        }) else {
            continue;
        };
        let frame = (time * tile.fps) as usize % tile.frames.len();
        let light = if row < 0 { 0.85 } else { (0.7 + 0.05 * row as f32).min(1.0) };
        for column in -9..9 {
            let at = center + vec2(column as f32 * cell, HORIZON + row as f32 * cell);
            sprites.draw(&tile.frames[frame], at, Color::new(light, light, light, 1.0), false);
        }
    }
    draw_rectangle(center.x - 144.0, center.y + HORIZON, 288.0, 3.0, Color { a: 0.45, ..BLACK });
}

fn draw_fighters(arena: &Arena, sprites: &Sprites, data: &'static GameData, center: Vec2, time: f32) {
    let mut order: Vec<usize> =
        (0..arena.fighters.len()).filter(|i| arena.fighters[*i].alpha > 0.0).collect();
    order.sort_by(|a, b| arena.fighters[*a].feet.y.total_cmp(&arena.fighters[*b].feet.y));
    for &index in &order {
        draw_fighter(arena, index, sprites, data, center, time);
    }
    // In front of everyone.
    for index in order {
        if arena.acting == Some(index) && arena.shot.is_none() && arena.popups.is_empty()
            || arena.aimed == Some(index)
        {
            let head = center + arena.fighters[index].head();
            let at = head + vec2(-4.0, -11.0 + (time * 8.0).sin().round());
            let params = DrawTextureParams { rotation: FRAC_PI_2, ..Default::default() };
            let color = if arena.aimed == Some(index) { GOLD } else { WHITE };
            sprites.draw_with("PointerSprite", at, color, params);
        }
    }
}

fn draw_fighter(
    arena: &Arena,
    index: usize,
    sprites: &Sprites,
    data: &'static GameData,
    center: Vec2,
    time: f32,
) {
    let f = &arena.fighters[index];
    let feet = (center + f.feet + f.offset).round();
    let shadow = Color { a: data.game.shadow.alpha * f.alpha, ..WHITE };
    sprites.draw_centered(&data.game.shadow.sprite, feet - vec2(0.0, 1.0), shadow, false);
    if f.charged && f.unit.life > 0 {
        for i in 0..8 {
            let part = (time * 0.9 + i as f32 / 8.0).fract();
            let x = (i * 37 % 8) as f32 * 3.0 - 10.0;
            pixel(feet + vec2(x, -part * (f.height + 4.0)), GOLD);
        }
    }
    let color =
        if f.flash > 0.0 { Color::new(1.0, 0.35, 0.35, f.alpha) } else { Color { a: f.alpha, ..WHITE } };
    let (sprite, flip_x) = f.sprite(data);
    // Bobs by one pixel, everyone in their own time.
    let up = f.unit.life > 0 && (time * 3.0 + index as f32 * 1.7).sin() > 0.4;
    sprites.draw_standing(sprite, feet - vec2(0.0, f32::from(u8::from(up))), color, flip_x);

    // There is no room for badges in a big group. Its shield signs turn gold instead.
    let roomy = arena.side(f.side).count() <= 3;
    if f.on_defense && f.unit.life > 0 && roomy {
        let front = center + f.chest() + vec2(f.side.forward() * 14.0, 0.0);
        let color = Color { a: 0.65 + 0.2 * (time * 5.0).sin(), ..WHITE };
        for badge in battle::badges(data, &f.unit, BadgeKind::Defense).take(1) {
            sprites.draw_centered(&badge.sprite, front, color, false);
        }
    }
}

/// The strike on its way, what blocks it, and the sparks.
fn draw_clash(arena: &Arena, sprites: &Sprites, center: Vec2, time: f32) {
    if let Some(shot) = &arena.shot {
        let at = (center + shot.position).round();
        if let Some(part) = shot.ring {
            let landing = center + shot.landing;
            draw_ring(landing, RING_END, LIGHTGRAY);
            draw_ring(landing, RING_START + (RING_END - RING_START) * part, GOLD);
        }
        match shot.sprite {
            Some(badge) => sprites.draw_centered(badge, at, WHITE, false),
            None => {
                draw_circle(at.x, at.y, 6.0, Color { a: 0.4, ..GOLD });
                draw_circle(at.x, at.y, 3.5, WHITE);
            }
        }
        if shot.charged {
            for i in 0..16 {
                let angle = i as f32 * 2.4 + time * 9.0;
                pixel(at + Vec2::from_angle(angle) * (12.0 + (i % 4) as f32), GOLD);
            }
        }
    }
    for (badge, at) in &arena.shields {
        sprites.draw_centered(badge, center + *at, WHITE, false);
    }
    for spark in &arena.sparks {
        pixel(center + spark.position, Color { a: spark.alpha(), ..GOLD });
    }
}

fn pixel(at: Vec2, color: Color) {
    draw_rectangle(at.x.floor(), at.y.floor(), 1.0, 1.0, color);
}

/// A circle one pixel thick.
fn draw_ring(center: Vec2, radius: f32, color: Color) {
    let (center, radius) = (center.round(), radius.round());
    let mut x = 0.0;
    while x <= radius * std::f32::consts::FRAC_1_SQRT_2 + 0.5 {
        let y = (radius * radius - x * x).sqrt().round();
        for (x, y) in [(x, y), (y, x)] {
            for corner in [vec2(x, y), vec2(-x, y), vec2(x, -y), vec2(-x, -y)] {
                pixel(center + corner, color);
            }
        }
        x += 1.0;
    }
}

/// The cells of a layer that are on screen.
fn cells_in(layer: &TileLayer, view: Rect, cell: f32) -> impl Iterator<Item = &[i32; 3]> {
    return layer.cells.iter().filter(move |[column, row, _]| {
        return Rect::new(*column as f32 * cell, *row as f32 * cell, cell, cell).overlaps(&view);
    });
}

fn draw_layer(layer: &TileLayer, sprites: &Sprites, view: Rect, cell: f32, time: f32) {
    for &[column, row, tile] in cells_in(layer, view, cell) {
        let sprite = layer.tiles[tile as usize].frame(time);
        sprites.draw(sprite, vec2(column as f32, row as f32) * cell, WHITE, false);
    }
}

/// How low on the screen a wall tile counts.
fn wall_depth(tile: &Tile, top: f32, cell: f32) -> f32 {
    if tile.front {
        // Someone behind an upper edge can have their feet up to a tile below its top.
        return top + 2.0 * cell;
    }
    // Where it starts to block the way. The feet of whoever stands behind it are never lower than that, so it covers
    // their shadow. Whoever is next to it stays in front.
    let solids = tile.solids.as_deref().unwrap_or(&[[0.0; 4]]);
    return top + solids.iter().map(|s| s[1]).reduce(f32::min).unwrap_or(0.0) + 1.0;
}

/// Everything that stands in the level and can hide behind something lower on the screen.
/// All of it is sorted by the bottom of its collider, which is where it touches the ground.
/// `posing` is set by the editor, which shows everyone where they start.
fn standing<'a>(
    world: &World,
    level: &'a Level,
    view: Rect,
    time: f32,
    posing: Option<&Types>,
) -> Vec<Standing<'a>> {
    let data = world.data;

    // The usual defaults: no tint, sorted by the bottom of the collider.
    let still = |position: [f32; 2], collider: [f32; 4], sprite, flip_x, shadow: Option<[f32; 2]>| Standing {
        position: position.into(),
        sprite,
        flip_x,
        shadow: shadow.map(Vec2::from),
        depth: position[1] + collider[1] + collider[3],
        color: WHITE,
    };

    let mut all = Vec::new();

    // Wall tiles. Those in the same place stay on top of each other in the order of the layer.
    let (wall, cell) = (&level.layers.wall, data.game.cell);
    let mut depths: HashMap<[i32; 2], f32> = HashMap::new();
    for &[column, row, tile] in cells_in(wall, view, cell) {
        let (tile, corner) = (&wall.tiles[tile as usize], vec2(column as f32, row as f32) * cell);
        if posing.is_none() && !tile.visible() {
            continue;
        }
        let depth = depths.entry([column, row]).or_insert(f32::MIN);
        *depth = depth.max(wall_depth(tile, corner.y, cell));
        all.push(Standing {
            position: corner + cell / 2.0,
            sprite: tile.frame(time),
            flip_x: false,
            shadow: None,
            depth: *depth,
            color: WHITE,
        });
    }

    for entity in &level.entities {
        match entity {
            Entity::Object(o) => {
                let object = still(o.position, o.collider, o.frame(time), o.flip_x, o.shadow);
                // What lies flat is still on top of a wall tile in the same place, like ripples on the sea.
                let flat = if o.collider[2] > 0.0 { 0.0 } else { 1.0 };
                all.push(Standing { depth: object.depth + flat, ..object });
            }

            // Open or closed
            Entity::Chest(c) => {
                let open = world.state.opened_chests.contains(&c.id);
                let sprite = if open { &c.open_sprite } else { &c.closed_sprite };
                all.push(still(c.position, c.collider, sprite, false, None));
            }

            // Glowing
            Entity::SavePoint(s) => all.push(Standing {
                color: glow([WHITE, BLUE], time),
                ..still(s.position, s.collider, &s.sprite, false, None)
            }),

            // On top of the wall that it is in, but below whoever steps out of it.
            Entity::Door(d) => {
                if let Some(sprite) = &d.sprite {
                    let [_, _, w, h] = data.sprites[sprite].rect;
                    let corner = Vec2::from(d.corner([w, h]));
                    // Entered from above, it is also on top of the edge that people can stand behind.
                    let up = d.opening == Direction::Up;
                    all.push(Standing {
                        position: corner + vec2(w, h) / 2.0,
                        depth: if up { corner.y + h } else { d.position[1] + d.collider[1] + 1.0 },
                        ..still(d.position, d.collider, sprite, false, None)
                    });
                }
            }

            // Editor: every NPC and enemy in the level file, facing down where they start
            Entity::Npc(n) => {
                if posing.is_some() {
                    let (sprite, flip_x) =
                        Animator::new(Direction::Down).sprite(&n.animations, &data.animations);
                    all.push(still(n.position, n.collider, sprite, flip_x, n.shadow));
                }
            }
            Entity::Enemy(e) => {
                if let Some(kind) = posing.map(|types| &types[&e.name]) {
                    let (sprite, flip_x) =
                        Animator::new(Direction::Down).sprite(&kind.animations, &data.animations);
                    all.push(still(e.position, kind.collider, sprite, flip_x, kind.shadow));
                }
            }
        }
    }

    // Game: whoever is really there right now. Empty in the editor, which posed them above.
    let (npcs, foes) = if posing.is_some() { (&[][..], &[][..]) } else { (&world.npcs[..], &world.foes[..]) };

    // NPCs
    all.extend(npcs.iter().map(|n| {
        let (sprite, flip_x) = n.animator.sprite(&n.data.animations, &data.animations);
        return Standing {
            color: WHITE.with_alpha(n.alpha),
            ..still(n.position.round().into(), n.data.collider, sprite, flip_x, n.data.shadow)
        };
    }));

    // Enemies
    all.extend(foes.iter().map(|f| {
        let (sprite, flip_x) = f.animator.sprite(&f.data.animations, &data.animations);
        return still(f.position.round().into(), f.data.collider, sprite, flip_x, f.data.shadow);
    }));

    // Player, blinking during the grace period after a battle
    let player = &data.game.player;
    let (sprite, flip_x) = world.animator.sprite(&player.animations, &data.animations);
    all.push(Standing {
        color: WHITE.with_alpha(match (world.grace * BLINKS_PER_SECOND) as u32 % 2 {
            0 => 1.0,
            _ => 0.5,
        }),
        ..still(world.player.round().into(), player.collider, sprite, flip_x, Some(data.game.shadow.offset))
    });

    return all;
}

/// Goes back and forth between the two colors.
fn glow([from, to]: [Color; 2], angle: f32) -> Color {
    let part = angle.sin() / 2.0 + 0.5;

    let from = from.to_vec();
    let to = to.to_vec();

    return Color::from_vec(std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part).into());
}
