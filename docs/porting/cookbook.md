# Porting cookbook

Recipes for the tasks that came up again and again in the two reference ports (a small mod with spawn rules, a
lantern block entity, a menu and an overlay; and a slice of a large machine mod with kinetic networks, belts and a
moving structure). Examples are generic; none is mod code. Names come from `mod_api`
([api-map.md](api-map.md), [host-methods.md](host-methods.md)); when one does not compile in your Horizon revision,
grep the Horizon checkout (`crates/horizon-mod-vocab/src/{hooks,host}`) rather than guessing.

General shape of a port, from what worked:

1. Put the **rules without game types** in `logic.rs` (plain Rust: numbers, positions as `[i32; 3]`, lists, verdict
   enums) and unit test them. Both ports got their best bugs caught there.
2. Keep the hooks thin: translate event -> logic call -> write back. `lib.rs` holds `register` and the hooks.
3. Keep the Java's NBT key names and save formats, so existing worlds load.
4. Keep state shared between hooks in a `state.rs` (`Mutex`/`RwLock`/`OnceLock` statics) when it is not saved data.
5. One file per Java feature family (`belt.rs`, `fan.rs`, `lantern.rs`), named after the Java class group.

## Blocks with properties and states

The content layer declares blocks; code only adds behaviour. A block is `data/<modid>/horizon/block/<name>.json`:

```json
{ "template": "minecraft:barrel",
  "properties": { "hardness": 1.0, "explosion_resistance": 1.0, "light": 15,
                  "sounds": "minecraft:lantern", "map_color": 18 },
  "shapes": { "default": [[0.25, 0.0, 0.25, 0.75, 1.0, 0.75]] },
  "state_properties": { "casing": { "type": "enum", "values": ["none", "andesite", "brass"] },
                        "lit": { "type": "boolean" } },
  "item": true,
  "components": { "minecraft:rarity": "common" } }
```

- Pick the **template** by behaviour, not looks. It lends its state properties, use effect, shape, loot class and item
  components. Needs: six-way `facing` -> a template that has it (`minecraft:barrel` for a block that also opens a
  menu; `minecraft:waxed_lightning_rod` has `facing` + `waterlogged` and no interaction); an axis -> a block with
  `axis` that is not a log (an axe would strip it) such as `minecraft:iron_chain` or `minecraft:basalt`; nothing
  special -> `minecraft:stone`. A template whose property *names* match but whose *values* differ is wrong (stairs'
  `facing` has four values).
- For properties the template lacks, declare `state_properties` on `minecraft:stone`: name ->
  `{"type": "enum", "values": [...]}` or `{"type": "boolean"}` (a bare list is refused). Set the default with
  `default_state` when the Java's is not the first value.
- Hardness, resistance, light, sounds, map colour are **not** in the jar's data: read them from the Java block
  registration (`strength(a, b)`, `lightLevel`, `sound`, `mapColor`) and write them into `properties`.
- Shapes: `Block.box(x0,y0,z0,x1,y1,z1)` takes 0..16, the JSON takes 0..1 (divide by 16). Several boxes in the list =
  `Shapes.or`. A shape that depends on state is built from `shapes` keyed by state, or answer it in
  `BlockPart` code.
- Invisible/air-like: `"template": "minecraft:air"` (or `cave_air`), `"item": false`, and `"render_shape": "INVISIBLE"` (the
  spelling the loader reads is upper case). Blocks drawn by a renderer: `render_shape` for entity-animated and
  `"occludes": false`.
- Block with no item of its own: `"item": false` (set `"block_item"` to point at another item).
- Light that depends on state: a `dynamic_light` declaration and `BlockPart::light_emission`.
- Behaviour (use, placement state, neighbour changes, removal) goes in a `BlockPart` attached in `register`:

```rust
struct Lamp;

#[mod_api::horizon_part]
impl BlockPart for Lamp {
    fn use_without_item(&self, _host: &mut dyn ServerHost, _e: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::Success)
    }
    // `getStateForPlacement`: return Some(Some(state)) to choose the placed state.
    fn state_for_placement(&self, level: &dyn LevelHost, e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        level.block_state_id("mymod:lamp[facing=up]").map(Some)
    }
}
// in register: r.block_part(keys.blocks.lamp, Lamp);
```

