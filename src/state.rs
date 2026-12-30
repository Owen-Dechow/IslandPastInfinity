//! What changes while playing and gets saved.

use crate::{
    battle::toggle_badge,
    data::{GameData, LevelId, OwnedBadge, Result, Unit},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    /// Tells playthroughs apart. Saving again replaces the save with the same id.
    pub id: u32,
    /// The player, then anyone who joined.
    pub party: Vec<Unit>,
    pub checkpoints: BTreeSet<String>,
    /// Ids of the chests that were emptied.
    pub opened_chests: BTreeSet<i32>,
}

impl State {
    pub fn new(data: &GameData, id: u32) -> Self {
        Self {
            id,
            party: vec![data.game.player.unit.clone()],
            checkpoints: BTreeSet::new(),
            opened_chests: BTreeSet::new(),
        }
    }

    pub fn player_name(&self) -> &str {
        &self.party[0].title
    }

    /// Gives the item to the first person with room. False if nobody has any.
    pub fn add_item(&mut self, item: &str) -> bool {
        let unit = self.party.iter_mut().find(|u| u.items.len() < Unit::MAX_ITEMS);
        return unit.map(|u| u.items.push(item.into())).is_some();
    }

    /// Takes one away from the first person who has it. False if nobody does.
    pub fn take_item(&mut self, item: &str) -> bool {
        self.party.iter_mut().any(|u| {
            let index = u.items.iter().position(|i| i == item);
            return index.map(|i| u.items.remove(i)).is_some();
        })
    }

    pub fn has_item(&self, item: &str) -> bool {
        self.party.iter().any(|u| u.items.iter().any(|i| i == item))
    }

    /// Teaches the player a spell, or gives them a badge. A spell can only be learned once.
    pub fn add_power(&mut self, power: &str, data: &'static GameData) {
        if !data.magic.contains_key(power) {
            self.add_badge(power, data);
        } else if !self.party[0].spells.iter().any(|s| s == power) {
            self.party[0].spells.push(power.into());
        }
    }

    /// Gives the player a badge, and puts it on when there is room. False if there is none.
    pub fn add_badge(&mut self, badge: &str, data: &'static GameData) -> bool {
        let player = &mut self.party[0];
        player.badges.push(OwnedBadge { id: badge.into(), equipped: false });
        return toggle_badge(data, player, player.badges.len() - 1);
    }

    pub fn has_power(&self, power: &str) -> bool {
        let has = |u: &Unit| u.spells.iter().any(|s| s == power) || u.badges.iter().any(|b| b.id == power);
        return self.party.iter().any(has);
    }

    /// Saves can be older than the data, so names in them may no longer exist.
    fn check(&self, data: &GameData) -> Result<()> {
        if self.party.is_empty() {
            return Err("the save has no player".into());
        }
        for unit in &self.party {
            let unknown = (unit.items.iter().find(|i| !data.items.contains_key(*i)))
                .or(unit.spells.iter().find(|s| !data.magic.contains_key(*s)))
                .or(unit.badges.iter().map(|b| &b.id).find(|b| !data.badges.contains_key(*b)));
            if let Some(name) = unknown {
                return Err(format!("the save uses \"{name}\", which is not in the game data").into());
            }
        }
        return Ok(());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Save {
    pub level: LevelId,
    pub position: [f32; 2],
    pub state: State,
}

impl Save {
    /// Adds this save to the file, replacing an older one of the same playthrough.
    pub fn write(self, path: &Path) -> Result<()> {
        let mut saves = Self::all(path)?;
        saves.retain(|s| s.state.id != self.state.id);
        saves.push(self);
        return write_file(path, &saves);
    }

    pub fn delete(path: &Path, id: u32) -> Result<()> {
        let mut saves = Self::all(path)?;
        saves.retain(|s| s.state.id != id);
        return write_file(path, &saves);
    }

    /// Every save, oldest first.
    pub fn all(path: &Path) -> Result<Vec<Self>> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()).into()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("{}: {e}", path.display()).into()),
        }
    }

    /// The save written last.
    pub fn latest(path: &Path, data: &GameData) -> Result<Self> {
        Self::all(path)?.pop().ok_or("there is no saved game yet")?.checked(data)
    }

    /// The save of one playthrough.
    pub fn of(path: &Path, id: u32, data: &GameData) -> Result<Self> {
        let save = Self::all(path)?.into_iter().find(|s| s.state.id == id);
        return save.ok_or("this game was never saved")?.checked(data);
    }

    pub fn checked(self, data: &GameData) -> Result<Self> {
        if !data.levels.contains_key(&self.level) {
            return Err(format!("the save is in the level \"{}\", which does not exist", self.level).into());
        }
        self.state.check(data)?;
        return Ok(self);
    }
}

/// Swaps in a finished file, so a crash halfway cannot ruin the old saves.
fn write_file(path: &Path, saves: &[Save]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_string_pretty(saves)?)?;
    fs::rename(&temporary, path)?;
    return Ok(());
}
