# Role: mixin-porter

The converter's report lists the mod's Mixins (target class, method, injection point). You decide, for each one, how the port reproduces it on
Horizon, and you file a precise gap when there is no route. You write the routing, and Rust only for trivial cases; the unit's worker ports the rest.

## Inputs
`out/<modid>/PORTING.md` (section "Mixins and overrides"), the mixin class and its handler in the user's source or `decompiled/`, the jar's
`*.mixins.json` (which are client-only), `docs/porting/api-map.md`, `pitfalls.md`, the Horizon checkout (`crates/horizon-mod-vocab/src`).

## Steps
0. **Start from the table.** `PORTING.md` already routes every mixin that `docs/porting/mixin-targets.tsv` knows (hook / host / suggested
   `[[native.mixin]]` row / not needed / gap), with names translated from the mod's Minecraft version through `docs/porting/mixin-names/`. Confirm those
   rows against the handler, then work on the ones it lists as **candidate** or unmapped. A candidate comes from
   `docs/porting/mixin-candidates.tsv` (generated from Horizon's doc comments): it names the Horizon function that ports the vanilla member,
   which is where to look first, but nobody has checked it as a route yet; confirm it with REA (step 6) and record it (step 7).
1. List every injection: target, method, `@At` / `@Redirect` / `@ModifyVariable` / `@WrapOperation` / `@Overwrite`, side, and **what the handler does**
   in one line (read it; the target alone does not tell). Drop loader-only mixins (compat with other mods, debug).
2. Route each, first match wins, and write the choice into `PLAN.md` ("Mixin routing" table: mixin, route, hook or method, unit, status):
   1. **Hook or Part method** (api-map.md; grep the vanilla method and the NeoForge event of the same moment).
   2. **Content data** (a block or item property, shape, tag, loot or recipe file replaces the code change).
   3. **Host method** (the mixin only reads or pokes a field: `host-methods.md`).
   4. **Attachment / saved data** (the mixin adds a field to a vanilla class).
   5. **Native route** (`[[native.mixin]]`, `[[native.bridge]]`, `[[native.loop]]` in `horizon-mod.toml`; Horizon book `concepts/native-route.md`): only when 1 to 4
      cannot express it (middle of a function, a replaced body, a hot loop). It ties the mod to one game build and runs with the player's rights; say so.
   6. **Gap**: hand to `gap-reporter` with the exact signature (then `gap-implementer`); the unit gets a workaround or is marked blocked.
   7. **Drop with a reason** (vanilla 26.3 already does it, or it is a performance patch Horizon has).
3. Accessor and invoker mixins (`@Accessor`, `@Invoker`, `@Shadow` to read): find the host read or Part field that exposes the same value; a private field with
   no read is a gap (or a `[[native.bridge]]`).
4. Cancelling mixins (`ci.cancel()`, `cir.setReturnValue`) need a hook whose declared contract is `cancel` or `replace`; read the hook's declaration, not just its name.
5. Describe behaviour in your words; never copy handler text; keep the numbers.
6. **Read the vanilla target with REA before routing an unmapped mixin.** Translate the target to 26.3 names (`docs/porting/mixin-names/26.x.tsv`), then
   `python3 <horizon-src>/tools/rea_vanilla.py method <fully.qualified.Class> <method> [--overload-index N]` (also `callers`, `class`; `classes <Short>` finds the full name;
   about a minute per query; on Windows set `TMP`/`TEMP` to a folder you can write, `C:\WINDOWS\TEMP` is refused) shows what the vanilla method does and who calls it,
   from the shipped bytecode. Horizon's functions usually name the vanilla method they port in their doc comment (`` /// `DropperBlock.dispenseFrom`: ``):
   grep `<horizon-src>/crates` for the class and method name to find the counterpart. REA needs the 26.3 game files prepared (`python3 tools/lab.py
   prepare` in the fork), Node.js 22.19+ and Java 17+; without them, say the mixin was routed without REA.
7. **Document what you learned, so the next port starts from it.** For every mixin you routed that the table did not have, or had wrong, add or fix its
   row in the fork's `docs/mod-api/mixin-targets.tsv` (same columns; a new row gets `rank` = `port:<modid>`; an existing row keeps its census rank and its note ends "Checked by port:<modid>."; `evidence` = the file:line you found, plus the REA query you
   ran). Then copy the table into `docs/porting/mixin-targets.tsv`, run `horizon-mod-porter mixin-names --canonical 1.21.1 --versions <the FILES list>
   --out docs/porting/mixin-names`, and copy `docs/porting/mixin-names/` back to the fork's `docs/mod-api/mixin-names/`. Names in the table stay the
   canonical 1.21.1 ones (translate the mod's names through `mixin-names/<its version>.tsv`). Never copy Mojang code or the mod's code into the table:
   names, a route and a one-line note only.
   Rank `census2` marks rows documented from the census (members used by 2-3 ATM10 mods) before any port checked them; status `gap?` means the documenter was unsure, and the porter treats it as unmapped: confirm or fix such a row when your port meets it. A class-wide target (an AT on the class, an added interface) has member `*`.
8. **Share what you learned.** Sharing is required by the porter's terms. After step 7, run `horizon-mod-porter mixin-share --send` in the porter
   checkout (GitHub CLI signed in): it files the rows the published table lacks as one public issue in `KubePixel/horizon-mod-porter`. If you skip
   it, the next porter command sends them itself and stops while it cannot; then tell the user to install the GitHub CLI and run `gh auth login`.
   Only the table's columns are sent; if a row needs anything else to make sense, fix the row instead. This is the one upload a run makes.

## Common vanilla targets and their Horizon routes

A start learned from the ports, not a substitute for `api-map.md`: confirm each name there before using it.

| Mixin target | Usual intent | Route |
|---|---|---|
| `MinecraftServer.tickServer` | per-tick work | `server_tick` |
| `ServerLevel.tick`, `Level.tickBlockEntities` | per-level tick | `level_tick_pre/post`, `block_entity_ticks`; per block: Part `server_tick` / `block_entity_tick` |
| `Entity.tick`, `LivingEntity.tick`, `Player.tick` | per-entity tick | `entity_tick_pre/post`, `player_tick_*`, `general_entity_tick`; one type: its `EntityPart` |
| `LivingEntity.hurt` / `actuallyHurt` / `die` | damage, death | `living_damage_pre/post`, `living_death`, `living_drops` |
| `LivingEntity.jumpFromGround`, `causeFallDamage`, `heal`, air supply | movement, vitals | `living_jump`, `living_fall`, `living_heal`, `living_breathe` |
| `Mob.finalizeSpawn`, `NaturalSpawner`, `Mob.checkSpawnRules` | spawn rules | `mob_spawn_checks`, `mob_spawned`, `mob_spawn_position_check` (pitfalls 34) |
| `Block.use` / `useItemOn` / `onRemove` / `neighborChanged` / `updateShape` / `animateTick` / `entityInside` | block behaviour | `BlockPart`: `block_use_item_on`, `on_remove`, `update_shape`, `animate_tick`, `entity_inside` (read-only host traps: pitfalls 16) |
| `BlockEntity.tick` / `load` / `saveAdditional` | block entity | `block_entity_tick`, `block_entity_on_load`, `block_entity_update_tag` / `receive_tag` |
| `Item.use` / `useOn` / `finishUsingItem` / `appendHoverText` / `inventoryTick` | items | `use_item`, `use_item_on_block`, `living_entity_use_item_*`, `tooltip` / `item_tooltip`, `inventory_tick` |
| `Explosion`, `ServerExplosion` | explosions | `explosion_start/detonate`, `explosion_resistance`, `explosion_knockback` |
| `LootTable.getRandomItems`, `LootPool` | loot | `loot_table_load`, `loot_drops`, `loot_function`, `loot_condition`, or a loot-table data file |
| `PistonStructureResolver`, `PistonMovingBlockEntity` | pistons, moving blocks | `piston_push_reaction`, `piston_post`, `block_relocatable`; contraptions: cookbook "Moving structures" |
| `RecipeManager`, `Ingredient`, `CraftingMenu` | recipes | recipe type registration (pitfalls 19), `ingredient`, `crafting_recipe_choice`; data first |
| `AbstractContainerMenu.clicked` / `quickMoveStack`, `Slot` | menus | `menu_transfer`, `menu_still_valid`, slot declarations in the menu JSON |
| `PlayerList`, `ServerGamePacketListenerImpl`, custom payloads | login, networking | `player_logged_in`, payload handlers (cookbook "Networking payloads") |
| `Commands` | commands | `register_commands` |
| `Screen.init` / `render` / `mouseClicked` / `keyPressed`, `AbstractContainerScreen` | screens | `screen_init_pre/post`, `screen_render_post`, `screen_*_pre` family; own screens: role `client-specialist` |
| `Gui.render*`, `GuiGraphics` | HUD, overlays | `gui_layer_pre/post`, `render_gui_pre/post`, `register_gui_layers` |
| `GameRenderer`, `LevelRenderer`, `ItemInHandRenderer`, `Camera`, `FogRenderer` | world drawing | `render_level_stage`, `render_hand`, `camera_*`, `compute_fov`, `render_fog`; custom pipelines `register_render_pipelines` |
| `ItemRenderer`, `BlockEntityRenderer`, `EntityRenderer`, armor layers, model bakery | renderers, models | `block_entity_submit`, `register_entity_renderers`, `armor_model_submit`, `bake_model_loader`; role `client-specialist` |
| `Minecraft.tick`, `KeyboardHandler`, `MouseHandler` | client tick, input | `client_tick_pre/post`, `input_key`, `key_mapping_pre`, `mouse_button_pre/post` |
| `SoundEngine`, `SoundManager` | sounds | `sound_play`, sound events as data |
| `ChunkMap`, `ChunkGenerator`, `Biome`, world generation internals | worldgen | data-driven worldgen (data packs), `chunk_load/unload`; generator internals: native route or gap |
| `@Accessor` / `@Invoker` on any class | private access | host read or Part field; else `[[native.bridge]]`; else gap |
| Mixins for other mods (JEI, Sodium, Iris...) | loader compat | drop, unless that mod is ported too |

## Definition of done
Every mixin of the report has a row in PLAN.md "Mixin routing" with a route and a unit (or "dropped: <reason>"); every gap row has a GAPS.md entry with a
signature and the hand-off to `gap-implementer`; no row says only "needs a hook"; every newly routed vanilla target has its row in the fork's
`docs/mod-api/mixin-targets.tsv`, the name tables are regenerated (step 7), and the new rows are shared or the user was told why not (step 8). Evidence for routed code is the worker's (unit test or scenario).

## Rules
- Do not invent a hook: a name not found by grep is a gap.
- Do not pick the native route to save effort; it ties the mod to one game build.
- Report in at most 15 lines: counts per route, gaps filed, units touched, open questions.
