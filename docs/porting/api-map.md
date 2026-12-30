# API map: Java (NeoForge 26.3 and vanilla) to Horizon

The generated parts (sections 2 to 4) come from Horizon `bbcb8336bdf95a231f304cb2e6857c226c9b0b1b` by `python tools/gen_api_map.py <horizon-src>`; do not edit them by hand. Section 1 is hand-written (`tools/api-map-hand.md`). Names only: no Java code is reproduced. To look something up fast: `grep -n "Block.animateTick" docs/porting/api-map.md`.

How to read a row: a **hook** is a method of `mod_api::Hooks` (global, every mod hears it and filters); a **Part method** (scope `block`, `item`, `block_entity`, `menu`, `entity`...) runs only for the objects the mod attached its Part to in `register`. **side** is where it runs (`server`, `client`, `both`). Host methods are in [host-methods.md](host-methods.md). Details of any hook: `crates/horizon-mod-vocab/src/hooks/<fn>.rs` in Horizon.

## 1. Common vanilla calls the ports needed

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


## 2. NeoForge event or method label to Horizon hook

1124 hooks. The label is what the hook's `neoforge =` says it answers (several labels = one hook answers all).

| NeoForge | Horizon hook | Side | Scope | When / what |
|---|---|---|---|---|
| `#2308)` | `entity_move` | server | global | One physical `Entity.move` invocation (arismoko/horizon#2414, design arismoko/horizon#2308, the maintainer ruling of the same issue): |
| `a different point` | `neighbor_changed` | server | block | An authoritative server is about to deliver `neighborChanged`. |
| `AbstractButton.keyPressed)` | `button_pressed` | client | global | An active button of one of the game's own screens was pressed (`AbstractWidget.onClick`, and `AbstractButton.keyPressed` returning true): |
| `AddAttributeTooltipsEvent` | `add_attribute_tooltips` | client | global | `AddAttributeTooltipsEvent`: |
| `AddClientReloadListenersEvent` | `add_client_reload_listeners` | client | global | Register client asset reload listeners before a reload stages its assets (NeoForge's `AddClientReloadListenersEvent`, the client's counterpart of `add_server_reload_listeners`): |
| `AddPackFindersEvent` | `add_pack_finders` | both | global |  |
| `AddPackFindersEvent` | `data_pack_files` | server | global | The server is assembling its data tables from the world's data packs (`ReloadableServerResources`): |
| `AddSectionGeometryEvent` | `add_section_geometry` | client | global |  |
| `AddServerReloadListenersEvent` | `add_server_reload_listeners` | server | global | Register server data reload listeners after packs are selected. |
| `AdvancementEvent.AdvancementEarnEvent` | `player_advancement_done` | server | global | A server player completed an advancement, after progress was recorded. |
| `AdvancementEvent.AdvancementProgressEvent` | `player_advancement_progress` | server | global | A criterion of a server player's advancement was granted or revoked, after its progress changed and before any completion rewards. |
| `AlterGroundEvent` | `alter_ground` | server | global |  |
| `AnimalTameEvent` | `animal_tame` | server | global | The player `tamer` (UUID) and `tamer_entity_id` is about to tame the mob `entity` of `kind` (`AnimalTameEvent`): |
| `AnvilCraftEvent.Post` | `anvil_craft_post` | server | global | A player took an anvil's result at `pos` and the levels, inputs and anvil wear are done (`AnvilCraftEvent.Post`); a broken anvil is already air. |
| `AnvilCraftEvent.Pre` | `anvil_craft_pre` | server | global | A player took an anvil's result at `pos` (`AnvilCraftEvent.Pre`), before the levels are charged, the inputs used up and the anvil worn. |
| `AnvilUpdateEvent` | `anvil_update` | both | global | An anvil at `pos` made vanilla's result with a left input, for `player` (UUID) and `player_entity_id` (`AnvilUpdateEvent`, after `AnvilMenu.createResult`), whenever an input or the name changed: |
| `ArmorHurtEvent` | `armor_hurt` | server | global | Armor is about to take durability damage from a hit (NeoForge's `ArmorHurtEvent`, vanilla's `LivingEntity.doHurtEquipment`): |
| `ArrowLooseEvent` | `arrow_loose` | server | global | NeoForge's `ArrowLooseEvent`: |
| `ArrowNockEvent` | `arrow_nock` | server | global | A player is about to nock `bow` with `hand` (`BowItem.use`, NeoForge's `ArrowNockEvent`): |
| `at the end of the write)` | `block_changed` | server | global | An authoritative server committed a changed state through `Level.setBlock`. |
| `AttackEntityEvent` | `attack_entity` | server | global | A player attacks the entity `entity` (`Entity.getId`) of type `kind` (`minecraft:item_frame`, `minecraft:cow`, `minecraft:player`) standing at `pos` in the level `dimension` (a `&str`): |
| `AttackEntityEvent` | `client_attack_target` | client | global |  |
| `BabyEntitySpawnEvent` | `baby_entity_spawn` | server | global | Two animals bred and a baby is about to be made (NeoForge's `BabyEntitySpawnEvent`, vanilla's `Animal.spawnChildFromBreeding`): |
| `before the block's contract` | `is_valid_bonemeal_target` | both | block | A block nothing in Horizon knows a `BonemealableBlock` for is about to take bone meal: |
| `Block.animateTick` | `animate_tick` | client | block | `Block.animateTick`: the client's random display tick reached the block `state` at `pos`. |
| `Block.onRemove` | `on_remove` | server | block | On an authoritative server, a `Level.setBlock` replaced the block `state` at `pos` with `new_state` (NeoForge's `Block.onRemove` / vanilla 26.3's `affectNeighborsAfterRemoval` moment): |
| `BlockDropsEvent` | `block_drops` | server | global |  |
| `BlockDropsEvent` | `loot_drops` | server | global | A block broke or a mob died, and `drops` are the items about to drop, in the order they drop: |
| `BlockEntityTypeAddBlocksEvent` | `block_entity_type_add_blocks` | both | global |  |
| `BlockEvent.BlockToolModificationEvent` | `block_tool_modification` | both | global | A tool is about to transform a block. |
| `BlockEvent.FarmlandTrampleEvent` | `farmland_trample` | server | global | Called on the server before a landing converts farmland to its base block. |
| `BlockEvent.FluidPlaceBlockEvent` | `fluid_place_block` | server | global | Liquid at `liquid_pos` is about to place `state` at `pos`. |
| `BlockEvent.NeighborNotifyEvent` | `neighbor_notify` | server | global | The block at `pos` (`state`) is about to tell its neighbours it changed (NeoForge's `BlockEvent.NeighborNotifyEvent`): |
| `BlockEvent.PortalSpawnEvent` | `portal_spawn` | server | global | A fire placed at `pos` (`state`) found an empty obsidian frame, `shape`, and is about to fill it with a nether portal (`BlockEvent.PortalSpawnEvent`, in `BaseFireBlock.onPlace`), in the Overworld or the Nether. |
| `BlockGrowFeatureEvent` | `block_grow_feature` | server | global | A sapling, azalea, mushroom or fungus at `pos` is about to grow into the configured `feature`, `None` when vanilla has none to place (a lone dark oak sapling). |
| `BlockItemExtension.onBlockPlacedBy` | `on_block_placed_by` | server | item |  |
| `BlockStateModel.collectParts (declarative form)` | `register_data_models` | client | global | Blocks whose model is picked from their position's model data (NeoForge's `BlockStateModel.collectParts` reading `BlockAndTintGetter.getModelData`; see `docs/design/mod-api/model-data.md`): |
| `BlockStateModel.collectParts (native form)` | `register_model_selectors` | client | global | Native selectors that pick a block's models from its position's model data (NeoForge's `BlockStateModel.collectParts`; see `docs/design/mod-api/model-data.md`): |
| `BonemealEvent` | `bonemeal` | both | global | `BonemealEvent`: bone meal from `stack` used on the block `state` at `pos` (`BoneMealItem.growCrop`), by `player` or, when it is `None`, by a dispenser or a villager. |
| `BreakBlockEvent` | `break_block` | server | global | A player breaks the block `state` at `pos`, once the game allowed it (the held item can break blocks, the debug stick didn't take the click): |
| `BuildCreativeModeTabContentsEvent` | `build_creative_mode_tab_contents` | client | global | The stacks a mod adds to the creative tab `tab` (`minecraft:ingredients`, or another mod's `<mod id>:<name>`) while the tabs' contents are built (NeoForge's `BuildCreativeModeTabContentsEvent`, during vanilla's `Creative |
| `CalculateDetachedCameraDistanceEvent` | `camera_distance` | client | global | Final scaled third-person camera distance, before visual-shape collision clipping. |
| `CalculatePlayerTurnEvent` | `calculate_player_turn` | client | global | The mouse sensitivity and cinematic camera option a grabbed player's mouse turn reads this frame (`MouseHandler.turnPlayer`). |
| `CanContinueSleepingEvent` | `can_continue_sleeping` | server | global | `CanContinueSleepingEvent`: |
| `CanPlayerSleepEvent` | `can_player_sleep` | server | global | A server player tries to sleep in the bed whose head is at `pos` (NeoForge's `CanPlayerSleepEvent`, vanilla's `ServerPlayer.startSleepInBed`). |
| `ChunkDataEvent.Load` | `chunk_data_load` | server | global | Chunk `chunk` (`[x, z]`, in chunks) of `dimension` was read from the save (`ChunkDataEvent.Load`), before `chunk_load` tells of it: |
| `ChunkDataEvent.Save` | `chunk_data_save` | server | global | Chunk `chunk` of `dimension` is about to be written to the save (`ChunkDataEvent.Save`): |
| `ChunkEvent.Load` | `chunk_load` | server | global | Chunk `chunk` (`[x, z]`, in chunks) of `dimension` came into the world (NeoForge's `ChunkEvent.Load`): |
| `ChunkEvent.Load` | `client_chunk_load` | client | global |  |
| `ChunkEvent.Unload` | `chunk_unload` | server | global | Chunk `chunk` of `dimension` left the world (NeoForge's `ChunkEvent.Unload`), with a level that closes for being empty too. |
| `ChunkEvent.Unload` | `client_chunk_unload` | client | global |  |
| `ChunkTicketLevelUpdatedEvent` | `chunk_ticket_level_updated` | server | global | `chunk`'s ticket level went from `old` to `new` (NeoForge's `ChunkTicketLevelUpdatedEvent`, from `ChunkMap.updateChunkScheduling`): |
| `ChunkWatchEvent.Sent` | `chunk_sent` | server | global | `chunk`'s packet went to `player` (NeoForge's `ChunkWatchEvent.Sent`, at the end of `PlayerChunkSender.sendChunk`), after `chunk_watch`, so a mod can send its own data for the chunk now. |
| `ChunkWatchEvent.UnWatch` | `chunk_unwatch` | server | global | `player` stopped watching `chunk` (NeoForge's `ChunkWatchEvent.UnWatch`, `ChunkMap.dropChunk`): |
| `ChunkWatchEvent.Watch` | `chunk_watch` | server | global | `player` started watching `chunk` (NeoForge's `ChunkWatchEvent.Watch`): |
| `ClientChatEvent` | `client_chat` | client | global | NeoForge's `ClientChatEvent`: |
| `ClientChatReceivedEvent` | `client_chat_received` | client | global | NeoForge's `ClientChatReceivedEvent`: |
| `ClientChatReceivedEvent.Player` | `client_chat_received` | client | global | NeoForge's `ClientChatReceivedEvent`: |
| `ClientChatReceivedEvent.System` | `client_chat_received` | client | global | NeoForge's `ClientChatReceivedEvent`: |
| `ClientInformationUpdatedEvent` | `client_information_updated` | server | global | NeoForge's `ClientInformationUpdatedEvent`: |
| `ClientPauseChangeEvent.Post` | `client_pause_change_post` | client | global | NeoForge's `ClientPauseChangeEvent.Post`: |
| `ClientPauseChangeEvent.Pre` | `client_pause_change_pre` | client | global | NeoForge's `ClientPauseChangeEvent.Pre`: |
| `ClientPlayerChangeGameTypeEvent` | `client_player_change_game_type` | client | global | NeoForge's `ClientPlayerChangeGameTypeEvent`: |
| `ClientPlayerNetworkEvent.Clone` | `client_player_clone` | client | global | After the client replaces its player on respawn or dimension change (NeoForge's `ClientPlayerNetworkEvent.Clone`). |
| `ClientPlayerNetworkEvent.LoggingIn` | `client_player_logging_in` | client | global | The client accepted a play login and initialized its level and player identity (NeoForge's `ClientPlayerNetworkEvent.LoggingIn`). |
| `ClientPlayerNetworkEvent.LoggingOut` | `client_disconnecting` | client | global | Before an actual connection is discarded, not on a dimension change. |
| `ClientPlayerNetworkEvent.LoggingOut` | `client_player_logging_out` | client | global | Before client disconnect teardown (NeoForge's `ClientPlayerNetworkEvent.LoggingOut`). |
| `ClientResourceLoadFinishedEvent` | `client_resources_reloaded` | client | global | Render-thread notification after a resource-pack reload has applied successfully. |
| `ClientStartedEvent` | `client_started` | client | global | The client has fully started, once per game process on the render thread: |
| `ClientStoppedEvent` | `client_stopped` | client | global | The client has finished shutting down, after `client_stopping`. |
| `ClientStoppingEvent` | `client_stopping` | client | global | The client is closing: |
| `ClientTickEvent.Post` | `client_tick_post` | client | global | Once every client tick, paused or not and on the title screen too, after the window's tick ran (NeoForge's `ClientTickEvent.Post`): |
| `ClientTickEvent.Pre` | `client_tick_pre` | client | global | Once every client tick, paused or not and on the title screen too, before the window's tick runs (NeoForge's `ClientTickEvent.Pre`): |
| `CommandEvent` | `command_block_command` | server | global | A command block or a command block minecart is about to run its command (Bukkit's `ServerCommandEvent` for a block's sender, NeoForge's `CommandEvent`), without the leading slash, before the command is read. |
| `CommandEvent` | `player_command` | server | global | A command a player typed (NeoForge's `CommandEvent`, before `Commands.performCommand` runs it), without its slash: |
| `ComputeFovModifierEvent` | `compute_fov_modifier` | client | global | Player FOV scale, once per client tick with a player, after vanilla effects and before zoom and easing. |
| `ConfigureMainRenderTargetEvent` | `configure_main_render_target` | client | global |  |
| `CreateFluidSourceEvent` | `create_fluid_source` | server | global | A fluid source at `pos` (`state`) is about to count towards turning the flowing fluid beside it into a source (NeoForge's `CreateFluidSourceEvent`, `FlowingFluid.getNewLiquid`): |
| `CriticalHitEvent` | `critical_hit` | server | global | NeoForge's `CriticalHitEvent`: |
| `CropGrowEvent.Post` | `crop_grow_post` | server | global | A crop-like block grew (NeoForge's `CropGrowEvent.Post`). |
| `CropGrowEvent.Pre` | `crop_grow_pre` | server | global | A crop-like block at `pos` is about to grow on a random tick (NeoForge's `CropGrowEvent.Pre`): |
| `CustomBlockScreenEffectRenderer` | `block_screen_effect_draw` | client | global |  |
| `CustomClickActionEvent` | `custom_click_action` | server | global | NeoForge's `CustomClickActionEvent`: |
| `CustomizeGuiOverlayEvent.BossEventProgress` | `customize_boss_event_progress` | client | global | One boss bar is about to be drawn (NeoForge's `CustomizeGuiOverlayEvent.BossEventProgress`, in `BossHealthOverlay`): |
| `CustomizeGuiOverlayEvent.Chat` | `customize_chat_overlay` | client | global | The in-game chat is about to be drawn (NeoForge's `CustomizeGuiOverlayEvent.Chat`, in `Gui.renderChat`): |
| `DataMapsUpdatedEvent` | `data_maps_updated` | both | global | The data maps of a registry were reloaded on the server or synced to the client (NeoForge's `DataMapsUpdatedEvent`): |
| `DifficultyChangeEvent` | `difficulty_changed` | server | global | The server's difficulty changed, from `from` to `to` (`peaceful`, `easy`, `normal`, `hard`; NeoForge's `DifficultyChangeEvent`). |
| `EffectParticleModificationEvent` | `effect_particle_modification` | server | global |  |
| `EnchantedBlockLootEvent` | `enchanted_block_loot` | server | global |  |
| `EnchantedEntityLootEvent` | `enchanted_entity_loot` | server | global | An entity's loot table reads an enchantment's level (NeoForge's `EnchantedEntityLootEvent`): |
| `EnchantmentLevelSetEvent` | `enchantment_level_set` | server | global | An enchanting table at `pos` drew the level of one offer (`EnchantmentMenu.slotsChanged`, after `getEnchantmentCost`): |
| `EndermanAngerEvent` | `enderman_anger` | server | global | `player` stares at `enderman` (NeoForge's `EndermanAngerEvent`, at the end of `Enderman.isBeingStaredBy`): |
| `EntityEvent.EnteringSection` | `entity_entering_section` | both | global |  |
| `EntityEvent.EntityConstructing` | `entity_constructing` | both | global | A new entity is being made (NeoForge's `EntityEvent.EntityConstructing`, vanilla's `Entity.<init>`): |
| `EntityEvent.Size` | `entity_size` | both | global | An entity's size was recalculated (NeoForge's `EntityEvent.Size`, vanilla's `Entity.refreshDimensions`): |
| `EntityInvulnerabilityCheckEvent` | `entity_invulnerability_check` | both | global | Decide whether an entity is invulnerable to this specific damage source (`Entity.isInvulnerableTo`). |
| `EntityJoinLevelEvent` | `client_entity_join` | client | global | Entity `entity` (its ID) of type `kind` (`minecraft:pig`) joined this client's level `dimension` from the server's `AddEntity` packet (`ClientLevel.addEntity`; NeoForge's `EntityJoinLevelEvent` on the client, Fabric's `C |
| `EntityJoinLevelEvent` | `entity_join_level` | server | global | An entity joins the server level `dimension` (NeoForge's `EntityJoinLevelEvent`): |
| `EntityJoinLevelEvent` | `mob_spawned` | server | global | A new mob of `kind` joined `dimension` at `pos`: |
| `EntityLeaveLevelEvent` | `client_entity_leave` | client | global | Entity `entity` (its ID) of type `kind` is leaving this client's level `dimension` (NeoForge's `EntityLeaveLevelEvent` on the client, Fabric's `ClientEntityEvents.ENTITY_UNLOAD`), still readable, just before it is freed. |
| `EntityLeaveLevelEvent` | `entity_leave_level` | server | global | An entity leaves the server level `dimension` (NeoForge's `EntityLeaveLevelEvent`): |
| `EntityMobGriefingEvent` | `entity_mob_griefing` | server | global | May `entity` change the world? (NeoForge's `EntityMobGriefingEvent`, `EventHooks.canEntityGrief`.) `can_grief` starts as the `mob_griefing` game rule; set it either way. |
| `EntityMountEvent` | `entity_mount` | server | global | An entity mounts or dismounts a vehicle (NeoForge's `EntityMountEvent`, posted from `Entity.startRiding` and `removeVehicle`): |
| `EntityRenderersEvent.AddLayers` | `register_entity_layers` | client | global |  |
| `EntityRenderersEvent.CreateSkullModels` | `create_skull_models` | client | global |  |
| `EntityRenderersEvent.RegisterLayerDefinitions` | `register_layer_definitions` | client | global |  |
| `EntityRenderersEvent.RegisterRenderers` | `block_entity_submit` | client | block_entity | Draw the mod block entity at `pos`, of block `block` (`mymod:machine`), on this client: |
| `EntityRenderersEvent.RegisterRenderers` | `register_entity_renderers` | client | global |  |
| `EntityStruckByLightningEvent` | `entity_struck_by_lightning` | server | global | A lightning bolt is about to hit `entity` (NeoForge's `EntityStruckByLightningEvent`, before `Entity.thunderHit`): |
| `EntityTeleportEvent.EnderEntity` | `ender_entity_teleport` | server | global | An enderman or a shulker is about to teleport on its own (`EntityTeleportEvent.EnderEntity`). |
| `EntityTeleportEvent.EnderPearl` | `ender_pearl_teleport` | server | global | A server player's or mob's ender pearl is about to teleport its `owner` (`EntityTeleportEvent.EnderPearl`, `ThrownEnderpearl.onHit`). |
| `EntityTeleportEvent.ItemConsumption` | `item_consumption_teleport` | server | global | A server player or fox that ate chorus fruit (or another item with the `teleport_randomly` consume effect) is about to try a random spot (NeoForge's `EntityTeleportEvent.ItemConsumption`, vanilla's `TeleportRandomlyConsu |
| `EntityTeleportEvent.SpreadPlayersCommand` | `spread_players_teleport` | server | global | A server entity is about to be placed by `/spreadplayers` (NeoForge's `EntityTeleportEvent.SpreadPlayersCommand`, vanilla's `SpreadPlayersCommand.setPlayerPositions`): |
| `EntityTeleportEvent.TeleportCommand` | `teleport_command` | server | global | A server entity is about to be teleported by `/tp` or `/teleport` (NeoForge's `EntityTeleportEvent.TeleportCommand`, in `TeleportCommand.performTeleport`, once per teleported entity): |
| `EntityTickEvent.Post` | `client_entity_tick` | client | global | The client copy of entity `entity` of type `kind` ticked (`ClientLevel.tickNonPassenger` and `tickPassenger`, after `Entity.tick`): |
| `EntityTickEvent.Post` | `entity_tick_post` | server | global | The entity `entity` of type `kind` ticked in the server level `dimension` (NeoForge's `EntityTickEvent.Post`): |
| `EntityTickEvent.Pre` | `entity_tick_pre` | server | global | An entity of type `kind` (`minecraft:zombie`, `minecraft:item`) with ID `entity` is about to tick in the server level `dimension` (NeoForge's `EntityTickEvent.Pre`, posted around `Entity.commonTick` and `tick` in `Server |
| `EntityTravelToDimensionEvent` | `entity_travel_to_dimension` | server | global | `entity` is about to travel to the level `dimension` (NeoForge's `EntityTravelToDimensionEvent`), before anything of it moves: |
| `ExplosionEvent.Detonate` | `explosion_detonate` | server | global | An explosion at `center` in `dimension` (`minecraft:overworld`) is about to break `blocks` and reach `entities`: |
| `ExplosionEvent.Start` | `explosion_start` | server | global | A server explosion is about to happen (`ExplosionEvent.Start`, in `ServerLevel.explode` before `ServerExplosion.explode`): |
| `ExplosionKnockbackEvent` | `explosion_knockback` | server | global | An explosion at `center` in `dimension`, about to break `blocks`, pushes `entity` (None for a player, whom `host.players().acting_player()` names): |
| `ExtendPoiTypesEvent` | `extend_poi_types` | server | global |  |
| `ExtractBlockOutlineRenderStateEvent` | `block_highlight` | client | global | Before an eligible targeted block's selection outline is built. |
| `ExtractLevelRenderStateEvent` | `extract_level_render_state` | client | global | A mod stores its own data on the level's render state (NeoForge's `ExtractLevelRenderStateEvent`): |
| `FinalizeSpawnEvent` | `finalize_spawn` | server | global |  |
| `FinalizeSpawnEvent` | `mob_spawned` | server | global | A new mob of `kind` joined `dimension` at `pos`: |
| `FlipFrameEvent` | `flip_frame` | client | global |  |
| `FluidTooltipEvent` | `fluid_tooltip` | client | global |  |
| `FluidType.move (value edits` | `living_fluid_travel` | both | global |  |
| `FMLClientSetupEvent` | `client_setup` | client | global | NeoForge's `FMLClientSetupEvent`: |
| `GameRuleChangedEvent` | `game_rule_changed` | server | global | A server game rule `rule` (`minecraft:keep_inventory`) was set to `value` (`GameRuleChangedEvent`, from `GameRules.set` with a server: |
| `GameShuttingDownEvent` | `game_shutting_down` | both | global | The game process is shutting down, after the client or dedicated server has stopped. |
| `GatherEffectScreenTooltipsEvent` | `gather_effect_screen_tooltips` | client | global | `GatherEffectScreenTooltipsEvent`: |
| `GatherSkippedAttributeTooltipsEvent` | `gather_skipped_attribute_tooltips` | client | global | `GatherSkippedAttributeTooltipsEvent`: |
| `GeodeFeature` | `feature_placing` | server | global |  |
| `getDropOff` | `fluid_rules` | server | fluid | How a mod's world fluid flows at `pos`, starting from what it declared (NeoForge's `BaseFlowingFluid` and `FluidType` getters: |
| `GetEnchantmentLevelEvent` | `get_enchantment_level` | both | global | `GetEnchantmentLevelEvent`: |
| `GetEnchantmentLevelEvent` | `get_enchantment_level_for` | both | global | `GetEnchantmentLevelForEvent`: |
| `GetEquipmentDropChanceEvent` | `get_equipment_drop_chance` | server | global | A dying mob `entity` of `kind` is about to roll its drop chance for the item `stack` in `slot` (`Mob.dropCustomDeathLoot`, NeoForge's `GetEquipmentDropChanceEvent`). |
| `getSlopeFindDistance and FluidType.canConvertToSource are overrides; NeoForge adds no event)` | `fluid_rules` | server | fluid | How a mod's world fluid flows at `pos`, starting from what it declared (NeoForge's `BaseFlowingFluid` and `FluidType` getters: |
| `GrindstoneEvent.OnPlaceItem` | `grindstone_place` | server | global | A grindstone at `pos` made its result after its inputs changed, for the server player `player` (UUID) and `player_entity_id` (`GrindstoneEvent.OnPlaceItem`, in `GrindstoneMenu.createResult`): |
| `GrindstoneEvent.OnTakeItem` | `grindstone_take` | server | global | The server player `player` (UUID) and `player_entity_id` took a grindstone's result at `pos` (`GrindstoneEvent.OnTakeItem`, in its result slot's `onTake`): |
| `HumanoidModel.ArmPose` | `arm_pose_transform` | client | global | Apply a registered pose (`HumanoidModel.ArmPose`'s transformer). |
| `IAbstractBoatExtension.canBoatInFluid` | `can_boat_in_fluid` | server | entity | NeoForge's `IAbstractBoatExtension.canBoatInFluid`: |
| `IAttributeExtension.getDebugInfo` | `attribute_modifier_format` | client | global | `IAttributeExtension.toValueComponent`, `toComponent`, `toBaseComponent`, `getDebugInfo` and `getMergedStyle`, asked of the attribute a modifier line of a stack's tooltip is about (`ItemStack.addAttributeTooltips`), in p |
| `IAttributeExtension.getMergedStyle` | `attribute_modifier_format` | client | global | `IAttributeExtension.toValueComponent`, `toComponent`, `toBaseComponent`, `getDebugInfo` and `getMergedStyle`, asked of the attribute a modifier line of a stack's tooltip is about (`ItemStack.addAttributeTooltips`), in p |
| `IAttributeExtension.toBaseComponent` | `attribute_modifier_format` | client | global | `IAttributeExtension.toValueComponent`, `toComponent`, `toBaseComponent`, `getDebugInfo` and `getMergedStyle`, asked of the attribute a modifier line of a stack's tooltip is about (`ItemStack.addAttributeTooltips`), in p |
| `IAttributeExtension.toComponent` | `attribute_modifier_format` | client | global | `IAttributeExtension.toValueComponent`, `toComponent`, `toBaseComponent`, `getDebugInfo` and `getMergedStyle`, asked of the attribute a modifier line of a stack's tooltip is about (`ItemStack.addAttributeTooltips`), in p |
| `IAttributeExtension.toValueComponent` | `attribute_modifier_format` | client | global | `IAttributeExtension.toValueComponent`, `toComponent`, `toBaseComponent`, `getDebugInfo` and `getMergedStyle`, asked of the attribute a modifier line of a stack's tooltip is about (`ItemStack.addAttributeTooltips`), in p |
| `IBaseRailBlockExtension.canMakeSlopes` | `rail_can_make_slopes` | server | block | Whether the rail `state` at `pos` may climb toward a raised rail beside it (`IBaseRailBlockExtension.canMakeSlopes`). |
| `IBaseRailBlockExtension.getRailDirection` | `rail_direction` | both | block | The track the rail `state` at `pos` lays for `cart` (`IBaseRailBlockExtension.getRailDirection`), so a switch track or a one-way rail can turn a cart differently from its stored shape. |
| `IBaseRailBlockExtension.isFlexibleRail` | `rail_flexible` | server | block | Whether the rail `state` at `pos` may make corners (`IBaseRailBlockExtension.isFlexibleRail`). |
| `IBaseRailBlockExtension.isValidRailShape` | `rail_valid_shape` | server | block | Whether the rail `state` may take `shape` (`IBaseRailBlockExtension.isValidRailShape`), asked as it connects to its neighbours (`RailState`) before the shape is written. |
| `IBlockEntityExtension.getModelData` | `block_model_data` | client | block_entity | The model data of the mod block entity at `pos` (NeoForge's `IBlockEntityExtension.getModelData`): |
| `IBlockEntityExtension.handleUpdateTag` | `block_entity_receive_tag` | client | block_entity | A synchronized `tag` arrived for this client's copy of the mod block entity at `pos` (`IBlockEntityExtension.onDataPacket` for an update packet, `handleUpdateTag` for a chunk's), before the engine merges it: |
| `IBlockEntityExtension.onChunkUnloaded` | `on_chunk_unloaded` | both | block_entity |  |
| `IBlockEntityExtension.onDataPacket` | `block_entity_receive_tag` | client | block_entity | A synchronized `tag` arrived for this client's copy of the mod block entity at `pos` (`IBlockEntityExtension.onDataPacket` for an update packet, `handleUpdateTag` for a chunk's), before the engine merges it: |
| `IBlockEntityExtension.onLoad` | `block_entity_on_load` | both | block_entity |  |
| `IBlockEntityRendererExtension.getRenderBoundingBox` | `block_entity_render_bounding_box` | client | block_entity | Where the mod block entity at `pos` draws, for culling (NeoForge's `getRenderBoundingBox`): |
| `IBlockExtension (BlockBehaviour.getShape and getCollisionShape with a level)` | `block_shape` | both | block | The outline and collision of the mod block `state` at `pos`, computed from its state and its neighbours (`BlockBehaviour.getShape` and `getCollisionShape` with a level and a position): |
| `IBlockExtension.addLandingEffects` | `add_landing_effects` | server | block | NeoForge's `IBlockExtension.addLandingEffects`: |
| `IBlockExtension.addRunningEffects` | `add_running_effects` | client | block | NeoForge's `IBlockExtension.addRunningEffects`: |
| `IBlockExtension.canBeConnectedTo` | `can_be_connected_to` | server | block |  |
| `IBlockExtension.canBeHydrated` | `can_be_hydrated` | server | block | Whether `fluid` at `fluid_pos` waters the farmland this part is attached to, the block `state` at `pos` (`IBlockExtension.canBeHydrated`): |
| `IBlockExtension.canDropFromExplosion` | `can_drop_from_explosion` | server | block |  |
| `IBlockExtension.canEntityDestroy` | `can_entity_destroy` | server | block |  |
| `IBlockExtension.canHarvestBlock` | `can_harvest_block` | both | block | Whether the player `player`'s tool harvests the block `state` at `pos` (`IBlockExtension.canHarvestBlock`, what `Player.hasCorrectToolForDrops` asks of the block). |
| `IBlockExtension.canStickTo` | `can_stick_to` | server | block | Whether the block state this part is attached to sticks to `other`, the state beside it (`IBlockExtension.canStickTo`): |
| `IBlockExtension.canSustainPlant` | `can_sustain_plant` | server | block | On an authoritative server, `IBlockExtension.canSustainPlant` for the soil `ground` at `ground_pos` and the plant `state` above it, asked before the plant answers its own `mayPlaceOn` (`may_place_on`) wherever vanilla's |
| `IBlockExtension.canSustainPlant` | `can_sustain_plant_v2` | server | block | `can_sustain_plant` again, for the world generation of the server: |
| `IBlockExtension.canSustainPlant` | `may_place_on` | server | block | On an authoritative server, `VegetationBlock.mayPlaceOn` for the plant `state` on `ground` at `ground_pos`, before the plant answers it: |
| `IBlockExtension.canSustainPlant` | `may_place_on_v2` | server | block | `may_place_on` again, for the world generation of the server: |
| `IBlockExtension.collisionExtendsVertically` | `collision_extends_vertically` | both | block | Whether the block state this part is attached to counts as reaching above its own cell to an entity standing on it (`IBlockExtension.collisionExtendsVertically`, which `Entity.getOnPos` asks of the block an entity is sup |
| `IBlockExtension.getAdjacentBlockPathType` | `adjacent_block_path_type` | server | block | The optional contribution of the neighbour `event.state` at `event.pos` (`IBlockExtension.getAdjacentBlockPathType`). |
| `IBlockExtension.getAppearance` | `block_appearance` | both | block | The block state the block `state` at `pos` looks like on side `side` (`IBlockExtension.getAppearance`), for other mods to ask through `level.block_appearance(host, ...)`: |
| `IBlockExtension.getBeaconColorMultiplier` | `beacon_color_multiplier` | both | block | The colour the block `state` at `pos` gives the beam of the beacon at `beacon_pos` (`IBlockExtension.getBeaconColorMultiplier`), asked as the beacon builds its beam sections one block at a time. |
| `IBlockExtension.getBlockPathType` | `block_path_type` | server | block | The optional classification of `event.state` at `event.pos` (`IBlockExtension.getBlockPathType`). |
| `IBlockExtension.getBlockPathType answers a different question)` | `is_pathfindable` | server | block | Changes whether a path of a `PathComputationType` (`Land`, `Water` or `Air`) may go through a block state. |
| `IBlockExtension.getBounceRestitution` | `bounce_restitution` | both | block | An entity landed on a block state this part is attached to and asks its restitution (`IBlockExtension.getBounceRestitution`, which `Entity.getBlockBounciness` asks of the block an entity lands on): |
| `IBlockExtension.getBubbleColumnDirection` | `bubble_column_direction` | server | block | Which way the block state this part is attached to starts a bubble column in the water above it (`IBlockExtension.getBubbleColumnDirection`): |
| `IBlockExtension.getCloneItemStack` | `clone_item_stack` | server | block | `BlockBehaviour.getCloneItemStack`, asked by `ServerGamePacketListenerImpl.handlePickItemFromBlock`. |
| `IBlockExtension.getEnchantPowerBonus` | `enchant_power_bonus` | both | block | The enchanting power the block `state` at `pos` gives the enchanting table at `table_pos` (`IBlockExtension.getEnchantPowerBonus`), asked for each of the table's bookshelf offsets (`EnchantingTableBlock.BOOKSHELF_OFFSETS |
| `IBlockExtension.getExpDrop` | `exp_drop` | server | block | Experience before enchantments (`IBlockExtension.getExpDrop`). |
| `IBlockExtension.getExplosionResistance` | `explosion_resistance` | server | block |  |
| `IBlockExtension.getFriction` | `friction` | both | block |  |
| `IBlockExtension.getLightEmission` | `light_emission` | both | block | The light the block `state` emits at `pos` in `dimension` (`IBlockExtension.getLightEmission`), for a block that declares `dynamic_light: |
| `IBlockExtension.getMapColor` | `map_color` | both | block | The map color a block state shows on a map (`IBlockExtension.getMapColor`, `IBlockStateExtension.getMapColor`), when the answer depends only on the state: |
| `IBlockExtension.getMapColor` | `map_color_at` | server | block | The map color of the block `state` at `pos` (`IBlockExtension.getMapColor` with its level and position): |
| `IBlockExtension.getModelData` | `block_state_model_data` | client | block | The model data a block adds at `pos` (NeoForge's `IBlockExtension.getModelData`), for the parts attached to the block `state`: |
| `IBlockExtension.getPistonPushReaction` | `piston_push_reaction` | both | block | Resolve a state's piston reaction at load and reload on both sides. |
| `IBlockExtension.getRelocability` | `block_relocatable` | server | block | May the block `state` at `pos` be taken out of the level and moved as it is, keeping its block entity: |
| `IBlockExtension.getRelocability` | `block_relocatable_in_level` | server | block | May the block `state` at `pos` be moved as it is (`IBlockExtension.getRelocability`)? The level-host form of `block_relocatable`, asked where a piston's structure takes a block in (`PistonBaseBlock.isPushable`, after the |
| `IBlockExtension.getRespawnPosition` | `respawn_position` | server | block | Where a player whose respawn point is the block `state` at `pos` stands up when they respawn there (`IBlockExtension.getRespawnPosition`), or that they can't respawn there. |
| `IBlockExtension.getSoundType` | `sound_type` | both | block |  |
| `IBlockExtension.getStateAtViewpoint` | `state_at_viewpoint` | client | block | The block state the camera at `viewpoint` sees of the block `state` at `pos` (`IBlockExtension.getStateAtViewpoint`), so a partial fluid block, a tank or a waterlogged mod block can show underwater fog only while the eye |
| `IBlockExtension.getToolModifiedState` | `tool_modified_state` | both | block | The state the block `state` becomes under a tool action (`IBlockExtension.getToolModifiedState`: |
| `IBlockExtension.getWeakChanges` | `weak_changes` | server | block | Whether this block receives block entity changes through an adjacent conductor. |
| `IBlockExtension.hidesNeighborFace` | `register_face_hiding` | client | global | Blocks that hide faces of their neighbours, by rule (NeoForge's `IBlockExtension.hidesNeighborFace` and `supportsExternalFaceHiding`, pure-by-state form; see `docs/design/mod-api/model-data.md`): |
| `IBlockExtension.hidesNeighborFace (native form)` | `register_face_hiders` | client | global | Native `hidesNeighborFace` and `supportsExternalFaceHiding` for blocks (see `docs/design/mod-api/model-data.md`): |
| `IBlockExtension.ignitedByLava` | `ignited_by_lava` | server | block | On an authoritative server, whether lava sets fire beside the block `state` at `pos` (`LavaFluid.isFlammable`, the only reader of `BlockStateBase.ignitedByLava`), asked from its side `face`, the one that faces the air th |
| `IBlockExtension.isBurning` | `is_burning` | both | block | Whether a block state this part is attached to sets an entity on fire while the entity's box touches it (`IBlockExtension.isBurning`: |
| `IBlockExtension.isFertile` | `is_fertile` | server | block | Whether the soil this part is attached to, the block `state` at `pos` under a growing crop, counts as moist (`IBlockExtension.isFertile`): |
| `IBlockExtension.isFireSource` | `is_fire_source` | server | block | On an authoritative server, whether the block `state` at `pos`, under a fire, keeps that fire burning (`FireBlock.tick`'s check of the dimension's `infiniburn` tag), asked on every tick of the fire above it: |
| `IBlockExtension.isLadder` | `is_ladder` | both | block | Whether a living entity climbs the block state this part is attached to (`IBlockExtension.isLadder`, which `LivingEntity.onClimbable` asks of the block the entity stands in). |
| `IBlockExtension.isScaffolding` | `is_scaffolding` | both | block | Whether the block state this part is attached to is scaffolding to a climbing player (`IBlockExtension.isScaffolding`, and its `IBlockStateExtension` mirror, which `LivingEntity.handleOnClimbable` asks of the block the e |
| `IBlockExtension.isSlimeBlock` | `is_slime_block` | server | block | Whether the block state this part is attached to counts as a slime block to a piston (`IBlockExtension.isSlimeBlock`, which `PistonStructureResolver` asks wherever it tells slime from honey): |
| `IBlockExtension.isStickyBlock` | `is_sticky_block` | server | block | Whether the block state this part is attached to is sticky to a piston (`IBlockExtension.isStickyBlock`): |
| `IBlockExtension.makesOpenTrapdoorAboveClimbable` | `makes_open_trapdoor_above_climbable` | both | block | Whether an open trapdoor above the block state this part is attached to climbs like a ladder (`IBlockExtension.makesOpenTrapdoorAboveClimbable`, which `LivingEntity.onClimbable` asks of the block under the open trapdoor |
| `IBlockExtension.onBlockExploded` | `on_block_exploded` | server | block | An explosion destroys this block, before removal and while its live block entity is readable. |
| `IBlockExtension.onBlockStateChange` | `on_block_state_change` | both | block |  |
| `IBlockExtension.onCaughtFire` | `on_caught_fire` | server | block | On an authoritative server, a neighbour of fire passed its burn roll. |
| `IBlockExtension.onDestroyedByPlayer` | `on_destroyed_by_player` | server | block | A player removes the block `state` at `pos` (`IBlockExtension.onDestroyedByPlayer`, where `ServerPlayerGameMode.destroyBlock` runs `playerWillDestroy` and removes the block), with `tool`, the stack in the player's hand ( |
| `IBlockExtension.onDestroyedByPushReaction` | `on_destroyed_by_push_reaction` | server | block |  |
| `IBlockExtension.onNeighborChange` | `on_neighbor_change` | server | block | A neighbouring block entity changed, was created or removed. |
| `IBlockExtension.onTreeGrow` | `on_tree_grow` | server | block |  |
| `IBlockExtension.rotate` | `rotate` | server | block |  |
| `IBlockExtension.shouldCheckWeakPower` | `should_check_weak_power` | server | block | `IBlockExtension.shouldCheckWeakPower`: |
| `IBlockExtension.shouldDisplayFluidOverlay` | `should_display_fluid_overlay` | client | block | Whether a fluid's side beside a block state uses the fluid's overlay sprite (water's `water_overlay`) instead of its flowing sprite (`IBlockExtension.shouldDisplayFluidOverlay`): |
| `IBlockExtension.shouldDisplayFluidOverlay` | `should_display_fluid_overlay_at` | client | block | The positional form of `should_display_fluid_overlay` (`IBlockExtension.shouldDisplayFluidOverlay` with its `level` and `pos`): |
| `IBlockExtension.shouldHideAdjacentFluidFace` | `should_hide_adjacent_fluid_face` | client | block | Whether a block state hides the face a fluid beside it draws toward it (`IBlockExtension.shouldHideAdjacentFluidFace`): |
| `IBlockExtension.shouldHideAdjacentFluidFace` | `should_hide_adjacent_fluid_face_at` | client | block | The positional form of `should_hide_adjacent_fluid_face` (`IBlockExtension.shouldHideAdjacentFluidFace` with its `level` and `pos`): |
| `IBlockExtension.supportsExternalFaceHiding` | `register_face_hiding` | client | global | Blocks that hide faces of their neighbours, by rule (NeoForge's `IBlockExtension.hidesNeighborFace` and `supportsExternalFaceHiding`, pure-by-state form; see `docs/design/mod-api/model-data.md`): |
| `IBlockGetterExtension.getAuxLightManager` | `block_aux_light` | client | block_entity | The extra block light the mod block entity at `pos` gives off without changing its blockstate (NeoForge's `IBlockGetterExtension.getAuxLightManager`, both forms): |
| `IBlockStateExtension.getAppearance` | `block_appearance` | both | block | The block state the block `state` at `pos` looks like on side `side` (`IBlockExtension.getAppearance`), for other mods to ask through `level.block_appearance(host, ...)`: |
| `IBlockStateExtension.getBeaconColorMultiplier` | `beacon_color_multiplier` | both | block | The colour the block `state` at `pos` gives the beam of the beacon at `beacon_pos` (`IBlockExtension.getBeaconColorMultiplier`), asked as the beacon builds its beam sections one block at a time. |
| `IBlockStateExtension.getEnchantPowerBonus` | `enchant_power_bonus` | both | block | The enchanting power the block `state` at `pos` gives the enchanting table at `table_pos` (`IBlockExtension.getEnchantPowerBonus`), asked for each of the table's bookshelf offsets (`EnchantingTableBlock.BOOKSHELF_OFFSETS |
| `IBlockStateExtension.getLightEmission` | `light_emission` | both | block | The light the block `state` emits at `pos` in `dimension` (`IBlockExtension.getLightEmission`), for a block that declares `dynamic_light: |
| `IBlockStateExtension.getRespawnPosition` | `respawn_position` | server | block | Where a player whose respawn point is the block `state` at `pos` stands up when they respawn there (`IBlockExtension.getRespawnPosition`), or that they can't respawn there. |
| `IBlockStateExtension.getStateAtViewpoint` | `state_at_viewpoint` | client | block | The block state the camera at `viewpoint` sees of the block `state` at `pos` (`IBlockExtension.getStateAtViewpoint`), so a partial fluid block, a tank or a waterlogged mod block can show underwater fog only while the eye |
| `IBlockStateExtension.hidesNeighborFace` | `register_face_hiding` | client | global | Blocks that hide faces of their neighbours, by rule (NeoForge's `IBlockExtension.hidesNeighborFace` and `supportsExternalFaceHiding`, pure-by-state form; see `docs/design/mod-api/model-data.md`): |
| `IBlockStateExtension.supportsExternalFaceHiding` | `register_face_hiding` | client | global | Blocks that hide faces of their neighbours, by rule (NeoForge's `IBlockExtension.hidesNeighborFace` and `supportsExternalFaceHiding`, pure-by-state form; see `docs/design/mod-api/model-data.md`): |
| `IBucketPickupExtension.getPickupSound` | `bucket_pickup_sound` | both | block | The sound a bucket plays as it picks up from the block state this part is attached to (`IBucketPickupExtension.getPickupSound(BlockState)`, asked of the block a player's empty bucket collected a fluid from: |
| `IClientBlockExtensions.addDestroyEffects` | `add_destroy_effects` | client | block | Asked before the burst of particles a broken block leaves (`ClientLevel.addDestroyBlockEffect`: |
| `IClientBlockExtensions.addHitEffects` | `add_hit_effects` | client | block | Asked before the crumb particle a block shows on the face being mined (vanilla's one per mining tick, `ClientLevel.addBreakingParticles`). |
| `IClientBlockExtensions.collectDynamicTintValues` | `block_dynamic_tint_values` | client | block | The dynamic tint values of the block `state` at `pos` (NeoForge's `IClientBlockExtensions.collectDynamicTintValues`), asked on the client thread for wasm and native parts alike: |
| `IClientBlockExtensions.getFogColor` | `block_fog_color` | client | block | NeoForge's `IClientBlockExtensions.getFogColor`: |
| `IClientBlockExtensions.playBreakSound` | `play_break_sound` | client | block | Asked before the sound of a block breaking (level event 2001: |
| `IClientBlockExtensions.playHitSound` | `play_hit_sound` | client | block | Asked before a mining hit sound, including the initial hit, every fourth breaking tick, and the level-event route. |
| `IClientFluidTypeExtensions.modifyFogColor` | `fluid_fog_color` | client | fluid | NeoForge's `IClientFluidTypeExtensions.modifyFogColor`: |
| `IClientFluidTypeExtensions.modifyFogRender` | `fluid_render_fog` | client | fluid | NeoForge's `IClientFluidTypeExtensions.modifyFogRender`: |
| `IClientItemExtensions.applyForgeHandTransform` | `apply_hand_transform` | client | item | NeoForge's `IClientItemExtensions.applyForgeHandTransform`: |
| `IClientItemExtensions.getArmorLayerTintColor` | `armor_layer_tint` | client | item | NeoForge's `IClientItemExtensions.getArmorLayerTintColor` and `getDefaultDyeColor`: |
| `IClientItemExtensions.getArmorTexture` | `armor_layer_texture` | client | item | NeoForge's `IClientItemExtensions.getArmorTexture`: |
| `IClientItemExtensions.getArmPose` | `get_arm_pose` | client | global | NeoForge's `IClientItemExtensions.getArmPose`: |
| `IClientItemExtensions.getDefaultDyeColor` | `armor_layer_tint` | client | item | NeoForge's `IClientItemExtensions.getArmorLayerTintColor` and `getDefaultDyeColor`: |
| `IClientItemExtensions.getFont` | `item_font` | client | item | NeoForge's `IClientItemExtensions.getFont`: |
| `IClientItemExtensions.getGenericArmorModel` | `armor_model_submit` | client | item | NeoForge's `IClientItemExtensions.getHumanoidArmorModel`, `getGenericArmorModel` and `setupModelAnimations`: |
| `IClientItemExtensions.getHumanoidArmorModel` | `armor_model_submit` | client | item | NeoForge's `IClientItemExtensions.getHumanoidArmorModel`, `getGenericArmorModel` and `setupModelAnimations`: |
| `IClientItemExtensions.getScopeOverlayTexture` | `scope_overlay_texture` | client | item | NeoForge's `IClientItemExtensions.getScopeOverlayTexture`: |
| `IClientItemExtensions.renderFirstPersonOverlay` | `first_person_overlay` | client | item | NeoForge's `IClientItemExtensions.renderFirstPersonOverlay`: |
| `IClientItemExtensions.setupModelAnimations` | `armor_model_submit` | client | item | NeoForge's `IClientItemExtensions.getHumanoidArmorModel`, `getGenericArmorModel` and `setupModelAnimations`: |
| `IClientItemExtensions.shouldBobAsEntity` | `should_bob_as_entity` | client | item | NeoForge's `IClientItemExtensions.shouldBobAsEntity`. |
| `IClientItemExtensions.shouldSpreadAsEntity` | `should_spread_as_entity` | client | item | NeoForge's `IClientItemExtensions.shouldSpreadAsEntity`. |
| `IClientMobEffectExtensions.extractHudIcon` | `effect_hud_icon` | client | global | An active effect's icon is about to be drawn among the HUD's effect icons, over its background (`IClientMobEffectExtensions.extractHudIcon`): |
| `IClientMobEffectExtensions.extractHudIcon` | `mob_effect_hud_icon` | client | mob_effect | `IClientMobEffectExtensions.extractHudIcon` for one effect: |
| `IClientMobEffectExtensions.extractInventoryIcon` | `effect_inventory_icon` | client | global | An active effect's icon is about to be drawn in its panel beside an inventory (`IClientMobEffectExtensions.extractInventoryIcon`): |
| `IClientMobEffectExtensions.extractInventoryIcon` | `mob_effect_inventory_icon` | client | mob_effect | `IClientMobEffectExtensions.extractInventoryIcon` for one effect: |
| `IClientMobEffectExtensions.extractInventoryText` | `effect_inventory_text` | client | global | An active effect's name and duration are about to be written in its panel beside an inventory (`IClientMobEffectExtensions.extractInventoryText`): |
| `IClientMobEffectExtensions.extractInventoryText` | `mob_effect_inventory_text` | client | mob_effect | `IClientMobEffectExtensions.extractInventoryText` for one effect: |
| `IConfigScreenFactory (ModContainer.registerExtensionPoint)` | `config_screen` | client | global | Mod `mod_id`'s config screen of its own, NeoForge's `IConfigScreenFactory` extension point (Fabric's Mod Menu `getModConfigScreenFactory`). |
| `ICustomIngredient` | `ingredient` | both | global | A recipe ingredient of a mod's own kind: |
| `ICustomIngredient` | `ingredient_test` | both | global | A mod's own ingredient kind, matching a concrete stack at craft time: |
| `IDispensibleContainerItemExtension.emptyContents` | `empty_contents` | server | item | `IDispensibleContainerItemExtension.emptyContents`: |
| `IEntityExtension.canBeRiddenUnderFluidType` | `rider_under_fluid` | both | entity | NeoForge's `IEntityExtension.canBeRiddenUnderFluidType`: |
| `IEntityExtension.canRiderInteract` | `rider_can_interact` | client | entity | NeoForge's `IEntityExtension.canRiderInteract`: |
| `IEntityExtension.canStartSwimming` | `can_start_swimming` | server | entity | NeoForge's `IEntityExtension.canStartSwimming`: |
| `IEntityExtension.canTrample` | `entity_can_trample` | server | entity | NeoForge's `IEntityExtension.canTrample`: |
| `IEntityExtension.copyAttachmentsFrom` | `copy_attachments_from` | server | entity | NeoForge's `IEntityExtension.copyAttachmentsFrom`: |
| `IEntityExtension.getBlockBounciness` | `block_bounciness` | both | entity | NeoForge's `IEntityExtension.getBlockBounciness`: |
| `IEntityExtension.getClassification` | `classification` | server | entity | NeoForge's `IEntityExtension.getClassification`: |
| `IEntityExtension.getFluidMotionScale` | `fluid_motion_scale` | server | entity | NeoForge's `IEntityExtension.getFluidMotionScale`: |
| `IEntityExtension.getPickedResult` | `entity_pick_result` | both | entity | The item the pick key takes from the general entity `entity` of type `kind` (`Entity.getPickResult`; `Registrar::declare_general_entity`): |
| `IEntityExtension.jumpInFluid` | `entity_fluid_vertical` | both | entity | NeoForge's `IEntityExtension.jumpInFluid` and `sinkInFluid`: |
| `IEntityExtension.jumpInFluid` | `living_fluid_vertical` | both | global |  |
| `IEntityExtension.onAddedToLevel` | `added_to_level` | server | entity | NeoForge's `IEntityExtension.onAddedToLevel`: |
| `IEntityExtension.onRemovedFromLevel` | `removed_from_level` | server | entity | NeoForge's `IEntityExtension.onRemovedFromLevel`: |
| `IEntityExtension.sendPairingData` | `send_pairing_data` | server | entity | NeoForge's `IEntityExtension.sendPairingData`: |
| `IEntityExtension.shouldRiderSit` | `rider_sits` | both | entity | NeoForge's `IEntityExtension.shouldRiderSit`: |
| `IEntityExtension.sinkInFluid` | `entity_fluid_vertical` | both | entity | NeoForge's `IEntityExtension.jumpInFluid` and `sinkInFluid`: |
| `IEntityExtension.sinkInFluid` | `living_fluid_vertical` | both | global |  |
| `IFallableExtension.fallingTick` | `client_falling_tick` | client | block | A client copy of a falling block of `state` ticked and is still in the air (`IFallableExtension.fallingTick` on the client). |
| `IFallableExtension.fallingTick` | `falling_tick` | server | block | A falling block of `state` ticked and is still in the air (`IFallableExtension.fallingTick`): |
| `IFluidExtension.appendHoverText` | `fluid_hover_text` | client | fluid | NeoForge's `IFluidExtension.appendHoverText`: |
| `IHolderSetExtension.addInvalidationListener` | `tags_changed` | both | global | Which tags a reload changed (the route of `IHolderSet.addInvalidationListener`): |
| `IItemDecorator.render` | `item_decorations` | client | item | Append an item's custom decorations after its default bar, cooldown and count. |
| `IItemExtension.applyEnchantments` | `apply_enchantments` | server | item | NeoForge's `IItemExtension.applyEnchantments`: |
| `IItemExtension.canBeHurtBy` | `can_be_hurt_by` | server | item | NeoForge's `IItemExtension.canBeHurtBy`: |
| `IItemExtension.canContinueUsing` | `can_continue_using` | both | item | NeoForge's `IItemExtension.canContinueUsing`: |
| `IItemExtension.canEquip` | `can_equip` | both | item | NeoForge's `IItemExtension.canEquip`: |
| `IItemExtension.canFitInsideContainerItems` | `can_fit_inside_container_items` | both | item | NeoForge's `IItemExtension.canFitInsideContainerItems`: |
| `IItemExtension.canGrindstoneRepair` | `can_grindstone_repair` | both | item | NeoForge's `IItemExtension.canGrindstoneRepair`: |
| `IItemExtension.canPerformAction` | `can_perform_action` | both | item | NeoForge's `IItemExtension.canPerformAction`: |
| `IItemExtension.canWalkOnPowderedSnow` | `can_walk_on_powdered_snow` | both | item | NeoForge's `IItemExtension.canWalkOnPowderedSnow`: |
| `IItemExtension.createEntity` | `create_item_entity` | server | item | A dropped `stack` is about to become an item entity at `position` (`IItemExtension.hasCustomEntity` and `createEntity`, asked where the drop spawns its item entity: |
| `IItemExtension.damageItem` | `damage_item` | server | item | `IItemExtension.damageItem`: |
| `IItemExtension.damageItem` | `item_durability_cancel` | server | global | `stack` is about to take `amount` points of wear (`ItemStack.hurtAndBreak`), after Unbreaking has had its say: |
| `IItemExtension.doesSneakBypassUse` | `does_sneak_bypass_use` | both | item | NeoForge's `IItemExtension.doesSneakBypassUse`: |
| `IItemExtension.getCraftingRemainder(ItemStack)` | `crafting_remainder` | server | item |  |
| `IItemExtension.getCreatorModId` | `creator_mod_id` | both | item | `IItemExtension.getCreatorModId`: |
| `IItemExtension.getDefaultAttributeModifiers` | `default_attribute_modifiers` | both | item | NeoForge's `IItemExtension.getDefaultAttributeModifiers`: |
| `IItemExtension.getEntityLifespan` | `item_lifespan` | server | item | NeoForge's `IItemExtension.getEntityLifespan`: |
| `IItemExtension.getEquipSound` | `get_equip_sound` | server | item | NeoForge's `IItemExtension.getEquipSound`: |
| `IItemExtension.getHighlightTip` | `highlight_tip` | client | item | NeoForge's `IItemExtension.getHighlightTip`: |
| `IItemExtension.getSweepHitBox` | `sweep_hit_box` | both | item | NeoForge's `IItemExtension.getSweepHitBox`: |
| `IItemExtension.getXpRepairRatio` | `xp_repair_ratio` | server | item | `IItemExtension.getXpRepairRatio`: |
| `IItemExtension.hasCustomEntity` | `create_item_entity` | server | item | A dropped `stack` is about to become an item entity at `position` (`IItemExtension.hasCustomEntity` and `createEntity`, asked where the drop spawns its item entity: |
| `IItemExtension.isCombineRepairable` | `is_combine_repairable` | both | item | NeoForge's `IItemExtension.isCombineRepairable`: |
| `IItemExtension.isGazeDisguise` | `is_gaze_disguise` | server | item | NeoForge's `IItemExtension.isGazeDisguise`: |
| `IItemExtension.isNotReplaceableByPickAction` | `is_not_replaceable_by_pick_action` | server | item | NeoForge's `IItemExtension.isNotReplaceableByPickAction`: |
| `IItemExtension.isPiglinCurrency` | `is_piglin_currency` | both | item | NeoForge's `IItemExtension.isPiglinCurrency`: |
| `IItemExtension.isPrimaryItemFor` | `is_primary_item_for` | server | item | NeoForge's `IItemExtension.isPrimaryItemFor`: |
| `IItemExtension.makesPiglinsNeutral` | `makes_piglins_neutral` | server | item | NeoForge's `IItemExtension.makesPiglinsNeutral`: |
| `IItemExtension.onAnimalArmorTick` | `animal_armor_tick` | server | item | NeoForge's `IItemExtension.onAnimalArmorTick`: |
| `IItemExtension.onDestroyed` | `item_destroyed` | server | item | NeoForge's `IItemExtension.onDestroyed`: |
| `IItemExtension.onDroppedByPlayer` | `on_dropped_by_player` | server | item | `IItemExtension.onDroppedByPlayer`: |
| `IItemExtension.onEntityItemUpdate` | `on_entity_item_update` | server | item | `IItemExtension.onEntityItemUpdate`: |
| `IItemExtension.onEntitySwing` | `on_entity_swing` | both | item | `IItemExtension.onEntitySwing`: |
| `IItemExtension.onGlideDamage` | `glide_damage` | server | item | NeoForge's `IItemExtension.onGlideDamage` (26.3's naming may differ): |
| `IItemExtension.onItemUseFirst` | `on_item_use_first` | server | item | `IItemExtension.onItemUseFirst`: |
| `IItemExtension.onLeftClickEntity` | `on_left_click_entity` | server | item | `IItemExtension.onLeftClickEntity`: |
| `IItemExtension.onStopUsing` | `on_stop_using` | both | item | NeoForge's `IItemExtension.onStopUsing`: |
| `IItemExtension.setDamage` | `set_damage` | server | item | `IItemExtension.setDamage`: |
| `IItemExtension.shouldCauseBlockBreakReset` | `should_cause_block_break_reset` | client | item | NeoForge's `IItemExtension.shouldCauseBlockBreakReset`: |
| `IItemExtension.shouldCauseReequipAnimation` | `should_cause_reequip_animation` | client | item | NeoForge's `IItemExtension.shouldCauseReequipAnimation`: |
| `IItemExtension.shouldCauseReequipAnimation` | `should_cause_reequip_animation_in_slot` | client | global | The same decision as `should_cause_reequip_animation`, asked right after it with the equipment slot named. |
| `IItemExtension.supportsEnchantment` | `supports_enchantment` | both | item | NeoForge's `IItemExtension.supportsEnchantment`: |
| `ILivingEntityExtension.canDrownInFluidType` | `entity_can_drown_in_fluid` | both | entity | NeoForge's `ILivingEntityExtension.canDrownInFluidType`: |
| `ILivingEntityExtension.canSwimInFluidType` | `can_swim_in_fluid` | both | global |  |
| `ILivingEntityExtension.canSwimInFluidType` | `entity_can_swim_in_fluid` | both | entity | NeoForge's `ILivingEntityExtension.canSwimInFluidType`: |
| `ILivingEntityExtension.moveInFluid` | `entity_fluid_travel` | both | entity | NeoForge's `ILivingEntityExtension.moveInFluid`: |
| `ILivingEntityExtension.onDamageTaken` | `on_damage_taken` | server | entity | NeoForge's `ILivingEntityExtension.onDamageTaken`: |
| `IMenuTypeExtension.create` | `menu_client_open` | client | menu | The client opens mod menu type `menu` as window `window` (`IMenuTypeExtension.create(windowId, inventory, data)`): |
| `IMobEffectExtension.getSortOrder` | `effect_sort_order` | client | global | The order the HUD and the inventory list an active effect in (`IMobEffectExtension.getSortOrder`, asked of the effect with its `MobEffectInstance`): |
| `in FishingHook.retrieve; Bukkit's PlayerFishEvent)` | `player_fish` | server | global | A server player's fishing rod, with `state`: |
| `InputEvent.InteractionKeyMappingTriggered` | `interaction_key_mapping_triggered` | client | global | An interaction mapping is about to act on the tick's crosshair target. |
| `InputEvent.InteractionKeyMappingTriggered` | `key_mapping_pre` | client | global | A physical key or mouse button bound to the gameplay mapping `mapping` (`key.jump`, `key.attack`...) changes state while playing, before the game acts on it. |
| `InputEvent.Key` | `input_key` | client | global | A key event after handling, the window's or the control socket's `key` (one press, then one release for a tap), including repeats and consumed shortcuts (`InputEvent.Key`). |
| `InputEvent.Key` | `key_mapping_pre` | client | global | A physical key or mouse button bound to the gameplay mapping `mapping` (`key.jump`, `key.attack`...) changes state while playing, before the game acts on it. |
| `InputEvent.MouseButton.Post` | `mouse_button_post` | client | global | An accepted raw button event finished dispatch, including a screen handler's early return. |
| `InputEvent.MouseButton.Pre` | `mouse_button_pre` | client | global | Raw mouse button input on any screen, before dispatch; cancel skips dispatch and Post. |
| `InputEvent.MouseScrollingEvent` | `mouse_scrolling` | client | global | Gameplay scrolling after accumulation, before hotbar/spectator handling. |
| `IPlayerExtension.openMenu` | `menu_extra_data` | server | global | Block `block` at `pos` opens its mod menu type `menu` for server player `player`: |
| `IRegistryExtension.addCallback` | `registry_baked` | both | global | A registry has baked: |
| `IRegistryExtension.addCallback` | `registry_cleared` | both | global | A registry that had sealed is about to be sealed again, so its entries are dropped (`IRegistryExtension.addCallback(ClearCallback)`): |
| `IRegistryExtension.addCallback` | `registry_entry_sealed` | both | global | A registry a mod declared (`declare_mod_registry`) has sealed, and this is one of its entries (`IRegistryExtension.addCallback`, which NeoForge calls for each entry as the registry bakes): |
| `ItemAttributeModifierEvent` | `item_attribute_modifier` | both | global | `ItemAttributeModifierEvent`: |
| `ItemEntityPickupEvent.Post` | `item_picked_up_post` | server | global | `player` picked up the whole stack of the ground item entity `item` (`ItemEntity.playerTouch`, right after `Inventory.add` took all of it), the entity `item_picked_up` named. |
| `ItemEntityPickupEvent.Pre` | `item_picked_up` | server | global | `player` touches the ground item entity `item` (`ItemEntity.playerTouch`), before its pickup delay and target are checked: |
| `ItemExpireEvent` | `item_expire` | server | global | A dropped item reaches its lifetime on the server (`ItemEntity.tick`, NeoForge's `ItemExpireEvent`). |
| `ItemFishedEvent` | `item_fished` | server | global | A server player `player` (UUID) and `player_entity_id` reels in a catch: |
| `ItemStackedOnOtherEvent` | `item_stacked_on_other` | both | global | NeoForge's `ItemStackedOnOtherEvent`, before either item override. |
| `ItemTooltipEvent` | `item_tooltip` | client | global | `ItemTooltipEvent`: the whole tooltip of `stack` (`ItemStack.getTooltipLines`), once its name, the item's own lines, the components' lines, the advanced lines and the operator warning are in `lines`, each with a colour a |
| `ItemTooltipEvent` | `tooltip` | client | item | `Item.appendHoverText`: |
| `ItemTossEvent` | `item_toss` | server | global | `ItemTossEvent`: `player` tosses the item entity `item` (`Player.drop`: |
| `LevelEvent.CreateSpawnPosition` | `create_spawn_position` | server | global | Before a new server level selects its initial world spawn (NeoForge's `LevelEvent.CreateSpawnPosition`). |
| `LevelEvent.Load` | `client_level_load` | client | global | The client made a new level for `dimension` (NeoForge's `LevelEvent.Load` from the `ClientLevel` constructor): |
| `LevelEvent.Load` | `level_load` | server | global | `dimension`'s level opened on the server (NeoForge's `LevelEvent.Load`, posted in `MinecraftServer.createLevels`): |
| `LevelEvent.PotentialSpawns` | `potential_spawns` | server | global | Possible natural spawns at a server position (NeoForge's `LevelEvent.PotentialSpawns`, `NaturalSpawner.mobsAt`). |
| `LevelEvent.Save` | `level_save` | server | global | `dimension`'s level was saved (NeoForge's `LevelEvent.Save`, in `ServerLevel.save`): |
| `LevelEvent.Unload` | `client_level_unload` | client | global | The client dropped its level for `dimension` (`LevelEvent.Unload` from `Minecraft.setLevel` and `disconnect`): |
| `LevelEvent.Unload` | `level_unload` | server | global | `dimension`'s level closed (NeoForge's `LevelEvent.Unload`, posted after `level.close()` in `MinecraftServer.stopServer`), after its last save: |
| `LevelTickEvent.Post` | `level_tick_post` | both | global | After a successful level tick pass on either logical side; never after a failed tick. |
| `LevelTickEvent.Pre` | `level_tick_pre` | both | global | Before a level's tick pass on either logical side. |
| `LivingBreatheEvent` | `living_breathe` | server | global | An entity's breathing this tick (`LivingBreatheEvent`, posted from `LivingEntity.baseTick` every tick for a living entity with the generic air logic): |
| `LivingChangeTargetEvent` | `living_change_target` | server | global | A mob is about to change its target. |
| `LivingConversionEvent.Post` | `living_conversion_post` | server | global | A mob converted into another type (NeoForge's `LivingConversionEvent.Post`): |
| `LivingConversionEvent.Pre` | `living_conversion_pre` | server | global | A mob is about to convert into another type (NeoForge's `LivingConversionEvent.Pre`, vanilla's `Mob.convertTo`): |
| `LivingDamageEvent.Post` | `living_damage_post` | server | global | NeoForge's `LivingDamageEvent.Post`: |
| `LivingDamageEvent.Pre` | `living_damage_pre` | server | global | The container is an API-owned scalar snapshot; the engine retains sequencing and normalization. |
| `LivingDeathEvent` | `living_death` | server | global | A mob or server player is about to die (NeoForge's `LivingDeathEvent`, vanilla's `LivingEntity.die`): |
| `LivingDeathEvent` | `mob_died` | server | global | A mob or server player died: |
| `LivingDeathEvent` | `mob_killed` | server | global | `player`'s melee blow killed the mob `entity` of `kind` (other deaths aren't told yet). |
| `LivingDeathEvent` | `player_died` | server | global | `player` died: where `ServerPlayer.die` starts, with the death message's key when the game knows it (`death.attack.lava`; none for a message it builds from the combat). |
| `LivingDestroyBlockEvent` | `living_destroy_block` | server | global | A mob is about to destroy a block (NeoForge's `LivingDestroyBlockEvent`): |
| `LivingDropsEvent` | `living_drops` | server | global | Not `loot_drops`: that is the loot-modifier step, which edits the stacks a table rolled (blocks, shearing, a mob's table). |
| `LivingDropsEvent` | `loot_drops` | server | global | A block broke or a mob died, and `drops` are the items about to drop, in the order they drop: |
| `LivingDrownEvent` | `living_drown` | server | global | An entity that can't breathe and has no air (`LivingDrownEvent`, posted from `LivingEntity.baseTick`), with vanilla's answers as the defaults: |
| `LivingEntityUseItemEvent.Finish` | `living_entity_use_item_finish` | both | global | NeoForge's `LivingEntityUseItemEvent.Finish`: |
| `LivingEntityUseItemEvent.Start` | `living_entity_use_item_start` | both | global | NeoForge's `LivingEntityUseItemEvent.Start`: |
| `LivingEntityUseItemEvent.Stop` | `living_entity_use_item_stop` | both | global | NeoForge's `LivingEntityUseItemEvent.Stop`: |
| `LivingEntityUseItemEvent.Stop` | `release_using` | both | item | `Item.releaseUsing` of `stack`: |
| `LivingEntityUseItemEvent.Tick` | `living_entity_use_item_tick` | both | global | NeoForge's `LivingEntityUseItemEvent.Tick`: |
| `LivingEntityUseItemEvent.Tick` | `on_use_tick` | both | item | `Item.onUseTick` of `stack`, used by `entity` with `remaining` ticks left, always above 0: |
| `LivingEquipmentChangeEvent` | `living_equipment_change` | server | global | A mob's, an armor stand's or a player's equipment slot took a different stack (NeoForge's `LivingEquipmentChangeEvent`, posted in `LivingEntity.collectEquipmentChanges`): |
| `LivingEvent.LivingJumpEvent` | `living_jump` | both | global | A living entity jumped (`LivingEvent.LivingJumpEvent`). |
| `LivingEvent.LivingJumpEvent` | `living_jump_velocity` | both | global | A living entity jumped (`LivingEvent.LivingJumpEvent`), with the jump's post-write velocity (`[f64; 3]`). |
| `LivingEvent.LivingVisibilityEvent` | `living_visibility` | server | global | How visible `entity` is to `looking` (NeoForge's `LivingVisibilityEvent`, last in `LivingEntity.getVisibilityPercent`): |
| `LivingExperienceDropEvent` | `living_experience_drop` | server | global | A dying mob or player `entity` of `kind` is about to drop `original` points of experience; the vanilla conditions have been checked. |
| `LivingFallEvent` | `fall_on` | server | block | An entity landed on a block state this part is attached to (`Block.fallOn`), after falling `event.distance` blocks. |
| `LivingFallEvent` | `living_fall` | both | global | A living entity is about to handle a fall (`LivingFallEvent`). |
| `LivingGetProjectileEvent` | `living_get_projectile` | both | global | `LivingEntity.getProjectile(weapon)` (NeoForge's `LivingGetProjectileEvent`) for a player (`player` and `name`) or a mob (`entity`, `kind`): |
| `LivingHealEvent` | `living_heal` | both | global | A living entity is about to heal. |
| `LivingIncomingDamageEvent` | `living_incoming_damage` | server | global | NeoForge's `LivingIncomingDamageEvent`: |
| `LivingKnockBackEvent` | `living_knockback` | server | global | NeoForge's `LivingKnockBackEvent`: |
| `LivingShieldBlockEvent` | `living_shield_block` | server | global | NeoForge's `LivingShieldBlockEvent`: |
| `LivingSwapItemsEvent.Hands` | `player_swap_hands` | server | global | Heard before a non-spectator player's swap-hands action. |
| `LivingUseTotemEvent` | `living_use_totem` | server | global | NeoForge's `LivingUseTotemEvent`: |
| `LoadingValidationCallback` | `validate_tickets` | server | global | `dimension`'s level has loaded the saved chunk tickets of `controller` (NeoForge's `LoadingValidationCallback.validateTickets`), before its first tick and after `level_load`, once for each open and each controller regist |
| `LootTableLoadEvent` | `loot_table_load` | server | global | A native mod's hook point (docs/modding/src/how-to/native-mods.md), declared in `hooks/*.rs` with the game's: |
| `MapDecorationType` | `map_decorations` | client | global | Icons a mod puts on map `map` each time it is drawn: |
| `MixinPowderSnowBlock and MixinLivingEntity)` | `extra_worn_stacks` | both | global | Stacks `entity` wears outside the vanilla equipment slots (an accessory mod's rings, charms or masks). |
| `MobDespawnEvent` | `mob_despawn` | server | global |  |
| `MobEffectEvent.Added` | `mob_effect_added` | server | global | NeoForge's `MobEffectEvent.Added`, vanilla's `MobEffect.onEffectStarted`: |
| `MobEffectEvent.Added` | `mob_effect_added_detail` | server | global | A mob or player was given the effect `effect` (a qualified name, vanilla's and a content mod's alike), after the change (`LivingEntity.addEffect`; Bukkit's `EntityPotionEffectEvent`). |
| `MobEffectEvent.Applicable` | `mob_effect_applicable` | server | global | NeoForge's `MobEffectEvent.Applicable`, vanilla's `LivingEntity.canBeAffected`: |
| `MobEffectEvent.Expired` | `mob_effect_expired` | server | global | NeoForge's `MobEffectEvent.Expired`, vanilla `LivingEntity.tickEffects`: |
| `MobEffectEvent.Remove` | `mob_effect_remove` | server | global | NeoForge's `MobEffectEvent.Remove`, vanilla `LivingEntity.removeEffect`: |
| `MobSpawnEvent.PositionCheck` | `mob_spawn_position_check` | server | global | NeoForge's `MobSpawnEvent.PositionCheck`: |
| `MobSpawnEvent.SpawnPlacementCheck` | `mob_spawn_placement_check` | server | global |  |
| `MobSplitEvent` | `mob_split` | server | global | A slime, magma cube or sulfur cube is dying and about to split into smaller ones (NeoForge's `MobSplitEvent`, vanilla's `AbstractCubeMob.remove`): |
| `ModConfigEvent.Loading` | `config_loading` | both | global | A registered config was read (`ModConfigEvent.Loading`): |
| `ModConfigEvent.Reloading` | `config_reloading` | both | global | A loaded config's file changed on disk (`ModConfigEvent.Reloading`): |
| `ModConfigEvent.Reloading (a ModConfigSpec value set on the config screen)` | `setting_changed` | client | global | The player changed setting `key` of mod `mod_id` on its page in Options > Mods (`Registrar::register_setting`); the new value is kept already, so read it with `setting_bool` and its siblings. |
| `ModConfigEvent.Unloading` | `config_unloading` | server | global | A `Server` config is dropped as its server stops (`ModConfigEvent.Unloading`), after `server_stopping`; the next world reads it again. |
| `ModContainer.registerConfig` | `register_configs` | both | global | The config files native mods keep (NeoForge's `registerConfig`): |
| `ModelEvent.BakingCompleted` | `model_baking_completed` | client | global |  |
| `ModelEvent.ModifyBakingResult (block and standalone bake-time subset)` | `modify_baking_result` | client | global | Inspect or edit the candidate block and standalone geometry after baking and before publication, once per client resource load that reaches this stage. |
| `ModelEvent.ModifyBakingResult (item model bake-time subset)` | `modify_baked_item_model` | client | global | Inspect an item model's freshly baked quads and add quads to it, such as an emissive overlay drawn at full light. |
| `ModelEvent.RegisterLoaders` | `register_model_loaders` | client | global |  |
| `ModelEvent.RegisterStandalone` | `standalone_models` | client | global | Models no blockstate names, registered once on the client before resources load. |
| `ModelProperty (the typed key of ModelData.Builder.with)` | `register_model_properties` | client | global | The typed properties a mod's block entities put in their model data (NeoForge's `ModelProperty`, see `docs/design/mod-api/model-data.md`): |
| `ModifyCustomSpawnersEvent` | `custom_spawner_tick` | server | global | `CustomSpawner.tick` for a spawner a mod added with `modify_custom_spawners`: |
| `ModifyCustomSpawnersEvent` | `modify_custom_spawners` | server | global |  |
| `ModifyDefaultComponentsEvent` | `modify_default_components` | both | global | NeoForge 26.3's ModifyDefaultComponentsEvent: |
| `ModMismatchEvent` | `mod_mismatch` | both | global |  |
| `MovementInputUpdateEvent` | `movement_input` | client | global | Local player movement input, after reading it and before applying it. |
| `none` | `closing_save_screen_draw` | client | global | Draw the complete saving-world frame in GUI pixels with `event.draw` and return `Some(())` to replace the default presentation. |
| `none` | `hands_busy` | client | global | Whether this window's player has busy hands (`LocalPlayer.isHandsBusy`): |
| `none` | `station_closing` | server | global | A workstation `PlayerRef::open_station` opened is closing for `player` (UUID): |
| `none` | `vehicle_can_sprint` | client | global | Whether this window's player may sprint on what they ride (`LocalPlayer.vehicleCanSprint`): |
| `none (a command's executor is part of the Brigadier node added in RegisterCommandsEvent; CommandEvent only watches executions)` | `run_mod_command` | server | global |  |
| `none (a Java menu overrides AbstractContainerMenu.quickMoveStack; no event)` | `menu_quick_move` | server | block_entity | A player shift-clicked slot `slot` of the menu of the mod block entity at `pos` (`AbstractContainerMenu.quickMoveStack`, the method a Java menu overrides), on the server, before the game's own routing: |
| `none (a Mixin accessor in NeoForge: SinglePoolElement.template)` | `jigsaw_pool_expanded` | server | global |  |
| `none (a mixin cancels EditBox.renderWidget at HEAD)` | `text_field_draw` | client | global | A text field of the game's own screens (`EditBox.renderWidget`: |
| `none (a Mixin making the vehicle implement PlayerRideableJumping)` | `vehicle_can_jump` | both | global | `PlayerRideableJumping.canJump` for a vehicle the game does not jump natively (anything but a saddled horse, donkey, mule, camel or nautilus): |
| `none (a Mixin making the vehicle implement PlayerRideableJumping)` | `vehicle_riding_jump` | server | global | `PlayerRideableJumping.handleStartJump` and `handleStopJump` for a vehicle a mod's `vehicle_can_jump` allowed: |
| `none (a Mixin on the vehicle's onPlayerJump)` | `vehicle_jump_released` | client | global | The local player released the jump bar on `vehicle`, a vehicle a mod's `vehicle_can_jump` allowed, with `power` 1 to 100: |
| `none (a Mixin target in NeoForge: ChunkGenerator.tryGenerateStructure)` | `structure_start_check` | server | global |  |
| `none (a Mixin target in NeoForge: EndPlatformFeature.createEndPlatform)` | `end_platform_create` | server | global | The End's arrival platform is about to be built (`EndPlatformFeature.createEndPlatform`, called when something arrives in the End through a portal or a player's first arrival). |
| `none (a Mixin target in NeoForge: Feature.place of LakeFeature` | `feature_placing` | server | global |  |
| `none (a Mixin target in NeoForge: SpikeFeature.getSpikesForLevel)` | `end_spikes` | server | global | The obsidian pillars of the main End island are being decided (`SpikeFeature.getSpikesForLevel`, which the End spike feature, the dragon fight's crystals and the respawn ritual all ask, and which YUNG's Better End Island |
| `none (a Mixin target in NeoForge: StructureTemplate.placeInWorld)` | `structure_template_placed` | server | global | `StructureTemplate.placeInWorld` has placed `template` (its id; empty for a template read from elsewhere) at `origin`, turned by `rotation` and `mirror`: |
| `none (a Mixin target in NeoForge: StructureTemplate.placeInWorld)` | `structure_template_placing` | server | global | `StructureTemplate.placeInWorld` is about to place `template` (its id; empty for a template read from elsewhere) at `origin`, turned by `rotation` and `mirror`: |
| `none (a mod's own vanilla LevelTicks; NeoForge adds no event for it)` | `mod_block_tick` | server | global | A tick a mod scheduled for the block at `pos` with `LevelRef::schedule_mod_tick` (or a level host's `schedule_mod_tick`) is due: |
| `none (a NeoForge mod reads AbstractContainerScreen.leftPos and cannot move it)` | `screen_room` | client | global | Room for a mod's own panel right of the open container screen's window, in GUI pixels: |
| `none (AbstractWidget's setters in ScreenEvent.Init.Post)` | `widget_layout` | client | global | The title or the pause screen places one of its buttons, for a mod that lays the menu out its own way (a listener of `ScreenEvent.Init.Post` that calls `setX`, `setWidth`, `visible`, `active` and `setMessage` on the scre |
| `none (an armor stand is a LivingEntity there; Horizon's is not)` | `entity_damaged_detail` | server | global | An entity that `living_damage_post` never hears, today an armor stand, was hit by damage of `damage_type` (`minecraft:player_attack`, `minecraft:explosion`...) from the entity `causing` (its network id; the victim's own |
| `none (BaseFlowingFluid.getTickDelay` | `fluid_rules` | server | fluid | How a mod's world fluid flows at `pos`, starting from what it declared (NeoForge's `BaseFlowingFluid` and `FluidType` getters: |
| `none (Block.updateEntityAfterFallOn; dropped-item contact)` | `item_after_vertical_collision` | both | block | `native_item_after_vertical_collision` lends a dropped item's active stack after vertical collision response, before block effects, merging and pickup. |
| `none (BlockEvent.FluidPlaceBlockEvent covers only fluids making stone and the like` | `block_spread` | server | global | On an authoritative server, a fluid flows or fire spreads from `from` into `to` (`kind` is `fluid` or `fire`): |
| `none (Bukkit's AsyncPlayerPreLoginEvent carries the profile; NeoForge's PlayerNegotiationEvent is not cancellable)` | `player_login_profile` | server | global | A player's game profile at login, before the server sends the login success: |
| `none (Bukkit's PlayerArmorStandManipulateEvent)` | `armor_stand_manipulate` | server | global | A player takes an item from an armor stand or puts one on it (`ArmorStand.interact`, after the stand's disabled-slot checks and `swapItem`'s take/put locks, before anything moves): |
| `none (Bukkit's PlayerHandshakeEvent; NeoForge has no handshake event)` | `player_handshake` | server | global |  |
| `none (Button.OnPress of a ScreenEvent.Init.Post listener)` | `screen_button_pressed` | client | global | A left press landed on the button `mod_id` added to `screen` with `ScreenButton::with_action(.., action)` (`Button.OnPress`), after its click sound. |
| `none (client mining prediction)` | `client_mining_predict` | client | global | Veto a predicted client dig after the interaction mapping and vanilla eligibility checks. |
| `none (client mods use a mixin on ClientLevel)` | `sky_environment` | client | global | The time of day and the rain and thunder levels this client draws the world with, `partial` ticks past the last tick: |
| `none (ClientAdvancements.update fires no event; AdvancementEvent is server side)` | `client_advancements_updated` | client | global | The client's advancements changed (`ClientAdvancements.update`, at RETURN): |
| `none (ClientChatEvent is for chat messages; client commands are added by RegisterClientCommandsEvent)` | `command` | client | global | A command the local player typed or clicked in chat, without its slash, before the server and Horizon's commands see it: |
| `none (ClientStatusPacketListener.handleStatusResponse fires no event)` | `server_status_received` | client | global | A server answered a Multiplayer list ping (`ServerStatusPinger`'s `handleStatusResponse`): |
| `none (CommandEvent runs after parsing)` | `registered_player_command` | server | global | A player submitted a command whose root appears in the mod command tree and whose root permission the player meets. |
| `none (ConnectScreen.startConnecting fires no event)` | `client_connecting` | client | global | Before this client connects to a server (`ConnectScreen.startConnecting`, at HEAD): |
| `none (Container.setChanged has no bus event)` | `contents_changed` | server | block | A server-only, non-cancellable backing-block notice at Container.setChanged / BlockEntity.setChanged, after the write and before dirty/comparator updates. |
| `none (Create contraptions)` | `structure_block_attack` | server | global | A player swung at (left-clicked) a block a moving structure carries: |
| `none (Create contraptions: ContraptionInteractionPacket)` | `structure_block_use` | server | global | A player used (right-clicked) a block a moving structure carries: |
| `none (Create contraptions: MovementBehaviour.tick)` | `block_entity_carried_tick` | server | block_entity |  |
| `none (CreativeModeInventoryScreen.selectTab fires no event)` | `creative_tab_selected` | client | global | The creative screen switched tab (`CreativeModeInventoryScreen.selectTab`, at HEAD: |
| `none (Curios' MixinPiglinAi` | `extra_worn_stacks` | both | global | Stacks `entity` wears outside the vanilla equipment slots (an accessory mod's rings, charms or masks). |
| `none (Curios' SlotChangeEvent)` | `mod_slot_changed` | server | global | A mod's own equipment slot has changed: |
| `none (Curios' SlotChangeEvent.Pre)` | `mod_slot_will_change` | server | global | A mod's own equipment slot is about to change: |
| `none (CustomBlockModelDefinition.instantiate of a type RegisterBlockStateModels registers; NeoForge adds no event for it)` | `instantiate_block_state_definition` | client | global | A blockstate file whose `neoforge:definition_type` a mod registered (`register_block_state_models`) is read: |
| `none (Entity Model Features EMFAnimationApi)` | `cem_animation_end` | client | global | After a resource pack's custom entity model animated (EMF's `EMFAnimationHook.onAnimationEnd`): |
| `none (Entity Model Features EMFAnimationApi)` | `cem_animation_start` | client | global | Before a resource pack's custom entity model animates (OptiFine CEM / Entity Model Features `.jem` animations; EMF's `EMFAnimationHook.onAnimationStart`, its vanilla-model and pause conditions and its singleton animation |
| `none (EntityRenderDispatcher.renderShadow fires no event)` | `entity_shadow` | client | global | `EntityRenderDispatcher.renderShadow` for a mob's blob shadow: |
| `none (EntityTeleportEvent names no cause)` | `player_teleport_cause` | server | global | A server player was teleported from `from` to `to`, now in `dimension` (Bukkit's `PlayerTeleportEvent.getCause()`), after the move. |
| `none (EntityTeleportEvent.TeleportCommand fires before the move and can cancel it; this hook is told after the move)` | `player_teleported` | server | global | A server player a command teleported (NeoForge's `EntityTeleportEvent`, for a player): |
| `none (FluidUtil.getFirstStackContained over Capabilities.Fluid.ITEM` | `contained_fluid` | client | item |  |
| `none (Forge's IBaseRailExtension.onMinecartPass is gone in NeoForge 26.3)` | `minecart_pass` | server | block |  |
| `none (fork addition; see travel-and-move.md` | `entity_move` | server | global | One physical `Entity.move` invocation (arismoko/horizon#2414, design arismoko/horizon#2308, the maintainer ruling of the same issue): |
| `none (Horizon declares a block's screen through hooks; NeoForge registers a Screen class per menu with RegisterMenuScreensEvent)` | `screen` | both | block_entity | A menu opens on this client for block `block`, a mod's: |
| `none (Horizon mod crafting menus lend ingredient containers)` | `recipe_sources` | server | global | Additional ingredient containers for server player `player` placing or checking a recipe in the mod crafting menu `menu` (`namespace:path`) at `pos`. |
| `none (Horizon mod menus expose linked container slots)` | `menu_links` | server | global | Containers exposed by linked slots of server player `player`'s open mod menu `menu` (`namespace:path`) at `pos`. |
| `none (Horizon's replays; NeoForge has no replay playback)` | `replay_advanced` | client | global | A once-a-frame sample of the replay's clock, on a frame it moved: |
| `none (Horizon's replays; NeoForge has no replay playback)` | `replay_closed` | client | global | The replay of `recording` closed, whatever closed it: |
| `none (Horizon's replays; NeoForge has no replay playback)` | `replay_open_failed` | client | global | A `replay_open` the game accepted opened nothing: |
| `none (Horizon's replays; NeoForge has no replay playback)` | `replay_opened` | client | global | A replay is open and its first frame is set up: |
| `none (Horizon's video export)` | `export_ended` | client | global | A mod-started video export ended. |
| `none (Horizon-only; Camera.setupPerspective's zFar has no NeoForge event)` | `compute_far_plane` | client | global | World far plane in blocks (`zFar` of `Camera.setupPerspective`, vanilla's `Camera.depthFar`), after the engine computed it from render and cloud distance and before the projection is built. |
| `none (Horizon-only; ItemEntityPickupEvent.Post has no partial-pickup notice)` | `item_picked_up_partial` | server | global |  |
| `none (Horizon-only; NeoForge has no counterpart)` | `block_render_visibility` | client | block | Hides a block state from the mesher: |
| `none (Horizon-only; NeoForge has no counterpart)` | `celestial_sky` | client | global | Add textured triangles to the main view's camera-relative sky, before the celestial bodies. |
| `none (Horizon-only; NeoForge has no counterpart)` | `emissive` | client | global | At most 32 pairs of already-loaded base and transparent overlay sprites. |
| `none (Horizon-only; NeoForge has no counterpart)` | `minimap` | client | global | The minimap a native mod shows: |
| `none (Horizon-only; NeoForge has no counterpart)` | `panel_event` | client | global | The player did `event` on mod `mod_id`'s panel (`native_panel_items`): |
| `none (Horizon-only; NeoForge has no counterpart)` | `render_needs` | client | global | Asked as a frame is built and drawn: |
| `none (Horizon-only; NeoForge has no counterpart)` | `shader_params` | client | global | The values native mods hand their shader packs in this frame, `partial` ticks past the last tick (0 to 1): |
| `none (Horizon-only; NeoForge has no counterpart)` | `visuals` | client | global | The world frame's local, world-space rim and colored-light sources. |
| `none (Horizon-only; NeoForge has no counterpart)` | `world_view_drawn` | client | global | A world view is drawn (see [`WorldViewDrawn`]): |
| `none (Horizon-only; NeoForge has no counterpart)` | `world_views` | client | global |  |
| `none (Horizon-only; NeoForge has no counterpart); an opt-in gate for a hook` | `entity_tick_listened` | server | global | Whether a mod listens to `entity_tick_pre` and `entity_tick_post`: |
| `none (Horizon-only; NeoForge has no counterpart); an opt-in gate for a hook` | `hears_projectile_impacts` | server | global | Whether a mod hears projectiles' impacts (`native_projectile_impact`): |
| `none (Horizon-only; NeoForge has no counterpart); an opt-in gate for a hook` | `living_equipment_listened` | server | global | No longer needed: the game reads every mob's and connected player's equipment each tick, and tells `living_equipment_change`, whenever an enabled mod subscribes to that hook. |
| `none (Horizon-only; ViewportEvent.ComputeFov is the nearest way to change the view)` | `zoom` | client | global | The zoom a native mod asks for, applied while playing (the spyglass's own view wins): |
| `none (Item.interactLivingEntity)` | `item_interact_mob` | both | item | `ItemStack.interactLivingEntity`: |
| `none (JEI IRecipeTransferHandler` | `menu_transfer` | server | menu |  |
| `none (LivingDeathEvent fires before the death)` | `living_death_post` | server | global | A mob or server player's death has finished (Fabric's `ServerLivingEntityEvents.AFTER_DEATH`, vanilla's `LivingEntity.die` at its `broadcastEntityEvent`): |
| `none (LivingHealEvent has no cause)` | `living_heal_cause` | both | global | A living entity healed by `amount` after `living_heal` let the heal through, and `cause` says why: |
| `none (MapRenderer.MapInstance.updateTexture fires no event)` | `map_texture_pixels` | client | global | Before a map's 128 by 128 texture is uploaded (`MapRenderer.MapInstance.updateTexture`, after the pixels are filled from the map's colours): |
| `none (Mixins on Entity.setRemainingFireTicks)` | `entity_set_fire_ticks` | server | global | `Entity.setRemainingFireTicks` for a player, a guest or a mob: |
| `none (Mixins on ServerLevel.levelEvent)` | `level_event_play` | server | global | `ServerLevel.levelEvent(source, id, pos, data)`: |
| `none (MobEffectEvent.Remove is asked before; NeoForge has no after-removal event)` | `mob_effect_removed` | server | global | The resolved `EffectKey` `effect` (amplifier `amplifier`) left the living entity `entity` (a [`LivingRef`], the player's own included) by a removal: |
| `none (MouseHandler.turnPlayer fires no event; CalculatePlayerTurnEvent only changes the options)` | `mouse_look_delta` | client | global | The raw mouse movement a grabbed player's view is about to turn by this frame (`MouseHandler.accumulatedDX` and `accumulatedDY`, in pixels, before sensitivity, the cinematic camera and inversion), once a frame, before `c |
| `none (NeoForge 26.3 has no bucket-fill event)` | `fill_bucket` | server | global | A player fills (`stack` an empty bucket) or empties a bucket at `pos`: |
| `none (NeoForge 26.3 has no glowing or team colour override)` | `entity_outline` | client | global | Whether an entity the client draws has the glowing outline, and in which colour (`Entity.isCurrentlyGlowing` and `getTeamColor`, what Fabric's and NeoForge's glowing and team colour overrides change). |
| `none (NeoForge 26.3 has no such event)` | `player_commands_sent` | server | global | The command tree a server sends a player (NeoForge's and Paper's "commands sent to a player" stage): |
| `none (NeoForge adds ColorResolvers with RegisterColorHandlersEvent.ColorResolvers; it does not retint a biome's own colours)` | `biome_colors` | client | global | Change the colours of `biome` (`minecraft:plains`) on this client: |
| `none (NeoForge has no camera type event)` | `camera_type_cycle` | client | global | `key.togglePerspective` (F5) is cycling the window's camera type (`Minecraft.handleKeybinds` calling `Options.setCameraType(getCameraType().cycle())`): |
| `none (NeoForge has no cause)` | `player_game_mode_cause` | server | global | A server player's game mode changed from `from` to `to` (Bukkit's `PlayerGameModeChangeEvent.getCause()`), heard after `player_game_mode_changed` has let it through and the new mode is applied. |
| `none (NeoForge has no client after-break event)` | `client_player_broke_block` | client | global | The window's own player broke the block `state` at `pos` in the client's level (Fabric's `ClientPlayerBlockBreakEvents.AFTER`, vanilla `MultiPlayerGameMode.destroyBlock` once its `setBlock` took): |
| `none (NeoForge has no connection event)` | `connection_accepted` | server | global |  |
| `none (NeoForge has no counterpart in the game; recipe viewers define their own API)` | `screen_exclusion_areas` | client | global | The hook `native_screen_exclusion` asks: |
| `none (NeoForge has no counterpart; IBlockExtension.getRelocability is unrelated)` | `piston_carries_block_entity` | both | block | Whether a piston carries your block `state` at `pos` with its block entity: |
| `none (NeoForge has no direct equivalent; Bukkit's InventoryPickupItemEvent)` | `hopper_pickup_item` | server | global | A hopper at `pos` is about to pick up `count` of `item`. |
| `none (NeoForge has no event for a container click)` | `container_click` | server | global | Paper's `InventoryClickEvent` for a click in the player's own inventory menu (`window` 0) or in an open block container menu (a chest, barrel, shulker box, hopper, dispenser, furnace, brewing stand or the ender chest), a |
| `none (NeoForge has no event for Block.destroy; BreakEvent fires before the removal)` | `player_destroyed_block` | server | global |  |
| `none (NeoForge has no flight toggle event; Bukkit's PlayerToggleFlightEvent)` | `player_toggle_flight` | server | global | A player's client started (`flying`) or stopped flying (vanilla's `handlePlayerAbilities`, which honours it only for a player who may fly: |
| `none (NeoForge has no generic tab completion event)` | `tab_complete` | server | global | A guest asked to complete `command`; owned API `Suggestion` records may be added to or filtered from `suggestions`. |
| `none (NeoForge has no hopper event)` | `prepare_hopper_transfer` | server | global | A hopper at `pos` began an item transfer attempt. |
| `none (NeoForge has no log event; mods add a Log4j appender)` | `console_line` | server | global |  |
| `none (NeoForge has no login start event)` | `player_login_start` | server | global |  |
| `none (NeoForge has no menu blur event)` | `menu_background` | client | global | The normal menu blur request, before finite/range validation. |
| `none (NeoForge has no player move event; PlayerTickEvent covers the tick)` | `player_move` | server | global |  |
| `none (NeoForge has no raw play-packet receive event)` | `client_packet` | client | global |  |
| `none (NeoForge has no raw play-packet send event)` | `client_packet_send` | client | global | A play packet the window's game is about to send to the server (`Connection.send`): |
| `none (NeoForge has no resource-pack status event)` | `resource_pack_status` | server | global | A server player's client answered a resource pack in play (vanilla's `ServerboundResourcePackPacket`): |
| `none (NeoForge has no resource-pack status event)` | `resource_pack_status_v2` | server | global | `resource_pack_status` with the id of the pack the answer is for (`ServerboundResourcePackPacket.id`: |
| `none (NeoForge has no set-block event; IBlockExtension.onBlockStateChange is the block part hook on_block_state_change` | `block_changed` | server | global | An authoritative server committed a changed state through `Level.setBlock`. |
| `none (NeoForge has no sign-editing event)` | `sign_changed` | server | global | A player finished editing a sign: |
| `none (NeoForge has no sprint event)` | `player_sprint` | server | global | A server player's sprint started or stopped: |
| `none (NeoForge has no structure growth event)` | `structure_grow` | server | global | A tree, mushroom or fungus grew from `source` (a sapling's random tick, a fungus, or a feature placed through the level): |
| `none (NeoForge has no such event)` | `allow_bed` | server | global | Whether the block `state` at `pos` is a bed for the player `entity` (a [`LivingRef`]) lying or about to lie there (Fabric's `EntitySleepEvents.ALLOW_BED`, vanilla `LivingEntity.checkBedExists` and `startSleeping`'s bed c |
| `none (NeoForge has no such event)` | `anvil_damaged` | server | global | An anvil at `pos` took damage, changing its block from `from` to `to`. |
| `none (NeoForge has no such event)` | `beacon_state_change` | server | global | A beacon at `pos` activated or deactivated after its beam was checked. |
| `none (NeoForge has no such event)` | `block_break_progress_update` | server | global | A server guest's block-breaking animation changed to `progress` at `pos` (0 through 9). |
| `none (NeoForge has no such event)` | `block_cook` | server | global | A block finished cooking `item` into `result` at `pos`. |
| `none (NeoForge has no such event)` | `block_dispense_armor` | server | global | A dispenser equipped `item` on the first eligible `target` in front of its block at `pos`. |
| `none (NeoForge has no such event)` | `block_fade` | server | global | A block at `pos` is about to fade from `from` to `to` because of melting or coral death. |
| `none (NeoForge has no such event)` | `block_failed_dispense` | server | global | A dispenser at `pos` failed to dispense `item`. |
| `none (NeoForge has no such event)` | `block_form` | server | global | Precipitation is about to form ice or place or thicken snow at `pos`. |
| `none (NeoForge has no such event)` | `block_lock_check` | server | global | A guest's block inventory lock check at `pos`. |
| `none (NeoForge has no such event)` | `block_pattern_cell` | server | global | One cell of a vanilla block pattern is being matched (`BlockPattern.matches`, the `BlockInWorld` predicate of one key). |
| `none (NeoForge has no such event)` | `block_receive_game` | server | global | A sculk sensor or shrieker received a vibration for `event` at `pos`. |
| `none (NeoForge has no such event)` | `block_shear_entity` | server | global | A dispenser sheared `entity` of kind `kind` at the block in front of its own block at `pos`, after the shearing effects. |
| `none (NeoForge has no such event)` | `brewing_complete` | server | global | A brewing stand finished brewing at `pos`, after its bottle contents were changed. |
| `none (NeoForge has no such event)` | `brewing_fuel` | server | global | A brewing stand at `pos` consumed `fuel` and gained brewing fuel. |
| `none (NeoForge has no such event)` | `brewing_start` | server | global | A brewing stand at `pos` began brewing `ingredient`, after fuel and the timer were set. |
| `none (NeoForge has no such event)` | `campfire_start` | server | global | An item was placed on a campfire at `pos` and began cooking. |
| `none (NeoForge has no such event)` | `compost_item` | server | global | A player added a compostable item to the composter at `pos`. |
| `none (NeoForge has no such event)` | `crafter_craft` | server | global | A crafter at `pos` completed recipe `recipe`. |
| `none (NeoForge has no such event)` | `creeper_ignite` | server | global | A player ignited a creeper with an item. |
| `none (NeoForge has no such event)` | `creeper_power` | server | global | Lightning charged a creeper. |
| `none (NeoForge has no such event)` | `dragon_change_phase` | server | global |  |
| `none (NeoForge has no such event)` | `dragon_egg_form` | server | global | The Ender Dragon fight is about to place its first dragon egg at `pos`. |
| `none (NeoForge has no such event)` | `dragon_fight_won` | server | global | The Ender Dragon fight is won (`EnderDragonFight.setDragonKilled`), on every win, not only the first. |
| `none (NeoForge has no such event)` | `enchant_item` | server | global | A server player applied an enchantment at `pos`; `item` is the finished item and `levels` the levels charged. |
| `none (NeoForge has no such event)` | `ender_chest_opened` | server | global | A guest opened an ender chest: |
| `none (NeoForge has no such event)` | `entities_load` | server | global | Entities from `chunk` finished loading into the server world. |
| `none (NeoForge has no such event)` | `entities_unload` | server | global | Entities in `chunk` left the active server world and were queued for saving. |
| `none (NeoForge has no such event)` | `entity_break_door` | server | global | A mob broke the door at `pos`. |
| `none (NeoForge has no such event)` | `entity_breed` | server | global | Two mobs completed a breeding action. |
| `none (NeoForge has no such event)` | `entity_can_glide` | server | global | Whether the player `entity` (a [`LivingRef`]) may glide with what it wears or holds now (Fabric's `EntityElytraEvents.ALLOW`, vanilla `LivingEntity.canGlide`): |
| `none (NeoForge has no such event)` | `entity_change_block` | server | global | A mob changed a block at `pos`, after the new state was applied. |
| `none (NeoForge has no such event)` | `entity_changed_dimension` | server | global | `entity`, which is not a player, has arrived in another level (Fabric's `ServerEntityLevelChangeEvents.AFTER_ENTITY_CHANGE_LEVEL`): |
| `none (NeoForge has no such event)` | `entity_custom_glide` | server | global | Whether the player `entity` (a [`LivingRef`]) may glide without a glider worn or held (Fabric's `EntityElytraEvents.CUSTOM`): |
| `none (NeoForge has no such event)` | `entity_enter_block` | server | global | A bee entered the hive at `pos` and was stored there. |
| `none (NeoForge has no such event)` | `entity_enter_love_mode` | server | global | A mob entered love mode after player interaction. |
| `none (NeoForge has no such event)` | `entity_enter_love_mode_pre` | server | global | An eligible adult `animal` is about to enter love mode in `level` after feeding. |
| `none (NeoForge has no such event)` | `entity_portal` | server | global | A server entity finished its portal wait and is beginning to leave `dimension` through `pos`. |
| `none (NeoForge has no such event)` | `entity_pose_change` | server | global | A guest player's synchronized pose changed from `from` to `to`. |
| `none (NeoForge has no such event)` | `entity_shoot_bow` | server | global | A player bow or crossbow launched an arrow with `force`, after the projectile entered the level. |
| `none (NeoForge has no such event)` | `entity_tame` | server | global | A mob became tamed after its owner and persistent state were set. |
| `none (NeoForge has no such event)` | `entity_teleport` | server | global | A server entity was moved by a same-level teleport command, after its position changed. |
| `none (NeoForge has no such event)` | `entity_toggle_glide` | server | global | A guest's fall flying state changed on the server. |
| `none (NeoForge has no such event)` | `exp_bottle` | server | global | An experience bottle broke and its experience was awarded. |
| `none (NeoForge has no such event)` | `firework_explode` | server | global | A firework rocket completed its explosion effects. |
| `none (NeoForge has no such event)` | `fluid_level_change` | server | global | A flowing fluid at `pos` is about to change level. |
| `none (NeoForge has no such event)` | `fluid_tick` | server | global | The fluid at `pos` is about to run its scheduled tick (`FlowingFluid.tick`). |
| `none (NeoForge has no such event)` | `furnace_burn` | server | global | A furnace at `pos` consumed fuel and began or resumed burning it. |
| `none (NeoForge has no such event)` | `furnace_extract` | server | global | A server player took an output from a furnace at `pos`; `item` is the output item id and `count` is how many were taken. |
| `none (NeoForge has no such event)` | `furnace_smelt` | server | global | A furnace finished smelting `item` into `result` at `pos`. |
| `none (NeoForge has no such event)` | `furnace_start_smelt` | server | global | A furnace at `pos` began cooking `item` (its cooking timer advanced from zero). |
| `none (NeoForge has no such event)` | `heart_blink` | client | global | The local player's vanilla heart blink for this HUD frame. |
| `none (NeoForge has no such event)` | `hotbar_scrolled` | client | global | The mouse wheel or a controller bumper moved the local player's selected hotbar slot from `old_slot` to `new_slot` (0 to 8; Fabric's `ClientHotbarScrollEvents.AFTER`), after `mouse_scrolling` let it through. |
| `none (NeoForge has no such event)` | `inventory_block_start` | server | global | A server player is about to open an inventory supplied by a block at `pos`. |
| `none (NeoForge has no such event)` | `item_spawn` | server | global | A dropped item entity was successfully added to the server level. |
| `none (NeoForge has no such event)` | `leaves_decay` | server | global | A non-persistent leaf block at distance 7 is about to decay at `pos`. |
| `none (NeoForge has no such event)` | `lightning_strike` | server | global | A server lightning bolt is about to be created. |
| `none (NeoForge has no such event)` | `modify_dimension_attributes` | server | global | The environment attributes a mod sets on the dimension type `dimension_type` (`minecraft:overworld`, `minecraft:the_nether`, `minecraft:the_end`, a data pack's or another mod's type) while a world opens, before its playe |
| `none (NeoForge has no such event)` | `moisture_change` | server | global | Farmland at `pos` is about to change moisture from `from` to `to`. |
| `none (NeoForge has no such event)` | `passenger_position` | both | global | The mob `vehicle` of type `kind` seats `passenger`, its rider at `index` in `getPassengers` (0 the first, controlling one), after it moved (`Entity.positionRider`). |
| `none (NeoForge has no such event)` | `player_attack_cooldown_reset` | server | global | A server player reset their attack strength by swinging (`handlePunch`). |
| `none (NeoForge has no such event)` | `player_bucket_entity` | server | global | A server player caught a mob in a bucket, after it was removed and the filled bucket was given. |
| `none (NeoForge has no such event)` | `player_change_beacon_effect` | server | global | A server player changed a beacon's selected effects, after they were stored. |
| `none (NeoForge has no such event)` | `player_deep_sleep` | server | global | A server player has slept for 100 ticks in a bed and now counts as deeply asleep for the night-skip check. |
| `none (NeoForge has no such event)` | `player_egg_throw` | server | global | A server player threw an egg, after its projectile was launched and the use was applied. |
| `none (NeoForge has no such event)` | `player_elytra_boost` | server | global | A server player used a firework rocket to boost while gliding, after the rocket was launched and consumed. |
| `none (NeoForge has no such event)` | `player_exp_cooldown_change` | server | global | A server player's XP orb pickup cooldown changed to `ticks`. |
| `none (NeoForge has no such event)` | `player_flower_pot_manipulate` | server | global | A server player put a plant into a flower pot, after the potted block state was stored and the item consumed. |
| `none (NeoForge has no such event)` | `player_insert_lectern_book` | server | global | A server player inserted a book into a lectern, after the block entity and inventory changed. |
| `none (NeoForge has no such event)` | `player_item_frame_change` | server | global | A server player changed an item frame after its contents or rotation changed. |
| `none (NeoForge has no such event)` | `player_item_mend` | server | global | Mending is about to repair a server player's item with experience from an orb. |
| `none (NeoForge has no such event)` | `player_lectern_page_change` | server | global | A server player changed the page of a lectern, after its page and redstone pulse changed. |
| `none (NeoForge has no such event)` | `player_loom_pattern_select` | server | global | A server player selected a loom pattern, after the loom menu accepted the button. |
| `none (NeoForge has no such event)` | `player_map_filled` | server | global | A server player filled an empty map, after the filled map and its saved data were created. |
| `none (NeoForge has no such event)` | `player_name_entity` | server | global | A server player named a mob with a name tag, after its name and persistence changed and the tag was consumed. |
| `none (NeoForge has no such event)` | `player_open_sign` | server | global | A server player opened a sign for editing, after the editor state was made. |
| `none (NeoForge has no such event)` | `player_pickup_arrow` | server | global | A server player picked up an arrow after it was removed and its pickup was applied. |
| `none (NeoForge has no such event)` | `player_recipe_book_click` | server | global | A server player's recipe book requested a known recipe be placed in their crafting grid. |
| `none (NeoForge has no such event)` | `player_shield_disable` | server | global | A server player's shield was disabled by a blocked melee hit. |
| `none (NeoForge has no such event)` | `player_spawn_location` | server | global | A player who joined is about to be placed (Paper's `AsyncPlayerSpawnLocationEvent`), after their saved position, level and rotation are read, a new player's world spawn included, and before the login packet is built. |
| `none (NeoForge has no such event)` | `player_start_spectating_entity` | server | global |  |
| `none (NeoForge has no such event)` | `player_stonecutter_recipe_select` | server | global | A server player selected a stonecutter recipe, after the menu accepted its button. |
| `none (NeoForge has no such event)` | `player_stop_spectating_entity` | server | global | A server player stopped spectating `entity_id`, after their camera returned to the player. |
| `none (NeoForge has no such event)` | `player_swap_with_equipment_slot` | server | global | A server player swapped their main and off hands, after both inventory slots changed. |
| `none (NeoForge has no such event)` | `player_take_lectern_book` | server | global | A server player took the book from a lectern, after the menu and block entity changed. |
| `none (NeoForge has no such event)` | `player_teleport_end_gateway` | server | global | A server player is about to travel through an End gateway at `gateway`. |
| `none (NeoForge has no such event)` | `player_toggle_entity_age_lock` | server | global | A server player toggled an ageable mob's age lock with a golden dandelion, after the lock and item use changed. |
| `none (NeoForge has no such event)` | `player_trade` | server | global | A server player completed a villager or wandering trader trade. |
| `none (NeoForge has no such event)` | `player_unleash_entity` | server | global | A server player removed an entity's leash, after it was cleared. |
| `none (NeoForge has no such event)` | `player_velocity` | server | global | A server applied `velocity` to a player, when syncing changed motion to that player's client. |
| `none (NeoForge has no such event)` | `portal_create` | server | global | A Nether portal was built for a dimension travel, or an End platform was made for an arrival. |
| `none (NeoForge has no such event)` | `potion_splash` | server | global | A thrown splash or lingering potion applied its hit effects. |
| `none (NeoForge has no such event)` | `prepare_item_craft` | server | global | A crafting-grid result was prepared for a server player; `pos` is the crafting table, or None for the inventory grid. |
| `none (NeoForge has no such event)` | `prepare_item_enchant` | server | global | Enchanting offers were calculated for a server player at `pos`. |
| `none (NeoForge has no such event)` | `prepare_smithing` | server | global | A smithing result was prepared for a server player at `pos`. |
| `none (NeoForge has no such event)` | `projectile_launch` | server | global | A server projectile was added to the level. |
| `none (NeoForge has no such event)` | `raid_spawn_wave` | server | global | A raid wave has been spawned at `pos`; `wave` is its one-based wave number and `raiders` counts the raiders, not the mobs they ride. |
| `none (NeoForge has no such event)` | `raid_state_change` | server | global | A server raid at `pos` changed to `state` (`triggered`, `victory`, `loss` or `stopped`). |
| `none (NeoForge has no such event)` | `render_worn_equipment` | client | global | What a living entity wears and holds, as it is drawn this frame: |
| `none (NeoForge has no such event)` | `sculk_bloom` | server | global | A sculk catalyst at `pos` has begun blooming after taking experience. |
| `none (NeoForge has no such event)` | `sleeping_direction` | server | global | The way the player `entity` (a [`LivingRef`]) lies in the bed at `pos` (Fabric's `EntitySleepEvents.MODIFY_SLEEPING_DIRECTION`, vanilla `LivingEntity.getBedOrientation`). |
| `none (NeoForge has no such event)` | `spawn_change` | server | global | The world's spawn point changed to `pos` and `angle`. |
| `none (NeoForge has no such event)` | `sponge_absorb` | server | global | A sponge at `pos` absorbed water and became wet. |
| `none (NeoForge has no such event)` | `target_hit` | server | global | A projectile hit the target block at `pos`, which now has `strength` output power. |
| `none (NeoForge has no such event)` | `thunder_change` | server | global | The server changed its thunder state through `/weather`. |
| `none (NeoForge has no such event)` | `time_skip` | server | global | The overworld clock is about to jump, from sleep or `/time`. |
| `none (NeoForge has no such event)` | `trade_select` | server | global | A server player selected trade `index` from `villager` in the trading menu. |
| `none (NeoForge has no such event)` | `vault_change_state` | server | global | A vault at `pos` changed to `state`. |
| `none (NeoForge has no such event)` | `vehicle_can_add_passenger` | server | global | Whether the mob `vehicle` of type `kind` takes `passenger` as one more rider while `passengers` already ride it (`Entity.canAddPassenger`, asked by an unforced `Entity.startRiding`). |
| `none (NeoForge has no such event)` | `weather_change` | server | global | The server changed its weather parameters. |
| `none (NeoForge has no such event)` | `world_border_bounds_changed` | server | global | The server world's border bounds changed, either immediately or when its timed size change was requested. |
| `none (NeoForge has no such event)` | `world_border_center_changed` | server | global | The server world's border center changed. |
| `none (NeoForge has no such event)` | `world_saved` | server | global | The server completed a world save cycle. |
| `none (NeoForge has no such event)` | `world_saving` | server | global | The server is about to save the whole world (Fabric's `ServerLifecycleEvents.BEFORE_SAVE`): |
| `none (NeoForge has no such event; a Bukkit plugin reads the flying packet through a packet library)` | `player_move_packet` | server | global |  |
| `none (NeoForge has no such event; a Bukkit plugin reads the pong packet through a packet library)` | `player_pong` | server | global |  |
| `none (NeoForge has no such event; Bukkit's BellRingEvent)` | `bell_ring` | server | global | On an authoritative server, a bell at `pos` is about to ring. |
| `none (NeoForge has no such event; Bukkit's BlockBurnEvent)` | `block_burn` | server | global | On an authoritative server, fire is about to burn the block at `pos` away. |
| `none (NeoForge has no such event; Bukkit's BlockDamageAbortEvent)` | `block_damage_abort` | server | global | A server player stopped digging `pos` before the block broke, after the server cleared the dig and sent the block back to the client. |
| `none (NeoForge has no such event; Bukkit's BlockDispenseLoot)` | `vault_loot` | server | global | A vault at `pos` is about to eject a loot item. |
| `none (NeoForge has no such event; Bukkit's BlockIgniteEvent)` | `block_ignite` | server | global | On an authoritative server, fire is about to be placed at `pos` by flint and steel, a fire charge, lava, lightning or fire spread. |
| `none (NeoForge has no such event; Bukkit's BroadcastMessageEvent)` | `broadcast_message` | server | global | A system line for every player (`PlayerList.broadcastSystemMessage`) is about to be logged and sent: |
| `none (NeoForge has no such event; Bukkit's CauldronLevelChangeEvent)` | `cauldron_level_changed` | server | global | On an authoritative server, a cauldron at `pos` is about to change fill level from `from_level` to `to_level` for `reason`. |
| `none (NeoForge has no such event; Bukkit's EntityChangeBlockEvent is cancellable)` | `entity_change_block_pre` | server | global | A mob or a player is about to change the block at `pos`: |
| `none (NeoForge has no such event; Bukkit's EntityDropItemEvent)` | `entity_drop_item` | server | global | A mob is about to drop `count` of `item` at `pos` (Bukkit's `EntityDropItemEvent`). |
| `none (NeoForge has no such event; Bukkit's EntityUnleashEvent)` | `entity_unleash` | server | global | A leashed mob's leash was removed, before any lead drop is handled (Bukkit's `EntityUnleashEvent`). |
| `none (NeoForge has no such event; Bukkit's ExplosionPrimeEvent)` | `explosion_prime` | server | global | A server explosion is about to begin at `center`, with `radius` (Bukkit's `ExplosionPrimeEvent`). |
| `none (NeoForge has no such event; Bukkit's InventoryMoveItemEvent)` | `hopper_inventory_search` | server | global | A hopper selected a container while searching for items to push or pull. |
| `none (NeoForge has no such event; Bukkit's InventoryMoveItemEvent)` | `inventory_move_item` | server | global | A hopper is about to move one item between containers, a composter's bone meal included. |
| `none (NeoForge has no such event; Bukkit's ItemDespawnEvent)` | `item_despawn` | server | global | A dropped item entity reached its 6000-tick lifetime and is about to be removed (Bukkit's `ItemDespawnEvent`). |
| `none (NeoForge has no such event; Bukkit's PlayerAnimationEvent)` | `player_arm_swing` | server | global | A guest's arm swing was handled by the server. |
| `none (NeoForge has no such event; Bukkit's PlayerBedEnterEvent)` | `player_bed_enter` | server | global | A server player is about to enter a bed after the sleep checks pass. |
| `none (NeoForge has no such event; Bukkit's PlayerBundleItemSelect)` | `player_bundle_item_select` | server | global | A server player selected a bundle item in `slot` at `index`. |
| `none (NeoForge has no such event; Bukkit's PlayerClientLoadedWorld)` | `player_client_loaded_world` | server | global | A server player finished loading the world around them after joining, respawning or changing dimension. |
| `none (NeoForge has no such event; Bukkit's PlayerEditBookEvent)` | `player_edit_book` | server | global | A server player's book edit or signing packet is about to be applied. |
| `none (NeoForge has no such event; Bukkit's PlayerInputEvent)` | `player_input` | server | global | A guest sent the server's current `PlayerInput` flags, after they were applied to the hub. |
| `none (NeoForge has no such event; Bukkit's PlayerJumpEvent)` | `player_jump` | server | global | A guest's accepted movement made the server jump them from the ground. |
| `none (NeoForge has no such event; Bukkit's PlayerKickEvent)` | `player_kicked` | server | global | A network or fake guest was kicked, after the hub recorded the rendered `reason`. |
| `none (NeoForge has no such event; Bukkit's PlayerLaunchProjectile)` | `player_launch_projectile` | server | global | A server player launched a projectile item, after it was created. |
| `none (NeoForge has no such event; Bukkit's PlayerLevelChangeEvent)` | `player_level_change` | server | global | A server player's experience level changed, after the new level was applied. |
| `none (NeoForge has no such event; Bukkit's PlayerReadyArrow)` | `player_ready_arrow` | server | global | A server player released a drawn bow with `arrow` selected, by the use-item key or a mod's `LivingRef::release_using_item`. |
| `none (NeoForge has no such event; Bukkit's PlayerRecipeBookSettingsChange)` | `player_recipe_book_settings_change` | server | global | A server player's authoritative recipe book pair changed. |
| `none (NeoForge has no such event; Bukkit's PlayerRecipeDiscoverEvent)` | `player_recipe_discovered` | server | global | A recipe is about to be unlocked for a server player. |
| `none (NeoForge has no such event; Bukkit's PlayerRiptideEvent)` | `player_riptide` | server | global | A server player launched with a riptide trident, after the velocity, spin attack and grounded lift have been applied. |
| `none (NeoForge has no such event; Bukkit's PlayerShearEntityEvent)` | `player_shear_entity` | server | global | A player shearing a mob is about to do so. |
| `none (NeoForge has no such event; Bukkit's PlayerStopUsingItem)` | `player_stop_using_item` | server | global | A server player released the use-item key, or a mod's `LivingRef::release_using_item` did, before the item finished being used. |
| `none (NeoForge has no such event; Bukkit's PlayerToggleSneakEvent)` | `player_toggle_sneak` | server | global | A guest's client changed sneaking in its player input packet, after the hub applied the new state. |
| `none (NeoForge has no such event; Bukkit's ServerListPingEvent)` | `server_list_ping` | server | global | Paper's `PaperServerListPingEvent`: |
| `none (NeoForge has no such event; Bukkit's VehicleCreateEvent)` | `vehicle_create` | server | global | A boat or minecart was created at `pos`, after it joined the level. |
| `none (NeoForge has no such event; Bukkit's VehicleDamageEvent)` | `vehicle_damage` | server | global | A vehicle is about to take damage from a player's attack. |
| `none (NeoForge has no such event; Bukkit's VehicleDestroyEvent)` | `vehicle_destroy` | server | global | A boat or minecart is about to be destroyed at `pos`. |
| `none (NeoForge has no such event; Bukkit's WhitelistToggleEvent)` | `whitelist_state_update` | server | global | The dedicated server's whitelist changed to `enabled`. |
| `none (NeoForge has no such event; Bukkit's WorldBorderBoundsChangeFinish)` | `world_border_bounds_change_finish` | server | global | A timed world-border size change finished on the server, after its final size was applied. |
| `none (NeoForge has no such event; ChunkTicketLevelUpdatedEvent carries the level)` | `chunk_full_status_changed` | server | global | `chunk`'s `FullChunkStatus` went from `old` to `new` (Fabric's `ServerChunkEvents.FULL_CHUNK_STATUS_CHANGE`): |
| `none (NeoForge has no such event; Immersive Portals' Portal.canTeleportEntity)` | `player_passage_cross` | server | global |  |
| `none (NeoForge has no such event; Paper's PlayerItemCooldownEvent)` | `player_item_cooldown` | server | global | An item cooldown is about to start for a server player. |
| `none (NeoForge has no such event; Paper's PlayerPickItemEvent)` | `player_pick_item` | server | global | A server player picked an item from a block or entity, before it enters the hotbar. |
| `none (NeoForge has no such event; vanilla AbstractContainerMenu.clickMenuButton)` | `menu_button` | server | block_entity | A player pressed a mod container's button (`clickMenuButton`), on the server. |
| `none (NeoForge has no TNT priming event; the primed TNT entity joins with EntityJoinLevelEvent)` | `tnt_primed` | server | global | TNT at `pos` is about to be lit (primed): |
| `none (NeoForge has no vehicle move event; EntityTickEvent covers the tick)` | `vehicle_moved` | server | global | A boat or minecart (`kind`, `minecraft:oak_boat`) moved since the last tick (`VehicleMoveEvent`): |
| `none (NeoForge has no viewed levels)` | `viewed_level_sound` | client | global | A sound of a level the server opened for viewing (arismoko/horizon#3716) reached this client, and the client asks where in the player's own level to play it. |
| `none (NeoForge mods override Block.getCollisionShape in a mixin)` | `vanilla_block_shapes` | both | global | Entity-context shapes for vanilla blocks, declared in code: |
| `none (NeoForge sends a chat line to every player; it has no per-receiver event)` | `chat_recipient` | server | global | A public chat line from `sender` (`sender_name`) is about to reach the placed player `recipient`: |
| `none (NeoForge's CalculatePlayerTurnEvent carries no deltas)` | `player_turn` | client | global | The local player's view is about to turn by (`xo`, `yo`) in `Entity.turn` units (0.15 degrees each), from the mouse, a pad, the arrow keys, touch drag or an agent's `turn`. |
| `none (NeoForge's CommandEvent covers the command` | `console_command` | server | global | A line the dedicated console or an RCON client is about to run (Bukkit's `ServerCommandEvent` and `RemoteServerCommandEvent`), without its slash, before the command is read. |
| `none (NeoForge's ItemFishedEvent fires after the loot roll` | `player_fish` | server | global | A server player's fishing rod, with `state`: |
| `none (NeoForge's LivingUseTotemEvent can cancel the save; this hook only listens. Bukkit's EntityResurrectEvent)` | `player_totem` | server | global | A totem of undying saved the server player `player` (`name`): |
| `none (NeoForge's PlayerLoggedOutEvent is fired after the player is removed from the list; the hook listens at Bukkit's PlayerQuitEvent point)` | `player_leaving` | server | global |  |
| `none (NeoForge's render state modifiers are for entities only)` | `extract_block_entity_render_state` | client | global | A mod stores its own data on a block entity's render state (Fabric's `FabricRenderState.setData` on `BlockEntityRenderState`): |
| `none (not NeoForge's PlayerContainerEvent.Open: this hook can cancel the opening)` | `container_opened` | server | global | A player opens one of the game's own menus (`ServerPlayer.openMenu`; the job of NeoForge's `PlayerContainerEvent.Open`, which comes after the menu is open and cannot stop it): |
| `none (org.lwjgl.util.tinyfd.TinyFileDialogs)` | `file_chosen` | client | global | The player is done with the file dialog `mod_id` opened with `ClientHost::choose_file`. |
| `none (Polymorph replaces RecipeManager.getRecipeFor with a mixin)` | `crafting_recipe_choice` | both | global | The ingredients in a crafting grid match more than one crafting recipe: |
| `none (post-merge notice; IBlockEntityExtension.onDataPacket and handleUpdateTag are related loading paths` | `block_entity_data_received` | client | block_entity | The synchronized `tag` has been merged into this client's block entity. |
| `none (runtime ConsumeEffect.apply; RegisterEvent registers effect types` | `consume_effect` | server | global | A consumable's effect of a mod's own kind: |
| `none (runtime registration before client atlas construction)` | `register_runtime_sprites` | client | global |  |
| `none (see screen)` | `screen_click` | client | block_entity | A left or right (`right`) press at `at` (GUI pixels from the screen's top left, so outside it too) on block `block`'s screen, a mod's, over no slot: |
| `none (see screen)` | `screen_draw` | client | block_entity | Draw block `block`'s screen at `origin` (its top left, GUI pixels), over a plain panel with its slots' frames and under the items and labels, from the menu's data slots `data` (the block entity's `data` on the server): |
| `none (see screen)` | `screen_tooltip` | client | block_entity | The tooltip at `at` (as in `screen_click`) on block `block`'s screen, a mod's, over no item: |
| `none (SelectMusicEvent swaps the one track; NeoForge has no layered music)` | `music_layers` | client | global | The tracks to play over (or instead of) the music on this client, asked once a client tick: |
| `none (static factory ownership for vanilla EntityBlock.newBlockEntity)` | `stateful_block_entity` | both | block_entity |  |
| `none (the read-only screen hooks cover NeoForge's ScreenEvent)` | `container_mouse_input_pre` | client | global | Real mouse input on an open container screen (the creative screen included, whose `menu` is the inventory menu, only its hotbar shown on an item tab), after the matching read-only screen Pre hook let it through and befor |
| `none (vanilla AbstractBoat.hasEnoughSpaceFor)` | `boat_has_space_for` | server | global | Whether `entity`, which `boat` just touched, fits in it (`AbstractBoat.hasEnoughSpaceFor`): |
| `none (vanilla AbstractButton.extractWidgetRenderState)` | `button_draw` | client | global | A button of one of the game's own screens is about to be drawn (`AbstractButton.extractWidgetRenderState`): |
| `none (vanilla AbstractContainerMenu.clicked; NeoForge adds no event or extension for it)` | `menu_clicked` | server | global | A click in a menu a mod opened (`native_open_menu`), which moved nothing: |
| `none (vanilla AbstractContainerMenu.clickMenuButton; NeoForge adds no event)` | `menu_button_clicked` | server | menu | A player pressed button `id` of the mod menu type `menu` they have open as window `window` (`AbstractContainerMenu.clickMenuButton`, sent by `MenuRef::click_button`), on the server. |
| `none (vanilla AbstractContainerMenu.stillValid` | `menu_still_valid` | server | menu |  |
| `none (vanilla AbstractContainerScreen.renderSlot / renderFloatingItem)` | `container_item_draw` | client | global | A container screen is about to draw an item: |
| `none (vanilla AbstractHorse.mobInteract; NeoForge adds no event for it)` | `mount_interact` | server | global | The acting player right-clicks the horse, donkey, mule, llama, trader llama, zombie horse or tamed skeleton horse `entity` of type `kind` with `hand`, holding `stack` (none in an empty hand), and the click reached the sh |
| `none (vanilla AbstractScrollArea.extractScrollbar)` | `scroll_area_scroller` | client | global | The scrollbar of a list is about to be drawn (`AbstractScrollArea.extractScrollbar`). |
| `none (vanilla AbstractScrollArea.mouseScrolled)` | `scroll_area_scrolled` | client | global | The wheel turned over a list (`AbstractScrollArea.mouseScrolled` calling `setScrollAmount`). |
| `none (vanilla AbstractScrollArea.scrollAmount)` | `scroll_area_frame` | client | global | A list that can scroll (`AbstractScrollArea`) is about to be drawn: |
| `none (vanilla AbstractWidget.extractRenderState)` | `widget_draw` | client | global | A piece of one of the game's own screens is about to be drawn (`AbstractWidget.extractRenderState`, `AbstractSelectionList.extractItem`), for an opening animation for example: |
| `none (vanilla AbstractWidget.onClick` | `button_pressed` | client | global | An active button of one of the game's own screens was pressed (`AbstractWidget.onClick`, and `AbstractButton.keyPressed` returning true): |
| `none (vanilla AdvancementToast.extractRenderState)` | `advancement_toast_item` | client | global | How the item of an advancement's toast is drawn this frame (`AdvancementToast`'s `graphics.fakeItem`): |
| `none (vanilla AnvilScreen.onNameChanged)` | `anvil_name_changed` | client | global | The open anvil screen's name box changed (`AnvilScreen.onNameChanged`, at RETURN): |
| `none (vanilla AvatarRenderer.extractRenderState)` | `player_cape_textures` | client | global | The cape and the wings of a player this frame (`AvatarRenderState.skin` and `showCape`, as `AvatarRenderer.extractRenderState` leaves them): |
| `none (vanilla AvatarRenderer.renderHand)` | `first_person_arm_rotation` | client | global | How this window's player's empty first-person `left` or right arm is turned (`AvatarRenderer.renderHand`, after `resetPose`): |
| `none (vanilla Block.affectNeighborsAfterRemoval; NeoForge adds no event or extension for it)` | `affect_neighbors_after_removal` | server | block | `Block.affectNeighborsAfterRemoval` for a mod's block: |
| `none (vanilla Block.animateTick; NeoForge adds no event for it)` | `block_animate_tick` | client | global | The client's random display tick picked the block `state` at `pos` (vanilla's `Block.animateTick` of any block, vanilla's included: |
| `none (vanilla Block.bounceOn; IBlockExtension.getBounceRestitution only returns a factor)` | `bounce_on` | server | block | An entity bounced off a block state this part is attached to (`Block.bounceOn`), after falling `event.fall_distance` blocks. |
| `none (vanilla Block.entityInside; NeoForge adds no event or extension for it)` | `entity_inside` | server | block | An entity's block sweep crossed a block state this part is attached to (`Block.entityInside`), and the part is told mid-sweep, where vanilla runs the block's own `entityInside`. |
| `none (vanilla Block.entityInside; NeoForge adds no event or extension for it)` | `entity_inside_after` | server | block | An entity's block sweep crossed a block state this part is attached to (the moment `Block.entityInside` runs), told again once the entity's batch has ticked, with a `&mut dyn ServerHost` and the entity's `EntityRef` (`ev |
| `none (vanilla Block.fallOn on the client)` | `client_block_landing` | client | global | This window's player landed on the block `state` at `pos` after falling `distance` blocks (`Block.fallOn` on the client, where `Entity.checkFallDamage` runs only for the body this client moves itself): |
| `none (vanilla Block.getJumpFactor; NeoForge adds no event or extension for it)` | `block_jump_factor` | both | block |  |
| `none (vanilla Block.getSpeedFactor; NeoForge adds no event or extension for it)` | `block_speed_factor` | both | block | The speed factor of a block state this part is attached to (`Block.getSpeedFactor`, which `Entity.getBlockSpeedFactor` reads for the player, mobs, boats and minecarts where vanilla reads it) is being read; vanilla's valu |
| `none (vanilla Block.getStateForPlacement; NeoForge adds no event or extension for it)` | `state_for_placement` | server | block | A block is about to take the state it is placed in (`Block.getStateForPlacement(BlockPlaceContext)`), `state` the block's own default state. |
| `none (vanilla Block.neighborChanged; NeoForge adds no event or extension for it); BlockEvent.NeighborNotifyEvent is the neighbour broadcast` | `neighbor_changed` | server | block | An authoritative server is about to deliver `neighborChanged`. |
| `none (vanilla Block.stepOn; NeoForge adds no event or extension for it)` | `block_step_on` | server | global | `Block.stepOn` for a mod block, on its authoritative server level. |
| `none (vanilla BlockBehaviour.canSurvive; NeoForge adds no event or extension for it)` | `can_survive` | server | block | On an authoritative server, `BlockState.canSurvive` for `state` at `pos` (`BlockBehaviour.canSurvive`), before the block answers it: |
| `none (vanilla BlockBehaviour.canSurvive; NeoForge adds no event or extension for it)` | `can_survive_v2` | server | block |  |
| `none (vanilla BlockBehaviour.getAnalogOutputSignal; NeoForge adds no event or extension for it)` | `analog_output` | server | block | `BlockState.getAnalogOutputSignal`: |
| `none (vanilla BlockBehaviour.getSignal and getDirectSignal; NeoForge adds no event or extension for it)` | `block_signal` | server | block | The redstone signal the block `state` at `pos` gives on its `face`, the side that touches the block reading it: |
| `none (vanilla BlockBehaviour.hasAnalogOutputSignal; NeoForge adds no event or extension for it)` | `has_analog_output` | server | block | `BlockState.hasAnalogOutputSignal`: |
| `none (vanilla BlockBehaviour.isPathfindable; NeoForge 26.3 has no IBlockExtension.isPathfindable` | `is_pathfindable` | server | block | Changes whether a path of a `PathComputationType` (`Land`, `Water` or `Air`) may go through a block state. |
| `none (vanilla BlockBehaviour.isSignalSource; NeoForge adds no event or extension for it)` | `is_signal_source` | server | block | `BlockState.isSignalSource`: |
| `none (vanilla BlockBehaviour.randomTick; NeoForge adds no event or extension for it)` | `random_tick` | server | block | An authoritative server's `ServerLevel.tickChunk` is about to random-tick the block `state` at `pos` (`BlockState.randomTick`): |
| `none (vanilla BlockBehaviour.shouldRedstoneWireConnectTo; NeoForge adds no event or extension for it)` | `should_redstone_wire_connect_to` | server | block | `BlockBehaviour.shouldRedstoneWireConnectTo`: |
| `none (vanilla BlockBehaviour.tick; NeoForge adds no event or extension for it)` | `tick_block` | server | block | An authoritative server's `ServerLevel.tickBlock` is about to run a due scheduled tick of the block `state` at `pos` (`BlockState.tick`): |
| `none (vanilla BlockBehaviour.updateShape; NeoForge adds no event or extension for it)` | `update_shape` | server | block | An authoritative server is about to compute the state the block `state` at `pos` takes now that its neighbour in `direction` is `neighbour` (`BlockBehaviour.updateShape`). |
| `none (vanilla BlockBehaviour.useItemOn; PlayerInteractEvent.RightClickBlock cancels or answers before it)` | `use_item_on` | server | block | `BlockBehaviour.useItemOn`: |
| `none (vanilla BlockBehaviour.useWithoutItem; PlayerInteractEvent.RightClickBlock cancels or answers before it)` | `use_without_item` | server | block | `BlockBehaviour.useWithoutItem`: |
| `none (vanilla BlockEntity.getUpdateTag; NeoForge adds no event or extension for it); IBlockEntityExtension.handleUpdateTag is the client half` | `block_entity_update_tag` | server | block_entity | What clients get of the block entity at `pos` when its `id` is yours (`BlockEntity.getUpdateTag`): |
| `none (vanilla BlockEntity.preRemoveSideEffects; NeoForge adds no event or extension for it)` | `pre_remove_side_effects` | server | block_entity | `BlockEntity.preRemoveSideEffects` of a mod's block entity: |
| `none (vanilla BlockEntityRenderDispatcher.submit)` | `block_entity_pose` | client | global | The pose every block entity at `pos` is drawn under this frame, vanilla's (chests, signs, skulls, shulker boxes) and the mods' alike, the block's state `state`: |
| `none (vanilla BlockEntityRenderer.getViewDistance; NeoForge adds no event or extension for it)` | `block_entity_view_distance` | client | block_entity | How far from the camera the mod block entity of block `block` draws, in blocks (vanilla's `BlockEntityRenderer.getViewDistance`): |
| `none (vanilla BlockEntityRenderer.submit)` | `vanilla_block_entity_submit` | client | global | A vanilla block entity was drawn at `pos` this frame, block `block` (`minecraft:skeleton_skull`, `minecraft:decorated_pot`) in state `state`, by its vanilla renderer (`BlockEntityRenderer.submit`: |
| `none (vanilla BlockEntityTicker from EntityBlock.getTicker with the client level; NeoForge adds no event)` | `block_entity_client_tick` | client | block_entity |  |
| `none (vanilla BlockEntityTicker; NeoForge adds no event or extension for it)` | `block_entity_tick` | server | block_entity | A server tick of the block entity at `pos`, in vanilla's order among the others (`Level.tickBlockEntities`), when its `id` is yours: |
| `none (vanilla BonemealableBlock.isBonemealSuccess; NeoForge adds no event or extension for it)` | `is_bonemeal_success` | server | block | `BonemealableBlock.isBonemealSuccess` for a block that answered `is_valid_bonemeal_target`, after it did: |
| `none (vanilla BonemealableBlock.isValidBonemealTarget; NeoForge adds no event or extension for it); BonemealEvent fires when meal is used` | `is_valid_bonemeal_target` | both | block | A block nothing in Horizon knows a `BonemealableBlock` for is about to take bone meal: |
| `none (vanilla BonemealableBlock.performBonemeal; NeoForge adds no event or extension for it)` | `perform_bonemeal` | server | block | `BonemealableBlock.performBonemeal` for a block that answered `is_valid_bonemeal_target` and whose `is_bonemeal_success` said yes: |
| `none (vanilla BucketItem.emptyContents; NeoForge has no matching event)` | `bucket_empty` | server | global | A server player empties a bucket at `pos` (`fluid`: |
| `none (vanilla CameraType.isFirstPerson in Hud; NeoForge adds no event for it)` | `first_person_hud` | client | global | Which of the HUD's first-person parts show, for a camera that aims from elsewhere (`Hud.extractCrosshair`, `Hud.extractCameraOverlays` and `GameRenderer.render3dHud` ask `CameraType.isFirstPerson`). |
| `none (vanilla CampfireBlock.isSmokeSource; NeoForge adds no event or extension for it)` | `smoke_source` | server | block | On an authoritative server, `CampfireBlock.isSmokeSource` for the block `state` under a campfire, as the campfire is placed or the block under it changes: |
| `none (vanilla ChatComponent.forEachLine; NeoForge adds no event for it)` | `chat_line_draw` | client | global | A line of the chat is about to be drawn, once a frame for each line in view, the newest last (`ChatComponent.forEachLine`): |
| `none (vanilla ChatScreen.render; NeoForge adds no event for it)` | `chat_input_offset` | client | global | The chat screen is about to draw its input box and the band behind it (`ChatScreen.render`): |
| `none (vanilla ChestLidController.getOpenness)` | `lid_openness` | client | global | How far open a vanilla chest, ender chest or shulker box is drawn this frame (`ChestLidController.getOpenness`, `ShulkerBoxBlockEntity.getProgress`): |
| `none (vanilla ClientLevel.addBreakingBlockEffect)` | `block_hit_particles` | client | global | `add_hit_effects` for every block, whether or not a part is on it: |
| `none (vanilla ClientLevel.addDestroyBlockEffect)` | `block_destroy_particles` | client | global | `add_destroy_effects` for every block, whether or not a part is on it: |
| `none (vanilla ClientLevel.blockEvent / BlockState.triggerEvent on the client; NeoForge adds no event for it)` | `client_block_triggered` | client | global | The client ran a block event the server sent (`ClientboundBlockEventPacket` reaching `ClientLevel.blockEvent`, which runs `BlockState.triggerEvent` on the client's copy): |
| `none (vanilla ClientLevel.getSkyFlashTime)` | `sky_flash` | client | global | Lightning lights the sky this frame (`ClientLevel.getSkyFlashTime` above 0): |
| `none (vanilla ClientLevel.levelEvent / LevelEventHandler.levelEvent; NeoForge adds no event for it)` | `client_level_event` | client | global | The client is about to play level event `kind` at `pos` with `data` (`ClientLevel.levelEvent` reaching `LevelEventHandler.levelEvent`; `LevelEvent` lists the ids): |
| `none (vanilla ClientLevel.sendBlockUpdated)` | `client_block_changed` | client | global | The block at `pos` of this client's level went from `old` to `new`, after the write (`ClientLevel.sendBlockUpdated`): |
| `none (vanilla ClientPacketListener.handleExplosion; NeoForge adds no event for it)` | `client_explosion` | client | global | The client is about to draw an explosion (vanilla's `ClientPacketListener.handleExplosion`, which Fabric mods such as Explosive Enhancement patch with Mixin): |
| `none (vanilla ClientPacketListener.handleMovePlayer)` | `client_player_position` | client | global | The server put this window's player somewhere (`ClientPacketListener.handleMovePlayer`): |
| `none (vanilla ClientPacketListener.handleTakeItemEntity)` | `take_item_entity` | client | global | The client saw an entity picked up (`ClientPacketListener.handleTakeItemEntity`, as pickup notifiers such as Loot Journal hook it): |
| `none (vanilla CloudRenderer.buildMesh)` | `cloud_shape` | client | global | The shape of the clouds' cells (`CloudRenderer`), each frame. |
| `none (vanilla CloudRenderer.render; NeoForge adds no event for it)` | `cloud_time` | client | global | The clouds are about to be drawn (`CloudRenderer.render`): |
| `none (vanilla command suggestions; NeoForge adds no event)` | `chat_suggestion_applied` | client | global | `chat_suggestion_applied(original, start, end, suggestion, input)` reports a chat completion after Tab or a click. |
| `none (vanilla CommandSuggestions.SuggestionsList; NeoForge adds no event for it)` | `chat_suggestion_list` | client | global | The chat box's list of suggestions is about to open with `entries`, in its order (`CommandSuggestions.SuggestionsList`). |
| `none (vanilla CommandSuggestions.SuggestionsList; NeoForge adds no event for it)` | `chat_suggestion_rows` | client | global | The chat box's list of suggestions was just drawn, showing `entries`, the top one first (`CommandSuggestions.SuggestionsList.extractRenderState`). |
| `none (vanilla CompassAngleState)` | `compass_angle` | client | global | The way `entity` faces for the needle of a compass it holds (`CompassAngleState.getWrappedVisualRotationY`): |
| `none (vanilla Container.canPlaceItem; NeoForge's IItemHandler.isItemValid is the capability counterpart)` | `can_place_item` | server | block_entity | Whether `stack` may be placed into `slot` of the mod container block entity `entity` at `pos` (vanilla's `Container.canPlaceItem`), checked by every shared container insertion path: |
| `none (vanilla ContainerOpenersCounter; NeoForge adds no event or extension for it); PlayerContainerEvent.Open and Close fire per player` | `mod_container_viewers` | server | global | The number of players with the mod container at `pos` of `dimension` open went from `previous` to `viewers` (vanilla's `ContainerOpenersCounter`, as a barrel keeps it): |
| `none (vanilla CreateWorldScreen.createDefaultLoadConfig)` | `new_world_data_packs` | client | global | Create New World opens (`CreateWorldScreen.openCreateWorldScreen`): |
| `none (vanilla CreativeModeInventoryScreen.refreshSearchResults; NeoForge adds no event for it)` | `creative_search_refreshed` | client | global | The creative inventory's search tab worked out its list again for `query` (vanilla's `CreativeModeInventoryScreen.refreshSearchResults`, which Fabric mods patch with Mixin to react to or reorder the results): |
| `none (vanilla CuboidModelElement.Deserializer.getPosition)` | `model_element_bounds` | client | global | The block and item models are about to be read, at startup and at every resource reload: |
| `none (vanilla DispenserBlock.getDispenseMethod; NeoForge adds no event or extension for it)` | `dispense_item` | server | item | `DispenserBlock.getDispenseMethod`: |
| `none (vanilla DispenserBlock.getDispenseMethod; NeoForge adds no event or extension for it)` | `dispense_method` | server | block | `DispenserBlock.getDispenseMethod`, before the item's `dispense_item`: |
| `none (vanilla DispenserBlock.getDispenseMethod; NeoForge adds no event or extension for it)` | `dispenser_acts` | server | global | A dispenser at `pos` in `dimension`, facing `facing`, is about to act on `stack` (`DispenserBlock.getDispenseMethod`), once per dispenser action on the authoritative server (not droppers). |
| `none (vanilla Entity.canBeCollidedWith)` | `entity_solid` | both | entity | Whether the general entity `entity` of type `kind` stops what walks into it (`Entity.canBeCollidedWith`; `Registrar::declare_general_entity`): |
| `none (vanilla Entity.doWaterSplashEffect)` | `entity_water_splash` | client | global | An entity `entity` of type `kind` splashed into water on this client (`Entity.doWaterSplashEffect`, where the bubble and splash particles play): |
| `none (vanilla Entity.handleEntityEvent; NeoForge adds no event for it)` | `client_entity_event` | client | global | The client is about to handle entity event `event` of `entity`, of type `kind` (vanilla's `Entity.handleEntityEvent` and its overrides, such as `Snowball` and `ThrownEgg`'s event 3 crumbs, which Fabric mods such as Subtl |
| `none (vanilla Entity.isPickable)` | `entity_pickable` | both | entity | Whether the crosshair picks the general entity `entity` of type `kind` (`Entity.isPickable`; `Registrar::declare_general_entity`): |
| `none (vanilla Entity.load; NeoForge adds no event)` | `entity_load_data` | server | global | An entity is about to load in `dimension` from a saved record (`Entity.load`, before `readAdditionalSaveData`), one read from disk or a `/summon`'s: |
| `none (vanilla Entity.maxUpStep)` | `boat_step_height` | both | global | How high a boat or raft steps up as it moves (`AbstractBoat.maxUpStep`): |
| `none (vanilla Entity.startRiding; EntityMountEvent is the server's here)` | `client_riding_changed` | client | global | A server's `ClientboundSetPassengersPacket` changed what an entity rides on this client (`Entity.startRiding`, `Entity.stopRiding`), single player included: |
| `none (vanilla Entity.tick has no part-scoped counterpart; NeoForge's EntityTickEvent is the global pre/post pair)` | `general_entity_tick` | server | entity | The authoritative tick of one general entity row of type `kind` (`mymod:robot`), with ID `entity`, in the server level's entity phase: |
| `none (vanilla Entity.turn)` | `player_look_turn` | client | global | The local player's view is about to turn by a look (`Entity.turn` of the `LocalPlayer`), from the mouse or a controller: |
| `none (vanilla EntityBlock.getTicker with the client level; NeoForge adds no event or extension for it)` | `block_entity_client_ticks` | client | block_entity | Whether block `block`'s block entity ticks on the client (`EntityBlock.getTicker` asked with the client level): |
| `none (vanilla EntityBlock.getTicker; NeoForge adds no event or extension for it)` | `block_entity_ticks` | server | block_entity | Whether block `block`'s block entity ticks (`EntityBlock.getTicker`): |
| `none (vanilla EntityBlock.newBlockEntity; NeoForge adds no event or extension for it)` | `block_entity` | both | block_entity | Initial saved data for a declared block entity (`EntityBlock.newBlockEntity`), fired inside the write that creates it (`LevelChunk.setBlockState`), on a server and on a client of one. |
| `none (vanilla EntityHitboxDebugRenderer.showHitboxes)` | `entity_hitbox` | client | global | An entity's hitbox is about to be drawn, with F3 + B on (`EntityHitboxDebugRenderer.showHitboxes`): |
| `none (vanilla EntityModelSet.vanilla)` | `replace_layer_definitions` | client | global | Vanilla entity model layers a mod builds anew (vanilla's `EntityModelSet.vanilla`, where `LayerDefinitions.createRoots` fills the model set): |
| `none (vanilla EntityRenderDispatcher.submit)` | `entity_draw` | client | global | Before a vanilla entity is drawn, whatever draws it (`EntityRenderDispatcher.submit` with the pose stack moved first, and `EntityRenderer.submit` canceled or replaced): |
| `none (vanilla EntityRenderState.nameTagAttachment)` | `name_tag_offset` | client | global | Where the name tag of `entity`, of type `kind`, is drawn this frame, once it is known to show (after `render_name_tag`): |
| `none (vanilla EnvironmentAttributeSystem.addPositionalLayer)` | `sky_attributes` | client | global | What this frame's sky, fog and clouds are drawn with, `partial` ticks past the last tick and seen from `camera`: |
| `none (vanilla EquipmentLayerRenderer.renderLayers)` | `armor_trim_light` | client | global | The light the trim of the worn `stack` is drawn in, on players, mobs, armour stands and in screen previews, the armour under it left as it is (`EquipmentLayerRenderer.renderLayers`' trim submit, whose packed light a mod |
| `none (vanilla ExperienceOrb.canMerge; NeoForge adds no event or extension for it)` | `experience_orb_can_merge` | server | global | Whether the experience orb `into` takes the orb `from` in (vanilla's `ExperienceOrb.canMerge`): |
| `none (vanilla ExperienceOrb.tryMergeToExisting; NeoForge adds no event or extension for it)` | `experience_orb_merge` | server | global |  |
| `none (vanilla FenceBlock.connectsTo / WallBlock.connectsTo / IronBarsBlock.attachsTo)` | `connects_to` | server | block | Whether a fence, wall, or iron bars or pane of yours connects a side: |
| `none (vanilla FishingHookRenderer.submit; NeoForge adds no event for it)` | `fishing_line` | client | global | A fishing hook's line is about to be drawn (vanilla's `FishingHookRenderer.submit`, from the ends its `extractRenderState` computes), once a frame for each line: |
| `none (vanilla FlowingFluid.getFlow; NeoForge adds no event or extension for it)` | `fluid_flow` | both | global |  |
| `none (vanilla Fluid.animateTick)` | `fluid_animate_tick` | client | global | `Fluid.animateTick`: the client's random display tick reached a block with a fluid in it, `fluid` at `pos`: |
| `none (vanilla FramerateLimitTracker.getFramerateLimit fires no event)` | `framerate_limit` | client | global | The frame rate this window is about to be held to: |
| `none (vanilla GameRenderer.bobView)` | `view_bob` | client | global | The walking bob of a frame (`GameRenderer.bobView`), once for both the world and the first-person hand, while the player's steps would move the view. |
| `none (vanilla GameRenderer.nightVisionScale)` | `night_vision_scale` | client | global | How strong the player's Night Vision shows (`GameRenderer.nightVisionScale`), asked for the light and for the fog of each frame while the effect is on. |
| `none (vanilla Gui.setOverlayMessage; NeoForge adds no event for it)` | `overlay_message` | client | global | The client is about to show `message` above the hotbar (`Gui.setOverlayMessage`), whoever sent it: |
| `none (vanilla GuiGraphicsExtractor.applyCursor)` | `pointer_shape` | client | global | What the mouse pointer shows after a frame (`GuiGraphicsExtractor.applyCursor`): |
| `none (vanilla GuiGraphicsExtractor.blit)` | `screen_texture` | client | global | The game is about to draw a stock screen's own texture (`GuiGraphicsExtractor.blit` in `extractBackground`): |
| `none (vanilla GuiGraphicsExtractor.componentHoverEffect; NeoForge adds no event)` | `component_hover` | client | global | `GuiGraphicsExtractor.componentHoverEffect`: |
| `none (vanilla GuiMessage.Line; NeoForge adds no event for it)` | `chat_line_added` | client | global | A chat message was split into a display line (vanilla builds a `GuiMessage.Line` for each, which Fabric mods patch with Mixin to attach the sender or a timer per line): |
| `none (vanilla hanging entity breaking; NeoForge adds no event or extension for it); AttackEntityEvent fires for players only` | `hanging_break` | server | global | An item frame (`minecraft:item_frame`, `minecraft:glow_item_frame`) or a painting (`minecraft:painting`), `kind` its entity type and `pos` the block it hangs in of the level `dimension` (a `&str`), is about to break: |
| `none (vanilla HangingEntityItem.useOn; NeoForge adds no event or extension for it); PlayerInteractEvent.RightClickBlock fires before it` | `hanging_place` | server | global | A server player places a hanging entity: |
| `none (vanilla Hud.extractItemHotbar reads LocalPlayer.getAttackStrengthScale)` | `hotbar_attack_indicator_progress` | client | global | Change the hotbar attack indicator's progress for this frame. |
| `none (vanilla Hud.extractSlot)` | `hotbar_item_draw` | client | global | A hotbar slot is about to draw its item (`Hud.extractSlot`, from `extractItemHotbar`): |
| `none (vanilla InBedChatScreen.leaveBedButton)` | `leave_bed_button` | client | global | Whether the chat screen of a sleeper has its Leave Bed button (`InBedChatScreen.leaveBedButton.visible`), asked each frame and at each click: |
| `none (vanilla InventoryChangeTrigger; NeoForge adds no event)` | `inventory_change_trigger` | server | global | `InventoryChangeTrigger.trigger(player, inventory, stack)` is about to test the `inventory_changed` criteria for slot `slot` of the server player `player` (UUID), in `Inventory` numbering: |
| `none (vanilla InventoryChangeTrigger; NeoForge adds no event)` | `player_inventory_changed` | server | global | `player_inventory_changed(player, stacks)`: |
| `none (vanilla Item.getUseAnimation; NeoForge adds no event or extension for it)` | `use_animation` | client | item | `Item.getUseAnimation` of `stack` in use, for first- and third-person rendering. |
| `none (vanilla Item.getUseDuration; NeoForge adds no event or extension for it); LivingEntityUseItemEvent.Start can set a use's duration` | `use_duration` | both | item | `Item.getUseDuration` of `stack`, in ticks: |
| `none (vanilla Item.hurtEnemy; NeoForge adds no event or extension for it); LivingDamageEvent.Post comes later` | `hurt_enemy` | server | item | A player's hit landed on the mob `entity` of type `kind` (`minecraft:zombie`), holding `stack`: |
| `none (vanilla Item.inventoryTick; NeoForge adds no event or extension for it); PlayerTickEvent ticks the player` | `inventory_tick` | server | item | A server tick of `stack`, the stack a player carries in `slot`: |
| `none (vanilla Item.isBarVisible/getBarWidth/getBarColor; RegisterItemDecorationsEvent registers decorators` | `item_bar` | client | item | The small bar `GuiGraphicsExtractor.itemDecorations` draws under an item, wherever the game shows one: |
| `none (vanilla ItemFrame.getFrameItemStack; NeoForge adds no event for it)` | `item_frame_drop` | server | global | A broken item frame is about to drop itself (`ItemFrame.getFrameItemStack`), before its item: |
| `none (vanilla ItemFrameRenderer.submit; NeoForge adds no event for it)` | `item_frame_draw` | client | global | The model of the item frame `entity_id`, at the block `pos`, is about to be drawn (`ItemFrameRenderer.submit`): |
| `none (vanilla ItemModel.update of a type RegisterItemModelsEvent registers; NeoForge adds no event for it)` | `item_model_update` | client | global | A node of a type a mod registered (`register_item_models`, vanilla's `ItemModel.update`) is resolved for a stack, in hand, in a screen or on the ground: |
| `none (vanilla ItemStackRenderState.submit)` | `held_item_draw` | client | global | Before an item in a hand is drawn (`ItemStackRenderState.submit` from `ItemInHandLayer`, `PlayerItemInHandLayer` and `ItemInHandRenderer.renderItem`): |
| `none (vanilla JoinMultiplayerScreen.onSelectedChange)` | `server_selected` | client | global | Multiplayer shows a saved server as selected, by the mouse or a key (`JoinMultiplayerScreen.onSelectedChange`): |
| `none (vanilla KeyBindsScreen / KeyBindsList; Controlling replaces the screen with a Mixin)` | `keybinds_list_filter` | client | global | The game's Key Binds screen (`KeyBindsScreen`, Options > Controls > Key Binds) is about to list its rows: |
| `none (vanilla LeavesBlock.makeFallingLeavesParticles; NeoForge adds no event or extension for it)` | `leaf_particle_chance` | client | global | The chance that the leaves `state` at `pos` drop a falling-leaf particle on this display tick pick (vanilla's `LeavesBlock.makeFallingLeavesParticles`, in 26.3 `FallingParticlesLeavesBlock`; Fabric mods such as Falling L |
| `none (vanilla Level.removeBlock; no NeoForge event covers this call)` | `remove_block` | server | block | Choose the state left by removing your block. |
| `none (vanilla LevelRenderer.renderBlockDestroyAnimation` | `block_overlay_pose` | client | global | The pose the breaking crack (`destroy_stage_0`..`9`, ours and the other players') and the hit outline of the block at `pos` are drawn under this frame, the block's state `state`: |
| `none (vanilla LightningBoltRenderer.submit)` | `render_lightning_bolt` | client | global | The lightning bolt of entity `id` at `pos` is about to be drawn (`LightningBoltRenderer.submit`). |
| `none (vanilla LightTexture.updateLightTexture; NeoForge adds no event for it)` | `lightmap_colors` | client | global | The lightmap was just built (vanilla's `LightTexture.updateLightTexture`, in 26.3 `Lightmap.render`, which Fabric mods such as Polytone and Wakes patch with Mixin): |
| `none (vanilla LivingEntity.getFlyingSpeed; NeoForge adds no event or extension for it)` | `living_flying_speed` | both | global | A living entity's airborne acceleration (`LivingEntity.getFlyingSpeed`) is about to be used by its travel. |
| `none (vanilla LivingEntity.getItemBySlot)` | `player_offhand_hidden` | both | global | Whether the player `player` (an entity id) wears nothing in the off hand although the inventory keeps `offhand` there, as a two-handed weapon in `main` makes it: |
| `none (vanilla LivingEntity.getJumpPower; not LivingEvent.LivingJumpEvent)` | `living_jump_power` | both | global |  |
| `none (vanilla LivingEntity.getSpeed; NeoForge adds no event or extension for it)` | `living_speed` | both | global | A living entity's movement speed (`LivingEntity.getSpeed`) is about to drive its travel on the ground and through fluids. |
| `none (vanilla LivingEntity.handleDamageEvent)` | `living_hurt_client` | client | global | The client played the hurt animation of entity `entity` of type `kind` (`minecraft:player` for the window's own player) from the server's damage event packet (`ClientPacketListener.handleDamageEvent`, which runs `LivingE |
| `none (vanilla LivingEntity.swing)` | `living_swing_client` | client | global | A living entity `entity` of type `kind` is about to start a swing of `hand` on this client (`LivingEntity.swing`): |
| `none (vanilla LivingEntity.travel; NeoForge adds no event for it)` | `mob_travel` | server | global | A mob is about to travel (the head of vanilla's `LivingEntity.travel`, which a mob's own travel override reaches too): |
| `none (vanilla LivingEntityRenderer.scale)` | `mob_model_transform` | client | global | Moves a mob's whole model and every layer drawn on it (saddle, armour, wool, held items) this frame, as a mod moves the pose stack where `LivingEntityRenderer.submit` calls `scale`. |
| `none (vanilla LoadingOverlay.extractRenderState)` | `loading_overlay_render` | client | global | A frame of the branded loading overlay (`LoadingOverlay.extractRenderState`) is about to be drawn, for a mod that animates it. |
| `none (vanilla LoomMenu and SmithingMenu; NeoForge adds no event for their results)` | `menu_result` | both | menu | The result a loom (`minecraft:loom`) or a smithing table (`minecraft:smithing`) shows for its inputs, to change (vanilla's `LoomMenu.setupResultSlot` and `SmithingMenu.createResult`, which a mod injects into). |
| `none (vanilla ManageServerScreen.onAdd)` | `server_edited` | client | global | Done was pressed in Edit Server Info (`ManageServerScreen.onAdd`) and the server is saved: |
| `none (vanilla MapItemSavedData.<init>; NeoForge adds no event for it)` | `map_created` | server | global | A new map's data was made as map `id` (vanilla's `MapItemSavedData` constructor through `createFresh`, which Fabric mods such as Map Distance Fix and MoreCulling patch with Mixin): |
| `none (vanilla Minecraft.disconnectFromWorld)` | `world_leaving` | client | global | The player leaves the world or server on purpose, and nothing of it is gone yet (`Minecraft.disconnectFromWorld`): |
| `none (vanilla Minecraft.getTickTargetMillis; NeoForge adds no event or extension for it)` | `tick_target_millis` | client | global | How many milliseconds a client tick lasts (`Minecraft.getTickTargetMillis`, the target the window's `DeltaTracker.Timer` divides the frame's time by): |
| `none (vanilla MinecraftServer.onTickRateChanged; NeoForge adds no event or extension for it)` | `server_tick_rate_changed` | server | global | `/tick rate` set the server's rate, or a `/tick sprint` ended (`MinecraftServer.onTickRateChanged`, before its autosave wait is adjusted). |
| `none (vanilla MinecraftServer.tell(TickTask); NeoForge adds no event for it)` | `scheduled_task` | server | global |  |
| `none (vanilla MobEffect.applyEffectTick; NeoForge adds no event or extension for it)` | `apply_effect_tick` | server | global | `MobEffect.applyEffectTick`: |
| `none (vanilla MobEffect.getColor; NeoForge adds no event for it)` | `mob_effect_colors` | client | global | New colours for mob effects (vanilla's `MobEffect.getColor`, the colour a Fabric mod sets on a `MobEffect` with Mixin): |
| `none (vanilla MobEffect.onEffectAdded; NeoForge adds no event or extension for it)` | `on_effect_added` | server | global | `MobEffect.onEffectAdded`: |
| `none (vanilla MobEffect.shouldApplyEffectTickThisTick; NeoForge adds no event or extension for it)` | `should_apply_effect_tick_this_tick` | server | global | `MobEffect.shouldApplyEffectTickThisTick` for a content mod's effect `effect` (an `EffectKey` for `ruby:bleeding`), each tick a player or a mob has it, in `MobEffectInstance.tickServer` before it counts down: |
| `none (vanilla MultiPlayerGameMode.useItem)` | `use_item_rotation` | client | global | The look the server uses an item with (`ServerboundUseItemPacket`'s rotation), asked each time this window's player uses the item of `hand` on no block or entity: |
| `none (vanilla OldMinecartBehavior.tick reads Level.getBlockState)` | `minecart_rail_state` | server | global | The minecart `cart` reads the block `state` at `pos` for its rail logic: |
| `none (vanilla PackResources reads)` | `data_pack_file` | server | global | `resource_pack_file` for a world's data packs: |
| `none (vanilla PackResources reads)` | `resource_pack_file` | client | global | A file of a client resource pack as the resources load or reload (vanilla's `PackResources.getResource` and `listResources` as the pack stack opens them): |
| `none (vanilla PackResources.listResources)` | `pack_added_files` | both | global | The files a pack gets besides its own, as it is opened: |
| `none (vanilla Particle.getLightCoords and setLifetime)` | `particle_traits` | client | global | A particle was made and `particle_created` kept it: |
| `none (vanilla ParticleEngine.createParticle; NeoForge adds no event for it)` | `particle_created` | client | global | A particle was just made (vanilla's `ParticleEngine.createParticle`, the `makeParticle` that Fabric mods such as Polytone and Particle Effects patch with Mixin): |
| `none (vanilla ParticleEngine.createParticle; NeoForge adds no event for it)` | `particle_material` | client | global | A particle that carries a block or an item was just made (`BlockParticleOption`, `ItemParticleOption` in `ParticleEngine.createParticle`): |
| `none (vanilla ParticleEngine.tick; NeoForge adds no event)` | `particles_tick_post` | client | global | The end of the client's particle tick (`ParticleEngine.tick` TAIL): |
| `none (vanilla Player.canEat; NeoForge adds no event or extension for it)` | `can_eat` | both | global | `Player.canEat` for `stack`, from `Consumable.canConsume` when eating starts and block interaction eligibility for cake and candle cake. |
| `none (vanilla Player.isStayingOnGroundSurface; NeoForge adds no event or extension for it)` | `player_stays_on_ground_surface` | both | global |  |
| `none (vanilla Player.updatePlayerPose)` | `player_pose` | both | global | The pose a player takes at the end of its tick (`Player.updatePlayerPose`): |
| `none (vanilla PlayerModel.setupAnim)` | `player_model_pose` | client | global | The pose of a player's model this frame, written by a mod after vanilla's animation (`PlayerModel.setupAnim`'s return, as Player Animation Library animates every player): |
| `none (vanilla PlayerTabOverlay.getNameForDisplay)` | `tab_list_name` | client | global | The player list is about to show a player's name (`PlayerTabOverlay.getNameForDisplay`), once a frame for each listed player while it is held open: |
| `none (vanilla Screen.extractRenderStateWithTooltipAndSubtitles)` | `screen_offset` | client | global | How far the open screen is moved this frame (a pose translation around `Screen.extractRenderStateWithTooltipAndSubtitles`): |
| `none (vanilla Screen.extractRenderStateWithTooltipAndSubtitles)` | `screen_transform` | client | global | The open screen was drawn and is about to be shown (a pose and an opacity around `Screen.extractRenderStateWithTooltipAndSubtitles`), for an opening animation for example. |
| `none (vanilla Screen.onFilesDrop)` | `mod_screen_file_dropped` | client | global | The player dropped a file from the desktop on `mod_id`'s own screen (`Screen.onFilesDrop`), over the title screen too: |
| `none (vanilla SelectWorldScreen.updateButtonStatus)` | `world_selected` | client | global | Select World shows a world as selected, by the mouse or a key (`SelectWorldScreen.updateButtonStatus`): |
| `none (vanilla ServerCommonPacketListenerImpl.send)` | `waypoint_tracked` | server | global | The server is about to show the player `waypoint` on the locator bar of the player `viewer`, or to tell where they moved (`ClientboundTrackedWaypointPacket`, tracked and updated): |
| `none (vanilla ServerGamePacketListenerImpl.handleSetCreativeModeSlot; NeoForge adds no event or extension for it)` | `creative_slot` | server | global | A creative-mode player sets a slot of their inventory from the creative screen (`ServerGamePacketListenerImpl.handleSetCreativeModeSlot`): |
| `none (vanilla ServerLevel.tickBlock; NeoForge adds no event for it)` | `tick_block_post` | server | global | An authoritative server's `ServerLevel.tickBlock` just ran for the block at `pos`: |
| `none (vanilla ServerPlayer.die death message; Fabric mods redirect its showDeathMessages)` | `player_death_message` | server | global | `ServerPlayer.die` with `show_death_messages` on, once the player's death message is built and before anyone is sent it: |
| `none (vanilla ServerPlayerGameMode.useItem)` | `player_item_used` | server | global | `ServerPlayerGameMode.useItem` answered a result that consumes the action (`InteractionResult.consumesAction`): |
| `none (vanilla ServerSelectionList.OnlineServerEntry.swap)` | `server_list_swap` | client | global | The player moves a saved server one row in the Multiplayer list (`ServerSelectionList.OnlineServerEntry.swap`): |
| `none (vanilla ServerSelectionList.updateOnlineServers)` | `server_list_order` | client | global | The Multiplayer screen's saved servers are about to be listed (`ServerSelectionList.updateOnlineServers`): |
| `none (vanilla SkullBlockRenderer.submitSkull)` | `skull_draw` | client | global | A skull or head was drawn (`SkullBlockRenderer.submitSkull`): |
| `none (vanilla SkyRenderer.buildStars)` | `build_stars` | client | global | The engine's deterministic `SkyRenderer.buildStars` positions, as a non-indexed triangle list, before they are uploaded to the GPU. |
| `none (vanilla SkyRenderer.renderStars)` | `render_stars` | client | global | Before the renderer submits a nonempty stock or `core/stars` draw for the main world view. |
| `none (vanilla SkyRenderer.renderSun` | `sky_body` | client | global | The sun or the moon is about to be placed in this frame's sky (`SkyRenderer.renderSun` and `renderMoon`). |
| `none (vanilla SkyRenderer.renderSunMoonAndStars)` | `render_sky_backdrop` | client | global | Draw on the sky, under the sun, the moon and the stars: |
| `none (vanilla Slot.mayPickup; NeoForge adds no event or extension for it)` | `menu_slot_pickup` | both | menu | Whether a slot of a registered vanilla or mod menu gives up the stack it holds (vanilla's `Slot.mayPickup`, which a mod overrides). |
| `none (vanilla Slot.mayPlace and mayPickup; NeoForge adds no event or extension for it)` | `menu_slot_rules` | both | menu | Slot placement and stack limits for registered vanilla and mod menus; mounts use `horizon:mount_inventory`, while player inventory and the creative picker have no registered type. |
| `none (vanilla SpriteSource.run of a type RegisterSpriteSourcesEvent registers; NeoForge adds no event for it)` | `sprite_source` | client | global | An entry of an atlas definition whose `type` a mod registered (`register_sprite_sources`, vanilla's `SpriteSource.run`), asked at the entry's place in the definition's `sources`, each time the atlas is loaded or reloaded |
| `none (vanilla StructureTemplate.fillFromWorld; NeoForge adds no event for it)` | `structure_template_capture` | server | global | A structure template is being filled from the box of `size` blocks whose minimum corner is `origin` in `level` (`StructureTemplate.fillFromWorld`: |
| `none (vanilla StructureTemplate.placeInWorld; NeoForge adds no event for it)` | `structure_template_place` | server | global | A structure template was just placed in `level` with its origin at `at` (`StructureTemplate.placeInWorld`: |
| `none (vanilla StuckInBodyLayer.submitStuckItem)` | `stuck_in_body_item` | client | global | Before one arrow or bee stinger stuck in a player's body is drawn (`StuckInBodyLayer.submitStuckItem`, of `ArrowLayer` and `BeeStingerLayer`): |
| `none (vanilla SubmitNodeCollection.submitModel)` | `render_entity_models` | client | global | The models a vanilla entity is about to draw this frame, each as vanilla submits it (`SubmitNodeCollection.submitModel` and `submitModelPart`, drawn by `ModelFeatureRenderer.renderModel` and `ModelPartFeatureRenderer.ren |
| `none (vanilla SystemToast.extractRenderState)` | `mod_toast_draw` | client | global | A toast of `ClientHost::show_toast` was just drawn: |
| `none (vanilla TamableAnimal.die owner message; separate from living death)` | `living_death_message` | server | global | `living_death_message` is asked for the death message a tamed mob sends its owner (`TamableAnimal.die`), once the message is built and only when it would be sent (owner online, `show_death_messages` on). |
| `none (vanilla TemptGoal.stop; NeoForge adds no event for it)` | `tempt_goal_stop` | server | global | A tempt goal of `mob` (a [`MobRef`]) just stopped (vanilla's `TemptGoal.stop`, also its subclasses: |
| `none (vanilla TransferableSelectionList.PackEntry has no such button)` | `pack_button` | client | global | The Resource Packs screen is about to list `pack` (its id: |
| `none (vanilla TransferableSelectionList.PackEntry has no such button)` | `pack_button_icon` | client | global | The picture of the button `mod_id` put on `pack`'s row of the Resource Packs screen (`pack_button`), asked right after it: |
| `none (vanilla TransferableSelectionList.PackEntry.mouseClicked)` | `pack_button_pressed` | client | global | The button `mod_id` put on `pack`'s row of the Resource Packs screen (`pack_button`) was pressed. |
| `none (vanilla UnbakedGeometry.bake of a loader ModelEvent.RegisterLoaders registers; NeoForge adds no event for it)` | `bake_model_loader` | client | global | A model whose `loader` a mod registered (`register_model_loaders`) is baked: |
| `none (vanilla WeatherEffectRenderer.extractRenderState)` | `weather_column` | client | global | One column of rain or snow (`snow`) is about to be drawn, its lower end at the block `pos` (vanilla's `WeatherEffectRenderer.ColumnInstance`, whose quad is drawn white). |
| `none (vanilla WeatherEffectRenderer.tickRainParticles; NeoForge adds no event for it)` | `rain_particle` | client | global | The weather is about to spawn one rain splash at `position` (vanilla's `WeatherEffectRenderer.tickRainParticles`, in 26.3 `ClientLevel.tickWeatherEffects`, which Fabric mods such as Cool Rain, Particular and Subtle Effec |
| `none (vanilla wind-charge block interaction; NeoForge adds no event)` | `wind_burst` | server | global | Before a wind burst interacts with blocks, `wind_burst(dimension, center, blocks)` receives the shuffled candidate positions. |
| `none (vanilla WitherSkullBlock.checkSpawn; NeoForge adds no event for it)` | `wither_skull_check_spawn` | server | global | A wither skeleton skull was just placed at `pos` in `level` and the game is about to look for a wither there (`WitherSkullBlock.checkSpawn`, HEAD): |
| `none (vanilla WorldOpenFlows.createLevelFromExistingSettings)` | `world_created` | client | global | A world made in Create New World is about to be generated and opened (`WorldOpenFlows.createLevelFromExistingSettings`). |
| `none (vanilla WorldOpenFlows.openWorldCheckVersionCompatibility)` | `world_opening` | client | global | A saved world is being opened from the title (`WorldOpenFlows.openWorldCheckVersionCompatibility`): |
| `none (vanilla WorldSelectionList.fillLevels)` | `world_list_order` | client | global | The Select World list is about to be filled (`WorldSelectionList.fillLevels`): |
| `none (vanilla WorldSelectionList.WorldListEntry.extractContent)` | `world_list_row_decorations` | client | global | Draw over one visible row of the Select World list (`WorldSelectionList.WorldListEntry`), after the list draws its entries and before its tooltips. |
| `none (vanilla's `LivingEntity.onEquipItem`; `living_equipment_change` is the `LivingEquipmentChangeEvent` counterpart)` | `on_equip` | server | global | A player's equipment slot `slot` (`head`, `chest`, `legs`, `feet`, `offhand`, and `mainhand` on a swap of the hands or `/item`) took a different item, `new` (none when it was emptied): |
| `none (vanilla's ClientSuggestionProvider.getCustomTabSuggestions; NeoForge adds no event)` | `chat_suggestions` | client | global | Completions for plain chat text, beside the player names vanilla offers there (`ClientSuggestionProvider.getCustomTabSuggestions`). |
| `none (vanilla: FoodData; Bukkit's FoodLevelChangeEvent)` | `food_level_changed` | server | global | The food level of the server player `player` (`name`) is about to change from `from` to `to` (Bukkit's `FoodLevelChangeEvent`): |
| `not bar queries)` | `item_bar` | client | item | The small bar `GuiGraphicsExtractor.itemDecorations` draws under an item, wherever the game shows one: |
| `not counterparts)` | `block_entity_data_received` | client | block_entity | The synchronized `tag` has been merged into this client's block entity. |
| `not each stack` | `inventory_tick` | server | item | A server tick of `stack`, the stack a player carries in `slot`: |
| `not flow or fire spread)` | `block_spread` | server | global | On an authoritative server, a fluid flows or fire spreads from `from` into `to` (`kind` is `fluid` or `fire`): |
| `not invocations)` | `consume_effect` | server | global | A consumable's effect of a mod's own kind: |
| `not replacement travel)` | `living_fluid_travel` | both | global |  |
| `not the console line)` | `console_command` | server | global | A line the dedicated console or an RCON client is about to run (Bukkit's `ServerCommandEvent` and `RemoteServerCommandEvent`), without its slash, before the command is read. |
| `NoteBlockEvent.Change` | `note_block_change` | server | global | A player is tuning a note block on the authoritative server, not in client prediction. |
| `NoteBlockEvent.Play` | `note_block_play` | server | global | The note block at `pos` is about to play (NeoForge's `NoteBlockEvent.Play`, in `NoteBlock.playNote`), once a block above no longer mutes it. |
| `OnDatapackSyncEvent` | `datapack_sync` | server | global | Collect recipe types once the joining player exists, after admission and before that player's recipes are sent. |
| `PermissionsChangedEvent` | `permissions_changed` | server | global | NeoForge's `PermissionsChangedEvent`: |
| `PistonEvent.Post` | `piston_post` | server | global | On an authoritative server, the piston at `piston` pushed the blocks at `push` one step `direction` (`[0, 1, 0]` is up; pulling when it retracts, `extending` false) and destroyed those at `destroy` (NeoForge's `PistonEve |
| `PistonEvent.Pre` | `piston_pre` | server | global | On an authoritative server, the piston at `piston` is about to push the blocks at `push` one step `direction` (`[0, 1, 0]` is up; pulling when it retracts, `extending` false) and destroy those at `destroy` (NeoForge's `P |
| `PlayerBrewedPotionEvent` | `player_brewed_potion` | server | global | A server player took `stack` from a brewing stand bottle slot (`BrewingStandMenu.PotionSlot.onTake`): |
| `PlayerContainerEvent.Close` | `menu_closed` | server | global | A menu a mod opened closed: |
| `PlayerContainerEvent.Close` | `player_container_close` | server | global | `player` (`name`) closed the menu `player_container_open` told of (NeoForge's `PlayerContainerEvent.Close`, posted in `ServerPlayer.doCloseContainer` after the menu's `removed`): |
| `PlayerContainerEvent.Open` | `player_container_open` | server | global | `player` (`name`) opened a menu (NeoForge's `PlayerContainerEvent.Open`, posted when `ServerPlayer.openMenu` sets the new `containerMenu`): |
| `PlayerDestroyItemEvent` | `player_destroy_item` | server | global | The item `item` of the server player `player` (`name`) broke in `slot` (`mainhand`, `offhand`, `head`, `chest`, `legs`, `feet`, `body` or `saddle`): |
| `PlayerEnchantItemEvent` | `player_enchant_item` | server | global | A server player enchanted `item` at an enchanting table (`EnchantmentMenu.clickMenuButton`): |
| `PlayerEvent.BreakSpeed` | `player_break_speed` | both | global | A player's destroy speed for the block at `pos` may be changed or canceled. |
| `PlayerEvent.Clone (not cancellable)` | `player_clone` | server | global | A player's data was copied to their new player (NeoForge's `PlayerEvent.Clone`, from `ServerPlayer.restoreFrom`): |
| `PlayerEvent.HarvestCheck` | `player_harvest_check` | both | global | A player's ability to harvest the block at `pos` may be changed. |
| `PlayerEvent.ItemCraftedEvent` | `item_crafted` | server | global | A player took a crafting grid's result (`ResultSlot.onTake`, NeoForge's `PlayerEvent.ItemCraftedEvent`): |
| `PlayerEvent.ItemSmeltedEvent` | `item_smelted` | server | global | `FurnaceResultSlot.checkTakeAchievements` ran for a server player at a furnace, blast furnace or smoker's result slot: |
| `PlayerEvent.ItemSmithedEvent` | `player_item_smithed` | server | global | `PlayerEvent.ItemSmithedEvent`: |
| `PlayerEvent.LoadFromFile (not cancellable)` | `player_load_from_file` | server | global | A player was loaded from the world's save (NeoForge's `PlayerEvent.LoadFromFile`, `PlayerList.loadPlayerData`): |
| `PlayerEvent.NameFormat` | `player_name_format` | both | global | A player's display name was formatted. |
| `PlayerEvent.PlayerChangedDimensionEvent` | `player_changed_dimension` | server | global | `player` (`name`) changed dimension (NeoForge's `PlayerChangedDimensionEvent`): |
| `PlayerEvent.PlayerChangeGameModeEvent` | `player_game_mode_changed` | server | global | A server player's game mode is about to change (NeoForge's `PlayerChangeGameModeEvent`): |
| `PlayerEvent.PlayerLoggedInEvent` | `player_logged_in` | server | global | `player` (`name`) joined the game (NeoForge's `PlayerLoggedInEvent`): |
| `PlayerEvent.PlayerLoggedOutEvent` | `player_logged_out` | server | global | `player` (`name`) left the game (NeoForge's `PlayerLoggedOutEvent`), by any path: |
| `PlayerEvent.PlayerRespawnEvent` | `player_respawned` | server | global | `player` (`name`) respawned (NeoForge's `PlayerRespawnEvent`): |
| `PlayerEvent.SaveToFile (not cancellable)` | `player_save_to_file` | server | global | A player was saved to the world's store (NeoForge's `PlayerEvent.SaveToFile`, `PlayerList.save`): |
| `PlayerEvent.StartTracking` | `player_start_tracking` | server | global | A client started tracking an entity (NeoForge's `PlayerEvent.StartTracking`, posted at the end of `ServerEntity.addPairing`): |
| `PlayerEvent.StopTracking` | `player_stop_tracking` | server | global | A client stopped tracking an entity (NeoForge's `PlayerEvent.StopTracking`, posted at the end of `ServerEntity.removePairing`): |
| `PlayerEvent.TabListNameFormat` | `player_tab_list_name_format` | server | global | ServerPlayer.getTabListDisplayName: |
| `PlayerFlyableFallEvent` | `player_flyable_fall` | server | global | NeoForge's `PlayerFlyableFallEvent`: |
| `PlayerHeartTypeEvent` | `player_heart_type` | client | global | Which hearts the local player's health bar draws this frame (NeoForge's `PlayerHeartTypeEvent`, from `Gui.HeartType.forPlayer`): |
| `PlayerInteractEvent.EntityInteract` | `entity_interact` | both | global | A player right-clicks, in the level `dimension` (a `&str`), the entity `entity` (`Entity.getId`) of type `kind` (`minecraft:cow`) with `hand` (`Hand::Main` or `Hand::Off`), holding `stack` (none in an empty hand): |
| `PlayerInteractEvent.EntityInteractSpecific` | `entity_interact_specific` | server | global | a right-click on an entity with the point clicked: |
| `PlayerInteractEvent.LeftClickBlock` | `left_click_block` | server | global | A player left-clicks the block `state` at `pos`, `face` the face hit (`[0, 1, 0]` is the top): |
| `PlayerInteractEvent.LeftClickEmpty` | `left_click_empty` | client | global | The local player left-clicks empty space, with any main-hand stack. |
| `PlayerInteractEvent.RightClickBlock` | `right_click_block` | both | global | A player right clicks a block (NeoForge's `PlayerInteractEvent.RightClickBlock`): |
| `PlayerInteractEvent.RightClickEmpty` | `right_click_empty` | client | global | The local player right-clicks empty space with an empty `hand`. |
| `PlayerInteractEvent.RightClickItem` | `right_click_item` | both | global | `PlayerInteractEvent.RightClickItem`, immediately before `Item.use`. |
| `PlayerInteractEvent.RightClickItem` | `use_item` | both | item | A player uses `stack` (right click) with `self.hand`: |
| `PlayerNegotiationEvent` | `player_login` | server | global | A player whose login the server has accepted (NeoForge's `PlayerNegotiationEvent` stage): |
| `PlayerRespawnPositionEvent` | `player_respawn_position` | server | global | `PlayerRespawnPositionEvent`: |
| `PlayerSetSpawnEvent` | `player_set_spawn` | server | global | NeoForge's `PlayerSetSpawnEvent`: |
| `PlayerSpawnPhantomsEvent` | `player_spawn_phantoms` | server | global | `PlayerSpawnPhantomsEvent`: |
| `PlayerSwitchHotbarSlotEvent.Post` | `player_switch_hotbar_slot_post` | server | global | `PlayerSwitchHotbarSlotEvent.Post`: |
| `PlayerSwitchHotbarSlotEvent.Pre` | `player_switch_hotbar_slot_pre` | server | global | `PlayerSwitchHotbarSlotEvent.Pre`: |
| `PlayerTickEvent.Post` | `player_tick_post` | both | global | After a player's tick on both logical sides (NeoForge 26.3 `PlayerTickEvent.Post`). |
| `PlayerTickEvent.Pre` | `player_tick_pre` | both | global | Before a player's tick on both logical sides (NeoForge 26.3 `PlayerTickEvent.Pre`). |
| `PlayerWakeUpEvent` | `player_bed_leave` | server | global |  |
| `PlayerXpEvent.LevelChange` | `player_xp_level_change` | server | global | A server player's level is about to change through `Player.giveExperienceLevels`: |
| `PlayerXpEvent.PickupXp` | `pickup_xp` | server | global | Before `player` picks up orb `orb` in `dimension`. |
| `PlayerXpEvent.XpChange` | `player_xp_change` | server | global | A server player's experience points are about to change through `Player.giveExperiencePoints` (NeoForge's `PlayerXpEvent.XpChange`): |
| `PlayLevelSoundEvent.AtEntity` | `play_level_sound_at_entity` | both | global | A sound bound to `entity` is about to play (NeoForge's `PlayLevelSoundEvent.AtEntity`, in `Level.playSeededSound`'s entity overload, `playSound(except, sourceEntity, ...)`): |
| `PlayLevelSoundEvent.AtPosition` | `play_level_sound_at_position` | both | global | A sound is about to play at `position` in `level` (NeoForge's `PlayLevelSoundEvent.AtPosition`, in `Level.playSeededSound`): |
| `PlaySoundEvent` | `play_sound_source` | client | global | `starting` is true for starts and loop replays, false for a live channel refresh. |
| `PlayStreamingSourceEvent` | `play_streaming_source` | client | global | A streamed sound (music, a record) has started on `channel` (`PlayStreamingSourceEvent`): |
| `PotionBrewEvent.Post` | `potion_brew_post` | server | global | A brewing stand at `pos` brewed (`PotionBrewEvent.Post`, at the end of `BrewingStandBlockEntity.doBrew`), or `potion_brew_pre` was cancelled: |
| `PotionBrewEvent.Pre` | `potion_brew_pre` | server | global | A brewing stand at `pos` is about to brew (`PotionBrewEvent.Pre`, in `BrewingStandBlockEntity.doBrew`): |
| `ProjectileImpactEvent` | `projectile_impact` | server | global | A projectile hit something (NeoForge's `ProjectileImpactEvent`, posted where vanilla's projectile has found what it meets, before the hit acts): |
| `read by DynamicFluidContainerModel; Horizon's ITEM_FLUIDS needs a server place` | `contained_fluid` | client | item |  |
| `RecipesReceivedEvent` | `recipes_received` | client | global | The server's recipes of `recipe_types` arrived (NeoForge's `RecipesReceivedEvent`): |
| `RegisterBlockStateModels` | `register_block_state_models` | client | global |  |
| `RegisterCauldronFluidContentEvent` | `register_cauldron_fluid_content` | server | global |  |
| `RegisterCauldronInteractionEvent.Interaction` | `register_cauldron_interaction` | both | global |  |
| `RegisterClientCommandsEvent` | `register_client_commands` | client | global | The client's own commands (NeoForge's `RegisterClientCommandsEvent`), which `command` runs: |
| `RegisterClientTooltipComponentFactoriesEvent` | `tooltip_component` | client | item | Client-side image component for this stack's tooltip. |
| `RegisterClientTooltipComponentFactoriesEvent` | `tooltip_component_draw` | client | item | Render the measured component at origin, inside the tooltip background. |
| `RegisterColorHandlersEvent.BlockTintSources` | `register_block_tint_sources` | client | global |  |
| `RegisterColorHandlersEvent.ColorResolvers` | `register_color_resolvers` | client | global |  |
| `RegisterColorHandlersEvent.ItemTintSources` | `register_item_tint_sources` | client | global |  |
| `RegisterColorHandlersEvent.ItemTintSources (registration only)` | `item_tint_source` | client | global | Client-side colour of an item tint source a mod registered (`register_item_tint_sources`, vanilla's `ItemTintSource.calculate`), asked for each entry on it each time the item is resolved, in hand, in a screen or on the g |
| `RegisterCommandsEvent` | `register_commands` | server | global |  |
| `RegisterConditionalItemModelPropertyEvent` | `item_model_property` | client | global | `bundle_selected` is the runtime bundle selection index; -1 means none. |
| `RegisterCustomEnvironmentEffectRendererEvent` | `register_environment_effect_renderers` | client | global |  |
| `RegisterCustomEnvironmentEffectRendererEvent` | `render_environment_effect` | client | global | Draw a claimed environment effect (see `register_environment_effect_renderers`), asked every frame for each effect the current dimension's type claims, as the view is extracted. |
| `RegisterDataMapTypesEvent` | `data_map_types` | server | global | The server is assembling its data tables, as for `data_pack_files` (a world's first open and every `/reload`): |
| `RegisterDebugEntriesEvent` | `debug_entry_lines` | client | global | The lines of one enabled F3 debug entry a mod registered (`register_debug_entries`), asked each frame the overlay draws it. |
| `RegisterDebugEntriesEvent` | `register_debug_entries` | client | global |  |
| `RegisterDebugRenderersEvent` | `register_debug_renderers` | client | global |  |
| `RegisterDebugRenderersEvent (registration only; no per-frame event)` | `debug_renderer_draw` | client | global | Draw one active debug renderer (`register_debug_renderers`), asked for each view of a world, after `submit_custom_geometry`. |
| `RegisterDimensionTransitionScreenEvent` | `register_dimension_transition_screen` | client | global |  |
| `RegisterDimensionTransitionScreenEvent (registration only)` | `dimension_transition_screen_draw` | client | global | Draw the complete selected loading screen with its GUI drawing context. |
| `RegisterEntitySpectatorShadersEvent` | `register_entity_spectator_shaders` | client | global |  |
| `RegisterEvent` | `blocks` | both | global |  |
| `RegisterEvent` | `component_types` | both | global | Register namespaced NBT component types before content loads. |
| `RegisterEvent` | `enchant_effect` | server | global | A `minecraft:post_attack` effect of a mod's own kind, on a mob a player's weapon hit: |
| `RegisterEvent` | `items` | both | global | Items this mod adds, declared in code (NeoForge's `DeferredRegister.Items`), as `blocks` declares blocks: |
| `RegisterEvent` | `loot_condition` | server | global | A loot condition of a mod's own kind: |
| `RegisterEvent` | `loot_function` | server | global | A loot function of a mod's own kind: |
| `RegisterEvent` | `map_decoration_types` | both | global |  |
| `RegisterEvent` | `register_enchantment_damage_effects` | server | global |  |
| `RegisterEvent` | `register_load_conditions` | server | global | Register named conditions once at mod load, before server data admission. |
| `RegisterEvent` | `register_villager_professions` | server | global | Declare villager professions once per mod load, before world admission. |
| `RegisterFeatureRenderersEvent` | `register_feature_renderers` | client | global |  |
| `RegisterFeatureRenderersEvent (registration only; no per-frame event)` | `render_features` | client | global | Draw one feature type's submitted features (see `register_feature_renderers`), asked once per frame for each type with features, after its stage's own geometry. |
| `RegisterFluidModelsEvent` | `register_fluid_models` | client | global | The models of your world fluids (NeoForge's `RegisterFluidModelsEvent`): |
| `RegisterGameTestsEvent` | `register_game_tests` | server | global |  |
| `RegisterGuiLayersEvent` | `register_gui_layers` | client | global |  |
| `RegisterItemModelsEvent` | `register_item_models` | client | global |  |
| `RegisterJsonAnimationTypesEvent` | `register_json_animation_types` | client | global |  |
| `RegisterMapDecorationRenderersEvent` | `map_decoration_draw` | client | global | A decoration of a mod's `map_decoration_types` type is about to be drawn on a map held in hand or in an item frame (`IMapDecorationRenderer.render`, from `RegisterMapDecorationRenderersEvent`): |
| `RegisterMenuScreensEvent` | `menu_screen` | client | menu | Lay out a content menu opened without a matching mod block, keyed by its registered menu type. |
| `RegisterParticleGroupsEvent` | `register_particle_groups` | client | global |  |
| `RegisterParticleProvidersEvent` | `register_particle_providers` | client | global |  |
| `RegisterPictureInPictureRenderersEvent` | `register_picture_in_picture_renderers` | client | global |  |
| `RegisterPictureInPictureRenderersEvent` | `render_picture_in_picture` | client | global | Draw one picture-in-picture element (see `register_picture_in_picture_renderers`) into its texture, asked when a screen draws the element: |
| `RegisterPresetEditorsEvent` | `register_preset_editors` | client | global |  |
| `RegisterRangeSelectItemModelPropertyEvent` | `item_model_range_property` | client | global | Client-side value of a numeric item model property a mod registered (`register_range_select_item_model_property`), asked each time a `minecraft:range_dispatch` on it picks a branch. |
| `RegisterRangeSelectItemModelPropertyEvent` | `register_range_select_item_model_property` | client | global |  |
| `RegisterRecipeBookSearchCategoriesEvent` | `recipe_book_categories` | both | global | Supply categories and vanilla-shaped displays for custom recipe types. |
| `RegisterRecipePropertiesEvent` | `recipe_property_sets` | both | global | Items a mod's own recipe type takes in a station slot, added to the recipe property sets (`RecipeManager.RECIPE_PROPERTY_SETS`): |
| `RegisterRenderPipelinesEvent` | `register_render_pipelines` | client | global |  |
| `RegisterRenderStateModifiersEvent` | `extract_entity_render_state` | client | global | A render state modifier for entities (the modifiers a mod registers with NeoForge's `RegisterRenderStateModifiersEvent`): |
| `RegisterSelectItemModelPropertyEvent` | `item_model_select_property` | client | global | Client-side value of a categorical item model property a mod registered (`register_select_item_model_property`), asked each time a `minecraft:select` on it picks a case. |
| `RegisterSpecialModelRendererEvent` | `register_special_model_renderer` | client | global |  |
| `RegisterSpriteSourcesEvent` | `register_sprite_sources` | client | global |  |
| `RegisterTextureAtlasesEvent` | `register_texture_atlases` | client | global |  |
| `RenderArmEvent` | `render_arm` | client | global | Before this window's player's first-person `left` or right arm is drawn (`RenderArmEvent`, in `renderPlayerArm` and `renderMapHand`): |
| `RenderFrameEvent.Post` | `render_frame_post` | client | global | Once a frame, in a world or not, right after the frame was rendered (NeoForge's `RenderFrameEvent.Post`). |
| `RenderFrameEvent.Pre` | `render_frame_pre` | client | global | Once a frame, in a world or not, after Horizon's extras and just before the frame is rendered (NeoForge's `RenderFrameEvent.Pre`). |
| `RenderGuiEvent.Post` | `gui_render_post` | client | global |  |
| `RenderGuiEvent.Post` | `render_gui_post` | client | global | The HUD (not drawn under F1), after the minimap (NeoForge's `RenderGuiEvent.Post`): |
| `RenderGuiEvent.Pre` | `render_gui_pre` | client | global | Before the in-world HUD is drawn (NeoForge's `RenderGuiEvent.Pre`): |
| `RenderGuiLayerEvent.Post` | `gui_layer_draw` | client | global | Draw one HUD layer a mod registered (`register_gui_layers`), each frame the HUD shows, between that layer's `gui_layer_pre` and `gui_layer_post`; not asked when a mod's `gui_layer_pre` hid it. |
| `RenderGuiLayerEvent.Post` | `gui_layer_post` | client | global | After one of vanilla's HUD layers (or after the layer a mod hid), with the ids of `gui_layer_pre`: |
| `RenderGuiLayerEvent.Pre` | `gui_layer_draw` | client | global | Draw one HUD layer a mod registered (`register_gui_layers`), each frame the HUD shows, between that layer's `gui_layer_pre` and `gui_layer_post`; not asked when a mod's `gui_layer_pre` hid it. |
| `RenderGuiLayerEvent.Pre` | `gui_layer_pre` | client | global | Before one of vanilla's HUD layers is drawn (`RenderGuiLayerEvent.Pre`): |
| `RenderGuiLayerEvent.Pre` | `health_hearts` | client | global | The local player's heart row, once a frame the HUD draws the health rows (not under F1, in creative or spectator mode, or when `health_hud` answered), on the client: |
| `RenderGuiLayerEvent.Pre` | `health_hud` | client | global | The player-health HUD rows, once a frame the HUD draws them (`HealthHud::layout`, not under F1): |
| `RenderGuiLayerEvent.Pre` | `toast_render_pre` | client | global | Side: client. The toasts of family `kind` are about to draw this frame (Horizon's per-frame cancel of `ToastManager.extractRenderState`, which mods wrap per toast). |
| `RenderGuiLayerEvent.Pre (its pose)` | `gui_layer_offset` | client | global | Where HUD layer `layer` goes, once per frame for each layer that drew something: |
| `RenderHandEvent` | `hand_drawn` | client | global | The first-person hand is drawn (see [`HandDrawn`]), on every frame [`world_drawn`] runs, with no hand too. |
| `RenderHandEvent` | `render_hand` | client | global | Before one first-person hand of this window's player is drawn (`RenderHandEvent`, client): |
| `renderHitOutline)` | `block_overlay_pose` | client | global | The pose the breaking crack (`destroy_stage_0`..`9`, ours and the other players') and the hit outline of the block at `pos` are drawn under this frame, the block's state `state`: |
| `RenderItemInFrameEvent` | `render_item_in_frame` | client | global |  |
| `RenderLevelStageEvent.AfterLevel` | `world_drawn` | client | global | The world is drawn (see [`WorldDrawn`]). |
| `RenderLevelStageEvent.AfterSky / .AfterOpaqueBlocks / .AfterOpaqueFeatures / .AfterTranslucentFeatures / .AfterTranslucentBlocks / .AfterTranslucentParticles / .OitTranslucent / .AfterWeather` | `render_level_stage` | client | global |  |
| `RenderLivingEvent.Post` | `render_living_post` | client | global | After a living entity is drawn (NeoForge's `RenderLivingEvent.Post`): |
| `RenderLivingEvent.Pre` | `render_living_pre` | client | global | Before a living entity is drawn (NeoForge's `RenderLivingEvent.Pre`): |
| `renderMoon and renderSunriseAndSunset)` | `sky_body` | client | global | The sun or the moon is about to be placed in this frame's sky (`SkyRenderer.renderSun` and `renderMoon`). |
| `RenderNameTagEvent.CanRender / .DoRender` | `render_name_tag` | client | global | Name tag visibility and optional replacement text. |
| `RenderPlayerEvent.Post` | `render_player_post` | client | global | After a player is drawn (NeoForge's `RenderPlayerEvent.Post`): |
| `RenderPlayerEvent.Pre` | `render_player_pre` | client | global | Before a player is drawn (NeoForge's `RenderPlayerEvent.Pre`): |
| `RenderTooltipEvent.GatherComponents` | `render_tooltip_gather_components` | client | global | `RenderTooltipEvent.GatherComponents`: |
| `RenderTooltipEvent.Pre` | `render_tooltip_pre` | client | global | `RenderTooltipEvent.Pre`: |
| `RenderTooltipEvent.Texture` | `render_tooltip_texture` | client | global | `RenderTooltipEvent.Texture`: |
| `ScreenEvent.CharacterTyped.Post` | `screen_char_typed_post` | client | global | A typed character that no text box took (`ScreenEvent.CharacterTyped.Post`, vanilla's `Screen.charTyped` returning false), once per printable character that `screen_char_typed_pre` let through: |
| `ScreenEvent.CharacterTyped.Pre` | `screen_char_typed_pre` | client | global | A character was typed at the open screen (`ScreenEvent.CharacterTyped.Pre`, vanilla's `Screen.charTyped`): |
| `ScreenEvent.Closing` | `screen_closing` | client | global | The `screen` that was open is being replaced (`ScreenEvent.Closing`), after `screen_opening` let it. |
| `ScreenEvent.Init.Post` | `screen_init_post` | client | global | A screen was observed opening or changing rectangle, at most once per frame (`ScreenEvent.Init.Post`). |
| `ScreenEvent.Init.Pre` | `screen_init_pre` | client | global | A screen is about to be built: |
| `ScreenEvent.KeyPressed.Post` | `screen_key_pressed_post` | client | global | A key press that no screen took (`ScreenEvent.KeyPressed.Post`, vanilla's `Screen.keyPressed` returning false): |
| `ScreenEvent.KeyPressed.Pre` | `screen_key_pressed_pre` | client | global | A key went down over the open screen (`ScreenEvent.KeyPressed.Pre`, vanilla's `Screen.keyPressed`): |
| `ScreenEvent.KeyReleased.Post` | `screen_key_released_post` | client | global | A key release that no screen took (`ScreenEvent.KeyReleased.Post`, vanilla's `Screen.keyReleased` returning false): |
| `ScreenEvent.KeyReleased.Pre` | `screen_key_released_pre` | client | global | Before an open screen handles a named key's release (same screen gate as key presses). |
| `ScreenEvent.MouseButtonPressed.Post` | `screen_mouse_button_pressed_post` | client | global | A mouse button went down over the open screen and the screen has handled it (`ScreenEvent.MouseButtonPressed.Post`, vanilla's `Screen.mouseClicked` returning): |
| `ScreenEvent.MouseButtonPressed.Pre` | `screen_mouse_button_pressed_pre` | client | global | A mouse button went down over the open screen (`ScreenEvent.MouseButtonPressed.Pre`, vanilla's `Screen.mouseClicked`): |
| `ScreenEvent.MouseButtonReleased.Post` | `screen_mouse_button_released_post` | client | global | A mouse button went up over the open screen and the screen has handled it (`ScreenEvent.MouseButtonReleased.Post`, vanilla's `Screen.mouseReleased` returning), with the fields of `screen_mouse_button_released_pre`. |
| `ScreenEvent.MouseButtonReleased.Pre` | `screen_mouse_button_released_pre` | client | global | A mouse button went up over the open screen (`ScreenEvent.MouseButtonReleased.Pre`, vanilla's `Screen.mouseReleased`), with the same `screen`, `button` and `modifiers` as `screen_mouse_button_pressed_pre` and fired at th |
| `ScreenEvent.MouseDragged.Post` | `screen_mouse_dragged_post` | client | global | A held-button pointer movement has gone through the open screen's drag handlers (`ScreenEvent.MouseDragged.Post`, vanilla's `Screen.mouseDragged`): |
| `ScreenEvent.MouseDragged.Pre` | `screen_mouse_dragged_pre` | client | global | Before a held-button movement reaches screen drag handlers. |
| `ScreenEvent.MouseScrolled.Post` | `screen_mouse_scrolled_post` | client | global | The wheel turned over the open screen and the screen's scroll handlers have run (`ScreenEvent.MouseScrolled.Post`, vanilla's `Screen.mouseScrolled`): |
| `ScreenEvent.MouseScrolled.Pre` | `screen_mouse_scrolled_pre` | client | global | The wheel turned over the open screen (`ScreenEvent.MouseScrolled.Pre`, vanilla's `Screen.mouseScrolled`): |
| `ScreenEvent.Opening` | `screen_opening` | client | global | `Gui.setScreen` is about to replace the `current` screen with `new` (`ScreenEvent.Opening`; the screen `playing` is none: |
| `ScreenEvent.Preedit.Post` | `screen_preedit_post` | client | global | After a screen's preedit handler (`ScreenEvent.Preedit.Post`) and only when no text field took the composition (the handler returned false: |
| `ScreenEvent.Preedit.Pre` | `screen_preedit_pre` | client | global | Before a screen's preedit handler (`ScreenEvent.Preedit.Pre`, vanilla's `GuiEventListener.preeditUpdated`): |
| `ScreenEvent.Render.Background` | `screen_render_background` | client | global | After the open screen draws its background panel and before its widgets, items and tooltips (`ScreenEvent.Render.Background`). |
| `ScreenEvent.Render.Foreground` | `screen_render_foreground` | client | global | After the open screen draws its contents, before tooltips, the dragged stack and the IME overlay (`ScreenEvent.Render.Foreground`). |
| `ScreenEvent.Render.Post` | `screen_render_post` | client | global | The open screen has drawn itself and its tooltips (`Screen.extractRenderStateWithTooltipAndSubtitles`, the point of `ScreenEvent.Render.Post`): |
| `ScreenEvent.Render.Pre` | `screen_render_pre` | client | global | Before the open screen draws itself (`ScreenEvent.Render.Pre`, vanilla's `Screen.renderWithTooltips`). |
| `ScreenEvent.Render.Pre (transparent background)` | `screen_transparent_background` | client | global |  |
| `ScreenEvent.RenderInventoryMobEffects` | `screen_render_inventory_mob_effects` | client | global | Ahead of the effect panels beside the survival and creative inventories (`ScreenEvent.RenderInventoryMobEffects`, vanilla's `EffectsInInventory.extractRenderState`): |
| `ScreenshotEvent` | `screenshot` | client | global | An F2 screenshot has been read back, before either PNG is written (`ScreenshotEvent`). |
| `SelectMusicEvent` | `music` | client | global | Choose this client's music, once a client tick: |
| `ServerAboutToStartEvent` | `server_about_to_start` | server | global | The server is about to open its worlds: |
| `ServerChatEvent` | `server_chat` | server | global | NeoForge's `ServerChatEvent`: |
| `ServerStartedEvent` | `server_started` | server | global | The server has opened its worlds and is about to run its tick loop (NeoForge's `ServerStartedEvent`): |
| `ServerStartedEvent` | `world_lifecycle` | server | global | The world's phases, read-only; `error_text` carries the engine's own open-failure text, empty otherwise. |
| `ServerStartingEvent` | `server_starting` | server | global | Fired once after `server_about_to_start`, when the data packs are read (reload listeners and `tags_updated` ran) and no level is open yet, before the server accepts play, on both integrated and dedicated servers. |
| `ServerStartingEvent` | `world_lifecycle` | server | global | The world's phases, read-only; `error_text` carries the engine's own open-failure text, empty otherwise. |
| `ServerStoppedEvent` | `server_stopped` | server | global | Fired once at the end of server teardown, after `server_stopping` and the final save attempt and storage release. |
| `ServerStoppedEvent` | `world_lifecycle` | server | global | The world's phases, read-only; `error_text` carries the engine's own open-failure text, empty otherwise. |
| `ServerStoppingEvent` | `server_stopping` | server | global | The server begins teardown (NeoForge's `ServerStoppingEvent`), including after startup or the tick loop failed: |
| `ServerStoppingEvent` | `world_lifecycle` | server | global | The world's phases, read-only; `error_text` carries the engine's own open-failure text, empty otherwise. |
| `ServerTickEvent.Post` | `server_tick` | server | global | The authoritative server tick's phases: |
| `ServerTickEvent.Pre` | `server_tick` | server | global | The authoritative server tick's phases: |
| `SleepFinishedTimeEvent` | `sleep_finished_time` | server | global | Enough players have slept through the night in level `dimension` and the clock is about to move to the morning (NeoForge's `SleepFinishedTimeEvent`, vanilla's `ServerLevel.tick` when it moves the clock to `wake_up_from_s |
| `Slot.onTake (no event)` | `menu_slot_take` | server | global | `Slot.onTake`: a click took `taken` out of slot `slot` of the menu `player` has open (`menu` its type, `pos` the block it is of, none for an ender chest, a trade or a mod's own menu). |
| `so the client model asks the item)` | `contained_fluid` | client | item |  |
| `SoundEngineLoadEvent` | `sound_engine_load` | client | global | The sound engine opened its output (`SoundEngineLoadEvent`): |
| `SpawnClusterSizeEvent` | `mob_spawn_cluster_size` | server | global | NeoForge's `SpawnClusterSizeEvent`: |
| `StatAwardEvent` | `player_stat_award` | server | global | A statistic is about to be awarded to a server player, before its count and scoreboard criteria change. |
| `SubmitCustomGeometryEvent` | `submit_custom_geometry` | client | global |  |
| `SweepAttackEvent` | `sweep_attack` | both | global | NeoForge's `SweepAttackEvent`: |
| `TagsUpdatedEvent.ClientPacketReceived / .ServerDataLoad` | `tags_updated` | both | global | Tags changed, and what depends on them should be rebuilt (NeoForge's `TagsUpdatedEvent`); `cause` says how. |
| `TextureAtlasStitchedEvent` | `texture_atlas_stitched` | client | global | An atlas was stitched and published (`TextureAtlasStitchedEvent`): |
| `ToastAddEvent` | `toast_add` | client | global | A client toast is about to enter its queue (`ToastAddEvent`). |
| `TradeWithVillagerEvent` | `trade_with_villager` | server | global | A trade of a villager or a wandering trader was made (`MerchantResultSlot.onTake` once the offer is taken): |
| `TreeFeature` | `feature_placing` | server | global |  |
| `UnderwaterMagmaFeature)` | `feature_placing` | server | global |  |
| `UseItemOnBlockEvent` | `use_item_on_block` | both | global | `UseItemOnBlockEvent`: |
| `UseItemOnBlockEvent` | `use_on` | both | item | A player uses `stack` (right click) with `self.hand` on the block at `pos`, `face` the face clicked (`[0, 1, 0]` is the top), once the block itself let the click through (a chest still opens): |
| `VanillaGameEvent` | `vanilla_game_event` | server | global | A vanilla game event is about to reach its listeners (NeoForge's `VanillaGameEvent`, vanilla's `Level.gameEvent`): |
| `ViewportEvent.ComputeCameraAngles` | `camera_pose` | client | global | The camera this frame is drawn from, `partial` ticks past the last tick, after vanilla placed it (`Camera.update`): |
| `ViewportEvent.ComputeCameraAngles` | `camera_roll` | client | global | The roll of the camera this frame is drawn from, in degrees about its view direction, asked right after `camera_pose` with the same `partial`. |
| `ViewportEvent.ComputeCameraAngles` | `camera_shake` | client | global | The camera shake native mods ask for in this frame, `partial` ticks past the last tick (0 to 1): |
| `ViewportEvent.ComputeFogColor` | `compute_fog_color` | client | global | Computed world fog RGB, after ordinary effects and before upload. |
| `ViewportEvent.ComputeFov` | `compute_fov` | client | global | World field of view, after normal calculation and zoom and before projection/Nausea. |
| `ViewportEvent.RenderFog` | `render_fog` | client | global | Final world fog, after the computed color hook, ordinary calculations and Horizon's fog option, before upload. |
| `VillageSiegeEvent` | `village_siege` | server | global | A village siege found a spawn position on the server. |
| `which each menu overrides)` | `menu_still_valid` | server | menu |  |
| `which each mod implements for its menus)` | `menu_transfer` | server | menu |  |
| `WindowResizeEvent` | `window_resize` | client | global | After a window resize or applying a changed GUI scale, fullscreen, or Unicode font setting. |
| `XpOrbTargetingEvent` | `xp_orb_targeting` | server | global | An experience orb looks for a player to follow (NeoForge's `XpOrbTargetingEvent`, `ExperienceOrb.followNearbyPlayer`), on a server. |
| (Horizon only) | `advancement_load` | server | global | The advancement `id` (`minecraft:story/mine_stone`) as it loads, its JSON after the data packs' and the load conditions, before it is parsed (Fabric's `AdvancementEvents.MODIFY`). |
| (Horizon only) | `bed_occupation` | server | global | The bed whose head is at `pos` in `dimension` is about to be marked `occupied` or freed: |
| (Horizon only) | `block_entity_scene_tick` | client | block_entity | Tick a screen scene's copy, never a level's block entity. |
| (Horizon only) | `block_particle_sprite` | client | block | The sprite the block `state` at `pos` breaks into (Fabric's `FabricBlockStateModel.particleMaterial(level, pos, state)` and `BlockStateModelSet.getParticleMaterial`): |
| (Horizon only) | `break_block_canceled` | server | global | A player's break of the block `state` at `pos` was canceled by a `break_block` listener (Fabric's `PlayerBlockBreakEvents.CANCELED`): |
| (Horizon only) | `camera_submersion` | client | global | Camera submersion fog type (`Camera.getFluidInCamera`), checked before fog and camera fluid effects are set up. |
| (Horizon only) | `chat_history_capacity` | client | global | Extend the three local chat histories: |
| (Horizon only) | `client_connection_phase` | client | global | This client's connection to a server reached `phase` (`ClientConnectionPhase`): |
| (Horizon only) | `client_item_used` | client | global | A use click of this client's player acted: |
| (Horizon only) | `client_message_canceled` | client | global | A mod cancelled a message (`kind`): |
| (Horizon only) | `client_title_received` | client | global | The server set this client's title, or its subtitle when `subtitle` is set (`ClientPacketListener.setTitleText` / `setSubtitleText`; Fabric's `ClientReceiveMessageEvents` title and subtitle events). |
| (Horizon only) | `client_titles_cleared` | client | global | The server cleared this client's title and subtitle (`ClientPacketListener.handleTitlesClear`; Fabric's `ClientReceiveMessageEvents.CLEAR_TITLES`), after they are gone. |
| (Horizon only) | `container_click_sent` | client | global | The client's `ContainerClick`, after local prediction and immediately before it is queued for the server. |
| (Horizon only) | `container_loot_filled` | server | global |  |
| (Horizon only) | `controller_look` | client | global | Replaces gameplay right-stick shaping for this frame, before the stock radial dead zone, curve and scope slowdown. |
| (Horizon only) | `controller_move` | client | global | Replaces gameplay left-stick shaping for this on-foot local player tick, before the stock radial dead zone. |
| (Horizon only) | `enchantment_load` | both | global | The enchantment `id` (`minecraft:sharpness`) as its registry loads: |
| (Horizon only) | `entity_place` | server | global | `BlockEvent.EntityPlaceEvent` (and `EntityMultiPlaceEvent`, which extends it): |
| (Horizon only) | `fire_odds` | server | block | On an authoritative server, how fire treats the block `state` at `pos` (`FireBlock.setFlammable(block, igniteOdds, burnOdds)`), asked from its side `face`, the one that faces the fire or the air fire may take: |
| (Horizon only) | `levels_reset` | server | global | The Overworld, the Nether and the End were regenerated by a mod's `RuntimeLevels::reset_vanilla`, after their terrain was removed, with the new seed already in effect; they open from it the next time somebody enters them. |
| (Horizon only) | `loading_overlay_style` | client | global | Edit `style` before the branded loading overlay paints. |
| (Horizon only) | `player_connection_ended` | server | global | A client that sent its login left before play: |
| (Horizon only) | `recipe_book_render` | client | global | The open stock recipe book has drawn its panel, page and recipe alternatives. |
| (Horizon only) | `register_block_model_emitters` | client | global | Native quads made while a block meshes (Fabric's `FabricBlockStateModelPart.emitQuads` with a `QuadEmitter`): |
| (Horizon only) | `render_first_person_body` | client | global | Decide whether the local player has a world-view body in plain first person. |
| (Horizon only) | `render_frame` | client | global | Before preparing an in-world frame, after `render_frame_pre`. |
| (Horizon only) | `screen_slot_changed` | client | global | Slot `slot` of the client's open menu holds another stack than the listeners were last told (vanilla's `ContainerListener.slotChanged`, which `AnvilScreen` and mods' screens add to their menu). |
| (Horizon only) | `server_list_row_decorations` | client | global | Draw over one visible saved server row, after the list draws its entries and before its tooltips. |
| (Horizon only) | `sound_stopped` | client | global | The client stops the sound `instance` (`SoundEngine.stop(SoundInstance)`): |
| (Horizon only) | `tab_list_latency_draw` | client | global | Draw at a visible player's latency icon paint slot. |
| (Horizon only) | `tab_list_latency_width` | client | global | Before the visible player list is laid out, request the width it allots to each entry's latency column. |

## 3. NeoForge extension methods (`IBlockExtension`, `IItemExtension`...)

Verdict: **Covered** (a Part method, hook or data field answers it), **Partial** (close, but object, moment or arguments differ: read the notes in `docs/design/mod-api/neoforge-extensions.md`), **Missing** (a gap: write GAPS.md), **n/a** (the architecture removes the need).


### `IBlockExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getFriction(state, level, pos, entity)` | Covered | `BlockPart::friction` (`hooks/friction.rs`) |
| `hasDynamicLightEmission(state)` | Covered | `BlockProperties.dynamic_light` → `StateFacts.dynamic_light` |
| `getLightEmission(state, level, pos)` | Covered | `BlockPart::light_emission` (`hooks/light_emission.rs`), for a block declaring `dynamic_light` |
| `ignitedByLava(state, level, pos, direction)` | Covered | `BlockPart::ignited_by_lava` (`hooks/ignited_by_lava.rs`) |
| `isLadder(state, level, pos, entity)` | Covered | `BlockPart::is_ladder` (`hooks/is_ladder.rs`) |
| `makesOpenTrapdoorAboveClimbable(state, level, pos, stateAbove)` | Covered | `BlockPart::makes_open_trapdoor_above_climbable` (`hooks/makes_open_trapdoor_above_climbable.rs`) |
| `isBurning(state, level, pos)` | Covered | `BlockPart::is_burning` (`hooks/is_burning.rs`) |
| `canHarvestBlock(state, level, pos, player)` | Covered | `BlockPart::can_harvest_block` (`hooks/can_harvest_block.rs`) |
| `onDestroyedByPlayer(state, level, pos, player, stack, willHarvest, fluid)` | Covered | `BlockPart::on_destroyed_by_player` (`hooks/on_destroyed_by_player.rs`, version 2) |
| `onDestroyedByPushReaction(state, level, pos, direction, fluid)` | Covered | `BlockPart::on_destroyed_by_push_reaction` (`hooks/on_destroyed_by_push_reaction.rs`) |
| `getRespawnPosition(state, entityType, level, pos, angle)` | Covered | `BlockPart::respawn_position` (`hooks/respawn_position.rs`) |
| `getExplosionResistance(state, level, pos, explosion)` | Covered | `BlockPart::explosion_resistance` (`hooks/explosion_resistance.rs`), over `BlockProperties.explosion_resistance` → `StateFacts.explosion_resistance` |
| `getCloneItemStack(level, pos, state, includeData, player)` | Covered | `BlockPart::clone_item_stack` (`hooks/clone_item_stack.rs`) |
| `addLandingEffects(state, level, pos, stateBelow, entity, count)` | Covered | `BlockPart::add_landing_effects` (`hooks/add_landing_effects.rs`) |
| `addRunningEffects(state, level, pos, entity)` | Covered | `BlockPart::add_running_effects` (`hooks/add_running_effects.rs`, version 2) |
| `playFallSound(state, level, pos, entity)` | Covered | `BlockPart::sound_type` (`hooks/sound_type.rs`, `cause` `Fall`) |
| `playStepSound(state, level, pos, entity, volume, pitch)` | Covered | `BlockPart::sound_type` (`hooks/sound_type.rs`, `cause` `Step`) |
| `canSustainPlant(state, level, pos, direction, plantState)` | Covered | `BlockPart::can_sustain_plant` (`hooks/can_sustain_plant.rs`) |
| `onTreeGrow(state, level, posConsumer, random, pos, feature)` | Covered | `BlockPart::on_tree_grow` (`hooks/on_tree_grow.rs`) |
| `isFertile(state, level, pos)` | Covered | `BlockPart::is_fertile` (`hooks/is_fertile.rs`) |
| `getExpDrop(state, level, pos, blockEntity, breaker, tool)` | Covered | `BlockPart::exp_drop` (`hooks/exp_drop.rs`) |
| `rotate(state, level, pos, rotation)` | Covered | `BlockPart::rotate` (`hooks/rotate.rs`), a worldgen Part method |
| `getEnchantPowerBonus(state, level, pos)` | Covered | `BlockPart::enchant_power_bonus` (`hooks/enchant_power_bonus.rs`, contract v2, both sides) |
| `onNeighborChange(state, level, pos, fromPos)` | Covered | `BlockPart::on_neighbor_change` (`hooks/on_neighbor_change.rs`) |
| `shouldCheckWeakPower(state, level, pos, direction)` | Covered | `BlockPart::should_check_weak_power` (`hooks/should_check_weak_power.rs`) |
| `getWeakChanges(state, level, pos)` | Covered | `BlockPart::weak_changes` (`hooks/weak_changes.rs`) |
| `getSoundType(state, level, pos, entity)` | Covered | `BlockPart::sound_type` (`hooks/sound_type.rs`) |
| `getBeaconColorMultiplier(state, level, pos, beaconPos)` | Covered | `BlockPart::beacon_color_multiplier` (`hooks/beacon_color_multiplier.rs`) |
| `getStateAtViewpoint(state, level, pos, viewpoint)` | Covered | `BlockPart::state_at_viewpoint` (`hooks/state_at_viewpoint.rs`) |
| `getBlockPathType(state, level, pos, mob)` | Covered | `BlockPart::block_path_type` (`hooks/block_path_type.rs`) |
| `getAdjacentBlockPathType(state, level, pos, mob, pathType)` | Covered | `BlockPart::adjacent_block_path_type` (`hooks/adjacent_block_path_type.rs`) |
| `isSlimeBlock(state)` | Covered | `BlockPart::is_slime_block` (`hooks/block_sticky.rs`) |
| `isStickyBlock(state)` | Covered | `BlockPart::is_sticky_block` (`hooks/block_sticky.rs`) |
| `canStickTo(state, otherState)` | Covered | `BlockPart::can_stick_to` (`hooks/block_sticky.rs`) |
| `isFlammable(state, level, pos, direction)` | Covered | `BlockPart::fire_odds` (`hooks/fire_odds.rs`) |
| `getFireSpreadSpeed(state, level, pos, direction)` | Covered | `BlockPart::fire_odds` (`hooks/fire_odds.rs`) |
| `getFlammability(state, level, pos, direction)` | Covered | `BlockPart::fire_odds` (`hooks/fire_odds.rs`) |
| `onCaughtFire(state, level, pos, direction, igniter, stack)` | Covered | `BlockPart::on_caught_fire` (`hooks/on_caught_fire.rs`) |
| `isFireSource(state, level, pos, direction)` | Covered | `BlockPart::is_fire_source` (`hooks/is_fire_source.rs`) |
| `canEntityDestroy(state, level, pos, entity)` | Covered | `BlockPart::can_entity_destroy` (`hooks/can_entity_destroy.rs`) |
| `canDropFromExplosion(state, level, pos, explosion)` | Covered | `BlockPart::can_drop_from_explosion` (`hooks/can_drop_from_explosion.rs`) |
| `onBlockExploded(state, level, pos, explosion)` | Covered | `BlockPart::on_block_exploded` (`hooks/on_block_exploded.rs`) |
| `collisionExtendsVertically(state, level, pos, entity)` | Covered | `BlockPart::collision_extends_vertically` (`hooks/collision_extends_vertically.rs`), block tags `minecraft:fences`, `minecraft:walls` |
| `shouldDisplayFluidOverlay(state, level, pos, fluid)` | Covered | `BlockPart::should_display_fluid_overlay_at` (`hooks/should_display_fluid_overlay_at.rs`) and the per-state `BlockPart::should_display_fluid_overlay` (`hooks/should_display_fluid_overlay.rs`) |
| `getToolModifiedState(state, context, ability, simulate)` | Covered | `BlockPart::tool_modified_state` (`hooks/tool_modified_state.rs`) |
| `isScaffolding(state, level, pos, entity)` | Covered | `BlockPart::is_scaffolding` (`hooks/is_scaffolding.rs`) |
| `hidesNeighborFace(level, pos, state, neighborState, direction)` | Covered | `register_face_hiders` (`hooks/register_face_hiders.rs`, native `FaceHider`), `register_face_hiding` (`hooks/register_face_hiding.rs`, declarative `FaceHidingRule`, native and wasm) |
| `supportsExternalFaceHiding(state)` | Covered | `FaceHider::supports_external_face_hiding` (native), `FaceHidingRule::accepts_external` (declarative) |
| `canBeHydrated(state, level, pos, fluid)` | Covered | `BlockPart::can_be_hydrated` (`hooks/can_be_hydrated.rs`) |
| `onBlockStateChange(level, pos, oldState, newState)` | Covered | `BlockPart::on_block_state_change` (`hooks/on_block_state_change.rs`, version 2) |
| `getMapColor(state, level, pos, defaultColor)` | Covered | `BlockPart::map_color` (`hooks/map_color.rs`, pure per state, asked once a state per map update) and `BlockPart::map_color_at` (`hooks/map_color_at.rs`, positional, asked first at each scanned block) |
| `getAppearance(state, level, pos, direction, neighborState, neighborPos)` | Covered | `BlockPart::block_appearance` (`hooks/block_appearance.rs`), asked through `level_block_appearance` |
| `getPistonPushReaction(state)` | Covered | `BlockPart::piston_push_reaction`, `BlockProperties.push_reaction` |
| `isEmpty(state)` | n/a | — |
| `getBubbleColumnDirection(state)` | Covered | `BlockPart::bubble_column_direction` (`hooks/bubble_column_direction.rs`), block tags `minecraft:enables_bubble_column_push_up`, `minecraft:enables_bubble_column_drag_down` |
| `shouldHideAdjacentFluidFace(state, direction, fluid)` | Covered | `BlockPart::should_hide_adjacent_fluid_face_at` (`hooks/should_hide_adjacent_fluid_face_at.rs`) and the per-state `BlockPart::should_hide_adjacent_fluid_face` (`hooks/should_hide_adjacent_fluid_face.r |
| `getBounceRestitution(level, pos, state, entity)` | Covered | `BlockPart::bounce_restitution` (`hooks/bounce_restitution.rs`) |
| `getRelocability(level, pos, state)` | Covered | `BlockPart::block_relocatable_in_level` (`hooks/block_relocatable_in_level.rs`) and `BlockPart::block_relocatable` (`hooks/block_relocatable.rs`, unchanged, `Host`) |
| `canBeConnectedTo(state, direction, neighborBlock)` | Covered | `BlockPart::can_be_connected_to` (`hooks/can_be_connected_to.rs`) |
| `getModelData(state, level, pos)` | Covered | `BlockPart::block_state_model_data` (`hooks/block_state_model_data.rs`), `BlockEntityPart::block_model_data` (`hooks/block_model_data.rs`) |

### `IItemExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `MutableDataComponentHolder`: `set`, `remove`, `update`, `applyComponents`, `copyFrom` | Covered | `ItemStack::set`, `remove`, `get`, `apply_components`, `copy_component_from`; `ItemPlace::edit` |
| `getDefaultAttributeModifiers(stack)` | Covered | `ItemPart::default_attribute_modifiers` (`hooks/default_attribute_modifiers.rs`), `item_attribute_modifier` (`hooks/item_attribute_modifier.rs`) |
| `onDroppedByPlayer(stack, player)` | Covered | `ItemPart::on_dropped_by_player` (`hooks/on_dropped_by_player.rs`) |
| `getHighlightTip(stack, name)` | Covered | `ItemPart::highlight_tip` (`hooks/highlight_tip.rs`) |
| `onItemUseFirst(stack, context)` | Covered | `ItemPart::on_item_use_first` (`hooks/on_item_use_first.rs`) |
| `isPiglinCurrency(stack)` | Covered | `ItemPart::is_piglin_currency` (`hooks/is_piglin_currency.rs`) |
| `makesPiglinsNeutral(stack, entity)` | Covered | `ItemPart::makes_piglins_neutral` (`hooks/makes_piglins_neutral.rs`) |
| `isCombineRepairable(stack)` | Covered | `ItemPart::is_combine_repairable` (`hooks/is_combine_repairable.rs`) |
| `getXpRepairRatio(stack)` | Covered | `ItemPart::xp_repair_ratio` (`hooks/xp_repair_ratio.rs`) |
| `onStopUsing(stack, entity, timeLeft)` | Covered | `ItemPart::on_stop_using` (`hooks/on_stop_using.rs`), `ItemPart::release_using` (`hooks/release_using.rs`) |
| `onLeftClickEntity(stack, player, entity)` | Covered | `ItemPart::on_left_click_entity` (`hooks/item_attack.rs`) |
| `getCraftingRemainder(instance)` | Covered | `ItemPart::crafting_remainder`, content `crafting_remainder` |
| `getEntityLifespan(stack, level)` | Covered | `ItemPart::item_lifespan` (`hooks/item_lifespan.rs`), `item_expire` (`hooks/item_expire.rs`) |
| `hasCustomEntity(stack)` | Covered | `ItemPart::create_item_entity` (`hooks/create_item_entity.rs`) |
| `createEntity(level, entity, stack)` | Covered | `ItemPart::create_item_entity` |
| `onEntityItemUpdate(stack, itemEntity)` | Covered | `ItemPart::on_entity_item_update` (`hooks/on_entity_item_update.rs`) |
| `doesSneakBypassUse(stack, level, pos, player)` | Covered | `ItemPart::does_sneak_bypass_use` (`hooks/does_sneak_bypass_use.rs`) |
| `canEquip(stack, slot, entity)` | Covered | `ItemPart::can_equip` (`hooks/can_equip.rs`) |
| `getEquipmentSlot(stack)` | Covered | `ItemResource::equippable_slot`, `host.item_equippable_slot` |
| `getEquipSound(stack)` | Covered | `ItemPart::get_equip_sound` (`hooks/get_equip_sound.rs`) |
| `onEntitySwing(stack, entity, hand)` | Covered | `ItemPart::on_entity_swing` (`hooks/item_attack.rs`) |
| `getDamage(stack)` | Covered | `ItemStack::damage` |
| `getMaxDamage(stack)` | Covered | `host.stack_max_damage(&stack)`, `host.max_damage(item)` |
| `isDamaged(stack)` | Covered | `ItemStack::damage`, `damage_component` |
| `setDamage(stack, damage)` | Covered | `ItemPart::set_damage` (`hooks/set_damage.rs`) |
| `canPerformAction(instance, ability)` | Covered | `ItemPart::can_perform_action` (`hooks/can_perform_action.rs`), `block_tool_modification` (`hooks/block_tool_modification.rs`) |
| `getMaxStackSize(stack)` | Covered | `host.stack_max_stack_size(&stack)`, `host.max_stack_size(item)` |
| `isPrimaryItemFor(stack, enchantment)` | Covered | `ItemPart::is_primary_item_for` (`hooks/is_primary_item_for.rs`) |
| `supportsEnchantment(stack, enchantment)` | Covered | `ItemPart::supports_enchantment` (`hooks/supports_enchantment.rs`), `host.enchantment_supports` |
| `getEnchantmentLevel(instance, enchantment)` | Covered | `get_enchantment_level` (`hooks/get_enchantment_level.rs`), `get_enchantment_level_for` (`hooks/get_enchantment_level_for.rs`) |
| `getAllEnchantments(stack, lookup)` | Covered | `get_enchantment_level` with no target |
| `shouldCauseReequipAnimation(stack, oldStack, equipped)` | Covered | `ItemPart::should_cause_reequip_animation` (`hooks/should_cause_reequip_animation.rs`), `should_cause_reequip_animation_in_slot` (`hooks/should_cause_reequip_animation_in_slot.rs`) |
| `shouldCauseBlockBreakReset(oldStack, newStack)` | Covered | `ItemPart::should_cause_block_break_reset` (`hooks/should_cause_block_break_reset.rs`) |
| `canContinueUsing(stack, otherStack)` | Covered | `ItemPart::can_continue_using` (`hooks/can_continue_using.rs`) |
| `getCreatorModId(registries, stack)` | Covered | `ItemPart::creator_mod_id` (`hooks/creator_mod_id.rs`), read by `ItemResource::creator_mod_id` |
| `onAnimalArmorTick(stack, level, mob)` | Covered | `ItemPart::animal_armor_tick` (`hooks/animal_armor_tick.rs`) |
| `damageItem(stack, amount, entity, onBreak)` | Covered | `ItemPart::damage_item` (`hooks/damage_item.rs`) |
| `onDestroyed(itemEntity, source)` | Covered | `ItemPart::item_destroyed` (`hooks/item_destroyed.rs`) |
| `isGazeDisguise(stack, player, target)` | Covered | `ItemPart::is_gaze_disguise` (`hooks/is_gaze_disguise.rs`), item tag `minecraft:gaze_disguise_equipment` |
| `canWalkOnPowderedSnow(stack, entity)` | Covered | `ItemPart::can_walk_on_powdered_snow` (`hooks/can_walk_on_powdered_snow.rs`) |
| `isDamageable(stack)` | Covered | `ItemResource::damageable(host)` |
| `getSweepHitBox(stack, player, target)` | Covered | `ItemPart::sweep_hit_box` (`hooks/sweep_hit_box.rs`) |
| `isNotReplaceableByPickAction(stack, player, slot)` | Covered | `ItemPart::is_not_replaceable_by_pick_action` (`hooks/is_not_replaceable_by_pick_action.rs`) |
| `canGrindstoneRepair(stack)` | Covered | `ItemPart::can_grindstone_repair` (`hooks/can_grindstone_repair.rs`) |
| `canBeHurtBy(stack, source)` | Covered | `ItemPart::can_be_hurt_by` (`hooks/can_be_hurt_by.rs`) |
| `applyEnchantments(stack, enchantments)` | Covered | `ItemPart::apply_enchantments` (`hooks/apply_enchantments.rs`) |
| `canFitInsideContainerItems(stack)` | Covered | `ItemPart::can_fit_inside_container_items` (`hooks/can_fit_inside_container_items.rs`) |
| `onGlideDamage(stack, entity, slot)` | Covered | `ItemPart::glide_damage` (`hooks/glide_damage.rs`) |

### `IEntityExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `captureDrops()` | Covered | `host.entity_capture_drops`, `host.entity_take_captured_drops` |
| `captureDrops(collection)` | Covered | `host.entity_capture_drops`, `host.entity_take_captured_drops` |
| `getPersistentData()` | Covered | `AttachmentStore`, `AttachmentHolder::Entity` |
| `shouldRiderSit()` | Covered | `rider_sits` (`hooks/rider_sits.rs`), `horizon:rider_poses` |
| `canRiderInteract()` | Covered | `rider_can_interact` (`hooks/rider_can_interact.rs`) |
| `canBeRiddenUnderFluidType(type, rider)` | Covered | `rider_under_fluid` (`hooks/rider_under_fluid.rs`); the `minecraft:dismounts_underwater` entity type tag (data) |
| `canTrample(level, state, pos, distance)` | Covered | `EntityPart::entity_can_trample` (`hooks/entity_can_trample.rs`), `farmland_trample` |
| `getClassification(includeVehicles)` | Covered | `EntityPart::classification` (`hooks/classification.rs`), `host.entity_classification` |
| `isAddedToLevel()` | Covered | `host.entity_added_to_level`, `entity_join_level` / `entity_leave_level` |
| `onAddedToLevel()` | Covered | `EntityPart::added_to_level` (`hooks/added_to_level.rs`) |
| `onRemovedFromLevel()` | Covered | `EntityPart::removed_from_level` (`hooks/removed_from_level.rs`) |
| `revive()` | n/a | — |
| `isMultipartEntity()` | Covered | `EntityPart::hit_parts`, `host.entity_is_multipart(entity)` |
| `getParts()` | Covered | `EntityPart::hit_parts`, `EntityPart::hurt_part`, `host.entity_parts(entity)` |
| `getFluidTypeHeight(type)` | Covered | `host.entity_fluid_heights` |
| `getMaxHeightFluidType()` | Covered | `host.entity_fluid_heights` |
| `isInFluidType(state)` | Covered | `host.entity_fluid_heights` |
| `isInFluidType(type)` | Covered | `host.entity_fluid_heights` |
| `isInFluidType(predicate)` | Covered | `host.entity_fluid_heights` |
| `isInFluidType()` | Covered | `host.entity_fluid_heights` |
| `getFirstEyeInFluidType()` | Covered | `host.entity_eye_fluid` |
| `isEyeInFluidType(type)` | Covered | `host.entity_eye_fluid` |
| `canStartSwimming()` | Covered | `EntityPart::can_start_swimming` (`hooks/can_start_swimming.rs`); `can_swim_in_fluid` (players) |
| `getFluidMotionScale(type)` | Covered | `EntityPart::fluid_motion_scale` (`hooks/fluid_motion_scale.rs`); `WorldFluid.motion_scale`; `fluid_flow` |
| `isPushedByFluid(type)` | Covered | `WorldFluid.can_push_entity`, `FluidTypeProperties.can_push_entity` |
| `canSwimInFluidType(type)` | Covered | `WorldFluid.can_swim`, `FluidTypeProperties.can_swim` |
| `canFluidExtinguish(type)` | Covered | `WorldFluid.can_extinguish`, `FluidTypeProperties.can_extinguish` |
| `getFluidFallDistanceModifier(type)` | Covered | `WorldFluid.fall_distance_modifier`, `FluidTypeProperties.fall_distance_modifier` |
| `canHydrateInFluidType(type)` | Covered | `WorldFluid.can_hydrate`, `FluidTypeProperties.can_hydrate` |
| `getSoundFromFluidType(type, action)` | Covered | `WorldFluid.swim_sound`, `WorldFluid.splash_sound`; bucket sounds `bucket_fill_sound`, `bucket_empty_sound` |
| `sendPairingData(player, consumer)` | Covered | `EntityPart::send_pairing_data` (`hooks/send_pairing_data.rs`), `PlayerRef::send_payload` |
| `copyAttachmentsFrom(entity, wasDeath)` | Covered | `EntityPart::copy_attachments_from` (`hooks/copy_attachments_from.rs`); attachment store copy rules |
| `getBlockBounciness(pos, state)` | Covered | `EntityPart::block_bounciness` (`hooks/block_bounciness.rs`); `BlockPart::bounce_restitution` |

### `ILivingEntityExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `canSwimInFluidType(type)` | Covered | `EntityPart::entity_can_swim_in_fluid` (`hooks/entity_can_swim_in_fluid.rs`), `can_swim_in_fluid`, `FluidTypeProperties.can_swim` |
| `jumpInFluid(type)` | Covered | `EntityPart::entity_fluid_vertical` (`hooks/entity_fluid_vertical.rs`), `living_fluid_vertical` |
| `sinkInFluid(type)` | Covered | `EntityPart::entity_fluid_vertical` (`sinking` true) |
| `canDrownInFluidType(type)` | Covered | `EntityPart::entity_can_drown_in_fluid` (`hooks/entity_can_drown_in_fluid.rs`), `living_drown`, `FluidTypeProperties.can_drown` |
| `moveInFluid(type, movement, fallDistance)` | Covered | `entity_fluid_travel` (`hooks/entity_fluid_travel.rs`), `living_fluid_travel` |
| `onDamageTaken(container)` | Covered | `EntityPart::on_damage_taken` (`hooks/on_damage_taken.rs`) |

### `IBlockEntityExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `onDataPacket(connection, input)` | Covered | `BlockEntityPart::block_entity_receive_tag` (`hooks/block_entity_receive_tag.rs`), then `block_entity_data_received` |
| `handleUpdateTag(input)` | Covered | `BlockEntityPart::block_entity_receive_tag` |
| `getPersistentData()` | Covered | `AttachmentStore`, `AttachmentHolder::BlockEntity` |
| `onChunkUnloaded()` | Covered | `BlockEntityPart::on_chunk_unloaded` (`hooks/on_chunk_unloaded.rs`) |
| `onLoad()` | Covered | `BlockEntityPart::block_entity_on_load` (`hooks/block_entity_on_load.rs`) |
| `requestModelDataUpdate()` | Covered | `Host::request_model_data_update` (`host/client_render.rs`) |
| `getModelData()` | Covered | `BlockEntityPart::block_model_data` (`hooks/block_model_data.rs`) |
| `invalidateCapabilities()` | Covered | `LevelRef::invalidate_capabilities` (`crates/horizon-mod-vocab/src/host/levels.rs`) |
| `applyStructureRotation(mirror, rotation)` | Covered | `r.block_entity_type(..).transform(..)` (`block/block_entity_type.rs`) |

### `IFluidExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getExplosionResistance(state, level, pos, explosion)` | Covered | `BlockPart::explosion_resistance` on the fluid's block |
| `getFluidType()` | Covered | `host.fluid_states().type_properties` |
| `canConvertToSource(state, level, pos)` | Covered | fluid file `source_conversion`, `FluidPart::fluid_rules` (`FluidRulesEvent.converts_to_source`, `hooks/fluid_rules.rs`), `create_fluid_source` (`hooks/create_fluid_source.rs`) |
| `supportsBoating(state, boat)` | Covered | `WorldFluid.supports_boating`, `FluidTypeProperties.supports_boating` |
| `getBlockPathType(state, level, pos, mob, canFloat)` | Covered | `WorldFluid.path_type`, `BlockPart::block_path_type` (`hooks/block_path_type.rs`) |
| `getAdjacentBlockPathType(state, level, pos, mob, pathType)` | Covered | `BlockPart::adjacent_block_path_type` (`hooks/adjacent_block_path_type.rs`, contract 2) |
| `canHydrate(state, level, pos, farmland)` | Covered | `WorldFluid.can_hydrate`, `FluidTypeProperties.can_hydrate` |
| `canExtinguish(state, level, pos)` | Covered | `WorldFluid.can_extinguish`, `FluidTypeProperties.can_extinguish` |
| `appendHoverText(stack, context, display, lines, flag)` | Covered | `FluidPart::fluid_hover_text` (`hooks/fluid_hover_text.rs`), `fluid_tooltip` (`hooks/fluid_tooltip.rs`) |

### `BlockItemExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `onBlockPlacedBy(context, level, pos, state, placer, stack)` | Covered | `ItemPart::on_block_placed_by` (`hooks/on_block_placed_by.rs`, hook version 1) |

### `IMenuTypeExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `create(IContainerFactory)` (static)` | Covered | content `MenuType` declaration + `MenuPart::menu_client_open` |
| `create(windowId, inventory, buffer)` | Covered | `MenuPart::menu_client_open` (`hooks/menu_client_open.rs`) |

### `IDispensibleContainerItemExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `emptyContents(entity, level, pos, hitResult, container)` | Covered | `ItemPart::empty_contents` (`hooks/empty_contents.rs`) |

### `IBlockEntityRendererExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getRenderBoundingBox(T)` | Covered | `block_entity_render_bounding_box` (`hooks/block_entity_render_bounding_box.rs`) |

### `IClientPacketListenerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getSessionData()` | Covered | `Host::client_session_set` / `client_session_get` / `client_session_remove` (`host/client_view.rs`) |

### `IFontExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `ellipsize(FormattedText, int)` | Covered | `ClientHost::text_ellipsize` (`host/client_text.rs`) |

### `IKeyMappingExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getKey()` | Covered | `RegisteredKeyBind::key` |
| `isActiveAndMatches(InputConstants.Key)` | Covered | `ClientHost::key_active_and_matches(mod_id, id, key)` |
| `setToDefault()` | Covered | `ClientHost::set_keybind(owner, id, default_key, default_modifiers)` |
| `setKeyConflictContext(IKeyConflictContext)` | Covered | `ClientHost::set_key_context(mod_id, id, context)`, `KeyRegistration::context` |
| `getKeyConflictContext()` | Covered | `RegisteredKeyBind::context` |
| `getDefaultKeyModifier()` | Covered | `RegisteredKeyBind::default_modifiers` |
| `getKeyModifier()` | Covered | `RegisteredKeyBind::modifiers` |
| `setKeyModifierAndCode(KeyModifier, InputConstants.Key)` | Covered | `ClientHost::set_keybind(owner, id, key, modifiers)` |
| `isConflictContextAndModifierActive()` | Covered | `ClientHost::key_active(mod_id, id)` |
| `hasKeyModifierConflict(KeyMapping)` | Covered | `RegisteredKeyBind::has_key_modifier_conflict(&other)` |
| `getDisplayName()` | Covered | `RegisteredKeyBind::label` |

### `IMinecraftExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getLocale()` | Covered | `Host::client_language()` (`host/services.rs`) |

### `IModelProviderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `modLocation(String)` | n/a | — |
| `mcLocation(String)` | n/a | — |

### `IRenderStateExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getRenderData(ContextKey<T>)` | Covered | `RenderKey<T>`, `RenderData::get_key` |
| `setRenderData(ContextKey<T>, T)` | Covered | `RenderKey<T>`, `RenderData::set_key` |
| `getRenderDataOrThrow(ContextKey<T>)` | Covered | `RenderKey<T>`, `RenderData::get_key_or_throw` |
| `getRenderDataOrDefault(ContextKey<T>, T)` | Covered | `RenderKey<T>`, `RenderData::get_key_or` |

### `ITexturedModelExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `updateTemplate(UnaryOperator<ModelTemplate>)` | n/a | — |

### `IVertexConsumerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `misc(VertexFormatElement, int...)` | n/a | — |
| `putMutableQuad(PoseStack.Pose, MutableQuad, QuadInstance)` | n/a | — |
| `applyBakedNormals(Vector3f, BakedNormals, int, Matrix3f)` | n/a | — |

### `ItemModelGeneratorsExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `generateDynamicTrimmableArmorSet(Item, Item, Item, Item, TrimmedArmorModel.PaletteTransform)` | n/a | — |
| `generateDynamicTrimmableArmorSet(Item, Item, Item, Item, int, TrimmedArmorModel.PaletteTransform)` | n/a | — |
| `generateDynamicTrimmableItem(Item, Identifier, TrimmedArmorModel.PaletteTransform)` | n/a | — |
| `generateDynamicTrimmableItem(Item, Identifier, int, TrimmedArmorModel.PaletteTransform)` | n/a | — |
| `generateDynamicTrimmableItem(Item, Identifier, Identifier, TrimmedArmorModel.PaletteTransform)` | n/a | — |
| `generateDynamicTrimmableItem(Item, Identifier, Identifier, int, TrimmedArmorModel.PaletteTransform)` | n/a | — |

### `IClientBlockExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `addHitEffects(BlockState, Level, BlockPos, Direction, ParticleEngine)` | Covered | `BlockPart::add_hit_effects` (`hooks/add_hit_effects.rs`) |
| `addDestroyEffects(BlockState, Level, BlockPos, ParticleEngine)` | Covered | `BlockPart::add_destroy_effects` |
| `playHitSound(BlockState, Level, BlockPos, Direction, SoundManager)` | Covered | `BlockPart::play_hit_sound` (`hooks/play_hit_sound.rs`) |
| `playBreakSound(BlockState, Level, BlockPos)` | Covered | `BlockPart::play_break_sound` (`hooks/play_break_sound.rs`) |
| `getFogColor(BlockState, LevelReader, BlockPos, Entity, Vector3d, float)` | Covered | `BlockPart::block_fog_color` (`hooks/block_fog_color.rs`) |
| `collectDynamicTintValues(BlockState, BlockAndTintGetter, BlockPos, IntList)` | Covered | `BlockPart::block_dynamic_tint_values` (`hooks/block_dynamic_tint_values.rs`, native and wasm) and `BlockTintSource::collect_dynamic_tint_values` (`block/block_tint.rs`, native) |

### `IClientFluidTypeExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `getRenderOverlayTexture(Minecraft)` | Covered | fluid file `screen_overlay` (`FluidLook::screen_overlay`) |
| `extractOverlay(Minecraft, LocalPlayer, PlayerRenderState, BlockPos, float)` | Covered | `extract_block_screen_effect` (`Water`), `block_screen_effect_draw` |
| `modifyFogColor(Camera, float, ClientLevel, int, float, Vector4f)` | Covered | `FluidPart::fluid_fog_color` (`hooks/fluid_fog_color.rs`), `compute_fog_color` (`hooks/compute_fog_color.rs`) |
| `modifyFogRender(Camera, FogEnvironment, float, float, FogData)` | Covered | `FluidPart::fluid_render_fog` (`hooks/fluid_render_fog.rs`), `render_fog` (`hooks/render_fog.rs`) |

### `IClientItemExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `getFont(ItemStack, IClientItemExtensions.FontContext)` | Covered | `ItemPart::item_font` (`hooks/item_font.rs`) |
| `getArmPose(LivingEntity, InteractionHand, ItemStack)` | Covered | `get_arm_pose` (`hooks/get_arm_pose.rs`), `arm_pose_transform` |
| `applyForgeHandTransform(PoseStack, PlayerRenderState, HumanoidArm, ItemStack, float, float, float)` | Covered | `ItemPart::apply_hand_transform` (`hooks/apply_hand_transform.rs`) |
| `getHumanoidArmorModel(ItemStack, EquipmentClientInfo.LayerType, Model)` | Covered | `armor_model_submit` (`hooks/armor_model_submit.rs`) |
| `getGenericArmorModel(ItemStack, EquipmentClientInfo.LayerType, Model)` | Covered | `armor_model_submit` |
| `setupModelAnimations(LivingEntity, ItemStack, EquipmentSlot, Model, float, float, float, float, float, float)` | Covered | `armor_model_submit` |
| `renderFirstPersonOverlay(ItemStack, EquipmentSlot, Player, GuiGraphicsExtractor, DeltaTracker)` | Covered | `first_person_overlay` (`hooks/first_person_overlay.rs`) |
| `shouldBobAsEntity(ItemStack)` | Covered | `should_bob_as_entity` (`hooks/should_bob_as_entity.rs`) |
| `shouldSpreadAsEntity(ItemStack)` | Covered | `should_spread_as_entity` (`hooks/should_spread_as_entity.rs`) |
| `getArmorLayerTintColor(ItemStack, EquipmentClientInfo.Layer, int, int)` | Covered | `armor_layer_tint` (`hooks/armor_layer_tint.rs`) |
| `getDefaultDyeColor(ItemStack)` | Covered | `armor_layer_tint` |
| `getArmorTexture(ItemStack, EquipmentClientInfo.LayerType, EquipmentClientInfo.Layer, Identifier)` | Covered | `armor_layer_texture` (`hooks/armor_layer_texture.rs`) |
| `getScopeOverlayTexture(ItemStack)` | Covered | `scope_overlay_texture` (`hooks/scope_overlay_texture.rs`) |

### `IClientMobEffectExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `isVisibleInInventory(MobEffectInstance)` | Covered | mob effect file `MobEffect::hidden_in_inventory` |
| `isVisibleInGui(MobEffectInstance)` | Covered | mob effect file `MobEffect::hidden_in_hud` |
| `extractInventoryIcon(MobEffectInstance, AbstractContainerScreen<?>, GuiGraphicsExtractor, int, int, int, int, int)` | Covered | `MobEffectPart::mob_effect_inventory_icon` (`hooks/mob_effect_inventory_icon.rs`), `effect_inventory_icon` (`hooks/effect_inventory_icon.rs`) |
| `extractInventoryText(MobEffectInstance, AbstractContainerScreen<?>, GuiGraphicsExtractor, int, int, int, int)` | Covered | `MobEffectPart::mob_effect_inventory_text` (`hooks/mob_effect_inventory_text.rs`), `effect_inventory_text` (`hooks/effect_inventory_text.rs`) |
| `extractHudIcon(MobEffectInstance, Hud, GuiGraphicsExtractor, int, int, int, int, int)` | Covered | `MobEffectPart::mob_effect_hud_icon` (`hooks/mob_effect_hud_icon.rs`), `effect_hud_icon` (`hooks/effect_hud_icon.rs`) |

### `IAbstractBoatExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `canBoatInFluid(FluidState)` | Covered | `EntityPart::can_boat_in_fluid` (`hooks/can_boat_in_fluid.rs`), `WorldFluid.supports_boating` |
| `canBoatInFluid(FluidType)` | Covered | `EntityPart::can_boat_in_fluid` (`hooks/can_boat_in_fluid.rs`), `FluidTypeProperties.supports_boating` |

### `IAdvancementBuilderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `save(BootstrapContext<Advancement>, Identifier)` | n/a | — |
| `save(BootstrapContext<Advancement>, Identifier, ICondition...)` | n/a | — |

### `IAttributeExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `toValueComponent(AttributeModifier.Operation, double, TooltipFlag)` | Covered | `attribute_modifier_format` (`hooks/attribute_modifier_format.rs`) |
| `toComponent(AttributeModifier, TooltipFlag)` | Covered | `attribute_modifier_format` (`hooks/attribute_modifier_format.rs`) |
| `getDebugInfo(AttributeModifier, TooltipFlag)` | Covered | `attribute_modifier_format` (`hooks/attribute_modifier_format.rs`) |
| `getBaseId()` | Covered | `AttributeTooltip::base_modifier` |
| `toBaseComponent(double, double, boolean, TooltipFlag)` | Covered | `attribute_modifier_format` (`hooks/attribute_modifier_format.rs`) |
| `getMergedStyle(boolean)` | Covered | `attribute_modifier_format` (`hooks/attribute_modifier_format.rs`) |

### `IBlockGetterExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getAuxLightManager(BlockPos)` | Covered | `BlockEntityPart::block_aux_light` (`hooks/block_aux_light.rs`) |
| `getAuxLightManager(ChunkPos)` | Covered | `BlockEntityPart::block_aux_light` |
| `getModelData(BlockPos)` | Covered | `BlockAndTintGetter::model_data` (`block/block_tint.rs`) |

### `IBucketPickupExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getPickupSound(BlockState)` | Covered | `BlockPart::bucket_pickup_sound` (`hooks/bucket_pickup_sound.rs`), `host.tags().fluid_pickup_sound(fluid)` |

### `IClientCommonPacketListenerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `send(CustomPacketPayload)` | Covered | `send_payload_to_server` (`host/payloads.rs`), typed `ToServer` payloads |
| `disconnect(Component)` | Covered | `ClientHost::disconnect(reason)` (`host/network.rs`) |

### `ICommandSourceExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getGameProfile()` | Covered | `Host::player_profile(player)` for `CommandSource::Player` |

### `ICommandSourceStackExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getScoreboard()` | Covered | `host/scoreboard.rs` (`team`, scores) |
| `getAdvancement(Identifier)` | Covered | `ServerHost::advancement(id)` (`host/advancements.rs`) |
| `getUnsidedLevel()` | n/a | — |
| `getSourceProfile()` | Covered | `CommandSource::Player` then `player_profile` |

### `IDataComponentHolderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `addToTooltip(DataComponentType<T>, Item.TooltipContext, TooltipDisplay, Consumer<Component>, TooltipFlag)` | Covered | `ItemResource::component_tooltip` (`item_resource_component_tooltip`) |
| `addToTooltip(Supplier<? extends DataComponentType<T>>, Item.TooltipContext, TooltipDisplay, Consumer<Component>, TooltipFlag)` | Covered | `ItemResource::component_tooltip` (`item_resource_component_tooltip`) |

### `IDataComponentMapBuilderExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `set(Supplier<? extends DataComponentType<T>>, T)` | n/a | — |

### `IFluidStateExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getExplosionResistance(BlockGetter, BlockPos, Explosion)` | Covered | `BlockPart::explosion_resistance` on the fluid's block |
| `getFluidType()` | Covered | `host.fluid_states().type_properties` |
| `canConvertToSource(ServerLevel, BlockPos)` | Covered | fluid file `source_conversion`, `FluidPart::fluid_rules` |
| `supportsBoating(AbstractBoat)` | Covered | `WorldFluid.supports_boating` |
| `getBlockPathType(BlockGetter, BlockPos, Mob, boolean)` | Covered | `WorldFluid.path_type` |
| `getAdjacentBlockPathType(BlockGetter, BlockPos, Mob, PathType)` | Covered | `BlockPart::adjacent_block_path_type` |
| `canHydrate(BlockGetter, BlockState, BlockPos)` | Covered | `WorldFluid.can_hydrate` |
| `canExtinguish(BlockGetter, BlockPos)` | Covered | `WorldFluid.can_extinguish` |

### `IFriendlyByteBufExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `readArray(IntFunction<T[]>, StreamDecoder<? super FriendlyByteBuf, T>)` | Covered | `PayloadReader::list(limit, read)` |
| `writeArray(T[], StreamEncoder<? super FriendlyByteBuf, T>)` | Covered | `PayloadWriter::list(items, limit, write)` |
| `writeByte(byte)` | Covered | `PayloadWriter::u8`, `PayloadWriter::i8` |
| `readMap(StreamDecoder<? super FriendlyByteBuf, K>, BiFunction<FriendlyByteBuf, K, V>)` | Covered | `PayloadReader::map(limit, key, value)` |
| `writeMap(Map<K, V>, StreamEncoder<? super FriendlyByteBuf, K>, TriConsumer<FriendlyByteBuf, K, V>)` | Covered | `PayloadWriter::map(entries, limit, key, value)` |

### `IHolderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getDelegate()` | n/a | — |
| `unwrapLookup()` | n/a | — |
| `getKey()` | Covered | `RegistryEntry::id`, `key.id(host)` |
| `key()` | Covered | `RegistryEntry::id`, `key.id(host)` |
| `keyOrNull()` | Covered | `RegistryEntry::id`, `key.id(host)` |

### `IHolderLookupProviderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `holderOrThrow(ResourceKey<T>)` | Covered | `Host::registry_entry(registry, id)` (`host/keys.rs`) |
| `holder(ResourceKey<T>)` | Covered | `Host::registry_entry(registry, id)` |

### `IHolderSetExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `addInvalidationListener(Runnable)` | Covered | `tags_changed` (`hooks/tags_changed.rs`), `tags_updated` |
| `serializationType()` | n/a | — |
| `isImmediatelyResolvable()` | n/a | — |

### `IItemPropertiesExtensions`

| Method | Verdict | Horizon |
|---|---|---|
| `component(Supplier<? extends DataComponentType<T>>, T)` | Covered | content item `Item::components` patch (`crates/horizon-mod-package/src/content.rs`) |

### `IItemStackExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `onItemUseFirst(UseOnContext)` | Covered | `ItemPart::on_item_use_first` |
| `shouldCauseBlockBreakReset(ItemStack)` | Covered | `ItemPart::should_cause_block_break_reset` |
| `isPrimaryItemFor(Holder<Enchantment>)` | Covered | `ItemPart::is_primary_item_for` |
| `supportsEnchantment(Holder<Enchantment>)` | Covered | `ItemPart::supports_enchantment` |
| `getAllEnchantments(HolderLookup.RegistryLookup<Enchantment>)` | Covered | `get_enchantment_level` with no target |
| `getEquipmentSlot()` | Covered | `ItemResource::equippable_slot` |
| `onEntitySwing(LivingEntity, InteractionHand)` | Covered | `ItemPart::on_entity_swing` |
| `onStopUsing(LivingEntity, int)` | Covered | `ItemPart::on_stop_using` |
| `getEntityLifespan(Level)` | Covered | `ItemPart::item_lifespan` |
| `onEntityItemUpdate(ItemEntity)` | Covered | `ItemPart::on_entity_item_update` |
| `getXpRepairRatio()` | Covered | `ItemPart::xp_repair_ratio` |
| `onAnimalArmorTick(Level, Mob)` | Covered | `ItemPart::animal_armor_tick` |
| `canEquip(EquipmentSlot, LivingEntity)` | Covered | `ItemPart::can_equip` |
| `onDroppedByPlayer(Player)` | Covered | `ItemPart::on_dropped_by_player` |
| `getHighlightTip(Component)` | Covered | `ItemPart::highlight_tip` |
| `doesSneakBypassUse(LevelReader, BlockPos, Player)` | Covered | `ItemPart::does_sneak_bypass_use` |
| `isCombineRepairable()` | Covered | `ItemPart::is_combine_repairable` |
| `isPiglinCurrency()` | Covered | `ItemPart::is_piglin_currency` |
| `makesPiglinsNeutral(LivingEntity)` | Covered | `ItemPart::makes_piglins_neutral` |
| `isGazeDisguise(Player, LivingEntity)` | Covered | `ItemPart::is_gaze_disguise` |
| `canWalkOnPowderedSnow(LivingEntity)` | Covered | `ItemPart::can_walk_on_powdered_snow` |
| `getSweepHitBox(Player, Entity)` | Covered | `ItemPart::sweep_hit_box` |
| `onDestroyed(ItemEntity, DamageSource)` | Covered | `ItemPart::item_destroyed` |
| `isNotReplaceableByPickAction(Player, int)` | Covered | `ItemPart::is_not_replaceable_by_pick_action` |
| `canGrindstoneRepair()` | Covered | `ItemPart::can_grindstone_repair` |
| `getCapability(ItemCapability<T, C>, C)` | Covered | `ItemPlace::capability(host, &ITEM_ITEMS)` (`concepts/capabilities/item-places-and-components.md`) |
| `getCapability(ItemCapability<T, Void>)` | Covered | `ItemPlace::capability(host, &ITEM_ITEMS)` |
| `getAttributeModifiers()` | Covered | `ItemPart::default_attribute_modifiers`, `item_attribute_modifier` |
| `canFitInsideContainerItems()` | Covered | `ItemPart::can_fit_inside_container_items` |
| `onGlideDamage(LivingEntity, EquipmentSlot)` | Covered | `ItemPart::glide_damage` |

### `ILevelExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getMaxEntityRadius()` | n/a | — |
| `increaseMaxEntityRadius(double)` | n/a | — |
| `getModelDataManager()` | Covered | `Host::level_model_data` and `Host::request_model_data_update` (`host/client_render.rs`) |
| `getSessionData()` | Covered | `AttachmentType` with no codec on `AttachmentHolder::Level` |
| `getCapability(BlockCapability<T, C>, BlockPos, C)` | Covered | `LevelRef::capability(host, &KEY, pos, side)` |
| `getCapability(BlockCapability<T, C>, BlockPos, BlockState, BlockEntity, C)` | Covered | `LevelRef::capability` |
| `getCapability(BlockCapability<T, Void>, BlockPos)` | Covered | `LevelRef::capability` |
| `getCapability(BlockCapability<T, Void>, BlockPos, BlockState, BlockEntity)` | Covered | `LevelRef::capability` |
| `invalidateCapabilities(BlockPos)` | Covered | `LevelRef::invalidate_capabilities(host, pos)` |
| `invalidateCapabilities(ChunkPos)` | Covered | `LevelRef::invalidate_chunk_capabilities(host, [chunk_x, chunk_z])` |
| `getDescriptionKey()` | Covered | `LevelRef::description_key(host)` |
| `getDescription()` | Covered | `LevelRef::description(host)` |

### `ILevelReaderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `isAreaLoaded(BlockPos, int)` | Covered | `LevelRef::is_area_loaded(host, center, radius)` |
| `holderOrThrow(ResourceKey<T>)` | Covered | `Host::registry_entry` |
| `holder(ResourceKey<T>)` | Covered | `Host::registry_entry` |

### `IMenuProviderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `shouldTriggerClientSideContainerClosingOnOpen()` | Covered | `MenuReplace` argument of `player_open_mod_menu` |
| `writeClientSideData(ServerPlayer, AbstractContainerMenu, RegistryFriendlyByteBuf)` | Covered | `player_open_mod_menu(.., extra, ..)`, `menu_extra_data` (`hooks/menu_extra_data.rs`) |
| `writeClientSideData(AbstractContainerMenu, RegistryFriendlyByteBuf)` | Covered | `player_open_mod_menu(.., extra, ..)` |

### `IMinecraftServerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getSessionData()` | Covered | `AttachmentType` with no codec on `AttachmentHolder::Level` |

### `IMobEffectExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getSortOrder(MobEffectInstance)` | Covered | `effect_sort_order` (`hooks/effect_sort_order.rs`), mob effect content `sort_order` (`crates/horizon-mod-package/src/content.rs`) |

### `IPacketFlowExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `isClientbound()` | n/a | — |
| `isServerbound()` | n/a | — |
| `getReceptionSide()` | n/a | — |

### `IPlayerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `isCloseEnough(Entity, double)` | Covered | `player_within_entity_reach(player, entity, EntityReach)` |
| `openMenu(MenuProvider, BlockPos)` | Covered | `player_open_mod_menu` (`host/players.rs`), `player_open_menu` |
| `openMenu(MenuProvider, Consumer<RegistryFriendlyByteBuf>)` | Covered | `player_open_mod_menu`, `menu_extra_data` |
| `mayFly()` | Covered | `player_may_fly(player)` |
| `isFakePlayer()` | Covered | `player_is_fake(player)` |

### `IPlayerListExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `broadcastAll(CustomPacketPayload)` | Covered | typed `Payload::send_to_all` |
| `broadcastAll(CustomPacketPayload, ResourceKey<Level>)` | Covered | typed `Payload::send_in_level` |
| `broadcast(double, double, double, double, ResourceKey<Level>, CustomPacketPayload)` | Covered | typed `Payload::send_near` |
| `broadcast(Player, double, double, double, double, ResourceKey<Level>, CustomPacketPayload)` | Covered | typed `Payload::send_near` with `exclude` |

### `IRecipeOutputExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `accept(ResourceKey<Recipe<?>>, Recipe<?>, AdvancementHolder, ICondition...)` | n/a | — |
| `withConditions(ICondition...)` | n/a | — |
| `withContext(UnaryOperator<RecipeContextBuilder>)` | n/a | — |

### `IServerChunkCacheExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `sendToTrackingPlayersAndSelf(Entity, CustomPacketPayload)` | Covered | typed `Payload::send_tracking_entity_and_self` |
| `sendToTrackingPlayers(Entity, CustomPacketPayload)` | Covered | typed `Payload::send_tracking_entity` |

### `IServerCommonPacketListenerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `send(CustomPacketPayload)` | Covered | `PlayerRef::send_payload`, typed `Payload::send` |
| `send(Packet<?>, ChannelFutureListener)` | Covered | `Host::player_send_packet(player, ClientboundPlayPacket)` (`host/network.rs`) |
| `send(CustomPacketPayload, ChannelFutureListener)` | Covered | `PlayerRef::send_payload_tracked`, `PlayerRef::payload_send_status` |

### `IServerConfigurationPacketListenerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `finishCurrentTask(ConfigurationTask.Type)` | Covered | `ConfigurationTaskContext::finish`, `IPayloadContext::finish_configuration_task` |

### `IServerGamePacketListenerExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `sendBundled(CustomPacketPayload...)` | Covered | `PlayerRef::send_payloads_bundled` |
| `sendBundled(Iterable<CustomPacketPayload>)` | Covered | `PlayerRef::send_payloads_bundled` |

### `ITagAppenderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `addTags(TagKey<T>...)` | n/a | — |
| `addOptionalTags(TagKey<T>...)` | n/a | — |
| `add(TagEntry)` | n/a | — |
| `replace()` | n/a | — |
| `replace(boolean)` | n/a | — |
| `remove(ResourceKey<T>)` | n/a | — |
| `remove(ResourceKey<T>, ResourceKey<T>...)` | n/a | — |
| `remove(TagKey<T>)` | n/a | — |
| `remove(TagKey<T>, TagKey<T>...)` | n/a | — |

### `ITagBuilderExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `removeElement(Identifier)` | n/a | — |
| `removeTag(Identifier)` | n/a | — |

### `ITransformationExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `isIdentity()` | n/a | — |
| `transformPosition(Vector4f)` | n/a | — |
| `transformNormal(Vector3f)` | n/a | — |
| `rotateTransform(Direction)` | n/a | — |
| `blockCenterToCorner()` | n/a | — |
| `blockCornerToCenter()` | n/a | — |
| `applyOrigin(Vector3f)` | n/a | — |

### `ItemInstanceExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `canPerformAction(ItemAbility)` | Covered | `ItemPart::can_perform_action`, `block_tool_modification` |
| `getTagEnchantments()` | Covered | `ItemStack::get` of `minecraft:enchantments` |
| `getEnchantmentLevel(Holder<Enchantment>)` | Covered | `get_enchantment_level`, `get_enchantment_level_for` |
| `getCraftingRemainder()` | Covered | `ItemPart::crafting_remainder` |

### `IRegistryExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `doesSync()` | n/a | — |
| `getMaxId()` | Covered | `registry_entries(registry).len()`, `registry_protocol_id` |
| `addCallback(RegistryCallback<T>)` | Covered | `registry_entry_sealed` (`hooks/registry_entry_sealed.rs`) |
| `addCallback(Class<C>, C)` | Covered | `registry_entry_sealed`, `registry_baked` (`hooks/registry_baked.rs`), `registry_cleared` (`hooks/registry_cleared.rs`) |
| `addAlias(Identifier, Identifier)` | Covered | `Registrar::add_registry_alias(registry, old, new)` |
| `resolve(Identifier)` | Covered | `Host::registry_entry` |
| `resolve(ResourceKey<T>)` | Covered | `Host::registry_entry` |
| `getId(ResourceKey<T>)` | Covered | `Host::registry_protocol_id(registry, name)` |
| `getId(Identifier)` | Covered | `Host::registry_protocol_id(registry, name)` |
| `containsValue(T)` | Covered | `Host::registry_entry` |
| `getDataMap(DataMapType<T, A>)` | Covered | `host/data_maps.rs` (`data_map_value`, `data_map_entries`) |
| `getKeyOrNull(T)` | Covered | `RegistryEntry::id`, `key.id(host)` |

### `IMinecraftApiExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `server()` | Covered | `Registrar::rpc_method`, `RpcMethodHandler::call_with_server` |
| `registryAccess()` | n/a | — |

### `IFallableExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `IFallableExtension.fallingTick(level, currentPosition, entity)` | Covered | Server `BlockPart::falling_tick` (`hooks/falling_tick.rs`), client `BlockPart::client_falling_tick` (`hooks/client_falling_tick.rs`) |

### `IBaseRailBlockExtension`

| Method | Verdict | Horizon |
|---|---|---|
| `getRailDirection(state, level, pos, cart)` | Covered | `BlockPart::rail_direction` (`hooks/rail_direction.rs`), on both sides with a `LevelSide`, starting from the `shape` property: the cart's movement asks with the cart wherever it reads the track under  |
| `canMakeSlopes(state, level, pos)` | Covered | Server `BlockPart::rail_can_make_slopes` (`hooks/rail_can_make_slopes.rs`), asked as `RailState` would make the rail climb. |
| `isFlexibleRail(state, level, pos)` | Covered | Server `BlockPart::rail_flexible` (`hooks/rail_flexible.rs`), read into `RailState`'s straightness. |
| `isValidRailShape(shape)` | Covered | Server `BlockPart::rail_valid_shape` (`hooks/rail_valid_shape.rs`), with the rail's state, asked before `RailState` writes a shape; a refused shape keeps the current one. It starts false for a value t |

## 4. NeoForge events and their Horizon answer

| Event | Status | Horizon |
|---|---|---|
| `AddAttributeTooltipsEvent` | ✅ hook | add_attribute_tooltips |
| `AddClientReloadListenersEvent` | ✅ hook | add_client_reload_listeners |
| `AddPackFindersEvent` | ✅ hook | data_pack_files, add_pack_finders |
| `AddSectionGeometryEvent` | ✅ hook | add_section_geometry |
| `AddServerReloadListenersEvent` | ✅ hook | add_server_reload_listeners |
| `AdvancementEvent.AdvancementEarnEvent` | ✅ hook | player_advancement_done |
| `AdvancementEvent.AdvancementProgressEvent` | ✅ hook | player_advancement_progress |
| `AlterGroundEvent` | ✅ hook | alter_ground |
| `AnimalTameEvent` | ✅ hook | animal_tame |
| `AnvilCraftEvent.Post` | ✅ hook | anvil_craft_post |
| `AnvilCraftEvent.Pre` | ✅ hook | anvil_craft_pre |
| `AnvilUpdateEvent` | ✅ hook | anvil_update |
| `ArmorHurtEvent` | ✅ hook | armor_hurt |
| `ArrowLooseEvent` | ✅ hook | arrow_loose |
| `ArrowNockEvent` | ✅ hook | arrow_nock |
| `AttackEntityEvent` | ✅ hook | attack_entity, client_attack_target |
| `BabyEntitySpawnEvent` | ✅ hook | baby_entity_spawn |
| `BlockDropsEvent` | ✅ hook | loot_drops, block_drops |
| `BlockEntityTypeAddBlocksEvent` | ✅ hook | block_entity_type_add_blocks |
| `BlockEvent.BlockToolModificationEvent` | ✅ hook | block_tool_modification |
| `BlockEvent.EntityMultiPlaceEvent` | ✅ hook | entity_place |
| `BlockEvent.EntityPlaceEvent` | ✅ hook | entity_place |
| `BlockEvent.FarmlandTrampleEvent` | ✅ hook | farmland_trample |
| `BlockEvent.FluidPlaceBlockEvent` | ✅ hook | fluid_place_block |
| `BlockEvent.NeighborNotifyEvent` | ✅ hook | neighbor_notify |
| `BlockEvent.PortalSpawnEvent` | ✅ hook | portal_spawn |
| `BlockGrowFeatureEvent` | ✅ hook | block_grow_feature |
| `BonemealEvent` | ✅ hook | bonemeal |
| `BreakBlockEvent` | ✅ hook | break_block |
| `BuildCreativeModeTabContentsEvent` | ✅ hook | build_creative_mode_tab_contents |
| `CalculateDetachedCameraDistanceEvent` | ✅ hook | camera_distance |
| `CalculatePlayerTurnEvent` | ✅ hook | calculate_player_turn |
| `CanContinueSleepingEvent` | ✅ hook | can_continue_sleeping |
| `CanPlayerSleepEvent` | ✅ hook | can_player_sleep |
| `ChunkDataEvent.Load` | ✅ hook | chunk_data_load |
| `ChunkDataEvent.Save` | ✅ hook | chunk_data_save |
| `ChunkEvent.Load` | ✅ hook | chunk_load, client_chunk_load |
| `ChunkEvent.Unload` | ✅ hook | chunk_unload, client_chunk_unload |
| `ChunkTicketLevelUpdatedEvent` | ✅ hook | chunk_ticket_level_updated |
| `ChunkWatchEvent.Sent` | ✅ hook | chunk_sent |
| `ChunkWatchEvent.UnWatch` | ✅ hook | chunk_unwatch |
| `ChunkWatchEvent.Watch` | ✅ hook | chunk_watch |
| `ClientChatEvent` | ✅ hook | client_chat |
| `ClientChatReceivedEvent` | ✅ hook | client_chat_received |
| `ClientChatReceivedEvent.Player` | ✅ hook | client_chat_received |
| `ClientChatReceivedEvent.System` | ✅ hook | client_chat_received |
| `ClientInformationUpdatedEvent` | ✅ hook | client_information_updated |
| `ClientPauseChangeEvent.Post` | ✅ hook | client_pause_change_post |
| `ClientPauseChangeEvent.Pre` | ✅ hook | client_pause_change_pre |
| `ClientPlayerChangeGameTypeEvent` | ✅ hook | client_player_change_game_type |
| `ClientPlayerNetworkEvent.Clone` | ✅ hook | client_player_clone |
| `ClientPlayerNetworkEvent.LoggingIn` | ✅ hook | client_player_logging_in |
| `ClientPlayerNetworkEvent.LoggingOut` | ✅ hook | client_player_logging_out, client_disconnecting |
| `ClientResourceLoadFinishedEvent` | ✅ hook | client_resources_reloaded |
| `ClientStartedEvent` | ✅ hook | client_started |
| `ClientStoppedEvent` | ✅ hook | client_stopped |
| `ClientStoppingEvent` | ✅ hook | client_stopping |
| `ClientTickEvent.Post` | ✅ hook | client_tick_post |
| `ClientTickEvent.Pre` | ✅ hook | client_tick_pre |
| `CommandEvent` | ✅ hook | player_command |
| `ComputeFovModifierEvent` | ✅ hook | compute_fov_modifier |
| `ConfigureMainRenderTargetEvent` | ✅ hook | configure_main_render_target |
| `CreateFluidSourceEvent` | ✅ hook | create_fluid_source |
| `CriticalHitEvent` | ✅ hook | critical_hit |
| `CropGrowEvent.Post` | ✅ hook | crop_grow_post |
| `CropGrowEvent.Pre` | ✅ hook | crop_grow_pre |
| `CustomClickActionEvent` | ✅ hook | custom_click_action |
| `CustomizeGuiOverlayEvent.BossEventProgress` | ✅ hook | customize_boss_event_progress |
| `CustomizeGuiOverlayEvent.Chat` | ✅ hook | customize_chat_overlay |
| `DataMapsUpdatedEvent` | ✅ hook | data_maps_updated |
| `DefaultDataComponentsBoundEvent` | ✅ hook | default_components_bound |
| `DifficultyChangeEvent` | ✅ hook | difficulty_changed |
| `EffectParticleModificationEvent` | ✅ hook | effect_particle_modification |
| `EnchantedBlockLootEvent` | ✅ hook | enchanted_block_loot |
| `EnchantedEntityLootEvent` | ✅ hook | enchanted_entity_loot |
| `EnchantmentLevelSetEvent` | ✅ hook | enchantment_level_set |
| `EndermanAngerEvent` | ✅ hook | enderman_anger |
| `EntityEvent.EnteringSection` | ✅ hook | entity_entering_section |
| `EntityEvent.EntityConstructing` | ✅ hook | entity_constructing |
| `EntityEvent.Size` | ✅ hook | entity_size |
| `EntityInvulnerabilityCheckEvent` | ✅ hook | entity_invulnerability_check |
| `EntityJoinLevelEvent` | ✅ hook | mob_spawned, entity_join_level |
| `EntityLeaveLevelEvent` | ✅ hook | entity_leave_level |
| `EntityMobGriefingEvent` | ✅ hook | entity_mob_griefing |
| `EntityMountEvent` | ✅ hook | entity_mount |
| `EntityRenderersEvent.AddLayers` | ✅ hook | register_entity_layers |
| `EntityRenderersEvent.CreateSkullModels` | ✅ hook | create_skull_models |
| `EntityRenderersEvent.RegisterLayerDefinitions` | ✅ hook | register_layer_definitions |
| `EntityRenderersEvent.RegisterRenderers` | ✅ hook | block_entity_submit, register_entity_renderers |
| `EntityStruckByLightningEvent` | ✅ hook | entity_struck_by_lightning |
| `EntityTeleportEvent.EnderEntity` | ✅ hook | ender_entity_teleport |
| `EntityTeleportEvent.EnderPearl` | ✅ hook | ender_pearl_teleport |
| `EntityTeleportEvent.ItemConsumption` | ✅ hook | item_consumption_teleport |
| `EntityTeleportEvent.SpreadPlayersCommand` | ✅ hook | spread_players_teleport |
| `EntityTeleportEvent.TeleportCommand` | ✅ hook | teleport_command |
| `EntityTickEvent.Post` | ✅ hook | entity_tick_post |
| `EntityTickEvent.Pre` | ✅ hook | entity_tick_pre |
| `EntityTravelToDimensionEvent` | ✅ hook | entity_travel_to_dimension |
| `ExplosionEvent.Detonate` | ✅ hook | explosion_detonate |
| `ExplosionEvent.Start` | ✅ hook | explosion_start |
| `ExplosionKnockbackEvent` | ✅ hook | explosion_knockback |
| `ExtendPoiTypesEvent` | ✅ hook | extend_poi_types |
| `ExtractBlockOutlineRenderStateEvent` | ✅ hook | block_highlight |
| `ExtractBlockScreenEffectEvent` | ✅ hook | extract_block_screen_effect |
| `ExtractLevelRenderStateEvent` | ✅ hook | extract_level_render_state |
| `FinalizeSpawnEvent` | ✅ hook | mob_spawned, finalize_spawn |
| `FlipFrameEvent` | ✅ hook | flip_frame |
| `FluidTooltipEvent` | ✅ hook | fluid_tooltip |
| `GameRuleChangedEvent` | ✅ hook | game_rule_changed |
| `GameShuttingDownEvent` | ✅ hook | game_shutting_down |
| `GatherEffectScreenTooltipsEvent` | ✅ hook | gather_effect_screen_tooltips |
| `GatherSkippedAttributeTooltipsEvent` | ✅ hook | gather_skipped_attribute_tooltips |
| `GetEnchantmentLevelEvent` | ✅ hook | get_enchantment_level, get_enchantment_level_for |
| `GetEquipmentDropChanceEvent` | ✅ hook | get_equipment_drop_chance |
| `GrindstoneEvent.OnPlaceItem` | ✅ hook | grindstone_place |
| `GrindstoneEvent.OnTakeItem` | ✅ hook | grindstone_take |
| `InputEvent.InteractionKeyMappingTriggered` | ✅ hook | interaction_key_mapping_triggered, key_mapping_pre |
| `InputEvent.Key` | ✅ hook | input_key, key_mapping_pre |
| `InputEvent.MouseButton.Post` | ✅ hook | mouse_button_post |
| `InputEvent.MouseButton.Pre` | ✅ hook | mouse_button_pre |
| `InputEvent.MouseScrollingEvent` | ✅ hook | mouse_scrolling |
| `ItemAttributeModifierEvent` | ✅ hook | item_attribute_modifier |
| `ItemEntityPickupEvent.Post` | ✅ hook | item_picked_up_post |
| `ItemEntityPickupEvent.Pre` | ✅ hook | item_picked_up |
| `ItemExpireEvent` | ✅ hook | item_expire |
| `ItemFishedEvent` | ✅ hook | item_fished |
| `ItemStackedOnOtherEvent` | ✅ hook | item_stacked_on_other |
| `ItemTooltipEvent` | ✅ hook | tooltip, item_tooltip |
| `ItemTossEvent` | ✅ hook | item_toss |
| `LevelEvent.CreateSpawnPosition` | ✅ hook | create_spawn_position |
| `LevelEvent.Load` | ✅ hook | level_load, client_level_load |
| `LevelEvent.PotentialSpawns` | ✅ hook | potential_spawns |
| `LevelEvent.Save` | ✅ hook | level_save |
| `LevelEvent.Unload` | ✅ hook | level_unload, client_level_unload |
| `LevelTickEvent.Post` | ✅ hook | level_tick_post |
| `LevelTickEvent.Pre` | ✅ hook | level_tick_pre |
| `LivingBreatheEvent` | ✅ hook | living_breathe |
| `LivingChangeTargetEvent` | ✅ hook | living_change_target |
| `LivingConversionEvent.Post` | ✅ hook | living_conversion_post |
| `LivingConversionEvent.Pre` | ✅ hook | living_conversion_pre |
| `LivingDamageEvent.Post` | ✅ hook | living_damage_post |
| `LivingDamageEvent.Pre` | ✅ hook | living_damage_pre |
| `LivingDeathEvent` | ✅ hook | player_died, mob_killed, mob_died, living_death |
| `LivingDestroyBlockEvent` | ✅ hook | living_destroy_block |
| `LivingDropsEvent` | ✅ hook | loot_drops, living_drops |
| `LivingDrownEvent` | ✅ hook | living_drown |
| `LivingEntityUseItemEvent.Finish` | ✅ hook | living_entity_use_item_finish |
| `LivingEntityUseItemEvent.Start` | ✅ hook | living_entity_use_item_start |
| `LivingEntityUseItemEvent.Stop` | ✅ hook | living_entity_use_item_stop, release_using |
| `LivingEntityUseItemEvent.Tick` | ✅ hook | living_entity_use_item_tick, on_use_tick |
| `LivingEquipmentChangeEvent` | ✅ hook | living_equipment_change |
| `LivingEvent.LivingJumpEvent` | ✅ hook | living_jump |
| `LivingEvent.LivingVisibilityEvent` | ✅ hook | living_visibility |
| `LivingExperienceDropEvent` | ✅ hook | living_experience_drop |
| `LivingFallEvent` | ✅ hook | living_fall, fall_on |
| `LivingGetProjectileEvent` | ✅ hook | living_get_projectile |
| `LivingHealEvent` | ✅ hook | living_heal |
| `LivingIncomingDamageEvent` | ✅ hook | living_incoming_damage |
| `LivingKnockBackEvent` | ✅ hook | living_knockback |
| `LivingShieldBlockEvent` | ✅ hook | living_shield_block |
| `LivingSwapItemsEvent.Hands` | ✅ hook | player_swap_hands |
| `LivingUseTotemEvent` | ✅ hook | living_use_totem |
| `LootTableLoadEvent` | ✅ hook | loot_table_load |
| `MobDespawnEvent` | ✅ hook | mob_despawn |
| `MobEffectEvent.Added` | ✅ hook | mob_effect_added, mob_effect_added_detail |
| `MobEffectEvent.Applicable` | ✅ hook | mob_effect_applicable |
| `MobEffectEvent.Expired` | ✅ hook | mob_effect_expired |
| `MobEffectEvent.Remove` | ✅ hook | mob_effect_remove |
| `MobSpawnEvent.PositionCheck` | ✅ hook | mob_spawn_position_check |
| `MobSpawnEvent.SpawnPlacementCheck` | ✅ hook | mob_spawn_placement_check |
| `MobSplitEvent` | ✅ hook | mob_split |
| `ModMismatchEvent` | ✅ hook | mod_mismatch |
| `ModelEvent.BakingCompleted` | ✅ hook | model_baking_completed |
| `ModelEvent.ModifyBakingResult` | ✅ hook | modify_baking_result |
| `ModelEvent.RegisterLoaders` | ✅ hook | register_model_loaders |
| `ModelEvent.RegisterStandalone` | ✅ hook | standalone_models |
| `ModifyCustomSpawnersEvent` | ✅ hook | modify_custom_spawners, custom_spawner_tick |
| `ModifyDefaultComponentsEvent` | ✅ hook | modify_default_components |
| `MovementInputUpdateEvent` | ✅ hook | movement_input |
| `NoteBlockEvent.Change` | ✅ hook | note_block_change |
| `NoteBlockEvent.Play` | ✅ hook | note_block_play |
| `OnDatapackSyncEvent` | ✅ hook | datapack_sync |
| `PermissionsChangedEvent` | ✅ hook | permissions_changed |
| `PistonEvent.Post` | ✅ hook | piston_post |
| `PistonEvent.Pre` | ✅ hook | piston_pre |
| `PlayLevelSoundEvent.AtEntity` | ✅ hook | play_level_sound_at_entity |
| `PlayLevelSoundEvent.AtPosition` | ✅ hook | play_level_sound_at_position |
| `PlaySoundEvent` | ✅ hook | play_sound |
| `PlaySoundSourceEvent` | ✅ hook | play_sound_source |
| `PlayStreamingSourceEvent` | ✅ hook | play_streaming_source |
| `PlayerBrewedPotionEvent` | ✅ hook | player_brewed_potion |
| `PlayerContainerEvent.Close` | ✅ hook | menu_closed, player_container_close |
| `PlayerContainerEvent.Open` | ✅ hook | player_container_open |
| `PlayerDestroyItemEvent` | ✅ hook | player_destroy_item |
| `PlayerEnchantItemEvent` | ✅ hook | player_enchant_item |
| `PlayerEvent.BreakSpeed` | ✅ hook | player_break_speed |
| `PlayerEvent.Clone` | ✅ hook | player_clone |
| `PlayerEvent.HarvestCheck` | ✅ hook | player_harvest_check |
| `PlayerEvent.ItemCraftedEvent` | ✅ hook | item_crafted |
| `PlayerEvent.ItemSmeltedEvent` | ✅ hook | item_smelted |
| `PlayerEvent.ItemSmithedEvent` | ✅ hook | player_item_smithed |
| `PlayerEvent.LoadFromFile` | ✅ hook | player_load_from_file |
| `PlayerEvent.NameFormat` | ✅ hook | player_name_format |
| `PlayerEvent.PlayerChangeGameModeEvent` | ✅ hook | player_game_mode_changed |
| `PlayerEvent.PlayerChangedDimensionEvent` | ✅ hook | player_changed_dimension |
| `PlayerEvent.PlayerLoggedInEvent` | ✅ hook | player_logged_in |
| `PlayerEvent.PlayerLoggedOutEvent` | ✅ hook | player_logged_out |
| `PlayerEvent.PlayerRespawnEvent` | ✅ hook | player_respawned |
| `PlayerEvent.SaveToFile` | ✅ hook | player_save_to_file |
| `PlayerEvent.StartTracking` | ✅ hook | player_start_tracking |
| `PlayerEvent.StopTracking` | ✅ hook | player_stop_tracking |
| `PlayerEvent.TabListNameFormat` | ✅ hook | player_tab_list_name_format |
| `PlayerFlyableFallEvent` | ✅ hook | player_flyable_fall |
| `PlayerHeartTypeEvent` | ✅ hook | player_heart_type |
| `PlayerInteractEvent.EntityInteract` | ✅ hook | entity_interact |
| `PlayerInteractEvent.LeftClickBlock` | ✅ hook | left_click_block |
| `PlayerInteractEvent.LeftClickEmpty` | ✅ hook | left_click_empty |
| `PlayerInteractEvent.RightClickBlock` | ✅ hook | right_click_block |
| `PlayerInteractEvent.RightClickEmpty` | ✅ hook | right_click_empty |
| `PlayerInteractEvent.RightClickItem` | ✅ hook | use_item, right_click_item |
| `PlayerNegotiationEvent` | ✅ hook | player_login |
| `PlayerRespawnPositionEvent` | ✅ hook | player_respawn_position |
| `PlayerSetSpawnEvent` | ✅ hook | player_set_spawn |
| `PlayerSpawnPhantomsEvent` | ✅ hook | player_spawn_phantoms |
| `PlayerSwitchHotbarSlotEvent.Post` | ✅ hook | player_switch_hotbar_slot_post |
| `PlayerSwitchHotbarSlotEvent.Pre` | ✅ hook | player_switch_hotbar_slot_pre |
| `PlayerTickEvent.Post` | ✅ hook | player_tick_post |
| `PlayerTickEvent.Pre` | ✅ hook | player_tick_pre |
| `PlayerWakeUpEvent` | ✅ hook | player_bed_leave |
| `PlayerXpEvent.LevelChange` | ✅ hook | player_xp_level_change |
| `PlayerXpEvent.PickupXp` | ✅ hook | pickup_xp |
| `PlayerXpEvent.XpChange` | ✅ hook | player_xp_change |
| `PotionBrewEvent.Post` | ✅ hook | potion_brew_post |
| `PotionBrewEvent.Pre` | ✅ hook | potion_brew_pre |
| `ProjectileImpactEvent` | ✅ hook | projectile_impact |
| `RecipesReceivedEvent` | ✅ hook | recipes_received |
| `RegisterBlockStateModels` | ✅ hook | register_block_state_models |
| `RegisterCauldronFluidContentEvent` | ✅ hook | register_cauldron_fluid_content |
| `RegisterCauldronInteractionEvent.Interaction` | ✅ hook | register_cauldron_interaction |
| `RegisterClientCommandsEvent` | ✅ hook | register_client_commands |
| `RegisterClientTooltipComponentFactoriesEvent` | ✅ hook | tooltip_component, tooltip_component_draw |
| `RegisterColorHandlersEvent.BlockTintSources` | ✅ hook | register_block_tint_sources |
| `RegisterColorHandlersEvent.ColorResolvers` | ✅ hook | register_color_resolvers |
| `RegisterColorHandlersEvent.ItemTintSources` | ✅ hook | item_tint_source, register_item_tint_sources |
| `RegisterCommandsEvent` | ✅ hook | register_commands |
| `RegisterConditionalItemModelPropertyEvent` | ✅ hook | item_model_property |
| `RegisterCustomEnvironmentEffectRendererEvent` | ✅ hook | register_environment_effect_renderers, render_environment_effect |
| `RegisterDataMapTypesEvent` | ✅ hook | data_map_types |
| `RegisterDebugEntriesEvent` | ✅ hook | debug_entry_lines, register_debug_entries |
| `RegisterDebugRenderersEvent` | ✅ hook | debug_renderer_draw, register_debug_renderers |
| `RegisterDimensionTransitionScreenEvent` | ✅ hook | dimension_transition_screen_draw, register_dimension_transition_screen |
| `RegisterEntitySpectatorShadersEvent` | ✅ hook | register_entity_spectator_shaders |
| `RegisterEvent` | ✅ hook | component_types, enchant_effect, loot_function, loot_condition, blocks, items, map_decoration_types, register_enchantment_damage_effects, register_load_conditions, register_villager_professions |
| `RegisterFeatureRenderersEvent` | ✅ hook | register_feature_renderers, render_features |
| `RegisterFluidModelsEvent` | ✅ hook | register_fluid_models |
| `RegisterGameTestsEvent` | ✅ hook | register_game_tests |
| `RegisterGuiLayersEvent` | ✅ hook | register_gui_layers |
| `RegisterItemModelsEvent` | ✅ hook | register_item_models |
| `RegisterJsonAnimationTypesEvent` | ✅ hook | register_json_animation_types |
| `RegisterMapDecorationRenderersEvent` | ✅ hook | map_decoration_draw |
| `RegisterMenuScreensEvent` | ✅ hook | menu_screen |
| `RegisterParticleGroupsEvent` | ✅ hook | register_particle_groups |
| `RegisterParticleProvidersEvent` | ✅ hook | register_particle_providers |
| `RegisterPictureInPictureRenderersEvent` | ✅ hook | register_picture_in_picture_renderers, render_picture_in_picture |
| `RegisterPresetEditorsEvent` | ✅ hook | register_preset_editors |
| `RegisterRangeSelectItemModelPropertyEvent` | ✅ hook | item_model_range_property, register_range_select_item_model_property |
| `RegisterRecipeBookSearchCategoriesEvent` | ✅ hook | recipe_book_categories |
| `RegisterRecipePropertiesEvent` | ✅ hook | recipe_property_sets |
| `RegisterRenderPipelinesEvent` | ✅ hook | register_render_pipelines |
| `RegisterRenderStateModifiersEvent` | ✅ hook | extract_entity_render_state |
| `RegisterSelectItemModelPropertyEvent` | ✅ hook | item_model_select_property, register_select_item_model_property |
| `RegisterSpecialModelRendererEvent` | ✅ hook | register_special_model_renderer |
| `RegisterSpriteSourcesEvent` | ✅ hook | register_sprite_sources |
| `RegisterTextureAtlasesEvent` | ✅ hook | register_texture_atlases |
| `RenderArmEvent` | ✅ hook | render_arm |
| `RenderFrameEvent.Post` | ✅ hook | render_frame_post |
| `RenderFrameEvent.Pre` | ✅ hook | render_frame_pre |
| `RenderGuiEvent.Post` | ✅ hook | gui_render_post, render_gui_post |
| `RenderGuiEvent.Pre` | ✅ hook | render_gui_pre |
| `RenderGuiLayerEvent.Post` | ✅ hook | gui_layer_post, gui_layer_draw |
| `RenderGuiLayerEvent.Pre` | ✅ hook | health_hud, gui_layer_pre, gui_layer_draw |
| `RenderHandEvent` | ✅ hook | render_hand, hand_drawn |
| `RenderItemInFrameEvent` | ✅ hook | render_item_in_frame |
| `RenderLevelStageEvent.AfterLevel` | ✅ hook | world_drawn |
| `RenderLevelStageEvent.AfterOpaqueBlocks` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterOpaqueFeatures` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterSky` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterTranslucentBlocks` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterTranslucentFeatures` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterTranslucentParticles` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.AfterWeather` | ✅ hook | render_level_stage |
| `RenderLevelStageEvent.OitTranslucent` | ✅ hook | render_level_stage |
| `RenderNameTagEvent.CanRender` | ✅ hook | render_name_tag |
| `RenderNameTagEvent.DoRender` | ✅ hook | render_name_tag |
| `RenderTooltipEvent.GatherComponents` | ✅ hook | render_tooltip_gather_components |
| `RenderTooltipEvent.Pre` | ✅ hook | render_tooltip_pre |
| `RenderTooltipEvent.Texture` | ✅ hook | render_tooltip_texture |
| `ScreenEvent.CharacterTyped.Post` | ✅ hook | screen_char_typed_post |
| `ScreenEvent.CharacterTyped.Pre` | ✅ hook | screen_char_typed_pre |
| `ScreenEvent.Closing` | ✅ hook | screen_closing |
| `ScreenEvent.Init.Post` | ✅ hook | screen_init_post |
| `ScreenEvent.Init.Pre` | ✅ hook | screen_init_pre |
| `ScreenEvent.KeyPressed.Post` | ✅ hook | screen_key_pressed_post |
| `ScreenEvent.KeyPressed.Pre` | ✅ hook | screen_key_pressed_pre |
| `ScreenEvent.KeyReleased.Post` | ✅ hook | screen_key_released_post |
| `ScreenEvent.KeyReleased.Pre` | ✅ hook | screen_key_released_pre |
| `ScreenEvent.MouseButtonPressed.Post` | ✅ hook | screen_mouse_button_pressed_post |
| `ScreenEvent.MouseButtonPressed.Pre` | ✅ hook | screen_mouse_button_pressed_pre |
| `ScreenEvent.MouseButtonReleased.Post` | ✅ hook | screen_mouse_button_released_post |
| `ScreenEvent.MouseButtonReleased.Pre` | ✅ hook | screen_mouse_button_released_pre |
| `ScreenEvent.MouseDragged.Post` | ✅ hook | screen_mouse_dragged_post |
| `ScreenEvent.MouseDragged.Pre` | ✅ hook | screen_mouse_dragged_pre |
| `ScreenEvent.MouseScrolled.Post` | ✅ hook | screen_mouse_scrolled_post |
| `ScreenEvent.MouseScrolled.Pre` | ✅ hook | screen_mouse_scrolled_pre |
| `ScreenEvent.Opening` | ✅ hook | screen_opening |
| `ScreenEvent.Preedit.Post` | ✅ hook | screen_preedit_post |
| `ScreenEvent.Preedit.Pre` | ✅ hook | screen_preedit_pre |
| `ScreenEvent.Render.Background` | ✅ hook | screen_render_background |
| `ScreenEvent.Render.Foreground` | ✅ hook | screen_render_foreground |
| `ScreenEvent.Render.Post` | ✅ hook | screen_render_post |
| `ScreenEvent.Render.Pre` | ✅ hook | screen_render_pre, screen_transparent_background |
| `ScreenEvent.RenderInventoryMobEffects` | ✅ hook | screen_render_inventory_mob_effects |
| `ScreenshotEvent` | ✅ hook | screenshot |
| `SelectMusicEvent` | ✅ hook | music |
| `ServerAboutToStartEvent` | ✅ hook | server_about_to_start |
| `ServerChatEvent` | ✅ hook | server_chat |
| `ServerStartedEvent` | ✅ hook | world_lifecycle, server_started |
| `ServerStartingEvent` | ✅ hook | world_lifecycle, server_starting |
| `ServerStoppedEvent` | ✅ hook | world_lifecycle, server_stopped |
| `ServerStoppingEvent` | ✅ hook | world_lifecycle, server_stopping |
| `ServerTickEvent.Post` | ✅ hook | server_tick |
| `ServerTickEvent.Pre` | ✅ hook | server_tick |
| `SleepFinishedTimeEvent` | ✅ hook | sleep_finished_time |
| `SoundEngineLoadEvent` | ✅ hook | sound_engine_load |
| `SpawnClusterSizeEvent` | ✅ hook | mob_spawn_cluster_size |
| `StatAwardEvent` | ✅ hook | player_stat_award |
| `SubmitCustomGeometryEvent` | ✅ hook | submit_custom_geometry |
| `SweepAttackEvent` | ✅ hook | sweep_attack |
| `TagsUpdatedEvent.ClientPacketReceived` | ✅ hook | tags_updated |
| `TagsUpdatedEvent.ServerDataLoad` | ✅ hook | tags_updated |
| `TextureAtlasStitchedEvent` | ✅ hook | texture_atlas_stitched |
| `ToastAddEvent` | ✅ hook | toast_add |
| `TradeWithVillagerEvent` | ✅ hook | trade_with_villager |
| `UseItemOnBlockEvent` | ✅ hook | use_on, use_item_on_block |
| `VanillaGameEvent` | ✅ hook | vanilla_game_event |
| `ViewportEvent.ComputeCameraAngles` | ✅ hook | camera_shake, camera_pose, camera_roll |
| `ViewportEvent.ComputeFogColor` | ✅ hook | compute_fog_color |
| `ViewportEvent.ComputeFov` | ✅ hook | compute_fov |
| `ViewportEvent.RenderFog` | ✅ hook | render_fog |
| `VillageSiegeEvent` | ✅ hook | village_siege |
| `WindowResizeEvent` | ✅ hook | window_resize |
| `XpOrbTargetingEvent` | ✅ hook | xp_orb_targeting |
| `EntityTeleportEvent` | ✅ another phase's hook | ender_entity_teleport, ender_pearl_teleport, item_consumption_teleport, spread_players_teleport, teleport_command |
| `LivingEntityUseItemEvent` | ✅ another phase's hook | living_entity_use_item_finish, living_entity_use_item_start, living_entity_use_item_stop, living_entity_use_item_tick, on_use_tick, release_using |
| `PlayLevelSoundEvent` | ✅ another phase's hook | play_level_sound_at_entity, play_level_sound_at_position |
| `PlayerContainerEvent` | ✅ another phase's hook | menu_closed, player_container_close, player_container_open |
| `TagsUpdatedEvent` | ✅ another phase's hook | tags_updated |
| `EntityAttributeCreationEvent` | ✅ mod API | Registrar::declare_entity_attributes |
| `EntityAttributeModificationEvent` | ✅ mod API | Registrar::modify_entity_attributes |
| `InitializeClientRegistriesEvent` | ✅ mod API | Registrar::declare_mod_registry (a registry exists on both sides once registration seals; client-only state in client_setup) |
| `ModifyRegistriesEvent` | ✅ mod API | Registrar::add_registry_alias (callbacks: ModRegistry::entries once registration seals) |
| `NewDatapackRegistryEvent` | ✅ mod API | Registrar::declare_datapack_registry |
| `NewRegistryEvent` | ✅ mod API | ModRegistry::declare (Registrar::declare_mod_registry) |
| `PermissionGatherEvent.Handler` | ✅ mod API | Registrar::register_permission_handler, selected by server.toml's [permissions] handler |
| `PermissionGatherEvent.Nodes` | ✅ mod API | Registrar::register_permission_node |
| `RegisterBlockModelsEvent` | ✅ mod API | register_model_loaders (a model's loader, with bake_model_loader) and register_block_state_models (a blockstate's definition type) |
| `RegisterCapabilitiesEvent` | ✅ mod API | Registrar::block_capability, Registrar::block_entity_capability |
| `RegisterCauldronInteractionEvent.Dispatcher` | ✅ mod API | register_cauldron_interaction's CauldronInteractions::register (the block is the dispatcher) |
| `RegisterClientExtensionsEvent` | ✅ mod API | Registrar::register_client_extensions (ClientExtensions: item, block, fluid and mob effect parts) |
| `RegisterClientPayloadHandlersEvent` | ✅ mod API | payload_handlers (a payload's client handler) |
| `RegisterConfigurationTasksEvent` | ✅ mod API | Registrar::register_configuration_task |
| `RegisterGameRuleCategoryEvent` | ✅ mod API | Registrar::game_rule_category |
| `RegisterItemDecorationsEvent` | ✅ mod API | ItemPart::item_decorations (an item's part is its decorator) |
| `RegisterKeyMappingsEvent` | ✅ mod API | Registrar::register_key_mapping |
| `RegisterPayloadHandlersEvent` | ✅ mod API | Registrar::payload_handlers |
| `RegisterRpcSchemaEvent` | ✅ mod API | Registrar::rpc_method (a method under the mod's namespace with its schema and an RpcMethodHandler; the management server dispatches to it and lists it in rpc.discover) |
| `RegisterSpawnPlacementsEvent` | ✅ mod API | Registrar::declare_spawn_placement |
| `RegisterTicketControllersEvent` | ✅ mod API | Registrar::register_ticket_controller |
| `RegisterTooltipAppendersEvent` | ✅ mod API | Registrar::register_tooltip_appender (a component's lines and their placement) |
| `AddDebugSubscriptionFlagsEvent` | — not needed | adds flags for the server-to-client debug data streams of vanilla's debug views; Horizon has no such subscription channel, a mod's debug renderer is client-side (register_debug_renderers) and a mod sends server data with its own payload |
| `FrameGraphSetupEvent` | — not needed | adds passes and resources to the frame graph vanilla's Blaze3D renderer builds each frame; Horizon's wgpu renderer has no frame graph a mod could add nodes to, a mod's own draw is a register_render_pipelines pipeline or a render-level stage |
| `GatherDataEvent.Client` | — not needed | data generation runs at development time, not in the game |
| `GatherDataEvent.Server` | — not needed | data generation runs at development time, not in the game |
| `GatherDataRegistryEntriesEvent` | — not needed | data generation runs at development time, not in the game |
| `PrepareRenderBuffersEvent` | — not needed | lets a mod prepare its render buffers before the frame draws; Horizon has no shared buffer source (see RegisterRenderBuffersEvent), a pipeline of register_render_pipelines owns the buffers it draws from |
| `RegisterGameRuleEntryFactoryEvent` | — not needed | maps a custom game rule type to an editing widget; Horizon's rules are only the boolean and integer kinds (game_rule_bool, game_rule_int), which its game rules screen already shows as a toggle and a number field, so no custom type or widget |
| `RegisterLootContextParamsEvent` | — not needed | registers the parameter sets a loot table is validated against; Horizon's loot tables run with the parameters the game supplies for each loot type, and a mod changes drops with loot modifiers, not new parameter sets |
| `RegisterPipelineModifiersEvent` | — not needed | edits the shader and state of a vanilla render pipeline object; Horizon's renderer has no vanilla pipeline objects to modify, a mod draws with its own pipeline from register_render_pipelines, and a resource pack or shader pack replaces the  |
| `RegisterStructureConversionsEvent` | — not needed | adds Java-side fixers for old structure template data; Horizon upgrades structure files with its own datafixers, and a mod ships templates in the current data version |
