//! The game's scripts.

use crate::{
    data::{DoorLoad, Entity},
    dialogue,
    game::Game,
    menu::Menu,
    world::Arrival,
};

/// People and enemies blink away when they leave for good.
pub const BLINKS: usize = 6;
pub const BLINK_SECONDS: f32 = 0.1;
pub const BLINK_GAP: f32 = 0.05;

pub async fn fade_in(g: Game) {
    let _hold = g.script.hold_player();
    g.script.fade(false, true).await;
}

/// The first save of a new game, so there is always one to go back to after losing.
pub async fn begin(g: Game) {
    let _hold = g.script.hold_player();
    g.script.fade(false, true).await;
    g.save().await;
}

pub async fn use_door(g: Game, index: usize) {
    let Entity::Door(door) = &g.level().entities[index] else { return };
    if door.load == DoorLoad::NoEnter {
        g.script.say(&door.blocked_text).await;
    } else {
        g.go_to(door.to_level, Arrival::Door(&door.to_door)).await;
    }
}

pub async fn use_save_point(g: Game) {
    let _hold = g.script.hold_player();
    if g.script.ask_yes_no("Save Game?").await {
        g.save().await;
    }
}

pub async fn open_chest(g: Game, index: usize) {
    let Entity::Chest(chest) = &g.level().entities[index] else { return };
    let mut left_behind = false;
    let text = {
        let state = &mut g.world_mut().state;
        let name = state.player_name().to_string();
        state.opened_chests.insert(chest.id);
        match (&chest.badge, &chest.item) {
            (Some(badge), _) => {
                let text = format!("{name} found {}.", g.data.badges[badge].title);
                if state.add_badge(badge, g.data) { text } else { text + dialogue::BADGES_FULL }
            }
            (None, Some(item)) => {
                let title = &g.data.items[item].title;
                if state.add_item(item) {
                    format!("{name} found {title}.")
                } else {
                    left_behind = true;
                    format!("{name} found {title}, but didn't have space in inventory.")
                }
            }
            (None, None) if chest.gold > 0 => {
                state.party[0].gold += chest.gold;
                format!("{name} found {} gold.", chest.gold)
            }
            (None, None) => format!("{name} found nothing."),
        }
    };
    g.script.say(&text).await;
    if left_behind {
        g.world_mut().state.opened_chests.remove(&chest.id);
    }
}

pub async fn talk(g: Game, name: String) {
    let _hold = g.script.hold_player();
    let player = g.world().player;
    let Some(npc) = g.world_mut().npc(&name).map(|npc| {
        npc.face(player);
        return npc.data;
    }) else {
        return;
    };
    let steps = if npc.steps.is_empty() { &g.data.dialogue[&npc.dialogue] } else { &npc.steps };
    dialogue::run(&g, steps).await;

    // The conversation may have been this NPC's reason to stay.
    if g.world().belongs(npc) {
        return;
    }

    let fade = |alpha| {
        if let Some(npc) = g.world_mut().npc(&name) {
            npc.alpha = alpha;
        }
    };

    for blink in 0..BLINKS {
        fade(1.0 - blink as f32 / BLINKS as f32);
        g.script.wait(BLINK_SECONDS).await;
        fade(0.0);
        g.script.wait(BLINK_GAP).await;
    }
    g.world_mut().npcs.retain(|n| n.data.name != name);
}

/// The menu on Z. The world goes on behind it, but the player stands still.
pub async fn party_menu(g: Game) {
    let _hold = g.script.hold_player();
    g.script.ui_mut().menu = Some(Menu::new(g.data, &g.world().state.party));
    loop {
        // First of all, so the key that opened it does not also close it.
        g.script.frame().await;
        let (input, dt) = (g.script.input(), g.script.dt());
        let mut ui = g.script.ui_mut();
        // The same tick as typed letters.
        ui.typed |= input.arrow.is_some() || input.submit.pressed;
        let closed = ui.menu.as_mut().is_none_or(|m| m.frame(&input, &mut g.world_mut().state.party, dt));
        if closed {
            ui.menu = None;
            return;
        }
    }
}
