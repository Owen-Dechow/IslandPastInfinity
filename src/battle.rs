//! The rules of a battle: who can do what, and what it does. No drawing and no waiting.

use crate::data::{Ai, Badge, BadgeKind, GameData, Sex, Unit};
use macroquad::rand::gen_range;

const MAX: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Attack,
    Defend,
    Item,
    Magic,
    /// Changing which badges are worn. Only players do it.
    Badges,
    Run,
}

impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Self::Attack => "Attack",
            Self::Defend => "Defend",
            Self::Item => "Item",
            Self::Magic => "Magic",
            Self::Badges => "Badges",
            Self::Run => "Run",
        }
    }

    /// What this unit can pick from.
    pub fn available(unit: &Unit) -> Vec<Self> {
        let mut actions = vec![Self::Attack, Self::Defend];
        if !unit.items.is_empty() {
            actions.push(Self::Item);
        }
        if !unit.spells.is_empty() {
            actions.push(Self::Magic);
        }
        if !unit.badges.is_empty() {
            actions.push(Self::Badges);
        }
        actions.push(Self::Run);
        return actions;
    }

    /// What an enemy does, by the chances in its AI. Impossible actions are left out.
    pub fn choose(unit: &Unit) -> Self {
        let options: Vec<(Self, u8)> =
            Self::available(unit).into_iter().map(|a| (a, a.chance(&unit.ai))).collect();
        let total: u32 = options.iter().map(|(_, chance)| u32::from(*chance)).sum();
        let mut roll = if total == 0 { 0 } else { gen_range(0, total) };
        for (action, chance) in options {
            if roll < u32::from(chance) {
                return action;
            }
            roll = roll.saturating_sub(u32::from(chance));
        }
        return Self::Attack;
    }

    fn chance(self, ai: &Ai) -> u8 {
        match self {
            Self::Attack => ai.attack,
            Self::Defend => ai.defend,
            Self::Item => ai.item,
            Self::Magic => ai.magic,
            Self::Badges => 0,
            Self::Run => ai.run,
        }
    }
}

/// One badge, item or spell thrown at someone, and the defense badges in its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strike {
    /// None for bare hands, items and spells.
    pub badge: Option<&'static Badge>,
    pub power: u8,
    pub guards: Vec<&'static Badge>,
}

/// What makes badges count double in a strike.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Boost {
    /// The attacker defended last turn.
    pub charged: bool,
    /// The target is on defense.
    pub on_defense: bool,
    /// The player pressed the key at the right moment, as the attacker or as the target.
    pub timed_attack: bool,
    pub timed_guard: bool,
}

impl Strike {
    /// Every attack badge is a strike of its own. Someone without any still has their hands.
    /// The target's defense badges share the strikes between them.
    pub fn attack(data: &'static GameData, attacker: &Unit, target: &Unit) -> Vec<Self> {
        let strike =
            |badge: &'static Badge| Self { badge: Some(badge), power: badge.power, guards: Vec::new() };
        let mut strikes: Vec<Self> = badges(data, attacker, BadgeKind::Attack).map(strike).collect();
        if strikes.is_empty() {
            strikes.push(Self { badge: None, power: 0, guards: Vec::new() });
        }
        let count = strikes.len();
        for (i, badge) in badges(data, target, BadgeKind::Defense).enumerate() {
            strikes[i % count].guards.push(badge);
        }
        strikes.iter_mut().for_each(|s| s.power += u8::from(s.badge.is_none()));
        return strikes;
    }

    /// For items and spells, which ignore the attacker's badges.
    pub fn with_power(data: &'static GameData, power: u8, target: &Unit) -> Self {
        Self { badge: None, power, guards: badges(data, target, BadgeKind::Defense).collect() }
    }

    /// Badges add their power to the 1 that any hit does. Good blocking can stop everything.
    pub fn damage(&self, boost: Boost) -> u8 {
        let double = |yes: bool| if yes { 2 } else { 1 };
        let power = match self.badge {
            Some(_) => 1 + u32::from(self.power) * double(boost.charged) * double(boost.timed_attack),
            None => u32::from(self.power),
        };
        let guard: u32 = self.guards.iter().map(|b| u32::from(b.power)).sum();
        let guard = guard * double(boost.on_defense) * double(boost.timed_guard);
        return power.saturating_sub(guard).min(u32::from(MAX)) as u8;
    }
}

