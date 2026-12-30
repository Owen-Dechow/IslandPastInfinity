//! What happens when the player talks to someone, step by step.

use super::{entities::Around, select::Thing};
use crate::{
    data::{GameData, Level, LevelId, Node},
    dialogue::PLAYER,
};
use std::collections::HashMap;

const MAX_CHOICES: usize = 6;

/// Something about a step that can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Kind,
    Text,
    Choice(usize),
    Cancel,
    /// One of the checkpoints there are.
    Checkpoint,
    /// The same, but typed, so that it can be a new one.
    Reach,
    Seconds,
    Strength,
    Fades,
    On,
    Sound,
    Instant,
    Level,
    X,
    Y,
    Save,
    Item,
    Badge,
    Power,
    Object,
    Name,
    Key,
    Animation,
    /// Whether this choice counts.
    Answer(usize),
    Next,
    /// The same as `Next`, for steps that ask something.
    Yes,
    Else,
    /// The same as `Else`, for an item.
    NoRoom,
    NotThere,
    /// Adds a step for the other way.
    AddElse,
    Remove,
}

impl Part {
    pub fn typed(self) -> bool {
        use Part::*;
        self.is_number() || matches!(self, Text | Choice(_) | Reach | Name)
    }

    pub fn is_number(self) -> bool {
        use Part::*;
        matches!(self, Seconds | Strength | X | Y)
    }

    pub fn label(self) -> String {
        match self {
            Part::Kind => "Do".into(),
            Part::Text => "Text".into(),
            Part::Choice(i) => format!("Choice {}", i + 1),
            Part::Cancel => "Can walk away".into(),
            Part::Checkpoint | Part::Reach => "Checkpoint".into(),
            Part::Seconds => "Seconds".into(),
            Part::Strength => "Shake".into(),
            Part::Fades => "Calms down".into(),
            Part::On => "Screen goes".into(),
            Part::Sound => "Sound fades too".into(),
            Part::Instant => "At once".into(),
            Part::Level => "Level".into(),
            Part::X => "X".into(),
            Part::Y => "Y".into(),
            Part::Save => "Saves the game".into(),
            Part::Item => "Item".into(),
            Part::Badge => "Badge".into(),
            Part::Power => "Power".into(),
            Part::Object => "Who".into(),
            Part::Name => "Remember as".into(),
            Part::Key => "Who".into(),
            Part::Animation => "Animation".into(),
            Part::Answer(i) => format!("Answer {}", i + 1),
            Part::Next => "Then".into(),
            Part::Yes => "If yes".into(),
            Part::Else => "If not".into(),
            Part::NoRoom => "If no room".into(),
            Part::NotThere => "If they have none".into(),
            Part::AddElse => "Add a step for that".into(),
            Part::Remove => "Remove this step".into(),
        }
    }
}

