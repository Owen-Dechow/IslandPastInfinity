# 2d-rpg-rs

Rust and macroquad port of the Unity project `2d-RPG`.

## Status

- [x] 1. Export the Unity data
- [x] 2. Walk around one level (tilemap, camera, player animation, collision)
- [x] 3. Text box, menus, fades
- [x] 4. World: doors, chests, NPCs, dialogue, checkpoints, saves
- [x] 5. Battle
- [x] 6. Title screen, rain, lightning, ambient audio, save point glow

## Run

```
cargo run                  # title screen
cargo run -- continue      # the last save
cargo run -- beach         # new game in a level: ship_top, ship_bottom, beach, beach_dungeon
```

Run it from the repo folder, because it reads `assets/` from there.

The level editor is built in, see below. Add `--no-default-features` to leave it out.

The picture is always 4:3, like the original 800x600 window. Other window shapes get black bars.

## Controls

| Key | Walking | Text and menus |
| --- | --- | --- |
| Arrow keys or WASD | Walk | Move the pointer |
| Space or Enter | Talk or open a chest, hold to dash | Finish the text, close it, or pick |
| Escape | | Go back, where allowed |
| Z | Open the party menu | Close the party menu |

On the title screen, Left and Right switch between a saved game and its Delete button.
In battle, pick a target with the arrow keys. Escape goes back to the actions. Press Space as the ring
closes to hit or block harder.

Walk into a door to go through it, and into the save point on the beach to save.

## Party menu

Z shows everyone in the party with their items, magic and badges. Items and spells with `"outside_battle": true`
in `items.json` and `magic.json` can be used from there. So far only healing does something outside of battles.
Nothing is used up on someone at full life. It is all in `src/menu.rs`.

Space puts a badge on or takes it off. One person can wear 4 (`Unit::MAX_WORN` in `src/data.rs`), and only worn badges
do something. A new badge goes on by itself when there is room. Life that no longer fits when a health badge
comes off is put away (`life_put_away`), and comes back with the next health badge that goes on.

## Scripts

Anything that plays out over time is an async function in `src/scripts.rs` that gets a `Game`:

```rust
pub async fn greet(g: Game) {
    let _hold = g.script.hold_player(); // no walking until this is dropped
    g.script.say("Hello!").await;
    if g.script.ask_yes_no("Sail away?").await {
        g.go_to(LevelId::Beach, Arrival::At(Vec2::ZERO)).await;
    }
}
```

`Session::frame` in `src/game.rs` starts them. Each one runs up to its next `.await` every frame.
Never keep `g.world()` or `g.world_mut()` in a variable across an `.await`. Clippy warns about it.

## One pixel size

All art on a screen has pixels of the same size. The picture is drawn at one pixel per pixel of art and only
then enlarged (`src/screen.rs`).

- In levels the camera and whoever walks move by pixels of the window, so nothing jitters. The pixels of the art
  still all have the same size.
- To zoom in, use a lower picture, never a bigger sprite. Levels show 300 pixels from top to bottom and battles
  150 (`BATTLE_HEIGHT` in `src/render.rs`), so battles look twice as big.
- Boxes, bars, signs and text in `src/ui_draw.rs` are drawn into the same small picture.
- The font is Bitfolk (`assets/fonts`, free under the Open Font License). One pixel of a letter is one pixel of
  art, so it has only one size. To change it, change `FONT` in `src/main.rs`, and `SIZE` and `CAPITAL` in
  `src/pixel_font.rs`. A test checks that the letters lie on the grid.
- Only the editor breaks the rule: its text may have any size that is easy to read.

## Art style

`tools/restyle.py` gives all exported art one palette. The export runs it by itself, and the Unity project keeps
the originals.

- `RAMPS` holds every color, by material from dark to light. Change one there and it changes everywhere.
- `DARKNESS` darkens a level: 0 is as drawn, 0.3 is dusk, 0.5 is night, 1 is black. Battles are as dark as
  their level, but text, menus and signs stay bright. Run the export after changing it: `python tools/export_unity.py ../2d-RPG`
- Do not edit files in `assets/textures` by hand: the next export replaces them.
- To get the original art back: `python tools/export_unity.py ../2d-RPG --original-art`

## Beach and jungle tiles

`tools/jungle.py` draws extra tiles for the beach and a jungle. The export puts them in `assets/textures/jungle.png`
and `thicket.png`.

