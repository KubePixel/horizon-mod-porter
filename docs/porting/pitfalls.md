# Pitfalls: what cost time in real ports, and how to avoid it

Each entry: the symptom, the cause, the habit that avoids it. Many were found only by running the game, not by
`cargo check`: that is why every unit of work ends with a `server` / `client` run.

## Content declarations

1. **Wrong base block.** The template lends behaviour. An `oak_log` template lets an axe strip your shaft; `stairs` give a block
   `half`/`shape` and a stair collision shape; a `carved_pumpkin` has four facings, so `up`/`down` states do not exist.
   Choose by the blockstate's property names **and values**; when none fits, `minecraft:stone` + `state_properties`
   ([cookbook](cookbook.md#blocks-with-properties-and-states)). Check every block declaration `convert` marked as a guess.
2. **A block that opens a menu silently opens nothing** unless its template's use effect opens a menu (`barrel`, `chest`, `furnace`).
3. **Epic (magenta) items.** A block item copies the template's rarity; a `heavy_core` template made three common items epic. Add
   `"components": {"minecraft:rarity": "common"}` (or the Java's rarity).
4. **Air-like blocks** (invisible lights, markers) are `minecraft:air`/`cave_air` templates with `"item": false` and `"render_shape": "INVISIBLE"`
   (upper case). A stone template made a solid block and an item.
5. **Light, hardness, sounds, map colour, shapes are not in the jar's data.** They are in the Java block registration; the converter does not
   carry them. A port without them has dark torches and full-cube lanterns. Port `properties` and `shapes` from the registration.
6. **Shapes in code** (`Block.box`, `Shapes.or`, rotated parts, masks) are not in any asset; reconstruct them from the Java, in 0..1 units.
7. **Entity-animated blocks** (drawn by a renderer) need `render_shape` set and `occludes: false`, or they show nothing or occlude neighbours.
   One block cannot mix "model" and "entity-animated" by state: declare the dominant one.
8. **Junk assets**: `.psd`/editor sources carried into `assets/` (delete them; the converter now skips them, check anyway).
9. **Missing creative tab / menu declaration**: no tab file means the content is in no tab; no menu JSON means the block cannot open its menu.
   Menu slot counts are marked guesses: read them from the Java container class (`addSlot` loops, `addDataSlots`).

## Text and translations

10. **Raw lang keys on screen.** Command feedback and tooltips send translation keys. If the key is not in the lang file you see the key.
    The Java's own jar may lack the keys its code uses (a bug of the original); add the keys the **code** uses, not only those in the jar.
    `ScreenTooltipEvent` lines and some other text are literal strings: translate them yourself.
11. **Tooltip text** follows the Java's key scheme; copy it and make sure `en_us.json` has every key.

## Hooks, parts and registration

12. **A stub you un-comment subscribes the mod** (`//~ ` stubs are off on purpose). Subscribe only to what you port. Delete dead stubs rather than
    leaving do-nothing listeners (events that come in pairs, like `LoggingOut` giving two client hooks: port the one the Java used).
13. **Block entity Part and block Part conflict.** Attaching both for the same blocks refuses the mod; put block hooks on the block entity Part.
14. **`Mod` must be `pub struct`** if a runner links the crate; the converter generates it public, keep it.
15. **The `impl Hooks` stays at the crate root** (`#[mod_api::horizon_mod]`), parts anywhere.
16. **Read-only hosts.** Many hooks give `&dyn Host`/`LevelHost` (no writes): `block_changed`, spawn checks, `pre_remove_side_effects`.
    Writes need a `ServerHost` or `LevelWriteHost` (`BlockPart::on_remove`, `server_tick`). Queue the work in mod state and apply it where a writer exists.
17. **The ticking block entity cannot read itself through the host** during its own tick (`host.block_entity(level, own_pos)` is `None` or stale).
    Use `event.entity`; keep a thread-local view if a helper needs "my own data".
18. **Client hosts**: screen hooks get `&dyn ClientHost`; they cannot open screens or send typed payloads. Queue and act in `client_tick_pre`.
19. **Unregistered recipe serializers refuse the whole recipe load** (and every recipe of the mod stops working). Register the mod's own
    recipe types raw in `register`.
20. **Unresolved `#c:` tags** log "invalid ingredient" and kill recipes. Horizon has the convention tags built in; if one is unresolved the name is wrong
    or mod-specific. Do not hand-copy NeoForge's tag data.
21. **Client + server must carry the same mod** (`side = "both"` in `horizon-mod.toml`); a server-only mod may not declare content. A bot or client
    that does not announce the mod list is refused at join: use the real client, or a bot that answers the mod-list challenge.

## Saved data and persistence

22. **A registry kept only in memory is lost on `stop`.** Only `save-all` wrote the attachment in one port; a removed block came back after a restart.
    Write the attachment from `level_save` **and** at the end of the tick when the data changed. Test: act, `stop` (no `save-all`), restart, dump.
23. **NBT keys**: keep the Java's names and types (`Int` vs `Byte` matter); read tolerant (missing key = default), write the Java's set plus
    extras beside it.
24. **Menu data (`entity.data`) starts empty on every load**: size it once; reading index 0 of an empty vec panics.
25. **Data does not reach clients** without `send_block_updated` or a block change; a renderer that reads block entity data shows stale values otherwise.
26. **Item stack data** can't be written from a click handler cheaply (`&ItemStack` read-only): per-player memory or replace the hand item.

## Menus and GUI

27. **Hidden player slots.** Old workaround (inventory moved 4000 px away, one dummy slot) is obsolete: declare `"slots": 0, "player_inventory": false`.
    Without it a settings menu shows the inventory.
28. **Menu buttons**: a block's menu routes clicks to `menu_button` on the block entity Part; a block-less menu to `MenuPart::menu_button_clicked`.
    Nothing happens if the screen never returns the click id.
29. **`gui_nine_slice("widget/button", ..)` drew nothing** in one build; use `Widgets` or `fill`. Verify on a screenshot.
30. **Client-only screen** opens with `mod_screen_open`; drawing code must first check `host.mod_screen()` is yours or it draws over other screens.

## Behaviour fidelity

31. **Reproduce numbers and edge cases**: spawn reason tables, off-by-one radii (cube `r` is `2r+1` wide), inclusive build limits, tick cadences,
    clamps. Put them in `logic.rs` and test with the Java's literal values worked out by hand.
32. **A bug of the original is behaviour**: reproduce it, note it in PLAN.md ("original prints a raw key; port adds the key"), and do not "fix" silently.
33. **Randomness**: use the mod's own RNG where the game's random is not handed to the hook; do not claim the same sequence.
34. **Entity categories**: `MobCategory` is not `is_enemy`/`is_animal` (a zombie horse is a monster but not an `Enemy`). Use `entity_type_category`.
35. **Moving structures** land unrotated unless you use `land_structure`; a bearing needs the pivot set at assembly, not a move-back each tick.
36. **Collision-aware entity moves** (conveyors): teleport has no collision and `push` is a velocity; note the approximation in GAPS.md.

## Tooling and environment (Windows)

37. **`\r` in `.bat` paths.** A batch written by an escape-processing shell turned `\r` of `...\resources` into a carriage return
    (`E:\Horizonesources`). Write batch files from files in the repository (CRLF by script), never `echo` a path with backslashes.
38. **Offline/pinned builds**: the generated `Cargo.toml` pins a git revision; offline or against a local checkout use the commented `path` line
    or `--config 'patch...'`. Commit `Cargo.lock` of a crate with registry dependencies (`toml`, `serde_json`).
39. **Shared target dir and jobs**: several agents building at once on one machine fight over `target/`; give each worker its own `CARGO_TARGET_DIR`
    (or run builds one at a time) and cap `CARGO_BUILD_JOBS`.
40. **Do not read the game's log for success**: success is the dump/screenshot the scenario asserts. "Can't keep up" while compiling is noise.
41. **Spawn tests need pressure**: a single idle player sees no natural spawns in two minutes. Use night, `difficulty=hard`, sampling. The kit's default server is a FLAT, PEACEFUL world (no animals, no monsters, a summon of a hostile mob is refused): start the scenario with `@world normal`, `@difficulty hard`, `@gamerule doMobSpawning true`, `@time midnight`. A `server` scenario can have players: `@bots 1 --goto X,Y,Z` joins a Horizon bot (`horizon-bots`, flying, mods accepted; the whitelist is off in the kit's server), and `@count TYPE X1 Y1 Z1 X2 Y2 Z2 >=N` counts entities of a type in a box, so a spawn proof is one `.server` scenario (cookbook, "Prove a spawn with a bot"). `server.log` is written live; a native mod's `log::info!` lines reach it too (they are forwarded from the server's `logs/latest.log`, prefixed `[mod_<id>]`).
42. **Do not wait for rare events** (a siege, a phantom): arm them with a command or a data merge, or mark the unit "unit-tested only" honestly.

## Converter output to check by hand

Found in the 2026-12 pack ports (about 30 NeoForge 1.21.1 mods). Each is a converter fault still open: check it in every port until it is fixed.

46. **One template guessed per mod.** The converter picks one template for a whole family from model or state names: `oak_*` for stone sets,
    `carved_pumpkin`/`oak_door` for barrels, `carved_pumpkin`/`basalt`/`end_rod` for plain lit blocks. Take each block's template from the Java
    registration it copies (`ofFullCopy(Blocks.X)`, `BlockBehaviour.Properties.of()` settings).
47. **One-box `shapes` and `occludes: false` on partial blocks** (slab, wall, button, plate) override a correct template and break wall
    connections. Remove them when the template already gives the shape.
48. **Blocks the Java never registers.** Jar leftovers (unregistered blocks, `pale_oak` models without textures) become declarations,
    creative-tab entries and failed asset checks. Declare only what the Java's registry code registers.
49. **Blocks with no vanilla twin are dropped.** "No vanilla block to copy" left blocks out, and their recipes went to `outside/`. Declare them
    on `minecraft:stone` with `state_properties` written as `{type: enum|boolean}` objects, not lists.
50. **Not carried from the Java:**
    - `lightLevel`, and per-state light;
    - `stacksTo` as a top-level `max_stack_size`;
    - `getName` overrides (use a `minecraft:item_name` component);
    - block containers with their menu, `open` state and sounds;
    - block-item fuel;
    - properties that do not change the model (`powered`): build the state list from `createBlockStateDefinition`.
    - item tint layers: a model with two tint layers is kept, but nothing tints them without an item tint source.
    `max_stack_size` goes at the top level of the item JSON; inside `components` the loader refuses it.
51. **Old asset layouts.**
    - Models may point at `blocks/` and `items/` texture folders while textures were carried to `block/` and `item/`.
    - Forge-marker blockstates need rewriting as plain variants.
    - A carried `assets/minecraft/atlases/blocks.json` makes the asset check flag every vanilla parent model: delete it.
    - Some mods' assets (lang, GUI sprites) were not carried at all: compare `assets/` with the jar.
    - Models that name a sprite the Java cuts at runtime need that sprite cut by hand.
    - Files are carried for blocks the converter itself left out (models, blockstates): delete them or declare the block.
52. **1.21 data that 26.x renamed or split.**
    - Recipes keep the 1.21 ingredient format.
    - Tags keep entity and item ids that 26.x split, such as `minecraft:potion` into `splash_potion` and `lingering_potion`; one bad entry
      refuses the whole tag.
    - Model overrides are not turned into range-dispatch item definitions.
53. **Access transformers are not in PORTING.md.** A jar with no `*.mixins.json` can still patch vanilla through AT lines
    (`META-INF/accesstransformer.cfg`); read that file and route every line as a mixin row.
54. **Other declaration faults.**
    - Item-only things (`machine_frame`) are declared as blocks.
    - A multipart `none|input|output` blockstate is not turned into `state_properties`.
    - `occludes`, `push_reaction` and `random_ticks` belong inside `properties`; at the top level they are refused.
    - Classes that attach to a face lose their `face` property; shapes are taken from models instead of the Java's `VoxelShape`s.
    - Assets and data for mods that are not ported (Patchouli books) are carried and fail the asset check.
    - Custom placement modifier types and `copy_components` with the original's component ids are carried unchanged: replace or drop them.
55. **Libraries.** The kit runs one mod. A ported library is a Cargo path dependency with default features off, so its own `#[horizon_mod]`
    entry point is not linked twice. A port that needs the library's assets carries copies of them. Record the library in `libraries.md`.
56. **The verdict can be wrong about size.** "8 blocks" was 154; "1 worldgen type in code" was a class nothing references. Count from the
    registry code.

## Scenarios

57. **Client timing.**
    - `@wait` counts real seconds, and a busy client ticks slower, so aim and clicks lag: use `wait <ticks>`.
    - `interact --sneak` set sneak too late: use `key shift down`.
58. **Quoting.**
    - A client `command` strips quotes inside NBT: write `\"`.
    - `@expect` takes no escaped quotes.
    - `@reject "ERROR"` matches the harmless "No key layers in MapLike" line: reject a narrower text.
59. **Assertions.**
    - `data get block ... <key>` drops the key from its answer, so `@expect "key"` fails: score it with `execute store result score`.
    - `summon item` is not a kit command: use `command summon minecraft:item ~ ~ ~ {Item:{id:\"ns:x\",count:1}}`.
    - `execute if items ... 8..` never answers "passed": count items with `data get`.
    - Truncate the log before an `@expect` that follows a run.
    - `@expect` sees only one sub-box of a large `fill` the kit split: keep boxes under 32,768 blocks.
60. **Kit defaults.**
    - A full hotbar from one client scenario makes the next fail: start each with `command clear`.
    - The server has `generate-structures=false`: set `@property generate-structures true` before `locate`.
    - `setblock` far from spawn needs `forceload add` first.
    - Mod config files must be copied into `target/kit/test/server/config/<mod>/` by hand.
    - The "game runs" check needs `HORIZON_RESOURCES`.
61. **The automatic verify does not judge models.** A door whose model faced the camera while its outline was turned 90° passed. Open every
    screenshot, and place a vanilla block with the same facing rule beside the mod's block.
    The screenshot check flags purple next to black as a missing texture, so legitimately purple art (lights, ornaments) fails it. Do not
    recolour the mod's textures to pass: note the false positive in REPORT.md.

62. **`block_signal`'s `face` is the side the reader touches**, the opposite of vanilla's `direction` argument: compare with care or the
    signal lands on the wrong side.
63. **Stubbed hooks are not routes.** The converter un-stubs hooks by event name; check that the hook can actually do what the Java does
    (none of Rebind Narrator's three stubs can change the narrator key). A feature with no route is a gap, not a port.
64. **Off-hand clicks after a handled main-hand click.** The Horizon client sends an off-hand use after a main-hand use that a block Part
    handled, so a toggle runs twice. Ignore the off hand in the Part until Horizon stops sending it.

## Reporting honestly

43. A feature is **done** only with evidence: unit test (logic), a server run (state), a screenshot (drawing). "Compiles" is 0% for drawing.
44. Missing Horizon API: stop inventing, write the GAPS.md entry (exact hook/host method) and a documented workaround, then move on.
45. Never copy Java into the repo; the port is Rust written from the behaviour. `decompiled/` stays local and git-ignored.