`Block.onPlace/onRemove` -> `BlockPart::on_remove(level: &mut dyn LevelWriteHost, ..)` (writes are allowed) and the global
`block_changed` hook (read-only, sees old and new state, good for registries). `neighborChanged` ->
`BlockPart::on_neighbor_change`; random ticks -> the block's `random_ticks` declaration plus the Part's tick hook.

## Block entities: saved data and ticking

```rust
// register
let kind = r.block_entity_type("lantern").blocks(&["mymod:lantern"]).build();
r.block_entity_part(&kind, Lantern).expect("part attaches");

#[mod_api::horizon_part]
impl BlockEntityPart for Lantern {
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) { e.ticks = true; }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, e: &mut BlockEntityTickEvent<'_>) {
        let mut d = Data::read(&e.entity.nbt);   // plain struct <-> NBT compound
        d.ticks += 1;
        d.write(&mut e.entity.nbt);
    }
}
```

- The block entity's saved data is the NBT compound `entity.nbt`. Write `read`/`write` on a plain struct, keep the
  Java's keys, and unit test the round trip plus a read of "the Java's format only".
- Menu data (`ContainerData`) is `entity.data` (a `Vec<i32>`, 16-bit on the wire); it starts **empty** on every load, so size it
  once (`if e.entity.data.is_empty() { e.entity.data = vec![..] }`) and update the entries, never rebuild each tick.
- A field the Java never saved: either keep it in `nbt` next to the Java's keys, or use a `BlockEntityPartState` /
  an `AttachmentType` with no codec (native mods).
- Another block entity's data: `host.block_entity(level, pos)?.data(host)`. Writes by other code inside the same tick are
  visible immediately. For the ticking entity itself use `event.entity`: the host answers `None` for its own position
  during its tick.
- Data reaches clients only when the block changes or after `level.send_block_updated(host, pos)`.
- A block entity Part is also the block Part for its blocks: do **not** attach a separate `BlockPart` for the same blocks
  (the mod is refused). Put `state_for_placement`, `on_remove` etc. on the block entity Part.
- Cleaning up on removal: `pre_remove_side_effects` runs while the entity still exists but with a read-mostly host;
  list what to clean there and perform writes in `BlockPart::on_remove` (same call), with a fallback in the end-of-tick
  `server_tick` if you worry.
- Different block entities per state: `stateful_block_entity`. Item/fluid/energy access for hoppers and pipes: register a
  capability, `r.block_entity_capability(&mod_api::ITEMS, &kind, |host, at| Some(Box::new(Handler(at))))`.
- Many ticking entities in one network: tick the network once per game tick from `server_tick` (or the first entity to tick)
  instead of per entity.