/// A name, and how to make a new step that goes on with this one.
type Kind = (&'static str, fn(Option<usize>) -> Node);

/// Every kind of step, by the name that it has here.
const KINDS: [Kind; 17] = [
    ("say", |next| Node::Say { text: "...".into(), next }),
    ("ask", |next| Node::Ask {
        prompt: "Well?".into(),
        choices: vec!["Yes".into(), "No".into()],
        allow_cancel: false,
        next,
    }),
    ("if answer", |then| Node::AnswerIndexIs { answers: vec![0], then, r#else: None }),
    ("set checkpoint", |next| Node::FulfillCheckpoint { checkpoint: "New checkpoint".into(), next }),
    ("if checkpoint", |then| Node::CheckpointFulfilled {
        checkpoint: "New checkpoint".into(),
        then,
        r#else: None,
    }),
    ("give item", |then| Node::GiveItem { item: String::new(), then, r#else: None }),
    ("take item", |then| Node::TakeItem { item: String::new(), then, r#else: None }),
    ("if has item", |then| Node::HasItem { item: String::new(), then, r#else: None }),
    ("give badge", |next| Node::GiveBadge { badge: String::new(), next }),
    ("give power", |next| Node::GivePower { power: String::new(), next }),
    ("if has power", |then| Node::HasPower { power: String::new(), then, r#else: None }),
    ("wait", |next| Node::Wait { seconds: 1.0, next }),
    ("shake the camera", |next| Node::ShakeCamera { seconds: 0.5, intensity: 5.0, decay: true, next }),
    ("fade the screen", |next| Node::ToggleOverlay {
        on: true,
        shake: 0.0,
        fade_volume: true,
        instant: false,
        next,
    }),
    ("go to a level", |next| Node::ChangeScene {
        level: LevelId::new("Beach"),
        position: [0.0, 0.0],
        save: false,
        next,
    }),
    ("find someone", |next| Node::GetObject { object: PLAYER.into(), key: "someone".into(), next }),
    ("animate someone", |next| Node::AnimateObject { key: "someone".into(), animation: None, next }),
];

/// The last ones are only in the dialogue from Unity. New steps cannot be like them.
const OFFERED: usize = KINDS.len() - 2;

/// The names of everything that a step can do.
pub fn kinds() -> impl Iterator<Item = &'static str> {
    KINDS[..OFFERED].iter().map(|(name, _)| *name)
}

pub fn kind_name(kind: usize) -> &'static str {
    KINDS[kind].0
}

pub fn kind(node: &Node) -> usize {
    match node {
        Node::Say { .. } => 0,
        Node::Ask { .. } => 1,
        Node::AnswerIndexIs { .. } => 2,
        Node::FulfillCheckpoint { .. } => 3,
        Node::CheckpointFulfilled { .. } => 4,
        Node::GiveItem { .. } => 5,
        Node::TakeItem { .. } => 6,
        Node::HasItem { .. } => 7,
        Node::GiveBadge { .. } => 8,
        Node::GivePower { .. } => 9,
        Node::HasPower { .. } => 10,
        Node::Wait { .. } => 11,
        Node::ShakeCamera { .. } => 12,
        Node::ToggleOverlay { .. } => 13,
        Node::ChangeScene { .. } => 14,
        Node::GetObject { .. } => 15,
        Node::AnimateObject { .. } => 16,
    }
}

/// Where a step can go: always, or when its question is true, and when it is not.
fn links(node: &mut Node) -> (&mut Option<usize>, Option<&mut Option<usize>>) {
    match node {
        Node::CheckpointFulfilled { then, r#else, .. }
        | Node::AnswerIndexIs { then, r#else, .. }
        | Node::GiveItem { then, r#else, .. }
        | Node::TakeItem { then, r#else, .. }
        | Node::HasItem { then, r#else, .. }
        | Node::HasPower { then, r#else, .. } => (then, Some(r#else)),
        Node::Say { next, .. }
        | Node::Ask { next, .. }
        | Node::FulfillCheckpoint { next, .. }
        | Node::ShakeCamera { next, .. }
        | Node::ToggleOverlay { next, .. }
        | Node::Wait { next, .. }
        | Node::ChangeScene { next, .. }
        | Node::GiveBadge { next, .. }
        | Node::GivePower { next, .. }
        | Node::GetObject { next, .. }
        | Node::AnimateObject { next, .. } => (next, None),
    }
}

fn change_links(steps: &mut [Node], change: impl Fn(usize) -> Option<usize>) {
    for node in steps {
        let (next, other) = links(node);
        for link in std::iter::once(next).chain(other) {
            *link = link.and_then(&change);
        }
    }
}

/// Puts a new step after this one.
pub fn add(steps: &mut Vec<Node>, after: usize) {
    change_links(steps, |to| Some(if to > after { to + 1 } else { to }));
    let next = links(&mut steps[after]).0.replace(after + 1);
    steps.insert(after + 1, KINDS[0].1(next));
}

/// Puts a new step at the end, for when the answer is no. Returns which one it is.
pub fn add_else(steps: &mut Vec<Node>, index: usize) -> usize {
    let new = steps.len();
    if let Some(link) = links(&mut steps[index]).1 {
        *link = Some(new);
    }
    steps.push(KINDS[0].1(None));
    return new;
}

/// Turns a step into another kind. It still leads to the same step.
pub fn set_kind(steps: &mut [Node], index: usize, new: usize, around: &Around) {
    let node = &mut steps[index];
    if kind(node) == new {
        return;
    }
    let link = *links(node).0;
    *node = KINDS[new].1(link);
    // Something that exists is a better start than a made up name.
    match node {
        Node::CheckpointFulfilled { checkpoint, .. } => {
            *checkpoint = around.checkpoints.first().unwrap_or(checkpoint).clone();
        }
        Node::ChangeScene { level, position, .. } => {
            *level = *around.data.levels.keys().next().expect("there is always one");
            *position = around.start(*level);
        }
        _ => {
            let first = |part| things(node, part, around.data).into_iter().next().map(|thing| (part, thing));
            if let Some((part, thing)) = [Part::Item, Part::Badge, Part::Power].into_iter().find_map(first) {
                pick(node, part, thing);
            }
        }
    }
}

/// The names of everything in a list of the game, in some order.
pub fn sorted<T, O: Ord>(all: &HashMap<String, T>, order: impl Fn(&T) -> O) -> Vec<String> {
    let mut names: Vec<_> = all.keys().cloned().collect();
    names.sort_by_key(|name| order(&all[name]));
    return names;
}

/// Everything that can be picked for this part of a step. Empty for parts that work in another way.
pub fn things(node: &Node, part: Part, data: &GameData) -> Vec<Thing> {
    match (node, part) {
        (Node::GiveItem { .. } | Node::TakeItem { .. } | Node::HasItem { .. }, Part::Item) => {
            Thing::items(data)
        }
        (Node::GiveBadge { .. }, Part::Badge) => Thing::badges(data),
        (Node::GivePower { .. }, Part::Power) => Thing::spells(data),
        (Node::HasPower { .. }, Part::Power) => {
            Thing::spells(data).into_iter().chain(Thing::badges(data)).collect()
        }
        _ => Vec::new(),
    }
}

/// What is picked now.
pub fn picked(node: &Node, data: &GameData) -> Option<Thing> {
    match node {
        Node::GiveItem { item, .. } | Node::TakeItem { item, .. } | Node::HasItem { item, .. } => {
            Some(Thing::Item(item.clone()))
        }
        Node::GiveBadge { badge, .. } => Some(Thing::Badge(badge.clone())),
        Node::GivePower { power, .. } | Node::HasPower { power, .. } => {
            let spell = data.magic.contains_key(power);
            Some(if spell { Thing::Spell(power.clone()) } else { Thing::Badge(power.clone()) })
        }
        _ => None,
    }
}

pub fn pick(node: &mut Node, part: Part, thing: Thing) {
    match (node, part, thing) {
        (
            Node::GiveItem { item: old, .. }
            | Node::TakeItem { item: old, .. }
            | Node::HasItem { item: old, .. },
            Part::Item,
            Thing::Item(new),
        )
        | (Node::GiveBadge { badge: old, .. }, Part::Badge, Thing::Badge(new))
        | (Node::GivePower { power: old, .. }, Part::Power, Thing::Spell(new))
        | (Node::HasPower { power: old, .. }, Part::Power, Thing::Spell(new) | Thing::Badge(new)) => {
            *old = new
        }
        _ => {}
    }
}

/// The name of a badge and what it is good for.
pub fn badge_text(data: &GameData, badge: &str) -> String {
    let Some(b) = data.badges.get(badge) else { return badge.into() };
    return format!("{} ({} {})", b.title, format!("{:?}", b.kind).to_lowercase(), b.power);
}

fn item_title(data: &GameData, item: &str) -> String {
    data.items.get(item).map_or(item, |i| &i.title).into()
}

fn power_title(data: &GameData, power: &str) -> String {
    data.power_title(power).unwrap_or(power).into()
}

/// Takes a step away. What led to it goes on with the step after it.
pub fn remove(steps: &mut Vec<Node>, index: usize) {
    let next = links(&mut steps[index]).0.filter(|next| *next != index);
    change_links(steps, |to| if to == index { next } else { Some(to) });
    steps.remove(index);
    change_links(steps, |to| Some(if to > index { to - 1 } else { to }));
    if steps.is_empty() {
        steps.push(KINDS[0].1(None));
    }
}

fn step_name(link: Option<usize>) -> String {
    link.map_or("the end".into(), |to| format!("step {}", to + 1))
}

fn yes(value: bool) -> String {
    if value { "yes" } else { "no" }.into()
}

/// The choices of the question that is asked before this step.
fn choices(steps: &[Node], index: usize) -> &[String] {
    let ask = |node: &Node| matches!(node, Node::Ask { .. });
    let found = steps[..index].iter().rfind(|n| ask(n)).or_else(|| steps.iter().find(|n| ask(n)));
    return match found {
        Some(Node::Ask { choices, .. }) => choices,
        _ => &[],
    };
}

/// A step in a few words.
pub fn summary(steps: &[Node], index: usize, data: &GameData) -> String {
    let ways = |then: &Option<usize>, other: &Option<usize>| {
        format!("{}, if not {}", step_name(*then), step_name(*other))
    };
    return match &steps[index] {
        Node::Say { text, .. } => format!("\"{text}\""),
        Node::Ask { prompt, choices, .. } => format!("ask \"{prompt}\" ({})", choices.join(" / ")),
        Node::AnswerIndexIs { answers, then, r#else } => {
            let all = choices(steps, index);
            let name = |i: &usize| all.get(*i).cloned().unwrap_or(format!("answer {}", i + 1));
            let names: Vec<_> = answers.iter().map(name).collect();
            format!("if answer {}: {}", names.join(" or "), ways(then, r#else))
        }
        Node::FulfillCheckpoint { checkpoint, .. } => format!("set checkpoint \"{checkpoint}\""),
        Node::CheckpointFulfilled { checkpoint, then, r#else } => {
            format!("if checkpoint \"{checkpoint}\": {}", ways(then, r#else))
        }
        Node::GiveItem { item, r#else, .. } => {
            format!("give {}, if no room {}", item_title(data, item), step_name(*r#else))
        }
        Node::TakeItem { item, r#else, .. } => {
            format!("take {}, if none {}", item_title(data, item), step_name(*r#else))
        }
        Node::HasItem { item, then, r#else } => {
            format!("if has {}: {}", item_title(data, item), ways(then, r#else))
        }
        Node::GiveBadge { badge, .. } => format!("give {}", badge_text(data, badge)),
        Node::GivePower { power, .. } => format!("give {}", power_title(data, power)),
        Node::HasPower { power, then, r#else } => {
            format!("if has {}: {}", power_title(data, power), ways(then, r#else))
        }
        Node::Wait { seconds, .. } => format!("wait {seconds} seconds"),
        Node::ShakeCamera { seconds, .. } => format!("shake for {seconds} seconds"),
        Node::ToggleOverlay { on, .. } => format!("fade {}", if *on { "to black" } else { "back in" }),
        Node::ChangeScene { level, .. } => format!("go to {level}"),
        Node::GetObject { object, key, .. } => format!("find {object} as {key}"),
        Node::AnimateObject { key, animation, .. } => {
            format!("{key} plays {}", animation.as_ref().map_or("nothing".into(), |a| a.replace('_', " ")))
        }
    };
}

/// Everything that can be changed about a step, with what it is now.
pub fn parts(steps: &[Node], index: usize, data: &GameData) -> Vec<(Part, String)> {
    let Some(node) = steps.get(index) else { return Vec::new() };
    let mut all = vec![(Part::Kind, kind_name(kind(node)).to_string())];
    match node {
        Node::Say { text, .. } => all.push((Part::Text, text.clone())),
        Node::Ask { prompt, choices, allow_cancel, .. } => {
            all.push((Part::Text, prompt.clone()));
            all.extend(choices.iter().enumerate().map(|(i, c)| (Part::Choice(i), c.clone())));
            if choices.len() < MAX_CHOICES {
                all.push((Part::Choice(choices.len()), String::new()));
            }
            all.push((Part::Cancel, yes(*allow_cancel)));
        }
        Node::AnswerIndexIs { answers, .. } => {
            let names = choices(steps, index);
            all.extend((0..names.len().max(2)).map(|i| {
                let name = names.get(i).map_or(String::new(), |n| format!(", {n}"));
                return (Part::Answer(i), yes(answers.contains(&i)) + &name);
            }));
        }
        Node::FulfillCheckpoint { checkpoint, .. } => all.push((Part::Reach, checkpoint.clone())),
        Node::CheckpointFulfilled { checkpoint, .. } => all.push((Part::Checkpoint, checkpoint.clone())),
        Node::Wait { seconds, .. } => all.push((Part::Seconds, seconds.to_string())),
        Node::ShakeCamera { seconds, intensity, decay, .. } => all.extend([
            (Part::Seconds, seconds.to_string()),
            (Part::Strength, intensity.to_string()),
            (Part::Fades, yes(*decay)),
        ]),
        Node::ToggleOverlay { on, shake, fade_volume, instant, .. } => all.extend([
            (Part::On, if *on { "black" } else { "back to normal" }.into()),
            (Part::Strength, shake.to_string()),
            (Part::Sound, yes(*fade_volume)),
            (Part::Instant, yes(*instant)),
        ]),
        Node::ChangeScene { level, position: [x, y], save, .. } => all.extend([
            (Part::Level, level.to_string()),
            (Part::X, x.to_string()),
            (Part::Y, y.to_string()),
            (Part::Save, yes(*save)),
        ]),
        Node::GiveItem { item, .. } | Node::TakeItem { item, .. } | Node::HasItem { item, .. } => {
            all.push((Part::Item, item_title(data, item)));
        }
        Node::GiveBadge { badge, .. } => {
            all.push((Part::Badge, badge_text(data, badge)));
        }
        Node::GivePower { power, .. } | Node::HasPower { power, .. } => {
            let kind = if data.magic.contains_key(power) { "magic" } else { "badge" };
            all.push((Part::Power, format!("{} ({kind})", power_title(data, power))));
        }
        Node::GetObject { object, key, .. } => {
            all.extend([(Part::Object, object.clone()), (Part::Name, key.clone())]);
        }
        Node::AnimateObject { key, animation, .. } => {
            let animation = animation.as_ref().map_or("none".into(), |a| a.replace('_', " "));
            all.extend([(Part::Key, key.clone()), (Part::Animation, animation)]);
        }
    }
    let mut copy = node.clone();
    let (next, other) = links(&mut copy);
    let (yes, no) = match node {
        Node::GiveItem { .. } => (Part::Next, Part::NoRoom),
        Node::TakeItem { .. } => (Part::Next, Part::NotThere),
        _ if other.is_some() => (Part::Yes, Part::Else),
        _ => (Part::Next, Part::Else),
    };
    all.push((yes, step_name(*next)));
    if let Some(other) = other {
        all.push((no, step_name(*other)));
        if other.is_none() {
            all.push((Part::AddElse, String::new()));
        }
    }
    all.push((Part::Remove, String::new()));
    return all;
}

/// The choice after or before this one, around the end.
pub fn next<T: PartialEq + Clone>(options: &[T], now: &T, forward: bool) -> T {
    let count = options.len();
    let index = options.iter().position(|o| o == now);
    let step = |i: usize| if forward { (i + 1) % count } else { (i + count - 1) % count };
    return options.get(index.map_or(0, step)).unwrap_or(now).clone();
}

/// Goes to the next choice, or the one before. `level` is the one that the person is in.
pub fn turn(steps: &mut Vec<Node>, level: &Level, index: usize, part: Part, forward: bool, around: &Around) {
    if part == Part::Remove {
        return remove(steps, index);
    }
    let count = steps.len();
    let keys: Vec<String> = steps
        .iter()
        .filter_map(|n| if let Node::GetObject { key, .. } = n { Some(key.clone()) } else { None })
        .collect();
    let node = &mut steps[index];
    let goes_on = matches!(part, Part::Next | Part::Yes);
    if goes_on || matches!(part, Part::Else | Part::NoRoom | Part::NotThere) {
        // A step that leads to itself would never end.
        let options: Vec<_> =
            std::iter::once(None).chain((0..count).filter(|i| *i != index).map(Some)).collect();
        let (then, other) = links(node);
        if let Some(link) = if goes_on { Some(then) } else { other } {
            *link = next(&options, link, forward);
        }
        return;
    }
    match (node, part) {
        (Node::Ask { allow_cancel: value, .. }, Part::Cancel)
        | (Node::ShakeCamera { decay: value, .. }, Part::Fades)
        | (Node::ToggleOverlay { on: value, .. }, Part::On)
        | (Node::ToggleOverlay { fade_volume: value, .. }, Part::Sound)
        | (Node::ToggleOverlay { instant: value, .. }, Part::Instant)
        | (Node::ChangeScene { save: value, .. }, Part::Save) => *value = !*value,
        (Node::AnswerIndexIs { answers, .. }, Part::Answer(i)) => {
            if answers.contains(&i) {
                answers.retain(|a| *a != i);
            } else {
                answers.push(i);
                answers.sort_unstable();
            }
        }
        (Node::CheckpointFulfilled { checkpoint, .. }, Part::Checkpoint) => {
            *checkpoint = next(&around.checkpoints, checkpoint, forward);
        }
        (Node::ChangeScene { level, position, .. }, Part::Level) => {
            let all: Vec<LevelId> = around.data.levels.keys().copied().collect();
            *level = next(&all, level, forward);
            *position = around.start(*level);
        }
        (Node::GetObject { object, .. }, Part::Object) => {
            let mut names = vec![PLAYER.to_string()];
            names.extend(level.npcs().map(|n| n.name.clone()));
            names.extend(level.enemies().map(|e| e.name.clone()));
            let mut seen = std::collections::HashSet::new();
            names.retain(|n| seen.insert(n.clone()));
            *object = next(&names, object, forward);
        }
        (Node::AnimateObject { key, .. }, Part::Key) => *key = next(&keys, key, forward),
        (Node::AnimateObject { animation, .. }, Part::Animation) => {
            let mut names: Vec<_> = around.data.animations.keys().cloned().map(Some).collect();
            names.sort();
            names.insert(0, None);
            *animation = next(&names, animation, forward);
        }
        _ => {}
    }
}

/// Sets what was typed. Text that makes no sense there changes nothing.
pub fn write(steps: &mut [Node], index: usize, part: Part, text: &str) {
    let Some(node) = steps.get_mut(index) else { return };
    let number = text.parse::<f32>().ok().filter(|n| n.is_finite());
    match (node, part) {
        (Node::Say { text: old, .. } | Node::Ask { prompt: old, .. }, Part::Text)
        | (Node::FulfillCheckpoint { checkpoint: old, .. }, Part::Reach)
        | (Node::GetObject { key: old, .. }, Part::Name)
            if !text.is_empty() =>
        {
            *old = text.into();
        }
        (Node::Ask { choices, .. }, Part::Choice(i)) => {
            if !text.is_empty() {
                match choices.get_mut(i) {
                    Some(old) => *old = text.into(),
                    None => choices.push(text.into()),
                }
            } else if i < choices.len() && choices.len() > 1 {
                // A question needs something to pick.
                choices.remove(i);
            }
        }
        (Node::Wait { seconds: old, .. } | Node::ShakeCamera { seconds: old, .. }, Part::Seconds) => {
            *old = number.unwrap_or(*old).clamp(0.0, 60.0);
        }
        (
            Node::ShakeCamera { intensity: old, .. } | Node::ToggleOverlay { shake: old, .. },
            Part::Strength,
        ) => {
            *old = number.unwrap_or(*old).clamp(0.0, 50.0);
        }
        (Node::ChangeScene { position, .. }, Part::X) => position[0] = number.unwrap_or(position[0]),
        (Node::ChangeScene { position, .. }, Part::Y) => position[1] = number.unwrap_or(position[1]),
        _ => {}
    }
}
