//! Ties the world, the scripts and the keyboard together, one frame at a time.

#[cfg(feature = "editor")]
use crate::data::EnemyType;
use crate::{
    data::{GameData, Level, LevelId},
    fight::fight,
    input::Input,
    script::{Runner, Script},
    scripts,
    state::Save,
    world::{Arrival, Bump, Target, Walk, World},
};
#[cfg(feature = "editor")]
use std::collections::BTreeMap;
use std::{
    cell::{Ref, RefCell, RefMut},
    path::PathBuf,
    rc::Rc,
};

/// What scripts get to work with. Clones all point at the same game.
#[derive(Clone)]
pub struct Game {
    pub script: Script,
    world: Rc<RefCell<World>>,
    pub data: &'static GameData,
    pub saves: Rc<PathBuf>,
}

impl Game {
    /// Do not keep the result across an `.await`.
    pub fn world(&self) -> Ref<'_, World> {
        self.world.borrow()
    }

    /// Do not keep the result across an `.await`.
    pub fn world_mut(&self) -> RefMut<'_, World> {
        self.world.borrow_mut()
    }

    pub fn level(&self) -> &'static Level {
        self.world().level
    }

    /// Fades out, swaps the level and fades back in.
    pub async fn go_to(&self, level: LevelId, arrival: Arrival<'_>) {
        let _hold = self.script.hold_player();
        self.script.fade(true, true).await;
        self.world_mut().enter(level, arrival);
        self.script.fade(false, true).await;
    }

    /// After losing a battle: back to the last save of this playthrough.
    pub async fn reload(&self) {
        let _hold = self.script.hold_player();
        self.script.cut(true, true);
        let id = self.world().state.id;
        let world = match Save::of(&self.saves, id, self.data) {
            Ok(save) => World::load(self.data, save),
            // Never saved, or no longer readable. Losing should not end the game.
            Err(error) => {
                eprintln!("could not load the last save, starting this level over: {error}");
                World::new_game(self.data, id, self.world().state.player_name(), Some(self.world().level_id))
            }
        };
        *self.world_mut() = world;
        self.script.fade(false, true).await;
    }

    pub async fn save(&self) {
        let result = self.world().save().write(&self.saves);
        if let Err(error) = result {
            eprintln!("could not save: {error}");
            self.script.say("The game could not be saved.").await;
        }
    }
}

pub struct Session {
    pub game: Game,
    runner: Runner,
}

impl Session {
    /// Starts on a black screen that fades in.
    pub fn new(world: World, saves: PathBuf) -> Self {
        let mut session = Self::on_black(world, saves);
        session.runner.spawn(scripts::fade_in(session.game.clone()));
        return session;
    }

    /// The same, and saves right away.
    pub fn new_game(world: World, saves: PathBuf) -> Self {
        let mut session = Self::on_black(world, saves);
        session.runner.spawn(scripts::begin(session.game.clone()));
        return session;
    }

    fn on_black(world: World, saves: PathBuf) -> Self {
        let (script, data) = (Script::default(), world.data);
        let game = Game { script, data, world: Rc::new(RefCell::new(world)), saves: Rc::new(saves) };
        game.script.cut(true, true);
        return Self { game, runner: Runner::default() };
    }

    /// Goes on with changed levels and types of enemies, where the player is or at the start of another level.
    #[cfg(feature = "editor")]
    pub fn change_levels(
        &mut self,
        levels: impl IntoIterator<Item = (LevelId, Level)>,
        enemies: BTreeMap<String, EnemyType>,
        other: Option<LevelId>,
    ) {
        let mut world = self.game.world.borrow_mut();
        let mut data = world.data.clone();
        data.levels.extend(levels);
        data.enemies = enemies;
        // Like the data that the game starts with, it lives until the program ends.
        let data: &'static GameData = Box::leak(Box::new(data));
        self.game.data = data;
        let at = other.map_or(world.player, |id| data.levels[&id].player_start.into());
        *world = World::new(data, world.state.clone(), other.unwrap_or(world.level_id), Arrival::At(at));
    }

    pub fn frame(&mut self, input: Input, dt: f32) {
        let (game, runner) = (&self.game, &mut self.runner);
        game.script.begin_frame(input, dt);
        if game.script.player_held() {
            game.world_mut().update(None, dt);
        } else {
            let walk = Walk { direction: input.direction, dash: input.submit.held && !input.cancel.held };
            let bump = game.world_mut().update(Some(walk), dt);
            let target = if input.submit.pressed { game.world().target() } else { None };
            // One script at most, so two can never fight over the screen.
            match (bump, target) {
                (Some(Bump::Door(index)), _) => runner.spawn(scripts::use_door(game.clone(), index)),
                (Some(Bump::SavePoint(_)), _) => runner.spawn(scripts::use_save_point(game.clone())),
                (Some(Bump::Foe(index)), _) => runner.spawn(fight(game.clone(), index)),
                (None, Some(Target::Npc(name))) => runner.spawn(scripts::talk(game.clone(), name)),
                (None, Some(Target::Chest(index))) => {
                    runner.spawn(scripts::open_chest(game.clone(), index));
                }
                (None, None) if input.menu.pressed => runner.spawn(scripts::party_menu(game.clone())),
                (None, None) => {}
            }
        }
        runner.update();
    }
}