**Testing a comparator output in a scenario.** `setblock` the comparator first (its `facing` pointing at the container), then fill the container
(`item replace block ...` or `data merge block`): a comparator placed by `setblock` next to an already filled container reads 0 until the container
changes, then `data get block <comparator> OutputSignal`. In a `.client` script, `place X Y Z` right after `tp` needs a `wait 20` between them (the
chunk and the player's position arrive a few ticks late, and the place misses).

## Menus and screens

Menu type (declaration) `data/<modid>/horizon/menu/<name>.json`:

```json
{ "slots": 9, "data_slots": 2, "results": [8], "player_inventory": true }
```

- `slots` 0..256 (0 = only buttons and data slots), `data_slots` the number of synced ints, `results` take-only slots.
- **No player inventory** (settings or info menus): `"slots": 0, "player_inventory": false`. The 36 hidden slots stay in
  the packets but no click reaches them. `"player_inventory": {"x": 8, "y": 40}` places it. The old trick of moving the
  inventory 4000 px away is obsolete.
- A block opens it: `r.block_container(&block, ModContainer { slots: N, menu: Some("mymod:name".into()), ..Default::default() })`
  and the block's template must open a menu itself (barrel, chest, furnace). Player clicks on widgets reach
  `BlockEntityPart::menu_button` (`event.context.id`, `event.entity`); the client sends them with the screen's click return value.
- A menu with no block (opened by an item or a command): `PlayerRef::open_mod_menu`, buttons arrive at
  `MenuPart::menu_button_clicked` (attach `r.menu_part("mymod:name", Part)`), data goes to the client with
  `host.menu_set_data(player, window, id, value)` and is read on the client with `host.screen_data()`.
- Screens draw in the block entity Part (`screen` returns the layout, `screen_draw`, `screen_click`, `screen_tooltip`) or, for a
  menu without a block or a client-only screen, in `screen_render_post` and the `screen_*_pre` input hooks.
- Widgets: `mod_api::client::widgets::Widgets` has buttons, **checkboxes**, **sliders** and text fields (`Outcome::Pressed/Toggled/Slid/Changed`).
  Add in tab order, draw in `screen_render_post`, feed the mouse and key hooks, return `Flow::Cancel` when consumed.
- Client-only screens (settings opened by a key or item): `host.mod_screen_open("mymod")`, check `host.mod_screen()` is yours
  before drawing, `host.mod_screen_set_pauses("mymod", true)` to pause single player, Escape closes.
- A click hook's host cannot open a screen: stash a request in the mod's state and open it in `client_tick_pre`.
- Tooltip lines (`ScreenTooltipEvent`, `TooltipEvent`) are literal strings or `Text`: translate them yourself
  (`host.translate(key)`).
- Drawing a button frame with `gui_nine_slice` drew nothing in a mod screen in one build: prefer the widget group or `fill`s and **check
  on screenshots**.

## Items

- Declaration `data/<modid>/horizon/item/<name>.json` (`template` item, `components` such as rarity, max stack, food).
  A block item takes its **block template's rarity**: set `"components": {"minecraft:rarity": "common"}` when the template is
  epic (a heavy core, a beacon...).
- Behaviour: `ItemPart` with `use_item` (right click in air; client passes with `Some(InteractionResult::Pass)`),
  `use_on`, `tooltip`, attached by `r.item_part(key, Part)`. Server-only work: `let HostSide::Server(host) = host else { return Some(InteractionResult::Pass) };`.
- Stack NBT/components persisted on the stack (first position of a two-click tool): `use_on` gets `&ItemStack`, so keep the
  value per player in memory (known gap) or replace the hand item.
- Tooltip text follows the Java: usually `<kind>.<ns>.<path>.tooltip` translation keys; make sure the lang file has them.
- Creative tab: `data/<modid>/horizon/creative_tab/<name>.json` (icon item and the item list in the Java's display order).

## Recipes and custom recipe types

- Standard recipes (shaped, shapeless, smelting...) are carried as data by the converter and work as is, **if** their
  `c:` tags resolve (they do; see below).
- A mod's own recipe type (`create:pressing`-style): carried raw. Register each type in `register`
  (`r.register_recipe_type(id)`, `r.register_raw_recipe_serializer(id, id)`), otherwise Horizon refuses the whole recipe load.
  Read them in code: `host.recipes_of_type(id)` (parse the JSON yourself, unit test the parser on a sample you write) or
  `level.recipe_for(host, &id, &RecipeInput::Single(stack))` for vanilla-style lookup.
- Count the recipes of a type that need fluids or heat before promising a machine: if the machine skips those, say so in the
  report and PLAN.md.
- Machine progress over a recipe: keep `progress`/`max` in the block entity NBT in the Java's key names.

## Spawn rules and events

| Java | Horizon hook |
|---|---|
| `MobSpawnEvent.PositionCheck` | `mob_spawn_position_check`: read `event.reason`, `event.kind` (entity type id), `event.pos`; set `*event.result = SpawnCheck::Succeed/Fail/Default` |
| `FinalizeSpawn` | the finalize-spawn hook (see api-map) |
| `PlayerSpawnPhantomsEvent` | `player_spawn_phantoms` (`event.position` is a double position) returns `Some(PhantomSpawnResult::Deny)` |
| `VillageSiegeEvent` | `village_siege`: `event.cancelled = true; return Flow::Cancel` |
| entity category (`MobCategory`) | `host.entity_type_category(id)` |

### Prove a spawn with a bot (one `.server` scenario)

A natural spawn needs a player nearby; `@bots` starts one (a headless Horizon bot that echoes the server's mod list), `@count` counts the result in a box:

```
# scenarios/spawn.server
@world normal
@difficulty hard
@gamerule doMobSpawning true
@time midnight
@bots 1 --goto 0.5,80,0.5          # waits until the server logged "joined the game"
@wait 60                           # game time to spawn in; add more for rarer mobs
@count minecraft:zombie -40 60 -40 40 100 40 >=1      # prints COUNT type=minecraft:zombie box=... n=3; fails when n < 1
@count minecraft:zombie -40 60 -40 40 100 40 =0       # =N, <=N, >=N; no check = just print the COUNT line
```

For a spawn rule you ported (a hook that blocks or allows), run the same scenario twice (rule on, rule off) and compare the `n=` values, or assert `=0` with the rule on.
A mod's own `log::info!` lines are in the output too (`[mod_<id>] ...`), so `@expect "[mod_tm] blocked zombie"` works. Chunk-generation spawns (mob packs when a chunk is generated)
are not the same path as natural spawns around a player: do not use them as the proof of a position check.

Keep "who may be blocked" decisions in `logic.rs` with an enum for the reason (`Natural`, `Spawner`, `Command`...) and a
table test for the mapping from `SpawnReason`. Natural vs intentional spawns is the usual edge case.

## Commands

```rust
fn register_commands(&self, _h: &mut dyn ServerHost, e: &mut RegisterCommandsEvent<'_>) {
    for usage in ["mymod", "mymod dump"] { e.commands.push(Command::op(usage, 2)); }
}
fn run_mod_command(&self, host: &mut dyn ServerHost, e: &mut RunModCommandEvent<'_>) -> Flow {
    match e.command.literals.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["mymod", "dump"] => { let _ = host.commands().feedback(Text::translate("mymod.dumped", vec![])); Flow::Cancel }
        _ => Flow::Continue,
    }
}
```

Arguments (numbers, positions, entities) are declared in the usage string; check the argument API in the command docs
(`host-methods.md`, `commands`) for typed ones. Use the translation keys **the code** uses and make sure the lang file has them
(the Java's own lang file may not).

## Config files

`register_configs` pushes `Config::new(modid, ConfigKind::Common|Client|Server, DEFAULT_TOML).file("modid.toml")`; parse in `config_loading`
and again in `config_reloading` (check `event.config.mod_id`). Write the parse as a pure function over text with the Java's
ranges and defaults: out-of-range or malformed value falls back **per key** to its default. Keep `DEFAULT_TOML` with the
Java's option names and comments. Typed client settings with an Options page: `register_setting`.

**Java config behaviour comes generated.** Every crate converted from code has `src/java_compat.rs`: `gson_reads_null(text)` (Gson reads an empty file as `null`, so the Java falls back to its defaults), `float_to_string(f32)` / `double_to_string(f64)` (Java's `Float.toString` / `Double.toString`, which Gson writes: `0.015`, `1.0E-4`, `100.0`), `mth_sin(f64)` / `mth_cos(f64)` (vanilla's 65536-entry `Mth.sin`/`Mth.cos` table, which `translate` maps `Mth.sin`/`Mth.cos` to: animations drift from vanilla with `f32::sin`), with tests against JVM outputs. Use them instead of rewriting them per crate; delete the file when unused.

**A client config read through `host.config_files()`** (Gson, YACL, Cloth, MidnightLib...) is read on the first `client_tick_pre`, once (a
`std::sync::Once` or a flag), not in `client_setup`: setup runs in the load phase and refuses `config_files`. `convert` generates that
`client_tick_pre` stub when a client entry point's Java reads the config folder.

**A config the main entry point reads** (`onInitialize`, a `@Mod` class: client and dedicated server; ClientSort's `clientsort-server.json`) is
read in `register`, through `cx.config_files()` (an `Option`: `None` in a wasm guest or a test without a game). `convert` generates that block
when the classes the main entry point reaches read the config folder; a mod with both kinds gets both.

**Config libraries of Fabric mods** (they recur in every mod of one author; no library port needed, a few lines each):

- **Puzzles Lib (Fuzs) TOML** (`<modid>-server.toml`, `-common`, `-client`; Forge Config API Port format): the same `register_configs` route as
  above with `ConfigKind` from the file's suffix. The file is `#comment` lines then `key = value`, sections `[a.b]` for nested `@Config` classes;
  the key is the Java field's `@Config(name = ..)`, else the field name. Parse each line and keep the default for any key that does not parse
  (the library corrects it the same way). Name Tag Upgrade: 7 booleans, `default_toml()` + `parse_config(text)` as pure functions.
- **JamLib (Jamalam) json5** (`config/<modid>.json5`, written by Jankson): no `register_configs`; read it with `host.config_files().read(&ConfigPath::new("<modid>.json5")?)`
  once (a `Mutex<Option<Config>>`), write the defaults when it is missing or unreadable (`files.write(..)`). Jankson writes `// comment` lines
  and trailing commas: strip comments outside strings and commas before `}`/`]`, then `serde_json`. Keep field names as the Java's (camelCase).
  DuskConfig (`cyclepaintings.json5`) is the same file shape.
- **Expected files from the library itself** (format check): when a config library's code does not import Minecraft (Jankson, a
  JamLib/DuskConfig/Collective config class, a plain TOML writer), run its own jar to write the file the port must read and write: a
  throwaway `Main.java` that calls the library's save on the mod's config class, compiled with `javac -cp <library jar>;<mod jar>` and run
  with `java -cp ...` (no game needed; it fails at once with `NoClassDefFoundError: net/minecraft/...` if the code does touch Minecraft, then
  fall back to the format notes above). Keep the written file out of the repository when it holds the mod's text, compare it with
  `default_toml()`/the port's output in a unit test by shape (keys, comments, order), and put a copy for scenarios in `scenarios/config/`.
- **Puzzles Lib payload names**: a Puzzles mod's play messages are `<modid>:main/<n>`, `n` counting from 0 in the order the mod registers them
  (`registerServerbound`/`registerClientbound` calls in one list). Register each with that `PayloadId` (and `.optional()`, so a vanilla client or a
  bot without the mod can still join) to stay wire-compatible with the original client.

## Particles and `animate_tick`

`BlockPart::animate_tick` (client, per random display pick) with `host.add_particle(&ParticleOptions::simple(key), pos, vel)`.
Request particle keys in `register` (`r.particle_key("minecraft:flame")`) and store them in a `OnceLock`. Use the mod's own random.
Never sample positions yourself in `client_tick_pre` (the old workaround) now that the hook exists.

## Sounds

Mod sound events go in `assets/<modid>/sounds.json` with the `.ogg` files (carried by the converter). Play with
`level.play_sound` / `play_sound_except` (server) or the client host's local sound methods; vanilla events use their ids.
A block's step/break/place sounds are the `sounds` property in its declaration (or `BlockPart::sound_type`).

## Saved world data (`SavedData`)

An `AttachmentType<T>` holds per-level, per-chunk, per-entity or per-block-entity data:

```rust
pub static SAVED: AttachmentType<Registry> = AttachmentType {
    namespace: "mymod", name: "registry", default: Registry::default,
    codec: Some(AttachmentCodec { encode, decode }),   // keep the Java's format
    copy_on_death: false, sync: false,
};
// load: in `level_load` -> SAVED.get_existing(host, Holder::Level); save: in `level_save` and when dirty
```

- Keep the in-memory copy (fast, usable from read-only hooks) and write it into the attachment from `level_save` **and** at the end
  of the tick when it changed. A plain `stop` does not call every save path; otherwise changes since the last `save-all` are lost.
- Unit test `decode(encode(x)) == x` and decode of the Java's exact layout.
- Per-player data: an attachment on the player with `copy_on_death` set as the Java does.

## Networking payloads

```rust
#[derive(PayloadCodec)] struct Toggle { id: VarInt, on: bool }
static TO_SERVER: OnceLock<ToServer<Toggle>> = OnceLock::new();
// register:
let mut p = r.payload_handlers(); let mut v = p.registrar("1");
let t = v.play_to_server_typed::<Toggle>(PayloadId("mymod:toggle".into()), |value, cx| { /* validate, then act */ Ok(()) });
let _ = TO_SERVER.set(t);
```

Send with the token (`token.send(host, &value)` client side, `ToClient::send(host, player, &value)` server side). Validate everything the
client sends (the server never trusts it). From a screen hook (`&dyn ClientHost`) use `queue_payload_to_server`. Prefer menu buttons
(`menu_button`) over a payload for "click a widget in a menu". Server -> client state for rendering usually rides block entity data or
an attachment with `sync: true` instead of a payload.

## Client rendering

- **Block entity renderer**: the Part's submit hook. `draw.push(); draw.translate(..); draw.rotate_about(axis, angle, pivot); draw.model(model_ref, ..); draw.pop();`
  Turning parts: `draw.spin(...)`; static output can be cached with `draw.keep()` until the entity's data changes, animated output redraws every frame.
  Angle formula and mesh offsets from the Java matter: port the **numbers**.
- **Partial models** (parts not in any blockstate): list ids in `standalone_models`, resolve `ModelRef`s in `model_baking_completed`.
- **Overlays in the world**: `render_level_stage` + `event.stage` (`AfterWeather` etc.), draw lines/quads with `event.draw`; a scrolling
  texture needs a `RenderPipeline::textured` (custom WGSL), otherwise use translucent colour quads.
- **HUD**: the HUD hooks with `DrawContext`; text via `draw.text`, width `draw.text_width`.
- **Player animations** (`PlayerModel.setupAnim` mixins, `model.leftArm.xRot = ..`): the `player_model_pose` hook; `translate` maps the model to its `parts: &mut PosedParts` (`model.leftArm` is `parts.get_mut(HumanoidPart::LeftArm).unwrap().pose`, a `PartPose` in texels and radians), `AbstractClientPlayer` to `PlayerRef`, `InteractionHand` to `Hand`, `HumanoidArm` to `MainHand`, `ArmPose` to `ArmPose`, `Mth.sin` to vanilla's table (`java_compat::mth_sin`). On a client only the local player is living to the host (`host.living`): read other players' hands and use ticks from the render hooks' `HumanoidRenderState` (`main_arm_left`, `use_hand`, `ticks_using_item`), which also answer `getMainArm` (no host read).
- Texture scrolling per draw: `uv_shift` (one sprite per draw). A model retextured per variant at bake time is a known gap.
- Always **look at the result**: `client` + screenshots (see the verify flow). Compiling says nothing about whether it draws.

## Moving structures (contraptions)

`level.assemble_structure_with_pivot(host, &cells, pivot)` lifts blocks (cells become air); `move_structure(host, s, delta)` sweeps with
collision (at most a block per axis, returns the fraction moved); `rotate_structure(host, s, axis, degrees)` at most 5 degrees per call
about the pivot; `land_structure` lands at the nearest quarter turn with states rotated; `disassemble_structure` lands unrotated at an
origin. Save the `StructureRef` (uuid, generation, origin) in the controller's NBT so it survives restarts. Gather the cells with a
pure BFS function (unit-testable, with a cap on block count) from "attached" rules; keep the speed/angle formula from the Java.

## Kinetic-style networks (a graph solved per game tick)

Pattern from the machine-mod port:

- Pure `Network` logic in a file with no game types: nodes = positions, edges from block orientation/kind, speed propagated with
  per-edge ratios and sign, conflict detection (two sources disagreeing), capacity vs stress sums, overstress = stopped.
- Block entities store their solved `Speed`, `Source`, `Network{Id,Stress,Capacity,Size}` in the Java's NBT names.
- Solve once per game tick (first kinetic entity to tick, or `server_tick`/`level_tick_pre`); mark dirty on `block_changed`; re-solve
  on the next tick, not recursively inside the hook.
- Drive machines (press, fan, mixer, belt) from the stored speed. Progress scales by speed over the Java's reference.
- Test: chains, loops, conflicts, overstress, reversal, all as unit tests with synthetic graphs; then one `server` script that builds the
  chain with `setblock` and `data merge block` and dumps the data.

## Convention (`c:`) tags

Horizon has the NeoForge `c:` tags built in (about 430). Do **not** hand-write `data/c/tags/...` for tags the recipes use, and treat a log line
about an unresolved `#c:` tag as: the tag name is not one of the built-in set (typo, a mod-specific tag, or a newer name); check the list in
Horizon (`data/c` of the built-in pack) and the mod's own `data/c/tags` carried by the converter. Mod-owned tags
(`create:...`) are carried; read them in code with `host.block_in_tag` / `host.fluid_in_tag` / item tag lookup.
