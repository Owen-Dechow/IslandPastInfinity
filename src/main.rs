mod animation;
mod arena;
mod badge_picker;
mod battle;
mod camera;
mod data;
mod dialogue;
#[cfg(feature = "editor")]
mod editor;
mod fight;
mod foe;
mod game;
mod input;
mod menu;
mod npc;
mod physics;
mod pixel_font;
mod render;
mod screen;
mod script;
mod scripts;
mod sound;
mod state;
mod style;
mod title;
mod ui;
mod ui_draw;
mod weather;
mod world;

use data::GameData;
use game::Session;
use input::Input;
use macroquad::prelude::*;
use pixel_font::PixelFont;
use render::{BATTLE_HEIGHT, Sprites, draw_world};
use screen::Screen;
use sound::Speaker;
use state::Save;
use std::path::Path;
use title::{Start, Title, Typing};
use ui::Ui;
use ui_draw::{Canvas, draw_ui};
use world::World;

/// A long hitch must not turn into one huge step through a wall.
const MAX_FRAME_TIME: f32 = 0.05;
const FONT: &str = "assets/fonts/Bitfolk-Regular.ttf";
/// In the folder the game runs from.
const SAVES: &str = "saves.json";

fn window() -> Conf {
    Conf {
        window_title: "2D RPG".into(),
        window_width: 800,
        window_height: 600,
        high_dpi: true,
        ..Default::default()
    }
}

#[macroquad::main(window)]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

/// What is on screen.
enum Scene {
    Title(Title),
    Play(Session),
}

async fn run() -> data::Result<()> {
    let assets = Path::new("assets");

    // Lives until the program ends, so scripts can borrow from it freely.
    let data: &'static GameData = Box::leak(Box::new(GameData::load(assets)?));
    rand::srand(miniquad::date::now().to_bits());
    let mut scene = first_scene(data, std::env::args().nth(1).as_deref())?;

    let sprites = Sprites::load(data, assets).await?;
    let font = PixelFont::load(Path::new(FONT))?;
    let mut speaker = Speaker::load(data.sounds.keys().map(String::as_str), assets).await?;
    let mut screen = Screen::default();

    #[cfg(feature = "editor")]
    let mut editor = editor::Editor::new(data)?;

    loop {
        let (input, dt) = (Input::read(), get_frame_time().min(MAX_FRAME_TIME));

        match &mut scene {
            Scene::Title(title) => {
                let start = title.frame(&input, &Typing::read(), dt);
                let canvas = Canvas::new(title::HEIGHT, &font);
                screen.draw(title::HEIGHT, Vec2::ZERO, BLACK, false, || {}, || title.draw(canvas));
                if let Some(start) = start {
                    scene = Scene::Play(match start {
                        Start::New(name) => {
                            Session::new_game(World::new_game(data, rand::rand(), &name, None), SAVES.into())
                        }
                        Start::Load(save) => Session::new(World::load(data, save), SAVES.into()),
                    });
                }
            }
            Scene::Play(session) => {
                #[cfg(feature = "editor")]
                {
                    let input = editor::Input::read();
                    if editor.frame(session, &input, dt) {
                        editor.draw(&mut screen, &session.game.world(), &sprites, &font, input.mouse);
                        next_frame().await;
                        continue;
                    }
                }

                session.frame(input, dt);
                play_sounds(session, &mut speaker);
                draw(&mut screen, &session.game.world(), &session.game.script.ui(), &sprites, &font);
            }
        }
        next_frame().await;
    }
}

fn play_sounds(session: &Session, speaker: &mut Speaker) {
    let mut ui = session.game.script.ui_mut();
    let mut world = session.game.world_mut();
    speaker.set_volume(ui.volume);
    speaker.set_loops(weather::loops(world.level).collect());
    if std::mem::take(&mut ui.typed) {
        speaker.play(&world.data.game.type_sound);
    }
    world.sounds.drain(..).for_each(|name| speaker.play(name));
}

fn draw(screen: &mut Screen, world: &World, ui: &Ui, sprites: &Sprites, font: &PixelFont) {
    let in_battle = world.arena.as_ref().is_some_and(|a| a.open);
    let height = if in_battle { BATTLE_HEIGHT } else { world.data.game.view_height };
    let center = world.camera.center + world.shake_offset();

    screen.draw(
        height,
        center,
        PURPLE,
        !in_battle,
        || draw_world(world, sprites, screen::view(height, center), get_time() as f32),
        || draw_ui(ui, world, sprites, Canvas::new(height, font)),
    );
}

/// The title screen, the last save for "continue", or a new game in the named level.
fn first_scene(data: &'static GameData, argument: Option<&str>) -> data::Result<Scene> {
    let world = match argument {
        None => return Ok(Scene::Title(Title::new(data, SAVES.into()))),
        Some("continue") => World::load(data, Save::latest(Path::new(SAVES), data)?),
        Some(name) => {
            let file = format!("{name}.json");
            let level = data.levels.keys().copied().find(|id| id.file() == file).ok_or_else(|| {
                let names: Vec<_> = data.levels.keys().map(|id| id.file().replace(".json", "")).collect();
                return format!("use \"continue\", or a level: {}", names.join(", "));
            })?;
            World::new_game(data, rand::rand(), &data.game.player.unit.title, Some(level))
        }
    };
    return Ok(Scene::Play(Session::new(world, SAVES.into())));
}
