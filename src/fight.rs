//! The battle script: turns, menus, texts and animations. The rules are in `battle.rs`.

use crate::{
    arena::{Arena, Shot, Side, Tone},
    badge_picker::{BadgePicker, Picked},
    battle::{self, Action, Boost, Strike},
    data::{EffectKind, Unit},
    game::Game,
    input::Arrow,
    npc::pick,
    scripts::{BLINK_GAP, BLINK_SECONDS, BLINKS},
    style::{BADGE, BAG, FEET, GOLD, PURPLE, RED, SHIELD, STAR, SWORD, Sign, effect_sign},
    ui::Choice,
};
use macroquad::{
    color::{BEIGE, Color, GRAY, SKYBLUE},
    math::{Vec2, vec2},
    rand::gen_range,
};
use std::cell::RefMut;

/// After a battle, enemies leave the player alone for this long.
const GRACE_SECONDS: f32 = 3.0;
const CURTAIN_SECONDS: f32 = 0.35;
const ENEMY_THINKS_SECONDS: f32 = 0.4;
/// How long a caption stays when nothing else is happening.
const CAPTION_SECONDS: f32 = 1.1;
const WINDUP_SECONDS: f32 = 0.45;
const FLIGHT_SECONDS: f32 = 0.75;
/// A press counts from this long before a strike lands until this long after.
const EARLY: f32 = 0.14;
const LATE: f32 = 0.08;
const AFTER_HIT_SECONDS: f32 = 0.45;
/// Strikes meet the target's shields this far in front of it.
const SHIELD_DISTANCE: f32 = 16.0;
const LUNGE: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Won,
    Lost,
    Fled,
}

/// What someone does with their turn. Numbers are indexes into the arena's fighters.
enum Turn {
    Attack(usize),
    Defend,
    /// The item's place in the bag, and who gets it.
    Item(usize, usize),
    /// The spell's place in the list, and everyone it hits.
    Magic(usize, Vec<usize>),
    /// The same person with other badges on.
    Badges(Box<Unit>),
    Run,
}

/// Fights the enemy with this index in the level.
pub async fn fight(g: Game, foe: usize) {
    let _hold = g.script.hold_player();
    let enemies = {
        let world = g.world();
        let first = world.foes[foe].data;
        let friends = world.level.enemies().filter(|e| first.cohorts.contains(&e.name));
        let friends: Vec<&Unit> = friends.map(|e| &g.data.enemies[&e.name].unit).collect();
        battle::pick_enemies(g.data, &first.unit, &friends, first.max_cohorts)
    };
    let players = g.world().state.party.clone();
    let arena = Arena::new(g.data, g.level(), g.world().player, players, enemies);
    g.world_mut().arena = Some(arena);

    let fight = Fight { g: g.clone() };
    fight.open().await;
    let end = fight.rounds().await;
    fight.close(end, foe).await;
}

struct Fight {
    g: Game,
}

