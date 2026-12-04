**First lookup for ANY signature: `horizon-mod-porter api <query>`** (`api animate_tick`, `api BlockPart::use_on`, `api LevelRef`,
`api Compound`, `api addHitEffects`). It reads the CURRENT Horizon checkout (`HORIZON_SRC` or `../horizon-src`) and prints the doc
comment, `file:line` and the exact signature (the compiled `mod_api_generated.rs`, with the event structs, when it is newer than the
sources). The tables below are generated from the pinned rev named at the top and can lag a newer checkout; `api` cannot.
Without the tool: `grep -rn "fn <name>" <horizon-src>/crates/horizon-mod-vocab/src` finds a declaration, and
`ls -t <horizon-src>/target/debug/build/horizon-mod-vocab/*/out/mod_api_generated.rs | head -1` is the exact trait the mod implements.

Renames to know (26.x): game rules are snake case (`doMobSpawning` is `spawn_mobs`, `doDaylightCycle` is `advance_time`,
`doWeatherCycle` is `advance_weather`); `Direction` has no `name()`; `Compound` keys are `JavaString`; a block declaration's `sounds`
is the id of a block whose sound type is used (`"minecraft:oak_planks"`), not a sound-type name.

Everything here was used by a real port (Torchmaster, a Create slice). Names are the `mod_api` names; the shape of the
call is shown with a generic example. If a name does not compile, `grep -rn "fn <name>" <horizon-src>/crates/horizon-mod-vocab/src`
(or look it up in [host-methods.md](host-methods.md)). In every hook the `host` argument is a `ServerHost` (server, can write),
a `ClientHost` (client) or a `HostSide` enum for hooks that run on both (`let HostSide::Server(host) = host else { return .. }`).

### Levels, blocks, block entities

| Java idea | Horizon |
|---|---|
| `level.getBlockState(pos)` | `let level = host.level(host.dimension())?;` then `level.block_state(host, [x, y, z])` (an `Option`: `None` when unloaded). `state.block()` is a `BlockKey`; compare with the keys from `content::Keys` |
| `level.isLoaded(pos)` / `hasChunkAt` | `level.is_loaded(host, pos)` |
| `state.is(Blocks.X)` / `state.is(tag)` | `host.block_key("minecraft:x")` once, compare keys; tags: `host.block_in_tag(id, "namespace:tag")` (convention tags are `c:...`) |
| `state.getValue(PROP)` / `setValue` | the state is a compact id: read with `host.block_states()` helpers; build one with `level.block_state_id("ns:block[facing=up]")` (a string with properties) or `host.block_state_default(key)` |
| `level.setBlock(pos, state, flags)` | `level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS \| BlockUpdateFlags::CLIENTS)` (`Result<bool>`) |
| `level.removeBlock` / `destroyBlock(pos, drop)` | `level.remove_block(host, pos, false)` / `level.destroy_block(host, pos, drop)` |
| `level.sendBlockUpdated` | `level.send_block_updated(host, pos)` (needed after changing block entity data a client renders) |
| `level.getBlockEntity(pos)` | `host.block_entity(level, pos)` gives a handle; `be.data(host)` reads its saved compound, `be.merge...` writes (see the cookbook). Inside that block entity's own tick use `event.entity` instead (see pitfalls) |
| `BlockEntityType.Builder` + registration | `r.block_entity_type("name").blocks(&["ns:block"]).build()` in `register`, then `r.block_entity_part(&kind, MyPart)` |
| `BlockEntity.saveAdditional/loadAdditional` | a compound `event.entity.nbt` in `block_entity_tick`/`BlockEntityPart` hooks: read and write NBT keys yourself, keep the Java's key names so saves migrate |
| `ServerTickingBlockEntity` / `getTicker` | `BlockEntityPart::block_entity_ticks` (set `event.ticks = true`) and `block_entity_tick` |
| `level.getHeight` / min build height | `level.height(host)` gives `(min_y, height)`; `host.surface_heights(dimension, &[(x, z)], Heightmap::WorldSurface)` |
| `level.getBrightness(LightLayer, pos)` | `level.brightness(host, LightLayer::Block, pos)` |
| `ClipContext` ray | `level.clip(host, from, to, ClipBlock::Collider, ClipFluid::Any)` (`ClipFluid::None/SourceOnly/Any/Water`) |
| `level.getGameTime()` | `level.game_time(host)` |
| `level.getRandom()` | `level.with_random(host, \|r\| r.next_int_bound(n))` or the mod's own RNG; the game's random is not given to hooks that have none |
| `level.getFluidState(pos)` | `level.fluid_state(host, pos)` gives a `FluidKey`; `host.fluid_key("minecraft:water")` to compare, `host.fluid_in_tag(id, tag)` |
| `level.getBlockCollisions` / shape | `level.block_shape(...)`, `level.collision_boxes(...)` |
| `level.getEntities(area)` | `level.entities_in(host, min, max)` |
| `level.playSound(player, ...)` | `level.play_sound(...)`; excluding one player (`playSound(except, ..)`): `level.play_sound_except(host, uuid, "ns:sound", pos, SoundSource::Blocks, volume, pitch)` |
| `level.addFreshEntity(ItemEntity)` | `level.spawn_item(...)`, `level.spawn_item_with_motion(...)` |
| `level.addParticle` | client only: `host.add_particle(&ParticleOptions::simple(key), pos, velocity)`; get the key in `register` with `r.particle_key("minecraft:smoke")` |
| `ResourceKey<Level>` / dimension name | `host.dimension()` is the name (`"minecraft:overworld"`); events that carry a `LevelDimension` have `.key().id()` for custom ones |
| `Level.isClientSide` | which `HostSide` variant (or hook side) you are in |