/// The badges of one kind that this unit has equipped.
pub fn badges(data: &'static GameData, unit: &Unit, kind: BadgeKind) -> impl Iterator<Item = &'static Badge> {
    let equipped = unit.badges.iter().filter(|b| b.equipped);
    return equipped.map(|b| &data.badges[&b.id]).filter(move |b| b.kind == kind);
}

/// Puts a badge on, or takes it off. Returns false if too many are on already.
pub fn toggle_badge(data: &'static GameData, unit: &mut Unit, index: usize) -> bool {
    if !unit.badges[index].equipped && unit.worn() >= Unit::MAX_WORN {
        return false;
    }
    let before = max_life(data, unit);
    unit.badges[index].equipped ^= true;
    // Only as much as the badge makes room for, so changing badges never heals what a battle did.
    let back = unit.life_put_away.min(max_life(data, unit).saturating_sub(before));
    unit.life_put_away -= back;
    unit.life += back;
    put_away_life(data, unit);
    return true;
}

/// Keeps the life that no longer fits for later.
fn put_away_life(data: &'static GameData, unit: &mut Unit) {
    let extra = unit.life.saturating_sub(max_life(data, unit));
    unit.life -= extra;
    unit.life_put_away = unit.life_put_away.saturating_add(extra);
}

/// Older saves can have more badges on than allowed. The first ones stay on.
pub fn limit_badges(data: &'static GameData, unit: &mut Unit) {
    unit.badges.iter_mut().filter(|b| b.equipped).skip(Unit::MAX_WORN).for_each(|b| b.equipped = false);
    put_away_life(data, unit);
}

pub fn max_life(data: &'static GameData, unit: &Unit) -> u8 {
    let total = badges(data, unit, BadgeKind::Health).fold(0u8, |sum, b| sum.saturating_add(b.power));
    return total.clamp(1, MAX);
}

/// Returns true if this filled the unit's life.
pub fn heal(data: &'static GameData, unit: &mut Unit, amount: u8) -> bool {
    let most = max_life(data, unit);
    unit.life = unit.life.saturating_add(amount).min(most);
    return unit.life == most;
}

/// Lowest and highest are both possible.
pub fn roll([low, high]: [u8; 2]) -> u8 {
    gen_range(u32::from(low), u32::from(high) + 1) as u8
}

pub fn chance(percent: u8) -> bool {
    gen_range(0, 100) < i32::from(percent)
}

/// The enemy that was touched, and whoever joins it.
pub fn pick_enemies(
    data: &'static GameData,
    first: &Unit,
    friends: &[&Unit],
    most_friends: u32,
) -> Vec<Unit> {
    let mut enemies = vec![first.clone()];
    for _ in 0..gen_range(0, most_friends + 1) {
        let index = gen_range(0, friends.len() + 1);
        enemies.push(friends.get(index).copied().unwrap_or(first).clone());
    }
    for unit in &mut enemies {
        unit.life = unit.life.min(max_life(data, unit));
    }
    number_titles(&mut enemies);
    return enemies;
}

/// Purple Blob, Purple Blob 2, Purple Blob 3.
fn number_titles(units: &mut [Unit]) {
    let titles: Vec<String> = units.iter().map(|u| u.title.clone()).collect();
    for (i, unit) in units.iter_mut().enumerate() {
        let same = titles[..i].iter().filter(|t| **t == titles[i]).count();
        if same > 0 {
            unit.title = format!("{} {}", titles[i], same + 1);
        }
    }
}

pub fn players_title(players: &[&Unit]) -> String {
    let companions = match players.len() {
        1 => return players[0].title.clone(),
        2 => "companion",
        _ => "companions",
    };
    return format!("{} and {} {companions}", players[0].title, his(players[0]));
}

pub fn enemies_title(enemies: &[&Unit]) -> String {
    let friends = match enemies.len() {
        1 => return enemies[0].title.clone(),
        2 => "sibling",
        _ => "mob",
    };
    return format!("{} and {} {friends}", enemies[0].title, his(enemies[0]));
}

fn his(unit: &Unit) -> &'static str {
    match unit.sex {
        Sex::Male => "his",
        Sex::Female => "her",
    }
}

pub fn a_or_an(title: &str) -> &'static str {
    if title.starts_with(|c: char| "AEIOUaeiou".contains(c)) { "an" } else { "a" }
}

/// Picks one of the lines and puts in the names. "Player" is whoever acts, "Enemy" the opponent.
pub fn statement(lines: &[String], unit: &Unit, opponent: &str) -> String {
    let line = &lines[gen_range(0, lines.len())];
    let words = line.split(' ').map(|word| match (word, unit.sex) {
        ("him" | "his", Sex::Female) => "her",
        ("male", Sex::Female) => "female",
        _ => word,
    });
    let line = words.collect::<Vec<_>>().join(" ");
    return line.replace("Player", "\0").replace("Enemy", opponent).replace('\0', &unit.title);
}