In Unity the rocks, palms, shells, barrels, masts and so on are tiles. `tools/objects.py` lists them, and the export
turns them into whole things. They look the same and block the way in the same places.
The level editor has all of them. They are entities, like people, enemies, chests, save points and doors: `Entity` in
`src/data.rs`. Every level has three layers of tiles: background, wall and overlay.

`tools/walls.py` has the walls that fit themselves together. The corners that Unity has no tile for are put together
from its other tiles.

A first draft of a jungle level is in there too, turned off. `BUILD_WORLD` at the top of `jungle.py` turns it on, and
`tools/jungle_map.txt` is its layout.

## Level editor

Press `\` while walking around to edit the level you are in. Press it again to play it with your changes. It is the
cargo feature `editor`, which is on by default. For a version to give away, leave it out:

```
cargo build --release --no-default-features
```

| Tool | Left mouse | Right mouse |
| --- | --- | --- |
| 1 Ground | paint ground or walls, the edges and corners draw themselves | take that ground or wall away |
| 2 Entities | add, select or drag people, enemies, chests, save points, doors, trees and so on | take the entity away |
| 3 Tiles | place any single tile, also one edge of a ground | take away the top tile |
| 4 Move | drag entities and the start | |
| 5 Clear | empty the tile, entities as well | the same |
| 6 Level | change a setting, make a level or go to another one | go back to the choice before |

The settings of the selected entity are below the list. Click one to go to the next choice, right click to go back.
Names, texts and numbers are typed: Enter keeps them, Escape does not.

- To remove entities: press "Remove" above the list and click them, right click them, or point at one and
  press Delete or X. The settings of an entity have "Remove" too.
- "Change" opens the steps of a conversation. Click "Do" to pick what a step does: say, ask, set checkpoint, give
  item, take item, give badge, give power, wait, shake the camera, fade the screen, go to a level, or one of the ifs: if
  answer, if checkpoint, if has item and if has power. "Then", "If yes" and "If not" say which step comes next,
  and "Add a step for that" makes one for the other way.
- The same badge can be given more than once, so use "if has power" or a checkpoint when somebody should
  give one only once. "Give power" teaches a spell, and "if has power" looks for a spell or a badge.
- "Item", "Badge", "Power" and what a chest "Holds" open a window with everything there is, badges with their
  pictures. Click one to pick it, or click beside the window or press Escape to go back. The wheel scrolls.
- A chest holds gold, an item or a badge. Items, badges and powers go to the player, and the ifs look at
  everyone in the party.
- "Talk" switches to one of the dialogues from Unity. Changing its steps makes a copy for
  that person. `{{NAME}}` in a text becomes the name of the player.
- Dialogues from Unity also have steps that find and animate someone. New steps cannot do that.
- All enemies of a type share their settings, in every level. Pick the type in the list to change it without
  adding one. "Make a new type" copies it.
- People stand behind the upper edge of the thicket.
- People can come or leave after a checkpoint. The editor always shows them, the game only when it is time.
- Enemies marked with "helps" can join the fight, up to "Most friends".
- Doors have a name, which is shown above them together with where they lead. Doors that lead to one follow when
  it gets another name.
- Four of the doors are paths into the thicket, one for each side of it. Put them
  on the edge of the thicket and paint path up to them.
- A door leads to one other door or to the start of a level, and a new one to itself at first. For a way back, set the other door as well.
  When that door is gone, the player arrives at the start of the level.
- Make a new level with "Make a new level" in 6 Level: type a name and press Enter. It is a file of its own in
  `assets/data/levels/` right away. "Go to" opens another level, and the player comes along. To delete a level,
  delete its file, and first the doors and steps that lead to it.
- The camera of a level follows the player or stays still. When it follows, it can stop at the edge of the map or
  go on. When it stays still, "Put the camera here" points it at the middle of the picture. The yellow frame
  shows everything that can be seen while playing.
- The sea, the shore and the pool move. `moving` in `assets/data/editor.json` says which tiles do, with how many pictures and
  how many per second. The pictures are in `sea.png`: `Sea_15_4`, `Sea_15_4~2`, `Sea_15_4~3` and so on.
- Only tiles in the wall layer block the way. Press `B` to see where. Water is background, so it needs invisible
  walls: the first tile in 3 Tiles. They always block a whole tile, and the game does not show them.
  Entities have their own colliders.

| Key | What it does |
| --- | --- |
| `H` | show all keys |
| Delete, `X` | remove the selected entity, or what is under the mouse |
| Mouse wheel | zoom, or scroll the list |
| WASD, arrows, middle mouse | look around |
| `[` `]` | size of the brush |
| `-` `=` | how dark the level is, battles included |
| `L` | layer for single tiles |
| `G` | grid |
| `B` | show what blocks the way, in red: the wall layer and entities with a collider |
| `T` | put the player at the mouse |
| Ctrl+Z, Ctrl+Y | undo, redo |
| Ctrl+S | save all changed levels to `assets/data/levels/` and the enemies to `assets/data/enemies.json` |

Changes that are not saved are gone when the game closes.

`src/editor/level.rs` has the changes to a map, `src/editor/entities.rs` those to entities, `src/editor/steps.rs`
those to conversations, and `src/editor/mod.rs` the screen, mouse and keys.

## Battles

- `src/battle.rs` holds the rules: damage, badges, healing, enemy choices. No drawing and no waiting.
- `src/fight.rs` is the script that runs a battle: turns, menus, texts, animations.
- `src/arena.rs` is what the battle looks like right now. `src/render.rs` and `src/ui_draw.rs` draw it.
- `src/badge_picker.rs` is the window for changing badges in a battle.
- `src/style.rs` holds the colors and small signs of all windows: the Z menu, texts, choices, the title and battles.
- `BATTLE_HEIGHT` in `src/render.rs` is how far battles are zoomed out. 200, 150 and 300 keep the pixels sharp.

Walking into an enemy starts a battle. Losing one goes back to the last save of that game.

The actions are a row of icons: Left and Right go through them, Space picks. Changing badges is a move too. Z ends it and uses the turn, but only when something changed. Escape undoes it.

Badges do the fighting:

- Only worn badges count, 4 at most.
- Every worn attack badge is a strike of its own. It does 1 damage plus the badge's power.
- The target's defense badges share the strikes between them and take their power off. 0 means blocked.
- Pressing Space as the ring closes doubles your attack badge, or your defense badges when you are the target.
  Only the first press counts. How exact it must be is set by `EARLY` and `LATE` in `src/fight.rs`.
- Defending doubles your defense badges until your next turn, and your attack badges in your next attack.
  Enemies do the same.
- Items and spells have a power of their own. Only defense badges change it.
- Health badges set the most life someone can have.

The Unity version added badges up into one number instead, with a random part. These differ too, because they
were bugs there:

- Either side can go first. Unity's `Random.Range(0, 1)` always picked the player.
- Running away uses the enemy's `escape_percent`, as a plain percentage. Unity used the player's, which is 0,
  so nobody could ever get away.
- Going back while choosing a target for an item or spell returns to the actions instead of using it anyway.
- Losing no longer duplicates companions.

## Saves

Saves go to `saves.json` in the repo folder, which git ignores. There is one save per playthrough:
saving again replaces it, and a new game gets its own. A game started from the title screen saves right
away. The title screen shows up to 8.

## Data

`assets/` is generated from the Unity project:

```
pip install pyyaml pillow
python tools/export_unity.py ../2d-RPG
```

Running it again overwrites `assets/`, except levels that were saved in the editor. Those have `"edited": true`.
The
types of enemies that were changed in the editor stay too. When something about levels changes, the export brings
such a level up to date and leaves the old file next to it as `<level>.backup`.
Delete such a level file to get the Unity level back. Add the line yourself if you edit a level by hand.

Conventions:

- 1 unit is 1 source pixel (Unity units times 100). y points down.
- `position` is the center of a sprite. `collider` is `[x, y, w, h]` relative to `position`.
- `solids` of a tile are the parts of it that block the way in the wall layer, in pixels from its top left corner.
- Tile `cells` are `[column, row, index into tiles]`. The tile's top left is `column * 16, row * 16`.
- Dialogue trees start at node 0. `next`, `then` and `else` are indexes into the same list.
- Speeds are pixels per second. Player speeds already include Unity's double multiply by `normalSpeed`.

The tests play the levels in `tests/levels/`, which the export writes too. Those stay as they are in Unity.

`src/data.rs` holds the matching types. `cargo test` checks that every reference in the data resolves.