impl Fight {
    /// Do not keep the result across an `.await`.
    fn arena(&self) -> RefMut<'_, Arena> {
        RefMut::map(self.g.world_mut(), |w| w.arena.as_mut().expect("a battle is on"))
    }

    fn unit(&self, index: usize) -> Unit {
        self.arena().fighters[index].unit.clone()
    }

    fn side_of(&self, index: usize) -> Side {
        self.arena().fighters[index].side
    }

    /// "Owen and his companion", "Sea Goblin and his mob"
    fn title(&self, side: Side) -> String {
        let arena = self.arena();
        let units: Vec<&Unit> = arena.side(side).map(|f| &f.unit).collect();
        return match side {
            Side::Players => battle::players_title(&units),
            Side::Enemies => battle::enemies_title(&units),
        };
    }

    async fn say(&self, text: String) {
        self.g.script.say(&text).await;
    }

    /// Shows a line that goes away by itself, or on a key.
    async fn caption(&self, text: String) {
        self.arena().caption = text;
        let mut left = CAPTION_SECONDS;
        while left > 0.0 {
            self.g.script.frame().await;
            left -= self.g.script.dt();
            if self.g.script.input().submit.pressed {
                break;
            }
        }
        self.arena().caption.clear();
    }

    /// Closes or opens the black curtain.
    async fn curtain(&self, closed: bool) {
        let goal = if closed { 1.0 } else { 0.0 };
        while self.arena().dark != goal {
            self.g.script.frame().await;
            let step = self.g.script.dt() / CURTAIN_SECONDS;
            let mut arena = self.arena();
            arena.dark = if closed { (arena.dark + step).min(1.0) } else { (arena.dark - step).max(0.0) };
        }
    }

    async fn open(&self) {
        self.curtain(true).await;
        self.arena().open = true;
        self.curtain(false).await;
        let enemies = self.title(Side::Enemies);
        let player = self.unit(0).title;
        self.say(format!("{player} engages {} {enemies}.", battle::a_or_an(&enemies))).await;
    }

    async fn rounds(&self) -> End {
        let mut side = pick(&[Side::Players, Side::Enemies]);
        loop {
            let team = self.arena().alive(side);
            for me in team {
                self.arena().fighters[me].on_defense = false;
                self.arena().acting = Some(me);
                let turn = match side {
                    Side::Players => self.ask_turn(me).await,
                    Side::Enemies => {
                        self.g.script.wait(ENEMY_THINKS_SECONDS).await;
                        self.choose_turn(me)
                    }
                };
                let fled = self.act(me, turn).await;
                self.arena().acting = None;
                if fled {
                    return End::Fled;
                }
                if self.arena().alive(side.other()).is_empty() {
                    return if side == Side::Players { End::Won } else { End::Lost };
                }
            }
            side = side.other();
        }
    }

    async fn close(&self, end: End, foe: usize) {
        let players = self.title(Side::Players);
        match end {
            End::Lost => {
                self.say(format!("{players} lost the battle!")).await;
                self.g.reload().await;
                return;
            }
            End::Won => {
                self.say(format!("{players} won the battle!")).await;
                let gold: u32 = self.arena().side(Side::Enemies).map(|f| f.unit.gold).sum();
                self.say(format!("{players} gained {gold} gold.")).await;
                self.arena().fighters[0].unit.gold += gold;
            }
            End::Fled => {}
        }
        self.curtain(true).await;
        {
            let mut world = self.g.world_mut();
            let arena = world.arena.take().expect("a battle is on");
            let party = arena.fighters.into_iter().filter(|f| f.side == Side::Players);
            world.state.party = party.map(|f| Unit { life: f.unit.life.max(1), ..f.unit }).collect();
            world.grace = GRACE_SECONDS;
            if end == End::Won {
                world.foes.remove(foe);
            }
        }
        // Back to the level from black.
        self.g.script.cut(true, false);
        self.g.script.fade(false, false).await;
    }

    // choosing

    async fn ask_turn(&self, me: usize) -> Turn {
        loop {
            if let Some(turn) = self.ask_action(me).await {
                return turn;
            }
        }
    }

    /// None if the player went back.
    async fn ask_action(&self, me: usize) -> Option<Turn> {
        let unit = self.unit(me);
        let actions = Action::available(&unit);
        let options = actions.iter().map(|action| {
            let sign: (Sign, Color) = match action {
                Action::Attack => (&SWORD, RED),
                Action::Defend => (&SHIELD, PURPLE),
                Action::Item => (&BAG, BEIGE),
                Action::Magic => (&STAR, SKYBLUE),
                Action::Badges => (&BADGE, GOLD),
                Action::Run => (&FEET, GRAY),
            };
            return Choice { text: action.title().into(), sign: Some(sign), ..Choice::default() };
        });
        return match actions[self.g.script.choose_sign(options.collect()).await] {
            Action::Attack => Some(Turn::Attack(self.ask_target(Side::Enemies).await?)),
            Action::Defend => Some(Turn::Defend),
            Action::Run => Some(Turn::Run),
            Action::Item => {
                // Equal items share a line, like in the party menu.
                let mut kinds: Vec<(usize, usize)> = Vec::new();
                for (index, id) in unit.items.iter().enumerate() {
                    match kinds.iter_mut().find(|(first, _)| unit.items[*first] == *id) {
                        Some((_, count)) => *count += 1,
                        None => kinds.push((index, 1)),
                    }
                }
                let options = kinds.iter().map(|(index, count)| {
                    let item = &self.g.data.items[&unit.items[*index]];
                    let note = if *count > 1 { format!("x{count}") } else { String::new() };
                    return Choice {
                        text: item.title.clone(),
                        sign: Some(effect_sign(item.kind)),
                        note,
                        faint: false,
                    };
                });
                let line = self.g.script.choose_from(None, options.collect(), 1, true).await?;
                let index = kinds[line].0;
                let side = aim(self.g.data.items[&unit.items[index]].kind, Side::Players);
                Some(Turn::Item(index, self.ask_target(side).await?))
            }
            Action::Magic => {
                let spells: Vec<_> = unit.spells.iter().map(|id| &self.g.data.magic[id]).collect();
                let options = spells.iter().map(|spell| Choice {
                    text: spell.title.clone(),
                    sign: Some(effect_sign(spell.kind)),
                    note: spell.price.to_string(),
                    faint: unit.magic < spell.price,
                });
                let index = self.g.script.choose_from(None, options.collect(), 1, true).await?;
                let side = aim(spells[index].kind, Side::Players);
                let targets = if spells[index].affects_all {
                    self.arena().alive(side)
                } else {
                    vec![self.ask_target(side).await?]
                };
                Some(Turn::Magic(index, targets))
            }
            Action::Badges => match self.pick_badges(unit).await {
                Picked::Changed(unit) => Some(Turn::Badges(Box::new(unit))),
                Picked::Nothing => None,
            },
        };
    }

    async fn pick_badges(&self, unit: Unit) -> Picked {
        let script = &self.g.script;
        script.ui_mut().badges = Some(BadgePicker::new(self.g.data, unit));
        loop {
            // First of all, so the key that got here does not also pick.
            script.frame().await;
            let input = script.input();
            let mut ui = script.ui_mut();
            ui.typed |= input.arrow.is_some() || input.submit.pressed;
            if let Some(picked) = ui.badges.as_mut().expect("it was just opened").frame(&input) {
                ui.badges = None;
                return picked;
            }
        }
    }

    /// Lets the player step through the living with the arrow keys. None if they went back.
    async fn ask_target(&self, side: Side) -> Option<usize> {
        let alive = self.arena().alive(side);
        if let [only] = alive[..] {
            return Some(only);
        }
        let script = &self.g.script;
        let mut selected = 0;
        loop {
            {
                let mut arena = self.arena();
                arena.aimed = Some(alive[selected]);
                arena.caption = arena.fighters[alive[selected]].unit.title.clone();
            }
            // First of all, so the key that got here does not also pick.
            script.frame().await;
            let input = script.input();
            match input.arrow {
                Some(Arrow::Left | Arrow::Up) => selected = (selected + alive.len() - 1) % alive.len(),
                Some(Arrow::Right | Arrow::Down) => selected = (selected + 1) % alive.len(),
                None => {}
            }
            if input.submit.pressed || input.cancel.pressed {
                self.arena().aimed = None;
                self.arena().caption.clear();
                return input.submit.pressed.then(|| alive[selected]);
            }
        }
    }

    fn choose_turn(&self, me: usize) -> Turn {
        let unit = self.unit(me);
        let anyone = |kind| pick(&self.arena().alive(aim(kind, Side::Enemies)));
        return match Action::choose(&unit) {
            Action::Attack => Turn::Attack(anyone(EffectKind::Attack)),
            Action::Defend => Turn::Defend,
            // Enemies never change badges.
            Action::Run | Action::Badges => Turn::Run,
            Action::Item => {
                let index = gen_range(0, unit.items.len());
                Turn::Item(index, anyone(self.g.data.items[&unit.items[index]].kind))
            }
            Action::Magic => {
                let index = gen_range(0, unit.spells.len());
                let spell = &self.g.data.magic[&unit.spells[index]];
                let targets = if spell.affects_all {
                    self.arena().alive(aim(spell.kind, Side::Enemies))
                } else {
                    vec![anyone(spell.kind)]
                };
                Turn::Magic(index, targets)
            }
        };
    }

    // acting

    /// Returns true if that ended the battle by running away.
    async fn act(&self, me: usize, turn: Turn) -> bool {
        let (data, texts) = (self.g.data, &self.g.data.game.battle);
        let unit = self.unit(me);
        let side = self.side_of(me);
        let opponents = self.title(side.other());
        match turn {
            Turn::Attack(target) => {
                let victim = self.unit(target);
                let text = battle::statement(&texts.attack_text, &unit, &victim.title);
                self.throw(me, target, text, Strike::attack(data, &unit, &victim)).await;
                self.arena().fighters[me].charged = false;
            }
            Turn::Defend => {
                {
                    let me = &mut self.arena().fighters[me];
                    (me.on_defense, me.charged) = (true, true);
                }
                self.caption(battle::statement(&texts.defend_text, &unit, &opponents)).await;
            }
            Turn::Badges(changed) => {
                self.arena().change_badges(me, data, *changed);
                self.caption(battle::statement(&texts.badges_text, &unit, &opponents)).await;
            }
            Turn::Run => {
                self.caption(battle::statement(&texts.run_text, &unit, &opponents)).await;
                // How easy it is depends on the enemy, whoever does the running.
                let enemy = if side == Side::Enemies { me } else { self.arena().alive(Side::Enemies)[0] };
                let away = battle::chance(self.unit(enemy).escape_percent);
                let text = if away { "And got away!" } else { "But couldn't get away." };
                self.caption(text.into()).await;
                return away;
            }
            Turn::Item(index, target) => {
                let id = self.arena().fighters[me].unit.items.remove(index);
                let item = &data.items[&id];
                self.caption(format!("{} tried using {}.", unit.title, item.title)).await;
                self.apply(me, item.kind, item.power, &[target]).await;
            }
            Turn::Magic(index, targets) => {
                let spell = &data.magic[&unit.spells[index]];
                self.caption(format!("{} tried {}.", unit.title, spell.title)).await;
                match unit.magic.checked_sub(spell.price) {
                    Some(left) => {
                        self.arena().fighters[me].unit.magic = left;
                        self.apply(me, spell.kind, spell.power, &targets).await;
                    }
                    None => self.caption("But didn't have enough magic.".into()).await,
                }
            }
        }
        return false;
    }

    /// What an item or spell does.
    async fn apply(&self, me: usize, kind: EffectKind, power: [u8; 2], targets: &[usize]) {
        for &target in targets {
            let power = battle::roll(power);
            match kind {
                EffectKind::Attack => {
                    let strike = Strike::with_power(self.g.data, power, &self.unit(target));
                    self.throw(me, target, String::new(), vec![strike]).await;
                }
                EffectKind::Heal => {
                    let title = self.unit(target).title;
                    let full = {
                        let mut arena = self.arena();
                        let above = arena.fighters[target].head();
                        arena.popup(format!("+{power}"), above, Tone::Heal);
                        battle::heal(self.g.data, &mut arena.fighters[target].unit, power)
                    };
                    self.caption(format!("{title} gained {power} HP.")).await;
                    if full {
                        self.caption(format!("{title}'s life is maxed out.")).await;
                    }
                }
                EffectKind::Special => self.caption("But nothing happened.".into()).await,
            }
        }
    }

    /// Steps forward and throws one strike after the other, until they are gone or the target is.
    async fn throw(&self, me: usize, target: usize, text: String, strikes: Vec<Strike>) {
        let forward = vec2(self.side_of(me).forward() * LUNGE, 0.0);
        self.arena().caption = text;
        self.arena().fighters[me].lean = forward;
        self.g.script.wait(WINDUP_SECONDS).await;
        for strike in &strikes {
            self.strike(me, target, strike).await;
            if self.unit(target).life == 0 {
                break;
            }
        }
        self.arena().fighters[me].lean = Vec2::ZERO;
        self.arena().caption.clear();
        if self.unit(target).life == 0 {
            self.fall(target).await;
        }
    }

    async fn strike(&self, me: usize, target: usize, strike: &Strike) {
        let (from, to, boost) = {
            let arena = self.arena();
            let (attacker, victim) = (&arena.fighters[me], &arena.fighters[target]);
            let shield = victim.chest() + vec2(victim.side.forward() * SHIELD_DISTANCE, 0.0);
            let boost =
                Boost { charged: attacker.charged, on_defense: victim.on_defense, ..Boost::default() };
            (attacker.chest(), shield, boost)
        };
        let attacking = self.side_of(me) == Side::Players;
        // There has to be a badge that the right moment can make stronger.
        let can_time = if attacking { strike.badge.is_some() } else { !strike.guards.is_empty() };
        let timed = self.fly(strike, from, to, boost.charged, can_time).await;
        let boost = Boost { timed_attack: timed && attacking, timed_guard: timed && !attacking, ..boost };

        let damage = strike.damage(boost);
        {
            let mut world = self.g.world_mut();
            world.sounds.push(&self.g.data.game.battle.hit_sound);
            if damage > 0 {
                world.shake(0.2, if timed || boost.charged { 3.0 } else { 1.5 }, true);
            }
        }
        {
            let mut arena = self.arena();
            let above = arena.fighters[target].head();
            arena.shot = None;
            let badges = strike.guards.iter().enumerate();
            arena.shields =
                badges.map(|(i, b)| (b.sprite.as_str(), to + vec2(0.0, i as f32 * 10.0))).collect();
            if timed {
                arena.hint = false;
                arena.popup(
                    if attacking { "Great hit!" } else { "Great block!" },
                    above - vec2(0.0, 9.0),
                    Tone::Great,
                );
            }
            if damage > 0 {
                let unit = &mut arena.fighters[target].unit;
                unit.life = unit.life.saturating_sub(damage);
                arena.hit(target, to, 10 + 4 * usize::from(damage.min(10)));
                arena.popup(format!("-{damage}"), above, Tone::Hurt);
            } else {
                arena.spark(to, 6);
                if attacking || !timed {
                    arena.popup("Blocked", above, Tone::Plain);
                }
            }
        }
        self.g.script.wait(AFTER_HIT_SECONDS).await;
        self.arena().shields.clear();
    }

    /// Sends a strike on its way. Returns whether the player pressed the key as it landed.
    /// Only the first press counts, so hammering the key does not help.
    async fn fly(&self, strike: &Strike, from: Vec2, to: Vec2, charged: bool, can_time: bool) -> bool {
        let (mut time, mut press) = (0.0, None);
        let script = &self.g.script;
        while time < FLIGHT_SECONDS + if can_time { LATE } else { 0.0 } {
            let part = (time / FLIGHT_SECONDS).min(1.0);
            self.arena().shot = Some(Shot {
                sprite: strike.badge.map(|b| b.sprite.as_str()),
                position: from.lerp(to, part) - vec2(0.0, (part * std::f32::consts::PI).sin() * 10.0),
                landing: to,
                charged,
                ring: (can_time && press.is_none()).then_some(part),
            });
            script.frame().await;
            time += script.dt();
            if script.input().submit.pressed && press.is_none() {
                press = Some(time);
            }
        }
        return can_time && press.is_some_and(|at| at >= FLIGHT_SECONDS - EARLY);
    }

    /// Someone has no life left.
    async fn fall(&self, target: usize) {
        let title = self.unit(target).title;
        if self.side_of(target) == Side::Players {
            self.arena().fighters[target].alpha = 0.35;
            self.caption(format!("{title} died.")).await;
            return;
        }
        self.arena().caption = format!("{title} has been destroyed.");
        for blink in 0..BLINKS {
            self.arena().fighters[target].alpha = 1.0 - blink as f32 / BLINKS as f32;
            self.g.script.wait(BLINK_SECONDS).await;
            self.arena().fighters[target].alpha = 0.0;
            self.g.script.wait(BLINK_GAP).await;
        }
        self.arena().caption.clear();
    }
}

/// Which side an effect is meant for, when `user` uses it.
fn aim(kind: EffectKind, user: Side) -> Side {
    if kind == EffectKind::Attack { user.other() } else { user }
}