### Items, players, entities

| Java | Horizon |
|---|---|
| `Item.use` / `useOn` / `appendHoverText` | `ItemPart` (`use_item`, `use_on`, `tooltip`), attached with `r.item_part(item_key, Part)` |
| `Block.useWithoutItem` / `useItemOn` | `BlockPart::use_without_item` / the item-on-block variant; return `Some(InteractionResult::Success)` |
| `BaseEntityBlock` menu opening (`openMenu`) | `r.block_container(&block, ModContainer { slots, menu: Some("ns:menu"), ..Default::default() })`; the block's template must itself open a menu (see pitfalls) |
| `ItemStack` fields, `getCount`, `shrink` | `ItemStack` value type; stack data components are read through its accessors; a click handler holds `&ItemStack` (read-only), replace with `set_hand_item` |
| `player.getInventory().add` / `give` | `player.give_stack(host, stack)`; counting/taking: the `ENTITY_ITEMS` capability |
| `player.isCreative()`, exhaustion | `player.is_creative(host)`, `player.add_exhaustion(host, n)` |
| `Entity.position/getDeltaMovement/setDeltaMovement/discard/teleport` | `host.living(..)`, `host.item_entity(..)`, `host.player(uuid)`; handles `position()`, `velocity()`, `set_velocity`, `push`, `discard`, `teleport_to` |
| `entity.hurt(source, amount)` | the host's damage methods in [host-methods.md](host-methods.md) (`living` area) |
| `EntityType.getCategory` | `host.entity_type_category(id)` |
| `item.getMaxStackSize()` | `ItemStack::max_count` if present in your Horizon rev, else a gap |
| Capability lookup `IItemHandler` | `level.capability(...)` / `r.block_entity_capability(&mod_api::ITEMS, &kind, \|host, at\| ...)` to answer it; handlers are `ITEMS`, `FLUIDS`, `ENERGY`, `ENTITY_ITEMS`... |

### Networking, commands, config, saved data

| Java | Horizon |
|---|---|
| `RegisterPayloadHandlersEvent`, custom payload | `#[derive(PayloadCodec)]` struct, `r.payload_handlers().registrar("1").play_to_server_typed::<T>(id, handler)` / `play_to_client_typed`; keep the returned token to send (cookbook: networking) |
| `Commands.literal(...)` tree | `register_commands` pushes `Command::op("mymod sub", 2)` usages; `run_mod_command` matches `event.command.literals`; answer with `host.commands().feedback(Text::translate(key, vec![]))` |
| `ModConfigSpec` | `register_configs` pushes `Config::new(modid, ConfigKind::Common, DEFAULT_TOML).file("name.toml")`; parse the text in `config_loading` and `config_reloading` |
| `SavedData` | an `AttachmentType<T>` on `Holder::Level` (or an entity, chunk, block entity): `T::get_existing(host, holder)`, `SAVED.set(host, holder, value)`; save from `level_save` or when it changes |
| `LOGGER.info` | server console: `host.messages().console_log("modid", ConsoleLevel::Info, line)`; `eprintln!` otherwise |
| `I18n` / `Component.translatable` | `Text::translate(key, args)`, `Text::literal(s)`. Tooltip lines of `TooltipEvent` are `(Text, colour)` |
| Registries (`DeferredRegister`) | content data files under `data/<modid>/horizon/{block,item,menu,creative_tab,...}/` plus keys requested in `register` (`content::Keys::request(r)`); the converter wrote them |
| Recipe type/serializer | `r.register_recipe_type(id)`, `r.register_raw_recipe_serializer(id, id)`; read the recipes yourself with `host.recipes_of_type(id)` / `level.recipe_for(host, &id, &RecipeInput::Single(stack))` |

### Client drawing

| Java | Horizon |
|---|---|
| `BlockEntityRenderer` | `BlockEntityPart` submit hook (`BlockEntitySubmitEvent`): `draw.model(..)`, `draw.push/pop`, `draw.translate`, `draw.rotate_about`, `draw.spin`, `draw.item`, `draw.keep()` (cache drawing until data changes) |
| Partial models (`AllPartialModels`-style) | `standalone_models` hook lists model ids; resolve the `ModelRef`s in `model_baking_completed` with `host.render_assets().model(&id)` |
| `RenderLevelStageEvent` overlay | `render_level_stage` (check `event.stage`), draw with `event.draw`: `lines`, `quads`, `fill` |
| `GuiGraphics`, `Screen.render` | `DrawContext::fill/text/item_stack/gui_nine_slice`, widgets in `mod_api::client::widgets::Widgets` (button, checkbox, slider, text field) |
| Menu + `Screen` of a block | `BlockEntityPart::screen`, `screen_draw`, `screen_click`, `screen_tooltip` and `menu_button` for the click; a menu without a block: `MenuPart::menu_button_clicked` |
| `Minecraft.setScreen` for a client screen | `host.mod_screen_open("modid")`, `mod_screen_close`, `mod_screen_set_pauses("modid", true)` |
| `Block.animateTick` | `BlockPart::animate_tick` |
