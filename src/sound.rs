//! Plays what the game asks for. All of it follows one master volume.

use crate::data::Result;
use macroquad::audio::{PlaySoundParams, Sound, load_sound, play_sound, set_sound_volume, stop_sound};
use std::{collections::HashMap, path::Path};

pub struct Speaker {
    sounds: HashMap<&'static str, Sound>,
    loops: Vec<&'static str>,
    volume: f32,
}

impl Speaker {
    pub async fn load(names: impl Iterator<Item = &'static str>, assets: &Path) -> Result<Self> {
        let mut sounds = HashMap::new();
        for name in names {
            let path = assets.join("sounds").join(name);
            sounds.insert(name, load_sound(&path.to_string_lossy()).await?);
        }
        return Ok(Self { sounds, loops: Vec::new(), volume: 1.0 });
    }

    pub fn set_volume(&mut self, volume: f32) {
        if self.volume != volume {
            self.volume = volume;
            self.sounds.values().for_each(|s| set_sound_volume(s, volume));
        }
    }

    pub fn play(&self, name: &str) {
        play_sound(&self.sounds[name], PlaySoundParams { looped: false, volume: self.volume });
    }

    /// Repeats these until told otherwise. When they change, everything else stops too,
    /// because then the player went somewhere else.
    pub fn set_loops(&mut self, loops: Vec<&'static str>) {
        if self.loops == loops {
            return;
        }
        self.sounds.values().for_each(stop_sound);
        for name in &loops {
            play_sound(&self.sounds[name], PlaySoundParams { looped: true, volume: self.volume });
        }
        self.loops = loops;
    }
}
