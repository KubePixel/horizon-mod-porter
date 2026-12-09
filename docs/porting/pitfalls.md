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

Found in the 2026-12 pack ports (about 30 NeoForge 1.21.1 mods). The converter now handles most of them **when it can read the Java** (`--source`, `--fetch-source` or `--decompile`; a jar alone still guesses from names, and PORTING.md marks those lines `(guess)`). What is left to check by hand is written under each entry.

46. **One template guessed per mod.** The converter reads each block's registration (`ofFullCopy(Blocks.X)`, the `Properties.of()` chain, the class chain) and takes the template, `hardness`, `explosion_resistance`, `sounds`, `light` (or a per-state `state_light` on `lit`), `occludes`, `push_reaction`, `random_ticks` and `requires_tool` from it. Check by hand: a copy of a vanilla block the converter has no property list for keeps the guess (the PORTING.md line says `kept as guessed`); a light level behind a helper method is flagged `WARNING` (it assumes the lit state); `sounds` names a block, and a sound type with no row in the table is left to the template; map colour is not carried.
47. **One-box `shapes` and `occludes: false` on partial blocks.** Removed when the template is a slab, stairs, wall, button, plate, fence, gate, door, trapdoor, pane, carpet, lantern, chain or torch; `occludes: false` stays only when the Java says `noOcclusion()`. Check by hand: shapes of custom blocks still come from the model's elements, not from the Java's `VoxelShape`s.
48. **Blocks the Java never registers.** A blockstate whose name is not a registration key and appears in no string literal of the Java is left out with its models, loot table and recipe; orphan models with a missing texture or parent are removed. Check by hand: names built by code the scan cannot follow (a name read from a map) are kept, so a leftover can survive; read the "Tidied or declared" list in PORTING.md.
49. **Blocks with no vanilla twin.** Declared on `minecraft:stone` (or the family template their class chain reaches) with typed `state_properties` read from `createBlockStateDefinition` and the blockstate, `default_state` from `registerDefaultState`, and their recipes moved back from `outside/` to `data/`. Check by hand: a property the Java names but whose values it does not (a constant of another class) is listed as not declared; an enum's values come in the Java's order, the first being the default.
50. **From the Java, now carried:** `lightLevel` (constant or per-state), `stacksTo` (`max_stack_size` at the top of an item's JSON, `minecraft:max_stack_size` in a block's `components`), block-item fuel (`getBurnTime`, as `minecraft:cooking_fuel`), the state list from `createBlockStateDefinition`. **Still by hand:**
    - `getName` overrides (use a `minecraft:item_name` component);
    - block containers with their menu, `open` state and sounds;
    - item tint layers: a model with two tint layers is kept, but nothing tints them without an item tint source.
    `max_stack_size` goes at the top level of the item JSON; inside `components` the loader refuses it (the converter moves it).
51. **Old asset layouts.** The converter rewrites `blocks/` and `items/` texture references to the folders the textures were carried to, does not carry `assets/minecraft/atlases/*.json`, turns Forge-marker blockstates into plain variants (one that holds per-variant textures or submodels is listed, rewrite it by hand), carries the mod's own lang, GUI sprites, sounds, fonts and particles even when the carry refuses the jar (AppleSkin's metadata says 1.19), does not carry Patchouli books and removes files of the blocks it left out. Check by hand: models that name a sprite the Java cuts at runtime need that sprite cut by hand.
52. **1.21 data that 26.x renamed or split.**
    - Recipes of vanilla types get 26.x ingredients (including `input` and `material`); one holding a tag inside a list, or a custom type, has no 26.x form and is listed in PORTING.md.
    - Entity-type tags lose `minecraft:potion` for `splash_potion` + `lingering_potion`; renamed ids (`minecraft:chain`) are updated in tags. Check by hand: other ids 26.x split are not known to the converter; one bad entry refuses the whole tag, so read the tag errors of the server log.
    - Model overrides: not checked by the converter; look at items whose 1.21 model has `overrides`.
