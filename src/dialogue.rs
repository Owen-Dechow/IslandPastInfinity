//! Runs the dialogue trees from `dialogue.json`.

use crate::{data::Node, game::Game, ui::columns_for, world::Arrival};
use std::collections::HashMap;

/// Steps in a row without a text or a question.
const MAX_SILENT: usize = 200;

/// What the player is called in `GetObject`.
pub const PLAYER: &str = "Player";

/// The last pick in this conversation.
#[derive(Default)]
struct Answer {
    /// None before the first question and after a cancelled one.
    index: Option<usize>,
    text: String,
}

/// Said after the name of a badge that could not be put on.
pub const BADGES_FULL: &str = " There is no room to wear it. Press Z to change badges.";

pub async fn run(g: &Game, tree: &'static [Node]) {
    let s = &g.script;
    let mut answer = Answer::default();
    // People and enemies by the key that they were found under.
    let mut found: HashMap<&'static str, &'static str> = HashMap::new();
    let mut at = Some(0);
    // Steps that lead in a circle without anything to see or do would never let the player go again.
    let mut silent = 0;
    while let Some(index) = at {
        let seen = matches!(
            tree[index],
            Node::Say { .. }
                | Node::Ask { .. }
                | Node::GiveItem { .. }
                | Node::TakeItem { .. }
                | Node::GiveBadge { .. }
                | Node::GivePower { .. }
        );
        silent = if seen { 0 } else { silent + 1 };
        if silent > MAX_SILENT {
            break;
        }
        at = match &tree[index] {
            Node::Say { text, next } => {
                s.say(&fill_in(g, text, &answer)).await;
                *next
            }
            Node::Ask { prompt, choices, allow_cancel, next } => {
                let prompt = fill_in(g, prompt, &answer);
                let choices: Vec<String> = choices.iter().map(|c| fill_in(g, c, &answer)).collect();
                let index =
                    s.choose(Some(&prompt), &choices, columns_for(choices.len()), *allow_cancel).await;
                answer = Answer { index, text: index.map(|i| choices[i].clone()).unwrap_or_default() };
                *next
            }
            Node::FulfillCheckpoint { checkpoint, next } => {
                g.world_mut().state.checkpoints.insert(checkpoint.clone());
                *next
            }
            Node::ShakeCamera { seconds, intensity, decay, next } => {
                g.world_mut().shake(*seconds, *intensity, *decay);
                s.wait(*seconds).await;
                *next
            }
            Node::ToggleOverlay { on, shake, fade_volume, instant, next } => {
                g.world_mut().shake(1.0, *shake, false);
                if *instant {
                    s.cut(*on, *fade_volume);
                } else {
                    s.fade(*on, *fade_volume).await;
                }
                *next
            }
            Node::Wait { seconds, next } => {
                s.wait(*seconds).await;
                *next
            }
            Node::ChangeScene { level, position, save, next } => {
                g.go_to(*level, Arrival::At((*position).into())).await;
                if *save {
                    g.save().await;
                }
                *next
            }
            Node::GetObject { object, key, next } => {
                found.insert(key, object);
                *next
            }
            Node::AnimateObject { key, animation, next } => {
                // Nothing happens when they are not in the level, like "Eric" in Unity.
                if let Some(name) = found.get(key.as_str()) {
                    g.world_mut().play_animation(name, animation.as_deref());
                }
                *next
            }
            Node::CheckpointFulfilled { checkpoint, then, r#else } => {
                if g.world().state.checkpoints.contains(checkpoint) { *then } else { *r#else }
            }
            Node::AnswerIndexIs { answers, then, r#else } => {
                if answer.index.is_some_and(|i| answers.contains(&i)) { *then } else { *r#else }
            }
            Node::GiveItem { item, then, r#else } => {
                let (name, title) = (player_name(g), &g.data.items[item].title);
                let fits = g.world_mut().state.add_item(item);
                let text = if fits { "got" } else { "has no room for" };
                s.say(&format!("{name} {text} {title}.")).await;
                if fits { *then } else { *r#else }
            }
            Node::TakeItem { item, then, r#else } => {
                let taken = g.world_mut().state.take_item(item);
                if taken {
                    s.say(&format!("{} gave away {}.", player_name(g), g.data.items[item].title)).await;
                }
                if taken { *then } else { *r#else }
            }
            Node::HasItem { item, then, r#else } => {
                if g.world().state.has_item(item) {
                    *then
                } else {
                    *r#else
                }
            }
            Node::GiveBadge { badge, next } => {
                let worn = g.world_mut().state.add_badge(badge, g.data);
                let text = format!("{} got {}.", player_name(g), g.data.badges[badge].title);
                s.say(&if worn { text } else { text + BADGES_FULL }).await;
                *next
            }
            Node::GivePower { power, next } => {
                g.world_mut().state.add_power(power, g.data);
                let title = g.data.power_title(power).unwrap_or(power);
                s.say(&format!("{} got {title}.", player_name(g))).await;
                *next
            }
            Node::HasPower { power, then, r#else } => {
                if g.world().state.has_power(power) {
                    *then
                } else {
                    *r#else
                }
            }
        };
        s.frame().await;
    }
}

fn player_name(g: &Game) -> String {
    g.world().state.player_name().into()
}

fn fill_in(g: &Game, text: &str, answer: &Answer) -> String {
    let index = answer.index.map_or("-1".into(), |i| i.to_string());
    return text
        .replace("{{ANSWER_IDX}}", &index)
        .replace('_', " ")
        .replace("{{NAME}}", g.world().state.player_name())
        .replace("{{ANSWER}}", &answer.text);
}