53. **Access transformers.** Every line of `META-INF/accesstransformer*.cfg` is a row in PORTING.md's Mixins section, routed through the same table as the Mixins. Check by hand: a row is only as good as the table's entry; `no mapped hook` means look the member up.
54. **Other declaration faults.**
    - A block family drawn by a custom model loader becomes invisible `minecraft:air` declarations, with the loader's models and
      per-item blockstates left behind. An anonymous or local class (`Outer$1`, `Outer$1Menu`) is never declared as a menu (listed as not declared); a named inner class (`Outer$Menu`) is, under a packer-safe file name.
    - Recipes of types Horizon lacks (library wrappers such as `mcjtylib:copy_components`) are carried and silently dead: port or delete them.
    - A dependency's carried assets reach every dependent mod: `convert` now drops a file byte-identical to one in a dependency (see 86); Patchouli pages are removed as before.
    - `shapes` come from model elements as one fixed box, not rotated by `facing` or changed by connections or `open`: a door's
      outline stood 90° off its model. Build per-state shapes from the Java's `VoxelShape` constants, or keep the template's shape.
    - Names built in `static {}` initialisers or nested switches are not read; the creative tab is alphabetical, not the Java's order.
    - An item the Java registers as an item (`machine_frame`) is declared as an item, and its blockstate is dropped.
    - A multipart `none|input|output` blockstate gives `state_properties`; classes that attach to a face keep `face` and `facing`.
    - `occludes`, `push_reaction` and `random_ticks` are moved inside `properties`.
    - Assets and data of Patchouli books are not carried.
    - Check by hand: custom placement modifier types and `copy_components` with the original's component ids are carried unchanged: replace or drop them.
    - Properties returned by a private static helper with no arguments (`glassProp()`, with or without links after the call) are read like an inline chain, and classes extending `TransparentBlock` get the glass template (Glassential: 22 glass and 11 pane blocks now come out `minecraft:glass` / `glass_pane`, not stone). Check by hand: a glass door or trapdoor class (`ofFullCopy(Blocks.GLASS)`) keeps the oak door / trapdoor template (vanilla has no glass one) without the glass sounds; helpers with arguments are not read.
    - `HorizontalDirectionalBlock`'s inherited `FACING` is declared with the four horizontal values, and every block registered through `registerBlock(...)` of a class whose chain adds `WATERLOGGED` gets it (a registration whose arguments name `Item...` classes was taken for an item: Trash Cans' `item_trash_can` lost it). Check by hand: a `FACING` from a class the scan cannot reach.
    - A baked model that adds quads per state in code (Elevator's arrow overlay) leaves a single-variant blockstate: rewrite it as multipart by hand.
    - Models whose `loader` is a mod's own (`fusion:model`; anything but `minecraft:` and `neoforge:`) lose `loader`, `type` and `connections` and are listed in PORTING.md (first 20), so they draw as plain models; connected-texture behaviour is by hand (Connected Glass: 425 models). `neoforge:` loaders are kept: check them.
    - A menu is declared only for a concrete `Menu` class that another class builds for a `MenuType` (abstract bases and unregistered ones are listed as not declared, with why). Every declaration is still `slots: 1`: size the real one from its Java (slots, data slots, player inventory).
    - A Mixin that adds an interface to a vanilla class (`Boat implements PlayerRideableJumping`) lists the interface's methods as "no Horizon answer yet" without naming the interface: look the interface up.
    - Assets under a namespace other than the mod id (`assets/borderless/` for `borderlesswindow`) are moved to `outside/`: move the ones the mod uses back.
    - A jar whose `neoforge.mods.toml` names no `minecraft` dependency gets "Minecraft unknown" in the verdict: read the version from the jar name.
    - A third-party library shaded into the jar (`FastNoiseLite` in Auroras) is decompiled and translated as mod logic: use a crate (`fastnoise-lite`) instead.
    - Config skeletons are named `<modid>-common.toml` even for a client spec: take the file name and kind from the `ModConfigSpec` registration.
    - A Mixin whose handler is just `return` is labelled "empty handler" (nothing to port; its Mixin-plugin condition may still gate it, which the converter does not read). Check by hand: handlers with a body that does nothing useful, and plugin conditions.
    - The generated crate has no `log` dependency: add it before using `log::info!`.
    - `--translate` output could not be used for invtweaks, moreoverlays or Auroras: treat it as notes, not as code.
    - Namespace folders left empty (`assets/minecraft/` after the atlases) are removed. Nothing by hand.
    - Models and textures at the root of a namespace, and `textures/blocks|items/` of a mod with no atlas source (Trash Cans, Entangled), are moved to `block/` / `item/` (a model goes to `block/` when a blockstate reaches it or a model that does; a texture by the models that name it) and the references rewritten. Root textures no model names are moved to `textures/gui/` only when a class that uses the vanilla GUI names `textures/<name>.png`; otherwise PORTING.md lists them as candidate GUI textures (library screens, SuperMartijn642, are not seen): move the ones screens draw by hand.
    - SuperMartijn642 Core Lib mods carry lang keys as `<modid>.block.<name>` / `<modid>.item.<name>`: for every registered block and item the converter also writes `block.<modid>.<name>` / `item.<modid>.<name>` in each lang file (never over an existing key). Keys for names it does not know stay as they are.
    - An enum's `state_properties` come in the Java's order with `default_state` from `registerDefaultState`, including for blocks registered through a method reference (`registerBlock("block", EntangledBlock::new)`, which the converter did not follow before). Without Java (jar alone) the order is still alphabetical with no default: check it.
    - Menus registered through a library's container type (SuperMartijn642's `BaseContainerType`: a concrete class whose chain has a constructor taking it) are listed in PORTING.md as not declared; write their `menu/<name>.json` from the Java by hand. Other libraries' container types are not recognised.
    - A library (no blocks or items, another mod of the same zip or pack depends on it, or `--library`) is generated in library shape: `standalone` is a default feature gating the `#[horizon_mod]` entry point, and its verdict says to port the surface its dependents use. A single jar converted alone is not known to be a library: pass `--library`. Which of its calls the dependents make is still found by grepping their imports.
    - Mixins on `net/neoforged/` classes (capability internals) with no table route are labelled "loader internal, not a vanilla member". Data component types declared only in Java are not listed (use `Hooks::component_types`); a block entity's saved data kept on its drop (`saveTileData`) is not listed (use `block_drops`).
    - Mystical Agriculture: every item came out on the `stick` template, farmland on `stone` (use `minecraft:farmland`), junk blocks and items were declared, bare `crafting_shaped` recipes were not converted, `crop_component` ingredients stayed unresolved, and a custom load condition left in `data/` stops the server at boot: delete or rewrite those recipes.
    - A library crate cannot register ids in its own namespace when linked into a dependent: a library's recipe serializer ids go in the dependent's namespace (Cucumber's `shaped_transfer_*` as `mysticalagriculture:`).
    - A hand-written crate: the entry struct must be named `Mod` (another name fails only at `build`), the package must be `mod-<id>` with the id as written (underscores kept), `render_shape` goes inside `properties`, and a block entity Part also needs an (empty) `BlockPart` impl on its block. A native mod cannot read its own assets at run time: `include_str!` data it parses (GeckoLib's `.geo.json`).
    - Since Horizon 4ea7e84fdd: accessory libraries (Curios) contribute worn stacks through the `extra_worn_stacks` hook (piglin gold, powder snow boots, freeze immunity, enderman/creaking gaze), and animated items (GeckoLib) draw in every view through `SpecialModelRenderers::register_drawer` with a `SpecialItemDrawer`. Players only for worn stacks; drawers get no glint or emissive layer yet.
    - A pure config library (Prickle) is called "data-only" and gets no translation; a dependency listed in `neoforge.mods.toml` may be unused by the mod's classes (AttributeFix and Bookshelf): grep the dependent's imports before porting the library. Damage-type data carried from a library can fail its tag ("unresolved required entries"): park it until a mod uses it. Generated Cargo features differ between crates: check `standalone` / `default` by hand.
    - Structures (YUNG's): Horizon already runs `yungsapi:yung_jigsaw`, `yung_single_element` and the processor data types `horizon:pick`, `horizon:yung_pillar`, `horizon:spawner_mobs`, `horizon:ring_sections`, `horizon:avoid_biomes`, so YUNG mods are ported as data. The converter drops every Java processor without trying those types and skips a mod's own placement type silently (the set is left out and `locate` fails): rewrite processors with the engine's types and placements as `minecraft:random_spread` plus the horizon keys. Entity processors are dropped.
    - 26.3 block states in structure data are `{"id": .., "properties": ..}`; the old `Name`/`Properties` form gives "missing block identifier" and the pool is left out with no verify failure.
    - A data file in the `minecraft:` namespace refuses the whole mod with one log line. Since Horizon 01fec93f0f a mod switches a vanilla structure set off with `Registrar::disable_structure_set("minecraft:strongholds")`, vetoes single starts with the `structure_start_check` hook, registers code processors (`register_structure_processor`) and placement types (`register_structure_placement_type`), and sees templates (`structure_template_placing` / `_placed`) and jigsaw pieces (`jigsaw_pool_expanded`); a data route that already works can stay.
    - Since Horizon 17859cf0f6: a mod registers its own features (`Registrar::register_feature`, `Feature::place`), trunk/foliage placers and state providers (`register_trunk_placer_type`, `register_foliage_placer_type`, `register_state_provider_type`), surface conditions (`register_material_condition_type`) and extra surface rules (`add_surface_rule`, JSON); the `feature_placing` hook vetoes vanilla features near structures; `level_temperature_at` reads biome temperature; structure templates carry their entities. Not yet: End spikes / platform overrides, `replace_density_function`.
    - Pool elements gated by `yungsapi:mod_loaded` (and `any_of`, `all_of`, `not`, `always_true`, `mod_loader`) are filtered against the enabled mods since Horizon 5f789b74bf: keep them. On older revisions the gated element was picked anyway, so delete those elements by hand there. Conditions that read the piece (`altitude`, `depth`, `random_chance`, `piece_in_range`, `rotation`, `biome`) are not evaluated: the element stays pickable, with one warning per pool.
    - `yungsapi:yung_jigsaw` takes `size` up to 128 since Horizon 5f789b74bf (Better Nether Fortresses' 46 places); before, anything above 20 was refused with no log line. A refused jigsaw now logs a warning naming the structure.
    - Processor data written by hand: 26.x renamed some ids (`minecraft:chain` is `minecraft:iron_chain`); a pool naming an unknown block is left out with a log line ("template pool ... left out: unknown block identifier") that `verify` does not flag. Read the server log after the first boot.
    - `/place structure` ignores its y when the structure has an absolute `start_height` (Better Dungeons' skeleton dungeon is at y -64..-33 wherever it is placed): find a structure's extent with a probe scenario of `fill ... replace` counts (boxes of at most 32,768 blocks) before writing `@expect` lines.
    - A template feature (`AbstractNbtFeature`, YUNG's Extras) or a Java structure type of procedural pieces (Better Mineshafts) has no data route: `place template` of the carried NBT proves only the templates.
    - `locate` of a disabled vanilla structure answers "There is no structure with type" (jungle temple) or "Could not find a structure of type ... nearby" (monument): read the answer before writing the `@expect`.
55. **Libraries.** The kit runs one mod. The converter generates a library crate with a `standalone` default feature (see entry 54). A ported library is a Cargo path dependency with default features off, so its own `#[horizon_mod]`
    entry point is not linked twice. A port that needs the library's assets carries copies of them. Record the library in `libraries.md`.
56. **The verdict can be wrong about size.** "8 blocks" was 154; "1 worldgen type in code" was a class nothing references. Count from the
    registry code.

## Scenarios

57. **Client timing.**
    - `@look-block` and `interact` miss outside the 33x33 stage or beyond 5 blocks of the target.
    - `@wait` counts real seconds, and a busy client ticks slower, so aim and clicks lag: use `wait <ticks>`.
    - `interact --sneak` set sneak too late: use `key shift down`.
58. **Quoting.**
    - A client `command` strips quotes inside NBT: write `\"`.
    - `@expect` takes no escaped quotes.
    - `@reject` skips the harmless "No key layers in MapLike" line the default server logs, so `@reject "ERROR"` works; other expected error lines still match.
59. **Assertions.**
    - `data get block ... <key>` drops the key from its answer, so `@expect "key"` fails: score it with `execute store result score`.
    - `summon item` is not a kit command: use `command summon minecraft:item ~ ~ ~ {Item:{id:\"ns:x\",count:1}}`.
    - `execute if items ... 8..` never answers "passed": count items with `data get`.
    - Truncate the log before an `@expect` that follows a run.
    - `experience query <player> points` truncates through a float and can answer one less than the sum (218 shows as 217): allow one point of slack.
    - `@count ... =0` prints "Test failed" (the game's answer to an empty match) and still passes: read the check, not the line.
    - `@expect` sees only one sub-box of a large `fill` the kit split: keep boxes under 32,768 blocks.
60. **Kit defaults.**
    - The kit fails any client reply that contains "error", so a block state property named `error` breaks every client scenario.
    - `server` and `client` run the last `build` and do not rebuild: run `build` after each change.
    - A client `tp` above the stage drops the player: stand on a pillar for a view from above.
    - The kit runs one mod: fill a dependency's machine with `data merge` instead of placing it.
    - A full hotbar from one client scenario makes the next fail: start each with `command clear`.
    - The server has `generate-structures=false`: set `@property generate-structures true` before `locate`.
    - `setblock` far from spawn needs `forceload add` first.
    - Mod config files must be copied into `target/kit/test/server/config/<mod>/` by hand.
    - The "game runs" check needs `HORIZON_RESOURCES` (or `--resources`): without it `verify` stops there (see `cli-contract.md`, Settings).
61. **The automatic verify does not judge models.** A door whose model faced the camera while its outline was turned 90° passed. Open every
    screenshot, and place a vanilla block with the same facing rule beside the mod's block.
    The screenshot check looks for the exact magenta/black checker crossing (a 2x2 pixel block alternating the two), so purple art beside black no
    longer trips it; an image of a texture that really alternates the two colours still would. Do not recolour the mod's textures to pass: note a false positive in REPORT.md.

62. **`block_signal`'s `face` is the side the reader touches**, the opposite of vanilla's `direction` argument: compare with care or the
    signal lands on the wrong side.
63. **Stubbed hooks are not routes.** The converter un-stubs hooks by event name (PORTING.md's checklist now says so above the list); check that the hook can actually do what the Java does
    (none of Rebind Narrator's three stubs can change the narrator key). A feature with no route is a gap, not a port.
64. **Off-hand clicks after a handled main-hand click.** The Horizon client sends an off-hand use after a main-hand use that a block Part
    handled, so a toggle runs twice (seen in mcwfurnitures, mcwholidays and six other Macaw's ports). Fixed in Horizon 9c39122a76 (the server drops an off-hand packet behind a consumed main-hand one); on older Horizon revisions, guard against a second use in the same tick.
65. **Block entity menus and ticks.**
    - A custom menu opened by right-click on a `minecraft:stone` block needs a `use_item_on` hook that calls `PlayerRef::open_menu`; pitfall 2 covers only menu templates.
    - `block_container` whose stacks live elsewhere (a shared channel) needs `block_container_keeps_contents`, or breaking the block drops them.
    - `block_entity_tick` never runs unless the Part answers `block_entity_ticks` with `ticks = true`.
66. **Scenario limits seen in ports.**
    - Server-scenario bots cannot send mod payloads: drive a payload-only feature through a test command the port adds, and say so in REPORT.md.
    - The kit's client `summon` refuses boats: use `command summon`.
    - A boat (any vehicle the client steers) ignores server-side velocity and teleports while a player rides it: a server push only works on an empty boat.
    - `@count` boxes for spawn proofs must stay inside the area the mod affects: caves below a torch's cube hold unaffected monsters.
    - `horizon-ctl key` cannot press backslash, F7 or F9: rebind the mod's key in `target/kit/test/client/horizon-mods.txt` for the scenario.
    - `open-inventory` in the kit's creative world opens the creative screen, which inventory mods skip: switch to survival first.
    - Long client replies are cut in the kit's output: assert on a short `data get` instead.
    - Adding a crate dependency makes the next build rebuild Horizon (about 150 s); run that build in the background, not under a 180 s tool limit.
    - A key or config scenario can pass without its setup ever running: assert a state only that path changes, or the pass proves nothing.
    - `client.log` is not emptied between runs: a crash line from the previous run fails a passing one. Two games in one kit folder make `interact` open nothing.
    - `verify --no-client` skips the `.server` scenarios too, without saying so.
    - `data get block` says "not a block entity" for a mod block entity whose saved compound is empty: write a key at once if a scenario must inspect it.
    - `horizon-ctl click-slot` on a mod screen panicked the client before Horizon 9fdd98f84c. Since then, in a mod menu SLOT is the menu's own index (its slots from 0, then 27 inventory and 9 hotbar slots) and an unknown SLOT is refused; on older revisions click by GUI pixels.
    - A comparator's `facing` is the side it reads from (vanilla `DiodeBlock`): point it at the container. One placed by `setblock` beside an existing container computes nothing until a neighbour update: place the comparator first or update a neighbour.
    - A later `@gamerule` line can be hoisted above an earlier one: keep one value per rule per scenario.
    - `data merge` of `Items` does not fill a mod container: insert through the mod's own path (a hopper, a click, a test command).
    - A seed is planted by `interact` on the `up` face of the farmland only.
    - A server with no player pauses, so `forceload` and worldgen checks do nothing: add `@bots 1`.
    - `fill A replace A` reports "No blocks were filled": count blocks with a `fill ... replace` into another block, or `execute if block`.
    - A killed `client` run can leave its runner process alive: kill it before the next build, or the build cannot replace the binary.

67. **Accessory libraries (Curios) in a dependent.** A dependent that ships `data/curios/...` (slot, entity or `curios:<slot>` tag files) needs `namespaces = ["curios"]` in `horizon-mod.toml`, or the mod is refused at boot ("a mod adds files in its own namespaces"). A menu type, an item and a place provider are named after the mod id, so a library linked into a dependent is told the namespace (`curios::hooks::register(r, "<id>")`), and the kit mod carries copies of the library's `data/<id>/horizon/menu|item` files. A `blockless` mod menu must place every declared slot in `menu_screen` (`None` is refused): put unused ones off screen. `player_open_mod_menu` from a command may not be backable in the same tick (`NoPlayerOrWindow`): back the slots from the next server tick.
68. **Kit output quirks seen in the Curios port.** A native mod's `log::info!` lines appear twice in the `server` output (once per forwarding path): count with `latest.log`, not the output. A dead runner process can keep `build` from replacing the exe (os error 32). A client `@stage` may leave the player in water: give `water_breathing` before a survival scenario. `client` boot can take 100 s to 6 min when the machine is busy.

69. **Registration through a library helper is not read (Placebo's `DeferredHelper`).** Hostile Neural Networks registers with `R.block("sim_chamber", SimChamberBlock::new, p -> p.strength(4.0F, 3000.0F).lightLevel(s -> 1).noOcclusion())` and `R.item("data_model", DataModelItem::new, p -> p.stacksTo(1))`: the converter's registration reader follows `Properties` chains but not a library helper's lambda, so every block came out as a bare `minecraft:carved_pumpkin` (no hardness, light or occlusion) and every item as a bare `minecraft:stick` (no `max_stack_size`, so models stacked to 64). Read `strength`, `lightLevel`, `noOcclusion` and `stacksTo` from the Java by hand. An asset-only item definition (`assets/<ns>/items/<name>.json` for a model file the Java never registers: HNN's `data_model_base`) is declared as an item and put in the creative tab: delete it from both.
70. **A library's data registries become Rust registries on the library port.** A mod on Placebo's `DynamicRegistry` (JSON under `data/<ns>/<path>/`, read at `AddReloadListenerEvent`) calls `placebo::reload::DynamicRegistry::register_to_bus` from `add_server_reload_listeners` and decodes with its own `serde_json` function; a screen or tooltip on the client needs the data too, and the client cannot read server data, so the dependent owns a level `AttachmentType<Compound>` that carries `sync_payload()` and applies it with `apply_sync` in `client_tick_post` (skip the apply when the payload equals the live one: an integrated client shares the server's statics). A validation that depends on the other registry (`RequiredData` against the tiers) cannot run in `prepare` (it may not read another listener's new state): run it in `on_validate_all` of the registry it checks, or skip it and say so.
71. **Gradient and other library-registered colours in data.** `"name_color": "rainbow"` is a Placebo `GradientColor` added to `TextColor.NAMED_COLORS`; a plain colour parser refuses it and the file is skipped with one `ERROR` line (the sheep model), which `verify` flags. Parse the name through `placebo::color::GradientColor::by_name` (first entry as the solid colour; `at(ticks)` where a screen draws its own text); a `Text` colour cannot animate (GAPS.md of `placebo`).

Since Horizon 8c23898201: NeoForge's 94 `c:` biome tags are built in (a mod no longer ships copies; its own file adds to them), a mod spawn egg (`<ns>:<type>_spawn_egg` or an egg whose `minecraft:entity_data` names the type) spawns its mob, entity templates `minecraft:creeper`, `enderman` and `drowned` exist with per-type `dimensions` and `category`, template state (creeper fuse, enderman carried block) saves and syncs, `neoforge:swim_speed` (base value) applies, and `MobRef::target` reads back after `set_target`. No flying template yet.

72. **Mobs and biome data (Creeper Overhaul port).**
    - A mod mob is `data/<ns>/horizon/entity_type/<name>.json` with a living template (`zombie`, `villager`, `wandering_trader`, `cat`, `parrot`, `wolf`; no creeper, no water mob). A zombie template burns in daylight: give it endless hidden `minecraft:fire_resistance` from code. Hit box, category and swim speed are not data.
    - Goals cannot read their own target back, and have no writer: queue explosions and other writes and do them in `server_tick`.
    - A `summon` more than 128 blocks from every player despawns at once: in `@world flat` the bot starts at y -60, so build the stage at y -61 and not at y 100.
    - `c:` biome tags (`c:is_jungle`, `is_desert`...) are not built in: the server logs `unknown biome tag #c:is_jungle: skipped` and `verify` does not flag it; ship `data/c/tags/worldgen/biome/is_*.json` from vanilla tags.
    - A config file must start with the declaring mod's id (`crepperoverhaul-client.jsonc` is refused: warning only).
    - 26.x has no `template_spawn_egg` tint: carried spawn-egg models show missing textures; each egg needs its own texture. Eggs of mod types do nothing (no template).
    - A payload the bots cannot answer must be `.optional()` or the bot is refused at join.
    - `options-set chat_visibility hidden` is an unknown option: a client script cannot hide the chat.
    - A server scenario's `@reject` sees the whole log, use `@reject-since`; a status effect read with `data get` has often expired after a long `@wait`.
    - `data/minecraft/tags/entity_type/*.json` of a mod loaded without refusing it (pitfall 124 is about other files).

## Reporting honestly

43. A feature is **done** only with evidence: unit test (logic), a server run (state), a screenshot (drawing). "Compiles" is 0% for drawing.
44. Missing Horizon API: stop inventing, write the GAPS.md entry (exact hook/host method) and a documented workaround, then move on.
45. Never copy Java into the repo; the port is Rust written from the behaviour. `decompiled/` stays local and git-ignored.

73. **Library ports whose surface is registration (Resourceful Lib).** `ResourcefulRegistries.create` / `register`, `ResourcefulCreativeModeTab`, `Network` and `ModInfoUtils` are what 5 of its 7 ATM10 dependents call, and Horizon already does the job: content is data (`entity_type`, `item`, `creative_tab`), payloads are `Registrar::payload_handlers`, the mod list is `RegistrationContext::mods()`. The library port is a thin Rust crate (an ordered id list, `is_mod_loaded`, a dataless payload, a pose guard) and the rest goes in its PLAN.md per dependent. Find the surface by reading the constant pools of the dependents' jars (every `Methodref` whose owner starts with the library's package) instead of decompiling seven jars; `convert --library` still decompiles the library, whose 130 widget classes are no starting point.
74. **Keeping a template mob calm: `living_change_target`, not goals (Enderman Overhaul port).** A zombie-template mob picks the nearest player by its own goals, which a mod cannot remove. A listener on `living_change_target` that answers `Flow::Cancel` and clears `new_target` is the route (passive and unprovoked endermen); the mod's own `MobRef::set_target` passes the same hook, so flag it (`allow_target` in the mob's state) before the call. A mob whose state a goal registers on its first tick is unknown to the hook on that tick and the template's target goals may pick a player then: answer from the entity type there (a scenario failed once in four runs until that was handled). `set_target` answers false for a player in creative or spectator: `gamemode survival Bot0` first. `living_damage_post` gives `source.causing` (the attacker's id) but its host cannot write: queue the hit and act in `server_tick`. There is no way to turn an entity id into an `EntityRef`: find it in `level.all_entities(host)`, or keep the ref from the goal that registered the mob.
75. **Goals only run with AI, and zombie-template mobs vanish on peaceful.** A mod that registers its per-mob state from a goal's tick (Creeper and Enderman Overhaul do) never sees a `{NoAI:1b}` mob: use mobs with AI for behaviour scenarios and `NoAI` only for counting and screenshots. `@difficulty peaceful` removes the mob at once (the template is a monster): use `hard` with `@gamerule spawn_mobs false`.
76. **Scenario geometry for eye contact.** The zombie template's eye is 1.74 high and the hit box cannot be changed (data has no `dimensions`), so an enderman on the same floor as a standing bot is 0.9 below the bot's eye: at 9 blocks that is 5.6 degrees, outside the stare cone (`1 - 0.025 / d`, 4.3 degrees); at 20 blocks it is 2.5 degrees against 2.9 and works. The bot looks along +z. `@expect` only sees the output since the previous command, so the mob whose log line is expected is summoned last and `@wait` follows it.
77. **Natural spawn scenarios.** A mod type of weight 10 beside the vanilla monster list gave 2 placement checks in 90 s at night near the bot, and one at y 13: count boxes must be tall (`-64..320`), waits long (150 to 200 s), and the proof that a biome modifier is active is the mod's own `mob_spawn_placement_check` log line (a debug log behind an env var is enough). `locate biome #ns:tag` answers "Can't find tag" for a mod's `tags/worldgen/biome/*.json` even when the biome modifier that names the tag works (snowy spawns came from `#endermanoverhaul:snowy_spawns`), so do not use it to judge a tag. A biome tag with `{"id": "#c:snowy", "required": false}` entries loaded without a log line.
78. **Tag files naming types the port leaves out.** `data/minecraft/tags/entity_type/arthropod.json`, `powder_snow_walkable_mobs.json` and a mod's own `ender_pearls.json` named the unported scarab and pearls: the server logs one `FAIL [content]: Couldn't load tag ... missing following references` line per reload pass (about 20 lines), `verify` flags them, and the whole tag is lost. Delete the entries (or the file) of every type the port does not declare. 26.x has no `minecraft:enderman` template (`LIVING_TEMPLATES`): variants of a vanilla mob that subclass it (`EnderMan`) become zombie-template mobs and the behaviour of the vanilla class has to be rewritten; the converter also left `data/<ns>/loot_tables/blocks/` (old plural folder) beside `loot_table/`: moved by hand to `loot_table/blocks/` (whether the plural folder is read was not tested).
79. **Client scenarios in the kit (Enderman Overhaul port).**
    - The client world `target/kit/test/client/saves/porter-test` persists between runs: a later run found the `@stage` platform missing and the player over open terrain. Delete the folder before a screenshot run that depends on the stage.
    - A client started right after another can fail with `cannot connect to ...\c.sock`; a client that hung after a scenario step (a `wait` after `command fill`) stays alive as `<mod>-runner.exe` and holds the build folder: kill it (`taskkill /IM <mod>-runner.exe /F`) before the next build.
    - The chat panel (about 270 px tall, bottom left) hides the lower half of anything 15 blocks away on the same level and cannot be hidden: stand 8 blocks above and 18 back (`tp 0 210 18.5`, `look-at 0 202 0.5`, then at most 40 ticks before the player falls off the 33x33 stage) so the models stand above it.
    - A mod model drawn through `model_part` four times (a base and three glow passes) among six other mod models made the whole entity pass draw nothing, vanilla mobs included, with no log line (Enderman Overhaul GAPS.md L8): when a view shows no mobs at all while `count` finds them, bisect the set of types in view before blaming the model.
    - A vanilla look beside a replaced one needs the replacing config off in the client folder (`config/<mod>-client.jsonc`: `"replaceDefaultEnderman": false`), written after the first run created the file.
80. **`verify` runs every scenario**, including a 13-minute natural-spawn one: keep such waits short (monsters despawn once far from the bot) and the number of long scenarios small. A natural-spawn proof that a count after a wait can fail by chance (0, 0, 1 in three runs of the same scenario) is asserted through the mod's own `spawned:` log line with `list` as the marker command, not through `@count`.
81. **Client APIs added in Horizon f3ce8512cd.** Widgets have `alpha`, text fields `hint`, `spans` and `keeps_focus`, `DrawContext::text_scrolling`; mod particles opt into `physics` with `on_ground` / `spawn_on_remove`; client reads for the action bar, selected item name, creative tab, frustum, screen post effect, sprite animation frames, map colours and advancement progress; hooks `creative_tab_selected`, `entity_shadow`, `client_connecting`, `mouse_look_delta`, `map_texture_pixels`, `client_advancements_updated`, `server_status_received`. `server_list_row_decorations` gained a `status` argument (breaking for older listeners). Still missing: a multi-line text area, a skull render mode, dynamic entity textures.
82. **Fluid and mob APIs added in Horizon fe0cb60377.** Tags a mod's data adds to its own declared fluids now apply (`fluid_in_tag("create:honey", "c:honey")`); `BlockEntityDrawContext::fluid_box_sprite` draws any fluid (a mod fluid whose `horizon/fluid/*.json` names a sprite also draws through `fluid_box`); `OnRemoveEvent::removed` carries the removed block entity; `LevelRef::new_liquid` and `LevelRef::queue_block_entity_sync`; `EntityType.fire_immune`; `EntityRef::is_looking_at_me` (enderman stare rules with disguises). A `remove_spawns` modifier already expands nested biome tags: a vanilla mob still spawning has another cause.
83. **Machine and gameplay APIs added in Horizon 168140ca61.** A fake player can act without a body (`PlayerActionSetup::without_body()`), machines wear tools with `stack_hurt_and_break`, and there are host calls for crossbow power, arrow pickup item and life, attack-strength ticker, boarding cooldown, merchant level-up, fire state by age and can-be-grass; End island mods use the `end_spikes` and `end_platform_create` hooks. Still missing: entity-dependent collision shapes (`collision_shape_for`), a multi-line text area, a skull render mode, dynamic entity textures, the dragon fight and level-data rows.
84. **Moving structures, Horizon 4ca8eca6fb.** `level_add_structure_cell` puts a block into a live structure with no world block behind it; `level_structure_pose` / `level_structure_cells` read the engine's copy; `StructureRef.lifted_origin` keeps the lift position (`origin` is the current one); `level_structure_to_world` / `_direction_to_world` map a carried cell; `level_move_structure_detailed` / `level_rotate_structure_detailed` name the block that stopped a step; a block entity whose block does not tick is carried as data with no carried-tick Part.
85. **Many mods in one game: `build-pack` and `pack-check`.** `build`, `server` and `client` take one crate; `horizon-mod-porter build-pack <crate>... --out DIR` builds one runner for all of them (what the 84-mod integration test did by hand) and `server-pack DIR` / `client-pack DIR` run scripts on it. Run `pack-check <crate>...` first: it lists what only showed at boot before (a recipe type or serializer registered by two mods is a fatal "Mod parts refused"; two mods claiming a namespace with `namespaces = [...]` leave one mod's content refused; a data file path in two mods; an id declared twice). A library is both linked into its dependents and registered as its own mod, with default features on (its `standalone` feature holds the `#[horizon_mod]`). `package` no longer packs `tests/`, `demo/`, `examples/` or a nested `target/` (a demo crate's build folder made packing take minutes), and a menu class that is a named inner class (`Outer$InnerMenu`) is written as `outer__inner.json`: the packer accepts only `[a-z0-9_.-]` in file names (marked PACKER-NAME in `extras.rs`; drop the mapping if the engine allows `$`). Not caught by `pack-check`: recipe types registered under computed ids, and anything that needs the game to see.
86. **Integration test lessons (84 of 91 ports in one game, 2026-12-06).** Since Horizon 176c3f2033 two mods may ship data in the same namespace (tags merge; the same file path warns and the later mod wins) and a mod whose content is refused, or that registers another mod's recipe type or id, is disabled whole with an error instead of crashing the server. Still, for a port:
    - an addon (a mod that requires another) no longer registers its parent's recipe types or serializers: `convert` takes the namespaces of its dependencies out of the types it owns, so `create:*` recipes stay data and are listed as foreign types (only the addon's own types go to `RECIPE_TYPES`). Files the addon keeps in a dependency's namespace are listed in PORTING.md as an addition or an override of the dependency's file (or "no dependency available to compare with");
    - `convert` no longer carries a dependency's assets: a file under `assets/<ns>/` or `data/<ns>/` (not the mod's own namespace) that is byte-identical to the same path in a dependency jar of the same zip or pack, in a `--dep <jar|crate>`, or in a library crate named in libraries.md, is dropped, the namespace leaves `namespaces` when nothing else of it remains, and PORTING.md lists what was dropped;
    - an anonymous or local class (`Outer$1`, `Outer$1Menu`) is never declared as a menu;
    - `verify` and `server` scale the boot timeout with the content (300 s plus 1 s per 50 files in `assets/` and `data/`); `--boot-timeout SECS` or `HORIZON_PORTER_BOOT_TIMEOUT` sets it; a failure by timeout says "BOOT TIMEOUT is the cause";
    - the asset check reports a model or texture of a namespace that is not the mod's own (bibliocraft's `block/template/*` for bibliowoods) as a separate "assets: missing from an unported dependency: <ns>" check, status skipped, not as the mod's own missing assets.
87. **Integration round 2 lessons (91 of 91 ports in one game, 2026-12-06).** `server-pack` counted 0 content files for a pack folder, so its 300 s boot timeout never grew; it now counts every unpacked mod, and `--boot-timeout` / `HORIZON_PORTER_BOOT_TIMEOUT` apply (a first boot hashes the content, ~5 min for 91 mods). A scenario that does not set `@property pause-when-empty-seconds` used to run paused after 60 s with nobody online; `server-pack` now defaults it to -1. Known data warnings (missing tags, unresolved ingredients of an unported dependency) printed as `FAIL`, so a loaded pack looked red; they are `WARN [data]` now and `--ignore` / `--ignore-file` excuse more. A JSON reply is judged by its `ok` and `chat`, not by keywords (`options-get` printed FAIL because of `key.keyboard.unknown`). Client scripts: quotes inside `{}`/`[]` are escaped for horizon-ctl. `pack-check` warns about data components used by data but registered by no crate (Nature's Aura, whose 16 vanilla-type recipes with a `neoforge:components` ingredient also kept the 1.21 `{"item": ..}` / `{"tag": ..}` ingredients next to it, because `fix_recipes` skips a recipe it cannot fully upgrade: write them as `"ns:id"` / `"#ns:tag"` by hand; ten `DataComponentType`s of `ModRegistry` were left out of `component_types`, so 48 recipes with `neoforge:components` ingredients were rejected: register EVERY `Registries.DATA_COMPONENT_TYPE` entry of the Java, also the ones only recipes name) and about tag entries no crate registers (Create's `c:teleporting_not_supported` named four contraption entity types its port does not register; `create:ignore_seat` pointed at `#c:capturing_not_supported`, which NeoForge ships empty and Horizon does not: ship an empty tag file). A tag that names a fluid declared only in code (`declare_fluid`) is still reported missing by the engine (a port may write the entry as `{"id": ..., "required": false}`). `build-pack` prints per-crate packaging time.
88. **Small-lane lessons (VANILLA ETERNAL, 2026-12-08).** `translate` no longer emits `src/ported/` modules for `@Mixin` classes (skip reason "mixin"): route them from PORTING.md's Mixin table instead. A Mixin row marked `candidate` with a `hooks/<hook>.rs:N` evidence names a hook that may already do the job (Clumps' merge mixins were `experience_orb_merge` candidates while only `pickup_xp` was stubbed): read the candidate's declaration before calling it a gap. A 1.21.11 target can be gone in 26.3 (`MagmaBlock.updateShape`, `SoulSandBlock.updateShape`: the bubble column trigger moved to the water), so check the class with REA before writing a native route. Each kit server now takes a free port unless the script sets `@property server-port`, so parallel ports no longer fail with "FAILED TO BIND TO PORT", and `verify --no-client` still runs the crate's `.server` scenarios.
89. **Small-lane lessons, round 2 (VANILLA ETERNAL, 2026-12-08).** `/raid` is a development command a dedicated server lacks: start a raid in a scenario with a job-site composter, an invulnerable villager whose `job_site` memory points at it, and `effect give @a minecraft:bad_omen 120 0` (Raid Omen after ~30 s, first wave ~15 s later; wait ~55 s before counting raiders). Only one server or client run at a time may use a crate's `test/` folder: a second one now fails with "another server or client run is using ...: wait for it to end" instead of wiping the first one's world. Mod config files a scenario needs go in `<crate>/scenarios/config/` (copied into the server's `config/` on every run). A single jar's Minecraft version comes from its file name or version when its metadata names a range (`--minecraft 1.21.11` forces it). A jar built against an older 1.21.x that tiny-remapper refused with "Unfixable conflicts" is retried with the conflicting ids pinned; `HORIZON_PORTER_KEEP_MAPPING=<file>` keeps the composed mapping even when the remapper fails. Generated crates depend on `serde_json` and `log` already, so Gson and logger code ports without editing `Cargo.toml`.
