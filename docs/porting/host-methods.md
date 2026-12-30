# Horizon host methods

Generated from Horizon `4557c3f6643529051e55ac633b6a0196858c2dc0` by `python tools/gen_api_map.py`; do not edit. Every method of the `Host` traits a mod can call, by area (file of `crates/horizon-mod-vocab/src/host/`). `side` is where it works (`both`, `server`, `client`). Reach them through the `host` argument of a hook (`ServerHost`, `ClientHost`, `Host`). Full signatures: `grep -n "fn <name>" crates/horizon-mod-vocab/src/host/<area>.rs`.


## advancements

| Method | Side | What |
|---|---|---|
| `advancement` | server | `ServerAdvancementManager.get(id)`: |

## block_entities

| Method | Side | What |
|---|---|---|
| `block_entity` | both | Find a block entity in a loaded chunk of an open level, or on a client in the level it shows. |
| `block_entity_identity` | both | The handle [`BlockEntitiesHost::block_entity`] gives, and also for a block entity out of the world for its own tick, whose identity and attachments stay in place meanwhile: |
| `block_entity_sync` | server | Sends clients the block at `pos` and its block entity's update tag (`block_entity_update_tag`) again, as `Level.sendBlockUpdated` does: |
| `block_entity_set_lock` | server | Change the lock through the same storage used by container opening and saving. |
| `block_entity_merge_data` | server | Merges `data` into the block entity's saved data and loads it, as `/data merge block` does (`BlockDataAccessor.setData`: |
| `block_entity_replace_data` | server | Replaces the saved payload, retaining identity and position metadata. |
| `block_entity_set_changed` | server | `BlockEntity.setChanged`: |
| `block_entity_set_name` | server | Sets the custom name, or clears it with None, as an anvil-renamed item placed with `components` sets `CustomName`. |
| `block_entity_set_data_slot` | server | Set a mod block entity's menu data slot in place, joining the current transaction. |
| `block_entity_set_data_slots` | server | Sizes a mod block entity's menu data explicitly, using the same silent storage write and journal as scalar data-slot writes. |
| `block_entity_set_item_slot` | server | Replace internal storage silently under the existing transaction; ITEMS routing is separate. |

## block_states

| Method | Side | What |
|---|---|---|
| `lit_block_name` | both | Read a loaded, light-emitting block. |
| `fluid_key` | both | Resolve a registered fluid identifier. |
| `block_state_id` | both | The state `name` names, read as `/setblock` reads a block (`BlockStateParser.parseForBlock`): |
| `block_state_string` | both | The state `state` as `/setblock` takes it back (`BlockStateParser.serialize`): |
| `block_state_default` | both | The default state of the resolved `block` key: |
| `item_crafting_remainder` | both | `Item.getCraftingRemainder`: |
| `block_item` | both | `Block.asItem`: the block's item identity, including air for a block with no item; None if either resolved identity is unavailable. |
| `item_block` | both | The block `item` places (`BlockItem.getBlock`, as `Block.byItem` reads it): |
| `set_block_property` | server | Sets property `key` of the block at `pos` to `value`, as a furnace's tick sets its `lit` (`Level.setBlock` with `UPDATE_ALL`: |
| `set_block_property_with` | server | `native_set_block_property` with `Level.setBlock`'s `flags`, as a brewing stand's tick sets its bottles with `flags::UPDATE_CLIENTS`. |

## boss_bars

| Method | Side | What |
|---|---|---|
| `boss_bar` | server | An existing custom boss bar by id (`minecraft:` when no namespace), or None. |
| `boss_bars` | server | Every custom boss bar, in the order `/bossbar list` shows them. |
| `create_boss_bar` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `boss_bar_set_name` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `boss_bar_set_color` | server | `ServerBossEvent.setColor`. |
| `boss_bar_set_overlay` | server | `ServerBossEvent.setOverlay`. |
| `boss_bar_set_darken_screen` | server | `ServerBossEvent.setDarkenScreen`. |
| `boss_bar_set_play_boss_music` | server | `ServerBossEvent.setPlayBossMusic`. |
| `boss_bar_set_create_world_fog` | server | `ServerBossEvent.setCreateWorldFog`. |
| `boss_bar_set_value` | server | `CustomBossEvent.setValue`: |
| `boss_bar_set_max` | server | `CustomBossEvent.setMax`: |
| `boss_bar_set_visible` | server | `ServerBossEvent.setVisible`: |
| `boss_bar_add_player` | server | `CustomBossEvent.addPlayer`. |
| `boss_bar_remove_player` | server | `CustomBossEvent.removePlayer`. |
| `boss_bar_remove` | server | `/bossbar remove` (`CustomBossEvents.remove`): |

## client_input

| Method | Side | What |
|---|---|---|
| `claim_items` | client | Right-clicks with these items (at most 64 ids) are mod `mod_id`'s; a later call replaces the list. |
| `poll` | client | Mod `mod_id`'s events since its last poll (at most 256 wait). |
| `cursor` | client | Where the mouse is, in GUI pixels. |
| `mod_key` | client | The saved key and modifiers for an owner-bound registration, or its declared default. |
| `is_down` | client | Whether mod `mod_id`'s registered mapping `id` is held (`KeyMapping.isDown`): |
| `consume_click` | client | Takes one click off mod `mod_id`'s registered mapping `id` (`KeyMapping.consumeClick`): |
| `key_active` | client | `KeyMapping.isConflictContextAndModifierActive` for mod `mod_id`'s registered mapping `id`: |
| `key_active_and_matches` | client | `KeyMapping.isActiveAndMatches(key)`: |
| `set_key_context` | client | `KeyMapping.setKeyConflictContext`: |
| `playing` | client | Playing, with nothing over the world: |
| `pointer_grabbed` | client | `MouseHandler.isMouseGrabbed` (the `mouseGrabbed` field Fabric mods read through an accessor): |
| `spectator_menu_open` | client | `SpectatorGui.isMenuActive`: |
| `mapping` | client | A vanilla mapping (`key.forward`, `key.playerlist`, `key.attack`…): |
| `all_keybinds` | client | Every registered key mapping across Minecraft vanilla controls, Horizon built-ins, and loaded mods, with translated labels, current/default keys, modifiers, and conflict scenes. |
| `input_keys` | client | Every input key the game knows (`InputConstants.Key.NAME_MAP`): |
| `set_keybind` | client | Rebinds a mapping (`owner == ""` for Vanilla/Horizon id like `"key.forward"`; non-empty `owner` for a mod's registration id), saves settings, and syncs live bindings. |
| `set_mapping_down` | client | Holds the vanilla gameplay mapping `key` down or lets it go (`KeyMapping.setDown`): |
| `click_mapping` | client | Adds one click to the vanilla gameplay mapping `key` (`KeyMapping.click`), as a press of its key does: |
| `millis` | client | Milliseconds on the game's own clock (`Util.getMillis`), counting from the game's start: |
| `modifiers` | client | The current window modifier keys in the same GLFW encoding as input hooks. |
| `clipboard_text` | client | The clipboard's text (`KeyboardHandler.getClipboard`), empty when it holds none, while a native mod handles a key, mouse or typed-text event. |
| `set_clipboard_text` | client | Puts `text` on the clipboard (`KeyboardHandler.setClipboard`) on the same terms as [`Self::clipboard_text`]. |

## client_narrator

| Method | Side | What |
|---|---|---|
| `narrate` | client | Has the narrator say `text` as a system message, through the same `GameNarrator` the game's own narration uses: |

## client_options

| Method | Side | What |
|---|---|---|
| `input_options` | client | A snapshot of the current input preferences. |
| `graphics_options` | client | A snapshot of the current graphics preferences. |
| `cloud_status` | client | The player's Clouds option: |
| `hide_lightning_flashes` | client | The player's Hide Lightning Flashes option, for people whom flashes harm: |
| `gui_options` | client | A snapshot of the current GUI and accessibility preferences. |
| `gui_scale` | client | The GUI scale in effect (`Window.getGuiScale`), at least 1; none on a server or when no window exists. |
| `chat_options` | client | A snapshot of the current chat preferences. |
| `audio_options` | client | A snapshot of the current audio preferences. |
| `input_glyph` | client | The live glyph for a vanilla gameplay mapping id such as `key.jump` or `key.attack`. |
| `mod_input_glyph` | client | The live keyboard/mouse glyph for `mod_id`'s registered mapping `id`, modifiers included. |
| `key_input_glyph` | client | The glyph for an explicit vanilla physical key or mouse name (`key.keyboard.r`, `key.mouse.left`, etc.), independent of which device was used last. |
| `controller_input_glyph` | client | The glyph for a physical button on this player's controller, using the selected artwork family. |
| `fullbright` | client | Whether fullbright is on as the player sees it: |
| `set_fullbright` | client | Turns fullbright on or off, saved with the rest of the settings as the Video settings' switch does; the next frame draws it. |
| `block_entity_cache` | client | Whether block entities of `kind` that stand still are drawn with the chunk (Video Settings, Block Entities) and not each frame. |
| `set_block_entity_cache` | client | Turns that on or off for `kind`, saved with the rest of the settings as the Video settings' switch does; the next frame draws it. |
| `set_render_distance` | client | Sets the Render Distance option to `chunks` (`Options.renderDistance().set`), applied at once as the Video Settings slider applies it: |
| `open_link` | client | Opens a web page in the player's browser, for a button on a mod's own screen (`Util.getPlatform().openUri`). |
| `open_config_file` | client | Opens one of the calling mod's own config files in the player's editor for it, for an "Edit manually" button (`Util.getPlatform().openFile`). |
| `open_config_folder` | client | Shows one of the calling mod's own config folders in the player's file manager, for a button that asks them to drop files in it (`Util.getPlatform().openPath`). |
| `glint_speed` | client | The Glint Speed accessibility option (`Options.glintSpeed`), 0 to 1, 0.5 unless changed: |
| `source_volume` | client | The volume option of one sound source, 0 to 1 (`Options.getSoundSourceVolume`): |
| `text_background_color` | client | `Options.getBackgroundColor(float)`: |

## client_render

| Method | Side | What |
|---|---|---|
| `instance_group_write` |  | Atomically overwrite retained model copies; use [`InstanceGroupRef::write`]. |
| `instance_group_set_len` |  | Set the drawn length; use [`InstanceGroupRef::set_len`]. |
| `instance_group_set_transform` |  | Replace the group pose; use [`InstanceGroupRef::set_group_transform`]. |
| `instance_group_destroy` |  | Retire retained model copies; use [`InstanceGroupRef::destroy`]. |
| `refresh_render_visibility` | client | Asks `block_render_visibility` again for every state and, when the answers differ from those in use, remeshes every loaded section with them. |
| `refresh_biome_colors` | client | Asks `biome_colors` again for every biome and, when the colours differ from those in use, rebuilds every loaded section and the far terrain with them (`LevelRenderer.allChanged`, as changing Biome Blend does). |
| `rebuild_terrain` | client | Vanilla's `LevelRenderer.allChanged`, as F3+A: |
| `display_light_override` | client | `Display.getBrightnessOverride` of a display this client is told of: |
| `request_model_data_update` | client | NeoForge's `IBlockEntityExtension.requestModelDataUpdate`: |
| `set_blocks_dirty` | client | Vanilla's `LevelExtractor.setBlocksDirty(x0, y0, z0, x1, y1, z1)`: |
| `level_model_data` | client | NeoForge's `ILevelExtension.getModelDataManager().getAt(pos)`: |
| `mod_image` | client | A mod's own RGBA image, uploaded into the HUD atlas slot `MOD_IMAGE_SPRITE` and drawn with `native_sprite`: |
| `create_dynamic_texture` | client | Vanilla's `TextureManager.register(id, new DynamicTexture(...))`, without a resource reload: |
| `update_dynamic_texture` | client | Vanilla's `DynamicTexture.upload` of new pixels: |
| `free_dynamic_texture` | client | Vanilla's `TextureManager.release`: |
| `set_title_panorama` | client | Shows your own cube behind the title and its screens (`PanoramaRenderer`): |
| `dynamic_texture_budget` | client | What the calling mod may still create: |
| `block_tint_color` | client | For a client mod drawing a block's faces itself (a copycat drawing its material's, from `block_sprites`): |
| `block_sprites` | client | Published asset/data read: |
| `texture_sprites` | client | Published asset/data read: |
| `sprite_animation` | client | Published asset/data read: |
| `sprite_pixels` | client | Published asset/data read: |
| `gui_sprite` | client | Published asset/data read: |
| `player_skin` | client | For a client mod drawing a player's model itself (a 3D map, a portrait): |
| `block_sprites_version` | client | Published asset/data read: |
| `block_light_flicker` | client | The torch light flicker the lightmap adds to block light (vanilla's `LightTexture.blockLightRedFlicker`, `LightmapRenderStateExtractor.blockLightFlicker` in 26.3, which Fabric mods such as Polytone and Wakes shadow): |
| `set_block_light_flicker` | client | Set the torch light flicker [`Self::block_light_flicker`] reads. |
| `submit_feature` | client | Submit a feature of `feature_type` (see `Hooks::register_feature_renderers`) from an entity renderer, layer, block entity drawing part or `submit_custom_geometry`. |
| `set_block_render_hidden` | client | Leaves the block at `pos` out of its section's mesh (`hidden`) or puts it back: |
| `player_skin_sprite` | client | For a client mod drawing another player with that player's skin (`BlockEntityDrawContext::model_part`, as `local_player_arm_skin` gives this window's own): |
| `skin_pixels` | client | For a client mod building geometry from a skin (`NativeImage.getPixel` of a player's `SkinTextureDownloader` image; 3D skin layers): |
| `head_item_skin` | client | The atlas sprite of the skin the player head `stack` is drawn with (`PlayerHeadSpecialRenderer.extractArgument`): |
| `item_pixels` | client | The picture of `stack` as a slot draws it (`GuiGraphicsExtractor.item`), read back: |
| `update_dynamic_texture_part` | client | Vanilla's `CommandEncoder.writeToTexture` of a part of a `DynamicTexture`: |
| `set_skin_meshes` | client | Draws `meshes` in place of cubes on every model that wears the skin sprite `skin` (`player_skin_sprite`'s, or [`Self::head_item_skin`]'s for a player head), as a mod does that swaps `ModelPart.render` of a skin's outer l |
| `set_terrain_shader` | client | Give the terrain's shader functions of this mod's own, in WGSL, from the next frame on; `None` takes them back. |
| `terrain_section_seen` | client | Seconds since the section whose lowest corner is `origin` (`TerrainSection::origin`) was first in view, for land that comes in when the player first looks at it. |

## client_text

| Method | Side | What |
|---|---|---|
| `text_string` | client | `Component.getString()`: |
| `text_visual_order` | client | `Component.getVisualOrderText()`: |
| `text_width` | client | `Font.width(FormattedText)`: |
| `text_split` | client | `Font.split(FormattedText, width)`: |
| `text_ellipsize` | client | `IFontExtension.ellipsize(FormattedText, int)`: |

## client_view

| Method | Side | What |
|---|---|---|
| `block_collision` | both | Collision boxes in block-local coordinates with an empty collision context. |
| `client_session_set` | client | Store `value` under `key` in the calling mod's session data for this connection (`IClientPacketListenerExtension.getSessionData`). |
| `client_fluid_state` | client | The fluid at `pos` in this client's copy of its level (`ClientLevel.getFluidState`): |
| `client_session_get` | client | The calling mod's session value under `key`, if set during this connection. |
| `client_session_remove` | client | Remove the calling mod's session value under `key`; whether there was one. |
| `hud_mode` | client | Read effective HUD visibility independently of first-person hands. |
| `native_corner_shown` | client | Whether F3's debug screen leaves `corner` free this frame for a box `render_gui_post` places: |
| `set_hud_mode` | client | Select HUD and hand visibility, including after vanilla F1 input handling. |
| `smooth_camera` | client | Whether the cinematic camera is on (`Options.smoothCamera`, which its key toggles). |
| `set_smooth_camera` | client | Turns the cinematic camera on or off (`Options.smoothCamera = on`), as its key does, from the next mouse turn. |
| `show_action_bar` | client | Show styled `line` in this client's action bar, replacing the previous overlay message and restarting its normal 60-tick lifetime. |
| `account` | client | The name and UUID the player joins worlds with (`Minecraft.getUser().getName()` and `getProfileId()`), on the title screen too: |
| `prove_identity` | client | Proves the player's identity to a web service of the mod's, as vanilla does to a server (`MinecraftSessionService.joinServer(uuid, accessToken, serverId)`): |
| `identity_proof` | client | How the calling mod's last `prove_identity` went. |
| `show_toast` | client | `SystemToast.addOrUpdate`: |
| `hide_toast` | client | `SystemToast.forceHide`: |
| `toggle_debug_entry` | client | `DebugScreenEntryList.toggleStatus(id)`, as F3+B does for the hitboxes: |
| `debug_entry_shown` | client | `DebugScreenEntryList.isCurrentlyEnabled(id)`: |
| `camera_type` | client | The window's camera type (`Options.getCameraType`), including its latest pending request. |
| `set_camera_type` | client | Request the window's camera type without cycling, also from shared-host callbacks. |
| `is_paused` | client | The applied client pause state, not whether a pause screen is open. |
| `clock` | client | The clock of the world this window shows, for client mods: |
| `set_client_day_time` | client | Sets the time of day of this client's copy of the level, in ticks (the clock its dimension goes by): |
| `raycast` | client | The first block along the view within `distance` (at most 1024), past the loaded chunks over the distant terrain. |
| `view_hit` | client | The first block along the view within `RAYCAST_MAX`, and its distance. |
| `first_person_item_tip` | client | Where a point of the item held in `hand` showed in the last drawn frame's first-person view, as a world position (a mod drawing a fishing line from the drawn rod's tip): |
| `camera` | client | The most recently extracted world frame's camera, if one exists. |
| `project` | client | World point `at` projected on this frame's screen (`GameRenderer.projectPointToScreen`): |
| `local_item_use` | client | The local player's item use as the client sees it: |
| `set_local_rotation` | client | Turns the local player's view to `yaw` and `pitch` (degrees), as `setYRot` and `setXRot` store them: |
| `ease_local_rotation` | client | `set_local_rotation` without moving the last tick's angles, as a mod that calls `setYRot` and `setXRot` alone: |
| `send_local_rotation` | client | Sends the local player's look to the server now (`ServerboundMovePlayerPacket.Rot`), as a mod that turns the player right before a use does: |
| `set_local_position` | client | Moves the local player's feet to `position` (`Entity.setPos`), through blocks as vanilla's does: |
| `camera_entity` | client | The entity the view follows (`Minecraft.getCameraEntity`): |
| `client_surface_heights` | client | Each column's height by `heightmap` in the world this window shows (`LevelReader.getHeight(type, x, z)` on a client level): |
| `client_surface_columns` | client | The surface of each requested `(x, z)` column, in input order (including repeats). |
| `level_chunk_deltas` | client | Chunk arrivals, changes and removals in the current client level (including singleplayer). |
| `client_far_surface` | client | For a client mod drawing a map past the loaded chunks: |
| `client_lod_columns` | client | Read the CPU footprints of exact far-terrain tiles by `(tile_x, tile_z, level)`. |
| `set_camera_entity` | client | Points the view at `entity` (`Minecraft.setCameraEntity`), as a server's camera packet does; the local player's own ref puts it back. |
| `crosshair_target` | client | The ordinary block-or-entity pick (Minecraft.hitResult), using the game's targeting ray, reach and occlusion. |
| `targeting` | client | Current targeting controls. |
| `set_targeting` | client | Set the window's targeting controls for subsequent picks. |
| `visible_sections` | client | The chunk sections the last drawn frame's camera sees (`LevelRenderer.visibleSections`): |
| `action_bar_message` | client | The action bar line on screen (`Gui.overlayMessageString`, set by `show_action_bar` or a server's overlay message). |
| `action_bar_ticks` | client | The action bar line's ticks left (`overlayMessageTime`: |
| `contextual_bar` | client | The bar vanilla puts above the hotbar now (`Hud.nextContextualInfoState`): |
| `selected_item_name_ticks` | client | Ticks the selected item's name still shows above the hotbar (`Gui.toolHighlightTimer`): |
| `creative_selected_tab` | client | The creative screen's selected tab (`CreativeModeInventoryScreen.selectedTab`) as the tab's id (`minecraft:inventory` for the survival inventory tab, `minecraft:search`, a mod tab's registered id). |
| `creative_search_items` | client | Every stack of the creative search tab, in its order (`CreativeModeTabs.searchTab() .getDisplayItems()`), with the stacks mods add to the tabs and the player's own permissions (`tryRebuildTabContents`). |
| `creative_select_tab` | client | Selects creative tab `tab` of the open creative screen (`CreativeModeInventoryScreen.selectTab`), as a click on it does: |
| `rebuild_creative_tabs` | client | Builds the creative tabs again (`CreativeModeTabs.buildAllTabContents`), so that `build_creative_mode_tab_contents` is asked for its stacks anew, as after a change of the mod's settings. |
| `creative_page` | client | The page of tabs the open creative screen shows, from 0 (Fabric's `FabricCreativeModeInventoryScreen.getCurrentPage`). |
| `creative_page_count` | client | How many pages of tabs the open creative screen has (`getPageCount`): |
| `creative_set_page` | client | Shows page `page` of the open creative screen (`switchToPage`), as its page buttons do: |
| `creative_destroy_slot_hovered` | client | Whether the pointer is over the creative screen's destroy item slot (`CreativeModeInventoryScreen.destroyItemSlot`, the bin at the survival inventory tab's lower right). |
| `frustum_contains_box` | client | Whether the world-space box `min`..`max` (block coordinates, `min` below `max` on each axis) touches the camera's view frustum of the last drawn frame (`Frustum.isVisible(AABB)` on `LevelRenderer.cullingFrustum`, or `cap |
| `set_screen_post_effect` | client | Has the world drawn through the post chain `effect` (`post_effect/<path>.json` of a resource pack, as the server's `ClientboundPostEffects` and a spectated creeper name theirs; `GameRenderer.postEffect` with `effectActiv |
| `screen_post_effect` | client | The chain `set_screen_post_effect` set (`GameRenderer.postEffect`), None when none is set. |
| `set_screen_post_effect_uniforms` | client | Writes the uniform block `block` of the post chains drawn from the next frame on, as a Java mod writes a `PostPass`'s `customUniforms` buffer every frame (Kairos Vibrance's sliders): |
| `set_frame_post_effect` | client | Has every finished frame drawn through the post chain `effect`, the HUD, the screens and the title included, as a mod does that runs one at the end of `GameRenderer.render`; None stops it. |
| `set_frame_post_effect_uniforms` | client | `set_screen_post_effect_uniforms` for the chain of `set_frame_post_effect`: |
| `map_colors` | client | The colour bytes of map `id` as this client has them (`MapItemSavedData.colors`, what `MapRenderer.MapInstance.data` holds): |
| `map_decorations` | client | What map `id` marks as this client has it (`MapItemSavedData.getDecorations`), in drawing order: |
| `advancement_progress` | client | How far the local player is through advancement `id`, as the client knows it (`ClientAdvancements.progress`, from the server's `ClientboundUpdateAdvancements`; the player's own state in single player): |
| `set_crosshair_block` | client | Replaces this client tick's crosshair block (`Minecraft.hitResult`) with one the mod traced itself, as a mod handing `GameRenderer.pick` its own `BlockHitResult` does (a block only the mod knows, such as an overlay drawn |
| `set_crosshair_ray` | client | Replaces the ray that finds what the crosshair is on (`GameRenderer.pick`), for a camera that aims from beside the player: |
| `destroy_delay` | client | `MultiPlayerGameMode.destroyDelay`: |
| `set_destroy_delay` | client | Sets `MultiPlayerGameMode.destroyDelay`, as a mod breaking its own crosshair block from a held attack does: |
| `use_delay` | client | `Minecraft.rightClickDelay`: |
| `set_use_delay` | client | Sets `Minecraft.rightClickDelay`, as a mod that places for the player does after its own placement (Bridging Mod's `delayPostBridging`). |
| `set_use_target_block` | client | Replaces `Minecraft.hitResult` for the use key alone, as a mod's Mixin on `startUseItem` turning a miss into its own block hit does (Bridging Mod's assisted placement): |
| `local_inventory_slot` | client | What slot `slot` of the local player's inventory holds, as this client has it (`Inventory.getItem`): |
| `firework_rocket_angled` | client | Whether the firework rocket `entity` was shot at an angle, from a crossbow or a dispenser (`FireworkRocketEntity.isShotAtAngle`), and so is drawn along its flight; one that flies straight up is not. |
| `horse_variant` | client | The coat of a horse, or the kind of a llama or trader llama (`Horse.getVariant`, `Llama.getVariant`), by its serialized name: |
| `mob_variant` | client | The kind of a mob its server tells every client. |
| `sheep_wool` | client | The dye colour of a sheep's wool, by its name (`light_blue`), and whether it is shorn (`Sheep.getColor`, `Sheep.isSheared`). |
| `main_arm_left` | client | Whether the main arm of a player or a mob is the left one (`LivingEntity.getMainArm`), the window's own player's by its setting. |
| `witch_drinking` | client | Whether a witch drinks a potion (`Witch.isDrinkingPotion`), which is no use of an item: |
| `panda_sneezing` | client | Whether a panda is about to sneeze (`Panda.isSneezing`); None for anything else. |
| `panda_can_act` | client | Whether a panda is free to do something (`Panda.canPerformAction`): |
| `block_state_particle_sprite` | client | The sprite of a state's model that its crumbs are cut from (`BlockStateModelSet.getParticleMaterial`), `minecraft:block/stone`: |
| `camel_dashing` | client | Whether a camel or camel husk dashes (`Camel.isDashing`); None for anything else. |
| `horse_markings` | client | A horse's markings (`Horse.getMarkings`): |
| `drawing_on_screen` | client | Asked from `held_item_draw`: |

## config

| Method | Side | What |
|---|---|---|
| `dist` |  | Physical process, not the logical side of this hook. |
| `game_version` |  | Exact Minecraft version supported by this process. |
| `server_data_version` |  | The engine's `DataVersion` written into level data and chunks. |
| `horizon_version` |  | Horizon version printed in crash reports. |
| `on` | both | Whether the player left mod `mod_id` on in Options > Mods. |
| `setting` | both | A mod's setting `key` (one file per key in `native_data_dir`). |
| `set_setting` | both | Keeps a mod's registered setting `key`. |
| `config_files` | both | The calling mod's own files in the game's `config/` folder, beside `options.txt` (beside `server.properties` on a dedicated server): |
| `save_config` | both | Writes `text` over the file `config` (from `config_loading` or `config_reloading`) was read from, as `ModConfig.save` does after a correction: |
| `data_files` | both | `horizon-mod-data/<mod id>/` in the game folder, never scanned as settings or config. |
| `dimension` | both | The level in place (`minecraft:overworld`), for a hook that isn't told which it runs in. |
| `server_has_time` | both | Whether the server's current tick still has time before the next one is due (`MinecraftServer.haveTime`, NeoForge's `ServerTickEvent.hasTime` and `LevelTickEvent.hasTime`): |
| `instance_dir` | both | The instance (game) folder, which its players share: |
| `game_tests_enabled` |  | Startup opt-in for test-only content. |
| `entity_range_percent` | server | The entity broadcast range the server hosts with, in percent of vanilla's range (`entity-broadcast-range-percentage` of server.properties, `/serversettings`). |
| `tick_stats` | server | The server's tick rate (20 unless `/tick rate` changed it) and the milliseconds its ticks took on average lately, as `/tick query` reports them. |
| `tick_times` | server | The last 100 server ticks' durations in nanoseconds, as `MinecraftServer.getTickTimesNanos` lays them out: |
| `mob_cost_sampling` | server | Times every mob's own tick (its riders inside it) from now on, or no longer, summed by level and mob type for `take_mob_costs`, as a profiler samples them: |
| `take_mob_costs` | server | The mob tick costs sampled since the last call (`mob_cost_sampling`), costliest first; clears them. |
| `count_packets` | server | Counts every player's play packets by id and direction from now on, or no longer, for `player_take_packet_counts`. |
| `server_view_distance` | server | The server's view distance in chunks (`PlayerList.getViewDistance`, `view-distance`): |
| `server_simulation_distance` | server | The server's simulation distance in chunks (`PlayerList.getSimulationDistance`, `simulation-distance`): |
| `server_set_view_distance` | server | Sets the server's view distance live, as `PlayerList.setViewDistance` (and the management protocol's `serversettings/view_distance/set`) do: |
| `server_set_simulation_distance` | server | Sets the server's simulation distance live, as `PlayerList.setSimulationDistance` does: |
| `set_tick_rate` | server | Sets the server's tick rate, as `/tick rate` does (`ServerTickRateManager.setTickRate`): |
| `world_dir` | server | The open world's folder (`world/`, beside its `level.dat`): |
| `log_file` | server | The path of the server log being written now (`logs/latest.log` under the game's home). |
| `world_data_files` | server | `horizon-mod-data/<mod id>/`, copied, backed up and deleted with that save. |
| `world_saved_data_read` | server | The calling mod's saved data file `<world>/data/<name>.dat`, where vanilla's `SavedDataStorage` (Fabric's `PersistentStateManager`) keeps a level's saved data: |
| `world_saved_data_write` | server | Writes `data` as the calling mod's `<world>/data/<name>.dat` at the call, as vanilla saves a `SavedData`: |
| `world_saved_data_write_raw` | server | Writes `root` as the whole gzipped NBT root of the calling mod's `<world>/data/<name>.dat`, as a Fabric or NeoForge mod writing its own file with `NbtIo.writeCompressed` does: |
| `game_rules` | server | Every current rule in the one server-wide store, by namespaced id. |
| `game_rule` | server | Read the server-wide rule from the first server hook onward. |
| `game_rule_default` | server | The default value of rule `id` in the server-wide store (`GameRule.getDefault`), the value the rule has before `/gamerule` or a mod changes it. |
| `reload_resources` | server | The retained server reload listeners of the last successful reload. |
| `translate` | server | The language template the server has for a translation key (`Language.getOrDefault`'s lookup), with its `%s` and `%1$s` placeholders left in: |
| `translate` | client | The selected language's text for a translation key (`Component.translatable`'s lookup), `None` when no language layer defines it. |
| `setting_bool` | client | The calling mod's toggle `key` (`Registrar::register_setting`): |
| `setting_choice` | client | The index of the option the player picked for the calling mod's choice `key`, else its default. |
| `setting_f64` | client | The calling mod's range `key`: |
| `setting_color` | client | The calling mod's colour `key`, `0xRRGGBB`: |
| `official_extra_settings` | client | The calling mod's old settings from `horizon-extras.txt`, when it is the official mod that took over a built-in extra (`fps_overlay`, `keystrokes`, `minimap`, `zoom`): |

## displays

| Method | Side | What |
|---|---|---|
| `display` | server | Narrows an entity to a display, or None for another kind, a stale handle or a client. |
| `display_set_transformation` | server | Sets the transformation. |
| `display_set_billboard` | server | `Display.setBillboardConstraints`. |
| `display_set_brightness` | server | `Display.setBrightnessOverride`; None clears the override. |
| `display_set_view_range` | server | `Display.setViewRange`. |
| `display_set_shadow_radius` | server | `Display.setShadowRadius`. |
| `display_set_shadow_strength` | server | `Display.setShadowStrength`. |
| `display_set_width` | server | `Display.setWidth`. False for a value that isn't finite. |
| `display_set_height` | server | `Display.setHeight`. False for a value that isn't finite. |
| `display_set_glow_color_override` | server | `Display.setGlowColorOverride`. |
| `display_set_interpolation_duration` | server | `Display.setTransformationInterpolationDuration`. |
| `display_set_start_interpolation` | server | `Display.setTransformationInterpolationDelay`. |
| `display_set_teleport_duration` | server | `Display.setPosRotInterpolationDuration`, kept from 0 to 59 as vanilla's load keeps it. |
| `display_set_text` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `display_set_line_width` | server | `TextDisplay.setLineWidth`; false for another kind of display. |
| `display_set_background` | server | `TextDisplay.setBackgroundColor`; false for another kind of display. |
| `display_set_text_opacity` | server | `TextDisplay.setTextOpacity`; false for another kind of display. |
| `display_set_text_shadow` | server | Sets the shadow flag; false for another kind of display. |
| `display_set_see_through` | server | Sets the see-through flag; false for another kind of display. |
| `display_set_default_background` | server | Sets the default-background flag; false for another kind of display. |
| `display_set_alignment` | server | Sets the alignment; false for another kind of display. |
| `display_set_block_state` | server | `BlockDisplay.setBlockState`; false for another kind of display or an unknown state. |
| `display_set_item` | server | `ItemDisplay.setItemStack`; None empties it. |
| `display_set_item_context` | server | `ItemDisplay.setItemTransform`; false for another kind of display. |

## draw

| Method | Side | What |
|---|---|---|
| `fluid_name` | client | Fluid `fluid`'s name as the lang names it (`fluid_type.<mod>.<name>`, vanilla's by its block), else its path in words. |
| `bake_layer` | client | Entity model layer `layer` baked into its `ModelPart` tree, each part at its pose, as `EntityModelSet.bakeLayer` bakes it: |
| `local_player_arm_skin` | client | The local player's first-person arm appearance: |
| `size` |  | The GUI's size in GUI pixels, width then height. |
| `item_model` |  | Item `item`'s icon drawn with model `model` (`minecraft:paper` as `mymod:wheel_icon`, an `item_model` of a content mod's), as `native_item` draws one; false for an unknown item. |
| `quad` |  | A quad of corners `points` (in order round it) in GUI pixels, `argb`: |
| `fill` |  | A rectangle in GUI pixels, `argb` (0x78000000 is the extras' box). |
| `fill_gradient` |  | `GuiGraphics.fillGradient`: |
| `sprite` |  | Part `src` (`[x, y, w, h]` in the sprite's own pixels) of sprite `name` (vanilla's `gui/...`, or a content mod's GUI texture `mymod:gui/...`), drawn stretched into `dst` (`[x, y, w, h]` in GUI pixels), every texel multip |
| `item` |  | Item `item`'s icon (`mymod:machine`) with its top left at `at`, `size` GUI pixels square (16 in a slot); false for an unknown item. |
| `texture` |  | `GuiGraphics.blit(RenderPipelines.GUI_TEXTURED, id, ...)` of a whole texture, not a GUI atlas sprite: |
| `text` |  | A line of text at `(x, y)` in GUI pixels, in `argb` as vanilla's `GuiGraphics` takes it (`0xFFFFFFFF` is opaque white). |
| `item_stack` |  | Stack drawing does not enforce resident count or damage maxima. |
| `gui_paint` |  | Paint GUI extraction calls through this window's atlas, including player faces. |
| `gui_nine_slice` |  | Vanilla's nine-slice widget rendering. |
| `gui_tooltip` |  | A vanilla tooltip at the cursor, in GUI pixels. |
| `text_width` |  | The width of `text` in GUI pixels, as `native_text` draws it on `draw` (`Font.width`). |
| `fluid` |  | Fluid `fluid` (`minecraft:water`, `mymod:oil`) drawn as a square with its top left at `at`, `size` GUI pixels wide (16 in a slot): |
| `draw_scene` |  | Draws `blocks`, a scene of block states at positions of its own (not the world's), into the box `rect` (x0, y0, x1, y1, GUI pixels) of a screen's `batch`, seen as `view` says: |
| `draw_scene_with_overlays` |  | Draws the same scene as [`draw_scene`](Self::draw_scene), then draws `overlays` in the order given, with the same view and clip. |
| `draw_scene_with_quads` |  | Draw a [`Scene`] with additional textured faces in its own coordinates. |
| `draw_scene_with_sections` |  | Draw one scene, with rigid poses on selected ranges of its blocks. |
| `push_clip` |  | `GuiGraphics.enableScissor`: |
| `pop_clip` |  | `GuiGraphics.disableScissor`: |
| `entity` |  | Draws living entity `entity` standing in `view.rect`, `view.size` GUI pixels a block, turned as `view.look` says: |
| `picture_in_picture` |  | Draws a picture-in-picture `element` (NeoForge's `RegisterPictureInPictureRenderersEvent`, vanilla's `PictureInPictureRenderer`) in `rect` (x0, y0, x1, y1, GUI pixels): |
| `draw_menu_background` |  | `Screen.extractMenuBackground`: |
| `blur_behind` |  | `GuiGraphics.blurBeforeThisStratum` (`Screen.extractBlurredBackground`): |
| `tiled_sprite` |  | Repeats sprite `sprite` across `rect` (`[x, y, w, h]` in GUI pixels) with each tile sized `size` GUI pixels square, tinted by `argb`. |
| `gui_draw_item_with` |  | Draw an item stack with custom count/decoration text (or None) at `at` in GUI units. |
| `widget_button` |  | A button as the game's screens draw one (`AbstractButton`): |
| `widget_checkbox` |  | A tick box with its label, as the game's screens draw one (`Checkbox`): |
| `widget_slider` |  | A slider as the game's screens draw one (`AbstractSliderButton`): |
| `widget_text_field` |  | A text field as the game's screens draw one (`EditBox`): |
| `set_widget_alpha` |  | `AbstractWidget.alpha` for the widgets that follow: |
| `text_scrolling` |  | `AbstractWidget.renderScrollingString`: |
| `input_glyph` |  | Draw a [`InputGlyph`] at the top-left of its layout box, using its stock artwork or key label. |
| `push_translation` |  | Save the current GUI translation. |
| `translate` |  | Add `by` in GUI pixels to the translation for subsequent draws. |
| `translation` |  | The current GUI translation in pixels. |
| `pop_translation` |  | Restore the last saved translation. |
| `game_time_delta_ticks` |  | The frame's gameplay-time advance in ticks (`DeltaTracker.getGameTimeDeltaTicks`), not the partial tick or the wall-clock GUI easing delta. |
| `hotbar_origin` |  | The stock HUD hotbar panel's top-left in absolute GUI pixels. |
| `gui_draw_item_decorations_with` |  | Draw only the normal bar, cooldown shade and count for a non-empty stack at `at` (its icon's top-left in GUI pixels). |
| `pipeline_vertices` |  | Draw `vertices` with the mod pipeline `pipeline`, atomically, as a GUI element of its own (vanilla's `GuiGraphics` with a `RenderPipeline`): |
| `request_cursor` |  | `GuiGraphicsExtractor.requestCursor`: |
| `text_highlight` |  | `GuiGraphicsExtractor.textHighlight` over `rect` (`[x, y, w, h]` in GUI pixels), the selection of a text box: |
| `push` |  | `PoseStack.pushPose`: |
| `pop` |  | `PoseStack.popPose`; the block's own pose is never popped. |
| `translate` |  | Moves what is drawn next by `by`, in blocks. |
| `rotate_about` |  | Turns what is drawn next by `degrees` about `axis` (counterclockwise seen from the axis' positive end, as `Axis.rotationDegrees`) through `pivot`, in blocks from the pose's origin: |
| `scale` |  | Scales what is drawn next by `by` about the pose's origin. |
| `keep` |  | Keeps what this call drew, with neither `block_entity_submit` nor `block_entity_render_bounding_box` called until its state, block entity, light or resource packs change. |
| `partial` |  | The frame's partial tick, 0 to 1 (`BlockEntityRenderState`). |
| `render_data` |  | `getRenderData` on the entity or mod block entity being drawn: |
| `level_render_data` |  | `getRenderData` on the level's render state: |
| `game_time` |  | The level's game time, or the scene's tick for a ticking scene block entity. |
| `animation_time` |  | The frame on this client's animation clock, in ticks with the partial tick: |
| `light` |  | The light the helpers draw with: |
| `set_light` |  | Lights what is drawn next with `light` (as `native_draw_light` reads it). |
| `set_glint` |  | What is drawn next shows the enchanted armour glint, as an enchanted piece of armour does (`RenderTypes.armorCutoutNoCullGlint`: |
| `quad` |  | Draws a quad with `corners` in blocks under `draw`'s pose, in a model face's order (top left, bottom left, bottom right, top right as seen from its front), textured with the `uv` rectangle (u0, v0, u1, v1 in texels of 16 |
| `cube` |  | Draws a box from `from` to `to` (texels of 16 per block, as a block model's element) under `draw`'s pose, with the faces given, by `Direction` (down, up, north, south, west, east), baked as a model element's are (`FaceBa |
| `block` |  | Draws block `block`'s model (`mymod:cog`, any block with a model) in the state with `properties` (`[("axis", "x")]`, the rest default) under `draw`'s pose, as vanilla's `submitBlockModel` draws a block in an entity's pla |
| `breaking_block` |  | Draws block `block`'s model as [`Self::block`] does, then the block-breaking crack over it at `stage` (0 to 9, `block/destroy_stage_<stage>`), as vanilla's `SubmitNodeCollector.submitBreakingBlockModel` (Fabric's) does: |
| `item` |  | Draws `stack` under `draw`'s pose as an item is drawn in the world (`ItemModelResolver.updateForTopItem` and `ItemStackRenderState.submit`), centred on the pose's origin, in its model's `display` transform: |
| `spin` |  | What is drawn next turns by itself: |
| `still` |  | What is drawn next stands still again, after `spin`. |
| `model` |  | Draws the resolved standalone model under `draw`'s pose: |
| `terrain_model` |  | Draws the resolved standalone model under `draw`'s pose, as [`Self::model`] places it, with the terrain's own materials: |
| `text` |  | Draws `text` under `draw`'s pose as vanilla's `Font.drawInBatch` draws a component in the world (a sign's line, a text display's): |
| `text_width` |  | The width of `text` in font pixels, as `text` draws it, styles included (`Font.width`), to lay a line out before drawing it. |
| `model_part` |  | Draws model part `part` and the parts under it under `draw`'s pose, as vanilla's `ModelPart.render` does: |
| `fluid_box` |  | Draws `stack` as a still fluid filling `bounds` (`[x0, y0, z0, x1, y1, z1]` in blocks under `draw`'s pose), as a tank's contents: |
| `fluid_box_sprite` |  | Draws a still fluid box of any fluid: |
| `item_bounds` |  | `ItemStackRenderState.getModelBoundingBox` of `stack` as [`item`](Self::item) would draw it in `display` (no owner, seed 0): |
| `item_held` |  | Draws `stack` as [`item`](Self::item) does, as `holder` holds it (`ItemModelResolver.updateForLiving`): |
| `item_quads` |  | The quads [`item`](Self::item) (no owner, seed 0), or [`item_held`](Self::item_held) with a `holder`, would draw `stack` with, in their order: |
| `item_quad` |  | Draws one item quad under `draw`'s pose as an item's own quads draw: |
| `sprite_quad` |  | Draws a quad of any texture the packs have (`particle/flame`, `mymod:particle/glow`, `item/apple`; up to 1024x512, an animated one playing) with `corners` and `uv` as [`quad`](Self::quad) takes them, times `argb` (`0xAAR |
| `text_on` |  | [`text`](Self::text) without an outline, over a box of the `0xAARRGGBB` `background` (`Font.drawInBatch`'s `backgroundColor`; a name tag's is `0x3F000000`): |
| `to_model` |  | Moves the pose to where vanilla's `RenderLayer.submit` finds it, in a living entity's own draw (an entity layer, `render_living_post`, `render_player_post`): |
| `smooth_quad` |  | [`quad`](Self::quad) for a bent surface, blended (`RenderTypes.entityTranslucent`): |
| `mul_pose` |  | Moves what is drawn next by `matrix`, a row-major 3x4 one in blocks (`PoseStack.mulPose`): |
| `block_state` |  | Draws `state` whole, as `BlockRenderDispatcher.renderSingleBlock` does: |
| `quad` |  | A quad of corners `corners` in solid `argb`. |
| `sprite` |  | A quad of corners `corners` showing sprite `name` of the game's 2D atlas (`block/fire_1`, `misc/underwater`), with `uv` the texture coordinates of each corner in sprite units (0 to 1 is the sprite once; beyond that it re |
| `draw_instance_group` |  | Draw a retained group once per view, with per-view culling and the batch route rules. |
| `lines` |  | Submit unlit ARGB world lines atomically. |
| `quads` |  | Submit unlit, alpha-blended world quads atomically, using the white atlas texel. |
| `beam` |  | Submit a beacon's beam atomically, textured and scrolling as a beacon's at this view's game time, alpha-blended without writing depth. |
| `text` |  | Submit a line of text atomically, facing the camera as a name tag does, in the game's font, alpha-blended without writing depth. |
| `pipeline_quads` |  | Submit world quads drawn by the mod pipeline `pipeline`, atomically: |
| `usage` |  | Queued counts and fixed capacities, shared by both depth modes and all listeners. |
| `draw_model_instances` |  | Draw every copy in `instances` of the resolved `model`. |
| `draw_item` |  | Draw `stack` as an item is drawn in the world (`BlockEntityDrawContext::item`) under `transform` (row-major 3x4, in this context's coordinates; in a `render_picture_in_picture` call, GUI pixels around the rectangle's cen |
| `draw_block` |  | Draw block `block`'s model in the state with `properties` under `transform` (`BlockEntityDrawContext::block`). |
| `draw_sprite` |  | Draw a quad textured with the `uv` rectangle (u0, v0, u1, v1, texels of 16 per side) of the atlas sprite `sprite` (`block/stone`, `item/diamond`, `mymod:block/casing`) times the 0xRRGGBB `tint`, its `corners` under `tran |
| `draw_text` |  | Draw `text` in the game's font with its styles in the transform's x-y plane, one unit a font pixel, y down, its left end at the origin (`BlockEntityDrawContext::text`); the 0xRRGGBB `color` colours unstyled spans, and `o |
| `draw_entity` |  | Draw a living entity as `DrawContext::entity` does (its type's renderer or a mod's, with layers), standing in `view.rect` in this context's x-y coordinates, `view.size` units a block, turned as `view.look` says, lit by t |
| `draw_block_entity` |  | Draw at `pos`, lit by the level there, what the block-entity renderer of a block in `state` draws of one just placed (`BlockEntityRenderDispatcher.submit` of an entity the level does not hold): |
| `draw_model_lit` |  | Draw one copy of the resolved `model` in the world, writing depth, as a block that moves is drawn: |
| `draw_item_lit` |  | Draw `stack` in the world as a dropped or framed item is: |
| `draw_sprite_lit` |  | Draw a quad of [`Self::draw_sprite`] in the world as an entity's model is: |
| `quads_lit` |  | [`Self::quads`] at `light`: |
| `text_lit` |  | [`Self::text`] at `light`, as [`Self::quads_lit`] lights quads: |
| `textured_quads` |  | Draw world quads textured with `texture`, the id of a dynamic texture (`create_dynamic_texture`) or a sprite `DrawContext::sprite` takes: |
| `draw_block_lit` |  | [`Self::draw_model_lit`] of the model a block in `state` rests with at `pos`: |
| `pipeline_quads_with` |  | [`Self::pipeline_quads`] with values of the mod's own for the shader, which reads them as `pipeline_params[i]`: |
| `pipeline_quads_textured` |  | [`Self::pipeline_quads_with`] of a pipeline declared with a texture ([`crate::RenderPipeline::textured`]) that samples `texture` in its place, named as in [`Self::textured_quads`]: |

## effects

| Method | Side | What |
|---|---|---|
| `muffle_sounds` |  | Muffles the game's sounds for a while, as ears ringing after a close blast hear them: |
| `set_reverb` | client | Puts one reverb on the sound output (OpenAL's one EAX reverb slot that every source sends to), or takes it away with `None`: |
| `flame_particle` | client | A small local vanilla particle; caller should rate-limit emission. |
| `set_lid_open` | client | Opens or closes the lid of the chest at `pos` as this player sees it (`ChestLidController.shouldBeOpen`: |
| `play_local_sound` | client | Plays `sound` for this player only (`SoundPlay`'s event: |
| `play_local_pcm` | client | Plays the mod's own samples for this player only, as `play_local_sound` plays a sound event: |
| `play_local_stream` | client | Plays audio the mod makes or decodes as it goes, for this player only (Fabric's `FabricSoundInstance.getAudioStream`): |
| `sound_source_pause` | client | Pauses every sound of `source` (`paused` true) or carries them on (false), as the pause menu pauses the world's sounds (`SoundEngine.pauseAllExcept`) but for one source and until it is carried on: |
| `sound_source_stop` | client | Stops every sound of `source` playing, a paused one too, as a stop-sound packet naming only the source does (`SoundEngine.stop(null, source)`, `/stopsound @s <source>`); a sound still waiting out a delay isn't playing ye |
| `particle_count` | client | The particles alive in the client's level (`ParticleEngine.countParticles`): |
| `clear_particles` | client | `ParticleEngine.clearParticles`: |
| `add_particle` | client | ClientLevel.addParticle: |
| `add_particle_with` | client | `ClientLevel.addParticle(options, overrideLimiter, alwaysShow, x, y, z, ...)`: |
| `set_particle_distance` | client | How far from the camera the game still makes a particle, the 32 blocks of `LevelRenderer.addParticleInternal`, for the game's own and the mods'; None takes the 32 back. |
| `create_fireworks` | client | `ClientLevel.createFireworks`: |
| `sound_events` |  | Every sound event the client's resources have (`SoundManager.getAvailableSounds`). |
| `audio_devices` | client | The output devices sound can play on (`SoundEngine.getAvailableSoundDevices`). |
| `audio_device` | client | The output device the options ask for (`Options.soundDevice`). |
| `set_dynamic_lights` | client | Sets the lights this mod shows that are no block's, in place of the ones it set last: |
| `block_shows_beam` | client | Whether the block at `pos` of the level this client shows draws a beam now: |

## entities

| Method | Side | What |
|---|---|---|
| `entity` | both | The entity `id` (the id events carry) as a handle for the `entity_*` methods: |
| `entity_residency` | both | Where the entity `entity` names is now, as its Part state (`EntityPartState`) checks it: |
| `level` | both | The level `dimension` (`minecraft:the_nether`) as a handle: |
| `entity_is_valid` | server | Whether the entity is still in the world and not removed (`Entity.isValid`): |
| `entity_type_exists` | both | Whether `id` names an entity type in the game's registry (`EntityType.byString` finds it), such as `minecraft:zombie` or a mod's type. |
| `entity_type_is_enemy` | both | Whether the entities of type `id` are `Enemy`s (`instanceof Enemy`), which a type's class decides, not its category: |
| `entity_type_is_animal` | both | Whether the entities of type `id` are `Animal`s (`instanceof Animal`): |
| `entity_type_category` | both | The spawning category of entity type `id` (`EntityType.getCategory`), by registry key, with no entity needed: |
| `entity_by_uuid` | server | Finds a loaded entity by UUID in the server level in place for this hook. |
| `summon` | server | Spawns an entity of `kind` (`minecraft:item_display`) at `pos` in the level in place, `dimension`, from `nbt` (its compound, as `/summon <kind> <pos> <nbt>` takes it; passengers included): |
| `set_experience_orb` | server | Writes the experience orb `id`'s `value` (the points a pickup gives), `count` (orbs merged into it, each worth `value`) and `age` (ticks lived; an orb despawns at 6000); a `None` is left as it is. |
| `experience_orbs` | server | The experience orbs of the server level `dimension` whose box meets the box `min`..`max`, in the level's order: |
| `spawn_falling_block` | server | Throws a falling block of `state` from `pos` (its bottom centre) at `velocity` (blocks a tick) in the level in place, `dimension`: |
| `entity_refresh_dimensions` | server | Works the entity's size out again (`Entity.refreshDimensions`): |
| `entity_nbt` | server | The entity's data as `/data get entity` shows it (`Entity.saveWithoutId`): |
| `entity_merge_nbt` | server | Merges `nbt` into the entity's data and loads the entity from it, as `/data merge entity` does (`EntityDataAccessor.setData`): |
| `entity_set_saved` | server | Keeps the entity out of the level's saves (`saved` false) or puts it back in (true, what every entity starts as): |
| `entity_add_tag` | server | Adds tag `tag` (`Entity.addTag`): |
| `entity_remove_tag` | server | Removes tag `tag` (`Entity.removeTag`): |
| `entity_set_custom_name` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `entity_set_custom_name_visible` | server | Shows the entity's name at any distance, or only when looked at (`Entity.setCustomNameVisible`): |
| `entity_set_visible_to` | server | Hides the entity from one viewer's client, or shows it again (Paper's `Player.hideEntity` and `showEntity`): |
| `entity_visible_to` | server | Whether `entity_set_visible_to` left the entity visible to that viewer (Paper's `Player.canSee(Entity)`): |
| `entity_reset_fall_distance` | server | `Entity.resetFallDistance`: |
| `entity_set_swimming` | server | Sets whether a player is swimming (`Entity.setSwimming`), the flag the next water update reads: |
| `entity_set_fall_distance` |  | Sets the blocks the entity has fallen (`Entity.fallDistance`), as Paper's `Entity#setFallDistance` does: |
| `entity_uuid` | server | The entity's UUID (`Entity.getUUID`), the one it is saved with; an entity that has none yet gets it now, as a new vanilla entity does. |
| `entity_set_invulnerable` | server | `Entity.setInvulnerable`: |
| `entity_set_damage_cooldown_time` | server | Sets `LivingEntity.damageCooldownTime`, as mods do to let rapid hits through (0). |
| `entity_set_invulnerable_time` | server | `Entity.setInvulnerableTime`: |
| `entity_hurt` |  | `Entity.hurtServer(level, source, amount)` of `amount` from a source of `damage_type` (`minecraft:generic`'s shape), `direct` the entity that dealt it (a shot arrow) and `causing` the one responsible for it (its shooter): |
| `entity_set_velocity` | server | Sets the entity's velocity (`Entity.setDeltaMovement`); clients see it as they see the entity move. |
| `entity_teleport_to` | server | Moves the entity to `pos` in its level (`Entity.teleportTo`), as `/tp` does: |
| `entity_teleport_to_level` | server | Sends the entity to `pos` in the level `dimension` (`minecraft:the_nether`, or a level a mod registered), as `Entity.teleport` does with a portal's transition: |
| `entity_run_command` | server | Runs the command `line` (a leading slash allowed) with the entity as its source, as vanilla runs a portal's or a sign's command: |
| `entity_run_command_with_output` | server | Runs the command exactly as `EntityRef::run_command` does, at the supplied `level`, returning whether it ran and the success and failure lines its source received, in order, as plain text. |
| `entity_set_rotation` | server | Turns the entity to `yaw` and `pitch` in degrees (`Entity.setYRot`, `setXRot`): |
| `entity_set_head_yaw` | server | Turns a mob's head to `yaw` (`Entity.setYHeadRot`); its body follows as its AI turns it. |
| `entity_push` | server | Adds `delta` to the entity's velocity (`Entity.push`, `addDeltaMovement`). |
| `entity_move_by` | server | Moves the entity by `delta` as `Entity.move(MoverType.SELF, delta)` does, for any entity the game simulates and for players on the server: |
| `entity_set_on_ground` | server | Sets the entity's ground flag (`Entity.setOnGround`) for the kinds that keep one and for players on the server. |
| `entity_set_collision_exclusions` | server | Sets the player's collision exclusions, boxes of its own level (`[min_x, min_y, min_z, max_x, max_y, max_z]`) in which that level's blocks don't stop it: |
| `entity_discard` | server | Removes the entity with no death and no loot (`Entity.discard`): |
| `entity_remove` | server | Removes the entity for `reason` (`Entity.remove`): |
| `entity_spawn_at_location` | server | Drops `stack` at the entity's feet, `y_offset` above (`Entity.spawnAtLocation`), or 0.15 out along a frame or painting's horizontal facing (`HangingEntity.spawnAtLocation`), moving as a new item does, with the default pi |
| `entity_capture_drops` | server | Starts capturing the drops of `entity` (NeoForge's `IEntityExtension.captureDrops` with a collection): |
| `entity_take_captured_drops` | server | Stops capturing the drops of `entity` and returns what it captured since `entity_capture_drops`, in order (`IEntityExtension.captureDrops()` returning the collection). |
| `entity_start_riding` | server | Attempts to board a vehicle through the shared server mount path. |
| `entity_stop_riding` | server | Gets the entity off its vehicle (`Entity.stopRiding`), where the vehicle lets it out, as `/ride ... |
| `entity_eject_passengers` | server | Gets every passenger off the entity (`Entity.ejectPassengers`), last first as vanilla walks the list, so `mob_ride` hears them in its order. |
| `entity_leash_to` | server | Gives the holder the mob's or boat's lead (`Leashable.setLeashedTo`): |
| `entity_leash_to_knot` | server | Ties the mob's or boat's lead to the fence at `pos`, as `entity_leash_to` does to an entity; the knot is there while a lead hangs on it. |
| `entity_detach_leash` | server | Takes the lead off a mob or boat: |
| `entity_play_sound` | server | `Entity.playSound(sound, volume, pitch)`: |
| `entity_game_event` | server | `Entity.gameEvent(event)`: |
| `entity_broadcast_event` | server | `Level.broadcastEntityEvent(entity, id)`: |
| `entity_set_remaining_fire_ticks` | server | Sets the remaining fire ticks (`Entity.setRemainingFireTicks`). |
| `entity_clear_fire` | server | Clears positive fire ticks while retaining fire immunity (`Entity.clearFire`). |
| `entity_extinguish_fire` | server | `Entity.extinguishFire`: |
| `entity_set_air_supply` | server | Sets the entity's air (`Entity.setAirSupply`). |
| `entity_set_silent` | server | Silences the mob or lets it make sounds again (`Entity.setSilent`). |
| `entity_set_glowing` | server | Sets the mob's persistent glowing tag (`Entity.setGlowingTag`). |
| `entity_detonate` | server | Explodes an entity now, as its own explosion would: |
| `entity_set_fuse` |  | Sets the fuse of a primed TNT: |
| `entity_set_hanging_direction` | server | Turns a painting, item frame or glow item frame in place to face `direction` (`HangingEntity.setDirection`, `ItemFrame.setDirection`): |
| `entity_set_item_frame_rotation` | server | Turns the item in an item frame or glow item frame (`ItemFrame.setRotation`): |
| `entity_set_painting_variant` | server | Changes a painting's variant in place (`Painting.setVariant`): |
| `entity_set_boarding_cooldown` | server | Sets `Entity.boardingCooldown` (see `entity_boarding_cooldown`) of a mob, which ticks down by one each tick; a negative count is 0. |
| `entity_set_no_gravity` | server | Sets the mob's no-gravity flag (`Entity.setNoGravity`). |
| `entity_set_no_physics` | server | Sets the entity's no-physics flag (`Entity.noPhysics`), the value `entity_no_physics` reads: |
| `entity_set_ticks_frozen` | server | Sets the entity's frozen ticks (`Entity.setTicksFrozen`). |
| `entity_set_portal_cooldown` | server | Sets the entity's portal cooldown (`Entity.setPortalCooldown`), the value `entity_portal_cooldown` reads, where that read keeps it: |
| `entity_set_invisible` | server | Sets the entity's shared invisibility flag (`Entity.setInvisible`). |
| `entity_play_bound_sound` | server | `Level.playSound(null, entity, sound, source, volume, pitch)`: |
| `entity_sprint_particles` | client | Spawn sprint particles when called explicitly by a client mod. |

## export

| Method | Side | What |
|---|---|---|
| `export_status` | client | The active mod-started export, or the most recent mod-started result if one has ended. |
| `start_export` | client | Reserves the output directory and queues a fixed-clock capture on an offscreen client. |
| `stop_export` | client | Requests a graceful stop of the active mod export. |

## fluids

| Method | Side | What |
|---|---|---|
| `cauldron_content_for_block` | both | Contents registered for `block`, or none if absent or no table has been built. |
| `cauldron_content_for_fluid` | both | Contents registered for `fluid`, or none if absent or no table has been built. |
| `cauldron_level` | both | Current level of `state`, or none without registered contents or a built table. |

## fluids_energy

| Method | Side | What |
|---|---|---|
| `energy_insert` | server | `SimpleEnergyHandler.insert`: |
| `energy_extract` | server | `SimpleEnergyHandler.extract`: |
| `fluid_tank_insert` | server | Puts as much of `fluid` as tank `tank` of those `at`'s side reaches takes: |
| `fluid_tank_extract` | server | Takes up to `max` out of tank `tank` of those `at`'s side reaches: |
| `level_pickup_fluid` | server | `BucketPickup.pickupBlock` for a mod's fluid container (NeoForge's `FluidUtil.tryPickupFluid`): |
| `level_place_fluid` | server | `BucketItem.emptyContents` of a bucket of `fluid` for a mod's fluid container (NeoForge's `FluidUtil.tryPlaceFluid`), with no hit result: |
| `level_play_fluid_effects` | server | The bucket's sound and game event for `fluid` at the centre of `pos` in the level in place, as `FluidUtil.triggerSoundAndGameEvent` plays them (`pickup`: |

## hud_layers

| Method | Side | What |
|---|---|---|
| `hud_layer_bounds` | client | Where HUD layer `layer` drew in the last frame, for a widget that keeps clear of it: |

## item_entities

| Method | Side | What |
|---|---|---|
| `item_entity` | both | Narrows an entity to a dropped item, or None for another kind, a stale handle, a client, or an item temporarily taken out for ticking. |
| `item_entity_set_stack` | server | Writes a nonempty complete stack using `ItemEntity.setItem`. |
| `item_entity_set_pickup_delay` | server | `ItemEntity.setPickUpDelay`. |
| `item_entity_set_default_pickup_delay` | server | `ItemEntity.setDefaultPickUpDelay`: |
| `item_entity_set_no_pickup_delay` | server | `ItemEntity.setNoPickUpDelay`. |
| `item_entity_set_never_pickup` | server | `ItemEntity.setNeverPickUp`: |
| `item_entity_set_target` | server | `ItemEntity.setTarget`; None allows any player to pick it up. |

## item_particles

| Method | Side | What |
|---|---|---|
| `item_particle_options` |  | Resolve vanilla's `ItemParticleOption` for this stack using the ground display context and seed 0, exactly like the game's eating particles. |

## items

| Method | Side | What |
|---|---|---|
| `max_stack_size` | both | The most of the item `item` one slot holds (`Item.getDefaultMaxStackSize`), or `None` for an unknown item: |
| `max_damage` | both | Default durability of the resolved item, or none if its metadata is unavailable. |
| `stack_max_stack_size` | both | `ItemStack.getMaxStackSize`: |
| `stack_max_damage` | both | `ItemStack.getMaxDamage`: |
| `item_key` | both | Resolve an item once at load, including vanilla items, to its process-local identity. |
| `item_default_component` | both | Item `item`'s default value of component `component`, in its prototype (`Item.components().get`): |
| `item_burn_time` | both | Item `item`'s cooking-fuel burn time in ticks (`FuelValues.burnDuration` of its `cooking_fuel` component, the data pack's context int provider resolved), None where it is no fuel. |
| `item_compost_chance` | both | Item `item`'s chance to raise a composter's level (its `compostable` component's layers provider resolved), None where it is not compostable. |
| `enchantments_compatible` | both | Whether enchantments `a` and `b` may share an item (`Enchantment.areCompatible`), by the world's enchantment definitions. |
| `item_can_be_enchanted_with` | both | Fabric's `FabricItemStack.canBeEnchantedWith`: |
| `entity_type_in_tag` | both | `EntityType.is(TagKey)`: |
| `flower_pot_potted_block` | both | `FlowerPotBlock.POTTED_BY_CONTENT`: |
| `spawn_egg_for` | both | `SpawnEggItem.byId`: the spawn egg item of entity type `entity`: |
| `bucket_entity_type` | both | `MobBucketItem.type`: |
| `item_bucket_fluid` | both | `BucketItem.content` (`BucketItem.getContent`; Fabric mods read the field through an accessor): |
| `item_from_snbt` | both | The stack an SNBT item compound stands for, read as `ItemStack.CODEC` reads a saved item: |
| `creative_tabs` | server | The tabs of the creative inventory that list items, in order, with vanilla's stacks and those of the content mods' tabs (`CreativeModeTabs.tabs()` after `buildAllTabContents`); `operator` asks for the operator items too |
| `dispense_default` | server | Drop one item as DefaultDispenseItemBehavior does. |
| `scratch_stack` | server | Holds `stack` outside the world, in the open transaction `tx` (`ItemAccess.forStack`): |
| `scratch_take` | server | Takes the stack out of scratch place `place`, in `tx`, ending the place: |
| `crossbow_power_for_time` | server | `CrossbowItem.getPowerForTime(useTicks, stack, user)`, the pull curve a crossbow's animation reads: |
| `stack_hurt_and_break` | server | `ItemStack.hurtAndBreak(amount, owner)` for a stack nobody is holding in a slot, such as a machine's tool: |
| `scratch_slots` | server | Holds `stack` outside the world in a two-slot copy whose item may change, in the open transaction `tx`: |
| `scratch_take_slots` | server | Takes both slots out of two-slot place `place`, in `tx`, ending the place: |
| `dispense_with_remainder` | server | `DefaultDispenseItemBehavior.consumeWithRemainder`: |
| `give` | client | Creative mode only: gives the player `count` of `item` (`minecraft:diamond`) as taking it from the creative inventory does (`ServerboundSetCreativeModeSlot`): |
| `hover_name` | client | `ItemStack.getHoverName()` as plain text: |
| `hover_name_text` | client | `ItemStack.getStyledHoverName()`, the first line of the tooltip and the name over the hotbar: |
| `enchantments` | client | Registered enchantments, in registry order. |
| `enchantment_min_cost` | client | `Enchantment.getMinCost(level)`: |
| `enchantment_supports` | client | Whether enchantment `id` can go on `item` (`Enchantment.isSupportedItem`). |
| `container_set_stack_limit` | server |  |
| `item_resource_enchant_randomly` | server |  |
| `container_insert` | server | Puts up to `amount` of `resource` into slot `slot` of those `at`'s side reaches, as a hopper would (`canPlaceItem`, the slot's limit, the same item and components), in transaction `tx`; what didn't fit. |
| `container_extract` | server | Takes up to `max` out of slot `slot` of those `at`'s side reaches, in transaction `tx`; through a side, only what that side may take (`canTakeItemThroughFace`). |
| `container_insert_kind` | server | Puts up to `amount` of `resource` into the slots `at`'s side reaches, as hoppers fill them, the slots holding it first and then the empty ones, in transaction `tx`, in one pass: |
| `container_extract_kind` | server | Takes up to `amount` of `resource` out of the slots `at`'s side reaches and may take from, in transaction `tx`, in one pass: |
| `game_stack` | server | The stack at a player's or an item entity's place; none for an empty one, a player who isn't here or is dead, an item entity not in the level in place, any other place (`ItemPlace::stack` reads those), and on a client. |
| `game_insert` | server | `ItemAccess.insert` at a player's place, an item entity's or an entity's slot: |
| `game_extract` | server | `ItemAccess.extract` at those places: |
| `game_edit` | server | Update the live stack at a worn or held place (`Equipment`, `PlayerHand`, `PlayerSlot`) in place to `resource`'s components (keeping its item and count), without re-equipping it or replaying equip sounds, game events or |
| `drop_at` | server | Drops `stack` at the middle of the block at `pos`, as a block entity's handler gives up what it can't put back. |

## keys

| Method | Side | What |
|---|---|---|
| `biome_key` | server | before world data is installed, or for an unknown id. |
| `game_event_key` | both |  |
| `block_key` | both | The key of the block named `id`, for a name that only arrives at run time (data, config, a command, a network message). |
| `effect_key` | both | The key of the effect named `id`: |
| `registry_entry` | both | Resolve a canonical entry in the current side's live registry. |
| `registry_entries` | both | Entry identifiers in the current table, each once. |
| `registry_entry_in_tag` | both | Membership in the current side's merged tags. |
| `registry_tag_entries` | both | The members of `tag` in `registry` in the merged tag's own order (`Registry.getTagOrEmpty`, `#tag` references expanded, each member once): |
| `registry_entry_json` | both | The entry `id` of the data-driven `registry` as its codec encodes it, as JSON (`painting_variant` gives `{"asset_id":..,"width":..,"height":..,"title":..}`): |
| `registry_entry_key_slot` | both | Resolve a live typed key's load-owned slot, never its protocol numeric id. |
| `block_keys` | both | Every block key in the registry's registration order: |
| `item_keys` | both | Every item key in the registry's registration order: |
| `entity_type_keys` | both | Every built-in entity-type key in registry order (`BuiltInRegistries.ENTITY_TYPE` order): |
| `menu_keys` | both | Every built-in menu-type key in registry order (`BuiltInRegistries.MENU` order): |
| `enchantment_keys` | both | Every enchantment key in global sorted loaded-registry order, including vanilla and mod data-pack entries together (`RegistryDataLoader` sorts by id). |
| `registry_protocol_id` | both | The network id of `name` in `registry` (`Registry.getId`): |

## levels

| Method | Side | What |
|---|---|---|
| `is_loaded` | both | Whether a mod with the `horizon-mod.toml` id `id` is installed: |
| `set_jigsaw_pools_distinct` | both | Whether a jigsaw of a structure tries each element of its template pool once, in the order of its first draw, instead of as often as its weight put it in the shuffled list (`StructureTemplatePool.getShuffledTemplates`): |
| `set_jigsaws_shuffled_by_priority` | both | Whether the jigsaws of a structure's piece are shuffled one `selection_priority` at a time (the priorities in the order they first appear in the template), then joined from the highest priority to the lowest, instead of |
| `set_blocked_jigsaws_skipped` | both | Whether a `rigid` piece is not tried at a jigsaw whose front block is outside the structure's bounds or in a piece already placed. |
| `chunk` | both | Find a loaded chunk in an open server level. |
| `level_add_water_ticket` | server | Mark the half-open box `min <= pos < max` as watered (`FarmlandWaterManager.addAABBTicket`). |
| `water_ticket_remove` | server | Remove this watered area, leaving overlapping tickets intact. |
| `level_spawn_mob` | server | Spawns a mob of `kind` (`minecraft:zombie`) at `pos` in the level as `EntityType.spawn` does with `reason`: |
| `level_set_spawn_limits` | server | Sets the level's natural spawning limits ([`SpawnLimits`]), from the next spawn pass on. |
| `level_set_spawn_limit` | server | Sets one category's natural spawning limit (a [`SpawnLimits`] field) from the next spawn pass on, as `set_spawn_limits` does for all of them, with the same keeping and refusals. |
| `level_set_ticks_per_spawn` |  | Sets how many ticks pass between one category's natural spawn passes (Paper's `World#setTicksPerSpawns`), from the next pass on: |
| `level_set_spawn_flags` | server | Sets which categories the level's natural spawning may spawn ([`SpawnFlags`]), from the next spawn pass on. |
| `level_register_passage` | server | Registers `passage` in the level ([`Passage`], arismoko/horizon#3775) and numbers it. |
| `level_remove_passage` | server | Removes the level's passage `id`: |
| `chunk_set_forced` | server | `/forceload add` or `remove` of one chunk (`ServerLevel.setChunkForced`): |
| `chunk_set_mod_forced` | server | The chunk ticket of `controller` for `owner` on `chunk` (`TicketController.forceChunk`): |
| `chunk_set_transient_forced` | server | Hold or release a runtime-only ticket of `controller` on this chunk for `operation`, an id the mod picks (a teleport search, say): |
| `level_set_block` | server | Set a block (`Level.setBlock`). |
| `level_remove_block` | server | Remove a block in place (`Level.removeBlock`), preserving its fluid. |
| `level_block_state_for_placement` | server | The state a placement described by `context` would get, without placing anything: |
| `level_remove_block_entity` | server | Remove the block entity at `pos` and keep its block (`Level.removeBlockEntity`). |
| `level_check_light` | server | Check the block light at `pos` again (`LevelLightEngine.checkBlock`), at the level's next light update, as an edit there is checked; checking the same position again before then queues nothing. |
| `level_invalidate_capabilities` | server | Tells kept capabilities at `pos` that a provider's answer there changed with no change of block or block entity (NeoForge's `invalidateCapabilities`), such as a machine whose side configuration changed: |
| `level_invalidate_chunk_capabilities` | server | [`LevelRef::invalidate_capabilities`] for every position of chunk `chunk` (its x and z chunk coordinates), NeoForge's `invalidateCapabilities(ChunkPos)`: |
| `level_destroy_block` | server | Destroy a block in the level in place (`Level.destroyBlock`), optionally dropping resources with `tool` (None is an empty hand). |
| `level_destroy_block_by` | server | [`LevelRef::destroy_block`] with `breaker` as the entity that breaks it (`Level.destroyBlock(pos, drop, entity)`): |
| `level_set_respawn_data` | server | `LevelData.setRespawnData(RespawnData.of(..))`, as `/setworldspawn` does: |
| `level_set_clock_time` | server | Sets the time of the level's own clock (its dimension type's `default_clock`, the one `level_clock_time` reads) to `time` ticks, as `/time set <time>` run in that level does: |
| `level_set_game_rule` | server | Sets game rule `rule` (`minecraft:keep_inventory` or `keep_inventory`) to `value`, as `/gamerule <rule> <value>` does (`GameRules.set` and `MinecraftServer.onGameRuleChanged`): |
| `level_set_map_data` | server | Repaint map `id` with `colors` (128 by 128 colour ids, row by row), pixel by pixel as `MapItemSavedData.setColor` does: |
| `level_set_map_locked` | server | `MapItemSavedData.setLocked` (Paper's `MapView#setLocked`): |
| `level_new_map` | server | `Bukkit.createMap(world)` / `MapItem.create`: |
| `level_block_tick` | server | Run the block at `pos`'s scheduled tick now (`ServerLevel.tickBlock`): |
| `level_request_save` | server | Ask for the level to be saved: |
| `level_set_world_border_center` | server | Moves the world border's centre (`WorldBorder.setCenter`), as `/worldborder center` does. |
| `level_set_world_border_size` | server | Sets the world border's size, as `/worldborder set`: |
| `level_set_world_border_damage` | server | The world border's damage (`setDamagePerBlock`, `setSafeZone`), as `/worldborder damage amount` and `buffer`: |
| `level_set_world_border_warning` | server | The world border's warning (`setWarningBlocks`, `setWarningTime`), as `/worldborder warning distance` and `time`: |
| `level_set_weather` | server | Sets the weather as `/weather` does (`ServerLevel.setWeatherParameters`): |
| `level_set_weather_levels` | server | How strong the rain and thunder are now (`Level.setRainLevel`, `setThunderLevel`), each clamped to 0 to 1 and set without fading. |
| `level_reset_weather_cycle` | server | `ServerLevel.resetWeatherCycle`: |
| `level_wake_up_all_players` | server | `ServerLevel.wakeUpAllPlayers`: |
| `level_fire_state_with_age` | server | `FireBlock.getStateWithAge(level, pos, age)`: |
| `level_can_be_grass` | server | `SpreadingSnowyDirtBlock.canBeGrass` for the block at `pos`: |
| `level_block_random_tick` | server | Random-tick `pos` now, as `ServerLevel.tickChunk` does for a position it picked: |
| `level_fluid_tick` | server | Run the flow step of the fluid at `pos` now (`FluidState.tick`, which `ServerLevel.tickFluid` calls for a due fluid tick): |
| `level_lightning_target` | server | `ServerLevel.findLightningTargetAround`: |
| `level_block_drops` | server | What the block at `pos` would drop (`Block.getDrops(state, level, pos, blockEntity, entity, tool)`), without breaking it or spawning anything: |
| `level_roll_loot` | server | One roll of the loot table `table` (`mymod:sifting/gravel`, the world's data packs merged), handed back instead of dropped: |
| `level_set_break_progress` | server | Send `ServerLevel.destroyBlockProgress` in this level: |
| `level_send_block_updated` | server | Tell the clients the block at `pos` changed (`Level.sendBlockUpdated`): |
| `level_queue_block_entity_sync` | server | Queue the block entity at `pos` to be sent to the clients again, however many times a tick asks (Create's `SmartBlockEntity.sendData`, vanilla's `Level.sendBlockUpdated` for a block entity): |
| `level_relight_chunks` | server | Queues the loaded chunks `chunks` (chunk coordinates) of the level in place, and the loaded chunks around them, to be lit again whole from their blocks, for a mod that wrote blocks by other means (`edit_blocks` queues th |
| `chunk_resend` | server | Sends the loaded chunk whole again, with its light, block entities and biomes as they are at the end of the tick, to every player watching it (`chunk_watchers`), as a chunk `edit_blocks` changed is sent: |
| `level_regenerate_chunks` | server | Generate the terrain of each loaded chunk of `chunks` again from the level's own generator and seed, as a fresh world would (noise, surface, carvers, structures, then the features, which may spill into the eight chunks a |
| `level_play_sound` | server | Plays sound event `sound` at `at` for the players in this level within range (16 blocks, times the volume above 1), as `ServerLevel.playSound(null, ...)` does, under `source`'s volume slider. |
| `level_play_sound_except` | server | `level_play_sound` leaving out the player `except` (`Level.playSound(except, ...)`), by UUID: |
| `level_arm_village_siege` | server | Arms the level's village siege the way `VillageSiege` does when a night is chosen for one (`siegeState = SIEGE_TONIGHT`, `hasSetupSiege = false`): |
| `level_send_particles` | server | Sends `count` particles around `at` to the players in this level within 32 blocks, as `ServerLevel.sendParticles` does: |
| `level_send_particles_at` | server | `level_send_particles` around each of `positions`, in order, in one call: |
| `level_level_event` | server | Plays level event `id` at `pos` with `data` for the players near it (`Level.levelEvent(null, id, pos, data)`): |
| `level_global_level_event` | server | Plays level event `id` at `pos` with `data` for every player on the server, in every level and at any distance (`ServerLevel.globalLevelEvent`). |
| `level_game_event` | server | Sends game event `event` (`minecraft:block_change`...) from `at`, as `Level.gameEvent(event, at, context)` does: |
| `level_block_event` | server | Queues block event `a`, `b` for `block` at `pos`, as `ServerLevel.blockEvent(pos, block, a, b)` does: |
| `level_explode` | server | Explodes at `center` as vanilla's full `Level.explode(source, damageSource, calculator, x, y, z, radius, fire, interaction, smallParticles, largeParticles, blockParticles, sound)` does (`native_explode`), `source` being |
| `level_explosion_resistance` | server | The resistance the blast `level.explode(host, source, center, radius, fire, interaction)` would set off would meet in the cell at `pos`, as its rays read it (`ExplosionDamageCalculator.getBlockExplosionResistance`), with |
| `level_explosion_resistances` | server | `level_explosion_resistance` for every cell of `cells`, one answer a cell in the order `cells` gives them. |
| `level_explosion_destroy_blocks` | server | Destroys the blocks at `positions` as the blast `level.explode(host, source, center, radius, fire, interaction)` would destroy them, without casting its rays, hurting or pushing entities, or any packet or sound: |
| `level_strike_lightning` | server | Strikes lightning at `at`, as summoning a `minecraft:lightning_bolt` does: |
| `level_pop_resource` | server | Drops `stack` as a broken block drops it (`Block.popResource`): |
| `level_spawn_item` | server | Spawns `stack` as an item entity at `x y z` (`new ItemEntity(level, x, y, z, stack)` and `addFreshEntity`): |
| `level_spawn_item_with_motion` | server | `spawn_item` with the item entity's motion set to `motion` (blocks a tick), as `new ItemEntity(level, x, y, z, stack, deltaX, deltaY, deltaZ)`, and the same `pickup_delay` ticks before it can be picked up (`ItemEntity.se |
| `level_award_experience` | server | Awards `amount` experience at `x y z` as vanilla's `ExperienceOrb.award` does: |
| `level_update_neighbors` | server | Tell the neighbours of `pos` that a block changed there, as vanilla's own writes do: |
| `level_neighbor_changed` | server | Tell the block at `pos` that `source`'s block beside it changed (`Level.neighborChanged`), as a diode tells the block in front of it before updating that block's neighbours. |
| `level_set_random` | server | Replace the random of the server level `level` names with `random`, a stream `native_level_random` gave and the mod drew from. |
| `level_generate_tree` | server | Place the configured feature `feature` at `pos` with the level's random, as `/place feature` does: |
| `level_generate_structure` | server | Place the registry structure `structure` (`minecraft:village_plains`, `minecraft:shipwreck`) with its start in the chunk of `pos`, as `/place structure` does (`Structure.generate` for that chunk, then `StructureStart.pla |
| `level_use_item_on_block` | server | Use `item` on the block at `pos` from `face` as a survival player standing beside that face would, with no player of the caller's: |
| `level_bone_meal` | both | Apply bone meal to the block at `pos` as a dispenser does (`BoneMealItem.growCrop`, then `growWaterPlant`), with no player and no item: |
| `level_grow_sapling_tree` | both | Grow the sapling at `pos` into its tree with no random roll, as `SaplingBlock.advanceTree` does: |
| `level_set_biome` | both | Set the biome of the 4x4x4 cell holding `pos` to `biome` (`minecraft:plains`), as `/fillbiome` does for one cell. |
| `level_fill_biome` | server | Set the biome of every 4x4x4 cell that holds a block of the half-open box `min <= pos < max` to `biome` (`minecraft:plains`), as `/fillbiome` does, and return how many cells changed. |
| `level_assemble_structure` | server | Lift the blocks at `cells` out of the level into one moving structure, the way Create's contraptions take blocks along: |
| `level_assemble_structure_with_pivot` | server | `level_assemble_structure` with the structure's pivot at the world point `pivot` instead of the selection's minimum corner: |
| `level_set_structure_pivot` | server | Move the pivot of `structure`, which lives in this level (the level in place), to the world point `pivot` of where it stands now: |
| `level_add_structure_cell` | server | Put `state` into `structure`'s local cell `local` with no world block behind it, as Create's piston puts its head into the cell of the base that stays in the world: |
| `level_move_structure_detailed` | server | `level_move_structure` that also says what held it: |
| `level_rotate_structure_detailed` | server | `level_rotate_structure` that also says what held it, as `level_move_structure_detailed` does for a move. |
| `level_move_structure_oriented` | server | Turn `structure` to the absolute orientation `yaw`, `pitch`, `roll` (degrees) and move it by `delta`: |
| `level_mount_structure_seat` | server | Seat `player` on `structure` at the cell-local point `local` (the seated player's feet; a cell's centre is its offset plus 0.5). |
| `level_dismount_structure_seat` | server | Take `player` off the seat `level_mount_structure_seat` gave them, where it is. |
| `level_remove_structure_cell` | server | Take the block in `structure`'s local cell `local` out of it for good, with its block entity, and answer its block id (`minecraft:chest`): |
| `level_set_structure_cell_data` | server | Replace the saved compound of the block entity `structure` carries in its local cell `local`; its `id` stays the cell's, whatever `data` names. |
| `level_rotate_structure` | server | Turn `structure`, which lives in this level (the level in place), by `degrees` (at most 5) about `axis` through its pivot (its local origin unless assembled with a pivot or moved by `level_set_structure_pivot`), as far a |
| `level_move_structure` | server | Move `structure`, which lives in this level (the level in place), by `delta`, at most one block on each axis, as far as it goes before its blocks' real collision shapes meet a world block's (gaps in it stay open: |
| `level_transfer_structure` | server | Move `structure`, which lives in this level, to `to` (the level in place; it may be this one) with its local origin at `origin`, unrotated, without landing it: |
| `level_disassemble_structure` | server | Land `structure` back into the level with its local origin at `origin` (its own [`StructureRef::origin`] puts every block back where it was), unrotated. |
| `level_land_structure` | server | Land `structure` where it stands, turned or not: |
| `level_schedule_mod_tick` | server | Schedules a tick of your own for the block at `pos` in `delay` game ticks, under `id` (`mymod:decay`), as a mod's own `LevelTicks` beside `ServerLevel.blockTicks` would: |
| `level_set_client_break_progress` | client | Show or clear the crack of `breaker` on the block at `pos` in this client's own view (`LevelRenderer.destroyBlockProgress`): |

## living

| Method | Side | What |
|---|---|---|
| `living` | both | The entity as a living entity (vanilla's `LivingEntity`: |
| `mob_effect_color` | both | The colour of effect `id` (`minecraft:speed`, or a mod's), `0xRRGGBB` (`MobEffect.getColor`), after the resource packs and mods that change it. |
| `living_set_client_attribute_base` | client | `living_set_attribute_base` from a client hook: |
| `living_set_attack_strength_ticker` | server | Sets a player's `Player.attackStrengthTicker`, the ticks since its last swing that `player_attack_strength_scale` reads (0 is a fresh swing, a full charge is the weapon's attack delay: |
| `living_apply_consume_effect` | server | Apply one loaded consumable effect without consuming the item. |
| `living_add_effect` | server | `LivingEntity.addEffect(instance)`: |
| `living_set_effect_duration` | server | `MobEffectInstance.duration` set on the active instance of `effect` (vanilla's package-private field, which Mekanism and Tombstone write): |
| `living_remove_effect` | server | `LivingEntity.removeEffect(effect)` the way its running out goes (`LivingEntity.tickEffects` drops it): |
| `living_remove_all_effects` | server | `LivingEntity.removeAllEffects()` the way their running out goes: |
| `living_stop_gliding` | server | `LivingEntity.stopFallFlying`: |
| `living_start_sleeping` | server | `LivingEntity.startSleeping`: |
| `living_stop_sleeping` | server | `LivingEntity.stopSleeping`: |
| `living_set_sleeping_pos` | server | `LivingEntity.setSleepingPos`: |
| `living_clear_sleeping_pos` | server | `LivingEntity.clearSleepingPos`: |
| `living_set_is_jumping` | server | `LivingEntity.setJumping`: |
| `living_set_sprinting` | server | `Entity.setSprinting` for a mob: |
| `living_set_tamed` |  | `TamableAnimal.setTame(tame, false)`: |
| `living_tame` | server | Tames a mob for `owner` as vanilla's taming does: |
| `living_set_body_rotation` | server | Turns a mob's body to `degrees` (`LivingEntity.setYBodyRot`, the `yBodyRot` its model turns with), as a mod does for a mob it has just spawned so it faces its way from the first frame (the Wither Spawn Animation altar's |
| `living_set_health` | server | Sets the entity's health (`LivingEntity.setHealth`; Paper's `Damageable#setHealth`), cut to its maximum health. |
| `living_set_absorption` | server | Sets the entity's absorption amount (`LivingEntity.setAbsorptionAmount`; Paper's `Damageable#setAbsorptionAmount`), cut to `0..=max_absorption` (the `minecraft:max_absorption` attribute). |
| `living_heal` | server | Heals the entity by `amount` (`LivingEntity.heal`), through the `living_heal` hook, which may change or cancel it. |
| `living_random_teleport` | server | `LivingEntity.randomTeleport(x, y, z, true, avoid)`: |
| `living_add_attribute_modifier` | server | Adds an attribute modifier (`AttributeInstance.addTransientModifier` or `addPermanentModifier`). |
| `living_replace_attribute_modifier` | server | Adds an attribute modifier in place of the one with the same id, if any (`addOrUpdateTransientModifier`, `addOrReplacePermanentModifier`): |
| `living_remove_attribute_modifier` | server | Removes the modifier with id `id` from the attribute (`AttributeInstance.removeModifier`), whatever its lifetime. |
| `living_set_attribute_base` | both | Sets the attribute's base value (`AttributeInstance.setBaseValue`); the value stays within the attribute's range. |
| `living_set_equipment` | server | Puts `stack` in `slot` (`LivingEntity.setItemSlot`); None, air or a zero count empties it. |
| `living_set_hand_item` | server | Puts `stack` in hand `hand` (`LivingEntity.setItemInHand`): |
| `living_hurt_and_break` | server | Damage an equipped stack without an equip/unequip notification. |
| `living_drop` | server | Throws `stack`, which the mod holds, from the eyes (`LivingEntity.drop`, `ServerPlayer.drop`), never through a slot: |
| `living_swing` | server | `LivingEntity.swing(hand, DEFAULT, sendToSwingingEntity)`: |
| `living_arrow_count` | server | `LivingEntity.getArrowCount`: |
| `living_set_arrow_count` | server | `LivingEntity.setArrowCount`: |
| `living_stinger_count` | server | `LivingEntity.getStingerCount`: |
| `living_set_stinger_count` | server | `LivingEntity.setStingerCount`: |
| `living_set_arrow_removal_ticks` | server | `LivingEntity.removeArrowTime`: |
| `living_set_stinger_removal_ticks` | server | `LivingEntity.removeStingerTime`, as `set_arrow_removal_ticks` for the stingers. |
| `living_set_item_use_remaining` | server | Sets `LivingEntity.useItemRemaining` of the item a player uses (the way a mod's tick moves the end of the use): |
| `living_start_using_item` | server | `LivingEntity.startUsingItem`: |
| `living_release_using_item` | server | `LivingEntity.releaseUsingItem`: |
| `living_set_waypoint_style` | server | Sets the style of the entity's locator bar waypoint (`Waypoint.Icon.style`, a `waypoint_style` asset id such as `minecraft:default`), as `/waypoint modify <entity> style` does: |
| `living_set_waypoint_color` | server | Sets the colour of the entity's locator bar waypoint (`Waypoint.Icon.color`) to `rgb` (`0xRRGGBB`; the bits above are dropped), or back to none, which shows a player in their team's colour. |
| `living_set_riptiding` | server | `LivingEntity.startAutoSpinAttack(ticks, damage)`: |
| `living_death_message` |  | Refuses text deeper than 512 component nodes. |

## math

| Method | Side | What |
|---|---|---|
| `math_profile` | both | The native engine's fixed selection for the seven platform-dependent Java Math operations. |

## menus

| Method | Side | What |
|---|---|---|
| `open_menu` | server | Opens a chest menu of `rows` rows (1 to 6) titled `title` for the player, showing `items` (by slot, padded with empty ones), in place of the menu they had open: |
| `menu` | server | The menu `open_menu` opened that the player has open as window `window` (the window id `open_menu`, `menu_clicked` and `menu_closed` give). |
| `close_menu` | server | Closes the player's native menu (a `menu_closed` follows). |
| `menu_set_data` | server | Sets data slot `id` of the mod menu type menu the player has open as window `window` (`ContainerData.set`, sent as `ContainerSetData`): |
| `menu_set_items` | server | Replaces everything the player's open `open_menu` menu `window` shows with `items` (by slot, padded with empty ones, extra ones dropped, as `open_menu` takes them) and sends it at once as one `ClientboundContainerSetCont |
| `local_player` | client | The local player in a logged-in client world. |
| `screen_menu` | client | The live menu shown by the current container screen (including the normal player inventory), or `None` without a supported open container screen. |
| `screen_data` | client | The data slots (`ContainerData`) of the open mod screen's menu as the server sent them, in slot order and 0 for one not sent yet; the block entity's `data` for a block's menu, `menu_set_data`'s values for a menu with no |
| `menu_click` | client | Submit clicks on the local player's live menu through normal prediction and `ContainerClick`. |
| `menu_close` | client | Close the local player's open container screen as Escape does (`AbstractContainerScreen.onClose`, `LocalPlayer.closeContainer`): |
| `menu_click_button` | client | Press button `button` of the local player's open menu as a click on one of its buttons does (`MultiPlayerGameMode.handleInventoryButtonClick`, `ContainerButtonClick`): |
| `menu_skip_release` | client | Tell `menu`'s open container screen that a mod took the press: |
| `menu_close_container` | server | Close a player's open menu as `ServerPlayer.closeContainer` does, running the normal lifecycle once: |

## merchants

| Method | Side | What |
|---|---|---|
| `merchant` | server | Narrows an entity to a villager or wandering trader, or None for another kind, a stale handle, or a client (a client mod narrows with `client_merchant`). |
| `client_merchant` | client | For a client mod: narrows an entity the server shows this window (`ClientLevel.getEntity`) to a villager or wandering trader, the client's half of `merchant`. |
| `merchant_level_up` | server | `Villager.increaseMerchantCareer`: |
| `merchant_set_offer` | server | Replaces offer `index` (a player trading with it is sent the new offers). |
| `merchant_add_offer` | server | Appends an offer, as `getOffers().add(offer)` does. |
| `merchant_remove_offer` | server | Removes offer `index`, the ones after it moving up. |
| `merchant_set_profession` | server | `Villager.setVillagerData` with a new profession: |
| `merchant_set_level` | server | `VillagerData.withLevel`: |
| `merchant_set_villager_type` | server | `VillagerData.withType`: |
| `merchant_set_xp` | server | `Villager.setVillagerXp`: |

## minecarts

| Method | Side | What |
|---|---|---|
| `minecart` | server | Narrows an entity to a minecart of any kind, or None for another kind of entity, a stale handle, a client, or an entity held out of storage. |
| `minecart_set_push` | server | Sets a furnace minecart's push, as a player's click with fuel sets it toward them (`MinecartFurnace.interact`): |
| `minecart_set_flipped` | server | `AbstractMinecart.setFlipped`; saved as `FlippedRotation`, not synced. |
| `minecart_set_damage` | server | `VehicleEntity.setDamage`: |
| `minecart_set_hurt_time` | server | `VehicleEntity.setHurtTime`: |
| `minecart_set_custom_display_block` | server | Sets the block the cart shows, or with None its kind's default again: |
| `minecart_set_display_offset` | server | `AbstractMinecart.setDisplayOffset`, in sixteenths of a block: |
| `minecart_set_fuel` | server | Sets a furnace minecart's fuel ticks, any int as vanilla's field holds it (saved as a short, the low 16 bits). |
| `minecart_prime_fuse` | server | `MinecartTNT.primeFuse(null)`: |
| `minecart_set_hopper_enabled` | server | `MinecartHopper.setEnabled`: |
| `minecart_set_command` | server | Sets a command block minecart's command (`BaseCommandBlock.setCommand`, which resets the success count), then `MinecartCommandBase.onUpdated`, as the edit screen's save does: |

## mobs

| Method | Side | What |
|---|---|---|
| `mob` | both | The entity as a vanilla Mob: |
| `kill_mob` | server | Kills mob `id` as `/kill` does: |
| `dragon` | server | The entity as the ender dragon, or None for another kind, a stale handle or a client. |
| `dragon_set_phase` | server | `EnderDragonPhaseManager.setPhase`: |
| `mob_add_goal` | server | `GoalSelector.addGoal(priority, goal)` on a mob's goal selector. |
| `mob_add_target_goal` | server | `GoalSelector.addGoal` on the mob's target selector. |
| `mob_remove_goal` | server | `GoalSelector.removeGoal` on the goal selector, by kind: |
| `mob_remove_target_goal` | server | `GoalSelector.removeGoal` on the target selector, by kind, as `remove_goal` does on the goal selector. |
| `mob_reset_goals` | server | Gives the mob the goals a new mob of its kind gets, for a mod whose goals changed while the mob lived (a hot reload, a new configuration): |
| `mob_move_to` | server | `PathNavigation.moveTo(x, y, z, speed)`: |
| `mob_move_to_path` |  | `PathNavigation.moveTo(Path, speed)`: |
| `mob_stop` | server | `PathNavigation.stop`. |
| `mob_set_navigation_speed` | server | `PathNavigation.setSpeedModifier`: |
| `mob_set_can_open_doors` | server | `PathNavigation.setCanOpenDoors`: |
| `mob_set_can_pass_doors` | server | `PathNavigation.setCanPassDoors`: |
| `mob_set_can_float` | server | `PathNavigation.setCanFloat`: |
| `mob_set_pathfinding_malus` | server | `Mob.setPathfindingMalus`: |
| `mob_set_target` | server | `Mob.setTarget`; None clears it. |
| `mob_set_aggressive` | server | `Mob.setAggressive`. False for an unavailable mob. |
| `mob_set_persistence_required` | server | `Mob.setPersistenceRequired`, which sets the flag and cannot clear it. |
| `mob_set_no_ai` | server | `Mob.setNoAi`: whether the mob's own AI runs. |
| `mob_set_ai_paused` | server | Pauses (`true`) or resumes the mob's AI step while its physics runs on, as vanilla's `isImmobile` does (a dying mob, a stunned ravager). |
| `mob_set_baby` | server | `Mob.setBaby` through the species' setter: |
| `mob_look_at` | server | `LookControl.setLookAt`, by the mob's `lookAt` path: |
| `mob_set_wanted_position` | server | `MoveControl.setWantedPosition`: |
| `mob_jump` | server | `JumpControl.jump`: the mob jumps on its next own tick by its own jump path — no velocity is written, and the control consumes the wish on that tick (a rabbit's jump control reads it too). |
| `mob_attack` | server | `Mob.doHurtTarget` against `target`: |
| `mob_restrict_to` | server | `Mob.restrictTo(pos, radius)`: |
| `mob_clear_restriction` | server | `Mob.clearRestriction`: |
| `mob_set_left_handed` | server | `Mob.setLeftHanded`: sets the mob flag the players around get with the mob's next entity data and see in its swing and held items. |
| `mob_shear` | server | `Shearable.shear` with shears, as a dispenser's shears shear a mob, without the block's events: |
| `mob_zombify` |  | `AbstractPiglin.finishConversion`, as a mod starts it: |
| `mob_set_can_pick_up_loot` | server | `Mob.setCanPickUpLoot`: |
| `mob_set_no_action_time` | server | `LivingEntity.setNoActionTime`: |
| `mob_set_brain_target` | server | `Brain.setMemory(ATTACK_TARGET, target)`, or `eraseMemory` for None: |

## mod_enchantments

| Method | Side | What |
|---|---|---|
| `enchantment_level_for` | server | and the caller's `mod_slot` named, so a mod can apply a per-wearer level. |
| `enchantment_modify_value` | server | Runs the value effects of `effect_component` (`minecraft:damage`, `minecraft:knockback`, `minecraft:item_damage`...) of every enchantment on `stack` over `base`, as vanilla's `EnchantmentHelper.modifyDamage`, `modifyKnoc |

## mod_slots

| Method | Side | What |
|---|---|---|
| `mod_slot_will_change` | server | order whether the mod's pending slot change may go ahead; false when one of them cancelled it. |
| `mod_slot_changed` | server | write is committed. Call this after the mod has written its stack. |

## mod_state

| Method | Side | What |
|---|---|---|
| `attachment_query` | both | Capture a SNAPSHOT of the current dimension's attachment residency and values. |
| `attachments` | both | The server-owned holders' attachments; `TYPE.get(host, holder)` reads one. |
| `attachment_validate_write` | server | Validate captured residency against the current dimension immediately before an ordinary journaled attachment write. |
| `transaction_open` | server | Opens a transaction, nested in the open one if any (`Transaction.open`), and gives back the seal that ends it. |
| `transaction_close` | server | Closes the transaction `seal` ends, committed or aborted, aborting first any opened inside it and left open. |
| `transaction_lifecycle` | server | Where the transaction system is (`Transaction.getLifecycle`): |
| `transaction_current` | server | The innermost open transaction, to write in (`Transaction.getCurrentOpenedTransaction`); none when none is open. |
| `transaction_depth` | server | How deeply `tx` is nested (`TransactionContext.depth`): |
| `schedule_task` | server | Asks for `Hooks::scheduled_task` to be called with `token` after `delay_ticks` server ticks (`MinecraftServer.tell(new TickTask(getTickCount() + delay, ..))`; 0 and 1 both mean the next tick, and a paused server does not |
| `cancel_task` | server | Withdraws a task the calling mod scheduled: |

## network

| Method | Side | What |
|---|---|---|
| `player_send_packet` | server | Sends `packet` to that player's client as it is (`ServerPlayer.connection.send`), as a Paper plugin sends a packet through ProtocolLib or PacketEvents: |
| `open_chat` | client | Opens the chat screen with `text` typed in for the player to finish and send, as T and / open it; nothing is sent. |
| `chat_line` | client | Adds `line` to this client's chat HUD and history (vanilla's `ChatComponent.addClientSystemMessage`): |
| `send_chat` | client | A mod's chat line or command (`/` first), sent as `send_chat` sends it (ClientPacketListener.sendChat / sendCommand), to any server: |
| `send_packet` | client | Submits a vanilla play packet to any server, including unrelated plugin payloads. |
| `disconnect` |  | Refuses text deeper than 512 component nodes before applying any changes. |

## payload_tokens

| Method | Side | What |
|---|---|---|
| `check_payload_token` | both | Whether `token` is one this load's registrar handed out: |

## payloads

| Method | Side | What |
|---|---|---|
| `player_send_payload` | server | Queue exact application bytes for this live player's connection. |
| `player_send_payload_tracked` | server | [`Self::player_send_payload`] with a completion report (NeoForge's `send(CustomPayload, ChannelFutureListener)`): |
| `player_payload_send_status` | server | How far a tracked send to `player` has got (the handle is the game's, `player` names the connection's owner). |
| `player_send_payloads_bundled` | server | Send `payloads` to this live player in order as one bundle (NeoForge's `ServerGamePacketListenerImpl.sendBundled`): |
| `send_payload_to_players` | server | Queue exact application bytes to every live player in `players` in one host call, returning each player's send outcome in the same order. |
| `send_payload_to_server` | client | Queue exact application bytes to the connected server, using the frozen declaration for its current protocol. |
| `queue_payload_to_server` | client | The same send from a **shared** host: |

## players

| Method | Side | What |
|---|---|---|
| `item_cooldown_group` | both | `ItemCooldowns.getCooldownGroup(stack)`: |
| `player` | both | Resolve a real online player by UUID, never a fake. |
| `fake_player` | server | Create or retrieve a connectionless player for the level currently in place. |
| `player_set_camera` | server | `ServerPlayer.setCamera`: |
| `server_max_players` | server | The most players who may be on at once (`PlayerList.getMaxPlayers`, `max-players`), as the server list shows it and logins are refused beyond. |
| `server_permission` | server | The answer to permission node `node` of kind `kind` for the player of `uuid`, online or not (NeoForge's `PermissionAPI.getOfflinePermission`): |
| `server_permission_in` | server | [`server_permission`](Self::server_permission) with the query's `contexts` (`PermissionAPI.getOfflinePermission`'s dynamic contexts): |
| `server_set_max_players` | server | Sets the player limit from the next login and server list ping on (Paper's `Server.setMaxPlayers`); players already on stay, even when they are more than the new limit. |
| `mod_command_raw` | server | The text of the mod command whose `run_mod_command` listeners are running, as submitted and without its leading slash; for `execute … run` and `return run`, the leaf command after `run`. |
| `mod_command_executor` | server | The entity the mod command whose `run_mod_command` listeners are running executes as (`CommandSourceStack.getEntity`), after `execute as`: |
| `server_player_inventory` | server | Read a real player's inventory by UUID. |
| `server_move_inventory_stack` | server | Move the exact stack an inventory snapshot showed. |
| `server_define_terrain_view` | server | Define or replace a view owned by the calling mod. |
| `player_set_terrain_view` | server | Select the calling mod's view for this connected player and dimension, or release its selection with `None`. |
| `profile_by_uuid` | server | The profile of the player with this UUID, as the server knows it, never asked of Mojang: |
| `offline_player_data` | server | The whole saved player file of the player with this UUID (`players/data/<uuid>.dat`), as the vanilla player compound `PlayerDataStorage` loads, so a mod can copy or restore a player who is not online. |
| `set_offline_player_data` | server | Writes `data` as the saved player file of the player with this UUID, replacing it whole, as `write_dat` writes a save. |
| `create_offline_player_data` | server | Writes a fresh saved player file for a UUID that never joined (`players/data/<uuid>.dat`): |
| `profile_by_name` | server | The profile of the player with this name, any case, as `profile_by_uuid` knows it: |
| `push_player` | client | For a client mod: a push added to the local player's velocity, in blocks a tick, as an explosion's knockback is (the window's player moves itself, as vanilla's client does). |
| `select_hotbar_slot` | client | For a client mod: chooses the local player's hotbar slot, `slot` (0 to 8), as `Inventory.setSelectedSlot` does for a number key. |
| `set_collision_exclusions` | client | For a client mod: the local player's collision exclusions, the client half of `EntityRef::set_collision_exclusions`, with the same boxes, rules and refusals (a client with no player of its own answers `Stale`). |
| `set_vehicle_collision_exclusions` | client | For a client mod: the collision exclusions of the mount its player steers (a saddled horse, a camel, a pig with its stick), which this client moves: |
| `set_vehicle_carried_boxes` | client | For a client mod: more boxes that stop the mount or boat its player steers, as its own does (`Entity.collide`): |
| `make_vehicle_stuck_in_block` | client | For a client mod: `Entity.makeStuckInBlock` on the mount its player steers: |
| `cross_passage` |  | Moves the window's player through `passage` (arismoko/horizon#3775), one its server told it of, as Immersive Portals' client does: |
| `last_passage_refusal` | client | The server's refusal of the window's last crossing ([`Self::cross_passage`]) and the passage it named, until the next crossing; None when it was not refused or no answer came yet. |
| `set_local_player_velocity` | client | For a client mod: sets the local player's velocity, in blocks a tick, without sending any network packet (for predicted pushes such as conveyor belts and hover boots, typically called from `player_tick_pre`). |
| `set_local_vehicle_velocity` | client | For a client mod: sets the velocity, in blocks a tick, of the vehicle the local player is steering (the boat or mount whose position this client owns), without sending any packet: |
| `set_local_player_on_ground` | client | For a client mod: sets the local player's on-ground flag without sending any network packet (for predicted movement such as hover boots or conveyor lifts, typically called from `player_tick_pre`). |
| `set_local_attack_strength_ticker` | client | For a client mod: sets `attackStrengthTicker` of the local player, the ticks since its last attack, which the indicators and a vanilla attack's checks here read (0 is `resetOnlyAttackStrengthTicker`). |
| `predict_attack` | client | For a client mod: `Player.attack(target)` on this client alone, for a blow the mod's server half strikes with `PlayerRef::attack`: |
| `player_request_recipe_book_settings` | client | Request a new pair for the local player's negotiated book. |
| `player_set_recipe_book_settings` | server | Set a registered custom book's authoritative pair and synchronize an accepted change. |
| `player_tell` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `player_action_bar` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `player_tab_list` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `player_disconnect` |  | Refuses text deeper than 512 component nodes before applying any changes. |
| `player_set_sleep_ignored` | server | Whether that player counts for `players_sleeping_percentage`: |
| `player_set_respawn_config` | server | `ServerPlayer.setRespawnPosition`, as `/spawnpoint` sets it: |
| `player_set_sleep_timer` | server | Sets the player's `sleepCounter`: |
| `player_set_nickname` | server | Shows `nickname` in place of that player's name in chat (their messages, `/me`, `/msg`) and in the Tab list; None shows their name again. |
| `player_set_sidebar` | server | Shows `sidebar` on that player's screen in place of the one shown before, or takes it away (None): |
| `player_send_sidebar` | server | Sends a one-shot sidebar to the player's sidebar slot, with the same checks and refusals as `player_set_sidebar`. |
| `player_set_list_name` | server | Shows `name` for that player in everyone's Tab list (Paper's `Player.playerListName`, NeoForge's `ServerPlayer.refreshTabListName`), colours and all; None shows the name the game would (their nickname or real name). |
| `viewer_entity_spawn` | server | Spawns a client-only entity of `kind` (a type such as `minecraft:shulker` or `minecraft:block_display`) at `pos` for `viewer`'s client alone: |
| `viewer_entity_move` | server | Moves a client-only entity made by `viewer_entity_spawn` to `pos`, in `viewer`'s client only (`TeleportEntity`). |
| `viewer_entity_remove` | server | Removes a client-only entity made by `viewer_entity_spawn` from `viewer`'s client (`RemoveEntities`). |
| `player_hide` | server | Hides that player (a vanish) from the players below permission `level`, or shows them again (None): |
| `player_send_entity_data` | server | Sends one viewer different data for an entity than everyone else has (`ClientboundSetEntityDataPacket` to that player alone): |
| `player_open_menu` | server | Opens a block entity's menu for a connected player (`ServerPlayer.openMenu`). |
| `player_open_mod_menu` | server | Opens content mod menu type `menu` for a connected player from anywhere, with no block (`ServerPlayer.openMenu(provider, extraDataWriter)`): |
| `player_open_station` | server | Opens vanilla workstation menu `menu` for a connected player with no block, as a Java item does with a `ContainerLevelAccess` at the player: |
| `player_back_mod_menu_slots` | server | Backs the container slots of the mod menu `window` that `player_open_mod_menu` opened for the player with storage that is not a block entity (arismoko/horizon#3385; NeoForge's `StackCopySlot` and `ResourceHandlerSlot`): |
| `player_send_map` | server | Sends the player `uuid` the whole picture of map `map_id`: |
| `player_show_dialog` | server | Opens `dialog` on the player's screen: |
| `player_show_dialog_id` | server | Opens the dialog `id` of the `minecraft:dialog` registry (a world pack's included, `mymod:shop`, or a vanilla one with or without `minecraft:`) on the player's screen, as `/dialog show` does. |
| `player_clear_dialog` | server | Closes the dialog the player's client shows (`/dialog clear`, `ServerPlayer.closeDialog`); nothing happens when it shows none. |
| `player_set_abilities` | server | Stores a server player's `Abilities` and tells their client (`ServerPlayer.onUpdateAbilities`). |
| `player_perform_action` | server | A fake player acts as a player does, through the game's own path for the action (`ServerGamePacketListenerImpl.handleUseItemOn` / `handleUseItem` / `handleInteract`'s ATTACK, and `ServerPlayerGameMode.destroyBlock`), as |
| `player_perform_action_scoped` | server | A machine's one use on the persistent actor, with its private state put back even when the action refuses. |
| `player_set_item_cooldown` | server | `ItemCooldowns.addCooldown(group, ticks)`: |
| `player_remove_item_cooldown` | server | `ItemCooldowns.removeCooldown(group)`: |
| `player_set_exp_cooldown` | server | Sets `Player.takeXpDelay`: |
| `player_set_warden_warning_cooldown` | server | Sets the player's `WardenSpawnTracker.cooldownTicks`: |
| `player_trigger_criterion` | server | Fires the mod's criteria trigger `trigger` (`mymod:pipe_connected`) for `player`: |
| `player_trigger_summoned_entity` | server | Fires vanilla's `minecraft:summoned_entity` trigger for `player` with `entity` as the summoned one (`SummonedEntityTrigger.trigger`): |
| `player_trigger_sheared_equipment` | server | Fires vanilla's `minecraft:player_sheared_equipment` trigger (`CriteriaTriggers.PLAYER_SHEARED_EQUIPMENT`) for the player, who sheared `stack` off `entity`: |
| `player_trigger_block_use` | server | The engine fires `any_block_use` once when the enclosing block use consumes. |
| `player_trigger_item_used_on_block` | server | `original` is copied after a before-block PASS and before block/item effects. |
| `player_trigger_consume_item` | server | (`CriteriaTriggers.CONSUME_ITEM.trigger`). |
| `player_set_last_death_location` | server | `Player.setLastDeathLocation`: |
| `player_feed` | server | `FoodData.eat(nutrition, saturationModifier)`: |
| `player_add_exhaustion` | server | `Player.causeFoodExhaustion`: |
| `player_set_food_level` | server | `FoodData.setFoodLevel`: |
| `player_set_saturation` | server | `FoodData.setSaturation`: |
| `player_set_exhaustion` | server | Sets the exhaustion as it is (Paper's `HumanEntity#setExhaustion`; vanilla's `FoodData` only adds to it). |
| `player_set_experience_points` | server | `ServerPlayer.setExperiencePoints`: |
| `player_set_experience_levels` | server | `ServerPlayer.setExperienceLevels`: |
| `player_set_game_mode` | server | Changes a player's game mode as `ServerPlayer.setGameMode` and `/gamemode` do, including the cancellable change hook and ability updates. |
| `player_set_selected_slot` | server | `Inventory.setSelectedSlot`: |
| `player_crafting_changed` | server | Makes the player's crafting results again from their grids, as `AbstractContainerMenu.slotsChanged` does after a change to a grid, and tells their client: |
| `player_drop_stack` | server | `Player.drop(stack, false, thrown_by_player)`: |
| `player_remove_fake` | server | Remove a fake without treating it as a disconnect or saving it. |
| `player_award_stat` | server | `Player.awardStat(stat, amount)`: |
| `player_reset_stat` | server | `Player.resetStat`: sets the statistic back to 0, which scoreboard criteria follow. |
| `player_award_recipes` | server | `ServerPlayer.awardRecipes`, as `/recipe give` does: |
| `player_reset_recipes` | server | `ServerPlayer.resetRecipes`, as `/recipe take` does. |
| `player_give_experience_points` | server | `ExperienceOrb.playerTouch`: |
| `player_give_levels` | server | `Player.giveExperienceLevels`: |
| `player_add_experience_points` | server | `Player.giveExperiencePoints` as it is: |
| `player_repair_items` | server | `ExperienceOrb.repairPlayerItems`: |
| `player_stop_sound` | server | `StopSoundCommand` for one player: |
| `player_play_sound` | server | `PlaySoundCommand` for one player: |
| `player_set_chunk_areas` | server | The calling mod's chunk areas for this player, in place of the ones it asked before; an empty slice withdraws them, and other mods' areas stay. |
| `player_set_view_center` | server | Centres the player's chunk tracking on `center`, a chunk of their own level, as `ServerPlayer.setCamera` does for a camera entity but without moving the player: |
| `player_destroy_block` | server | `ServerPlayerGameMode.destroyBlock`: |
| `player_break_allowed` | server | Whether the player may break the block at `pos` as far as the mods say, without breaking it: |
| `player_simulate_move` | both | Simulate one client movement tick for this server player without changing the player. |
| `player_respawn` | server | Respawns a dead player as their client's Respawn button does (`ServerGamePacketListenerImpl.handleClientCommand`'s `PERFORM_RESPAWN`, then `PlayerList.respawn`): |
| `player_take_packet_counts` | server | The play packets the player's connection sent and received since the last call while packets were counted (`count_packets`), by direction (sent first) then id; clears them. |
| `player_ack_block_changes` | server | Acknowledges the player's block actions up to `sequence` (`ServerGamePacketListenerImpl.ackBlockChangesUpTo`), for a mod that handled one itself, such as an editor's own message: |
| `player_show_block` | server | Shows that player alone `state` at `pos` in their level (`ClientboundBlockUpdatePacket` to their client; Paper's `Player.sendBlockChange`), at once. |
| `player_push_resource_pack` | server | Offers that player's client a resource pack while they play (`ClientboundResourcePackPushPacket`; Paper's `Player.sendResourcePacks`). |
| `player_pop_resource_pack` | server | Takes the resource pack `id` off that player's client (`ClientboundResourcePackPopPacket`; Paper's `Player.removeResourcePack`), or with None every pack the server pushed to them, the `server.properties` pack included. |
| `player_place_block` | server | Writes `state` at `pos` in `level` for the player, for a state the mod already chose (an editor's or a schematic's). |
| `player_set_inventory_slot` |  | Numbers: 0..35 main (0..8 hotbar), 36..39 feet to head, 40 offhand, 41 body, 42 saddle. |
| `player_update_inventory_slot` | server | The stack in inventory slot `slot` (`player_inventory_slots`' numbers) changed in place, as vanilla's and NeoForge mods' code edits the slot's own stack (`ItemStack.set`, `hurtAndBreak`, an energy item being charged in a |
| `player_set_ender_chest_slot` | server | `PlayerEnderChestContainer.setItem(slot, stack)`: |
| `player_give_stack` | server | Gives `stack` as `/give` does, components and all: |
| `player_set_persistent_data` | server | Replaces the compound mods keep on a server player (`player_persistent_data`) with `data`; an empty compound takes it away. |
| `player_set_advancements` | server | Replaces a server player's advancement progress with `json` (the text `player_advancements` gives, or another server's file), as `PlayerAdvancements.reload` then `applyFrom` load a file: |
| `player_set_profile_property` | server | Sets property `name` of the player's game profile (`textures` for a skin: |
| `player_refresh` | server | Sends the player to the other players again, as Paper's `hidePlayer` then `showPlayer` does: |
| `player_set_statistics` | server | Replaces all of the player's statistics with `json` (the text `player_statistics` gives, or another server's `stats/<uuid>.json`), as `StatsCounter.setValue` for each (Paper's `Player.setStatistic`): |
| `player_set_velocity` | server | Sets a server player's velocity in blocks a tick and tells their client (`Entity.setDeltaMovement` with `hurtMarked`, which sends `ClientboundSetEntityMotionPacket` about the player themselves; Paper's `Player.setVelocit |
| `player_send_resource_pack` | server | Offers the player a resource pack (`ClientboundResourcePackPushPacket` in play, Paper's `Player.setResourcePack(url, hash, required, prompt)`). |
| `player_set_view_distance` | server | Sets how many chunks around the player the server sends and keeps them (Paper's `Player.setViewDistance`), from 2 up to the server's view distance; a value outside is clamped, as `ChunkMap.getPlayerViewDistance` clamps w |
| `player_select_entities` | server | Resolves the selector `token` (`@a`, `@e[type=villager]`, `@p`, a player name) as a command the player ran would: |
| `player_try_pick_item` | server | `ServerGamePacketListenerImpl.tryPickItem`: |
| `player_attack` | server | The player attacks `target` with the stack in `hand`: |
| `player_lunge_forward` | server | `LivingEntity.lungeForwardMaybe`: |

## projectiles

| Method | Side | What |
|---|---|---|
| `spawn_projectile_from_rotation` | server | projectile: snowball, egg, pearl, potion, experience bottle, wind charge, or a registered mod thrown type. |
| `projectile` | server | Narrows an entity to a projectile: |
| `fishing_hook` | server | Narrows an entity to a cast fishing hook. |
| `projectile_set_owner` | server | `Projectile.setOwner`. |
| `projectile_deflect` | server | `Projectile.deflect(deflection, by, newOwner, byAttack, power)`, with `power` per axis, through `Projectile::deflect` for the projectile list (the engine path gameplay uses). |
| `projectile_set_pickup` | server | Sets `AbstractArrow.pickup`. |
| `projectile_set_life` | server | Sets `AbstractArrow.life`, the ticks an arrow has been stuck (see `projectile_life`): |
| `projectile_set_pierce_level` | server | `AbstractArrow.setPierceLevel`: |
| `projectile_set_base_damage` | server | `AbstractArrow.setBaseDamage`. |
| `projectile_set_critical` | server | `AbstractArrow.setCritArrow`; clients see the flag at once through the entity data. |

## raids

| Method | Side | What |
|---|---|---|
| `raid_set_omen_level` | server | `Raid.setRaidOmenLevel`: |
| `raid_stop` | server | `Raid.stop`: the raid ends as `stopped` and its boss bar leaves the players; the `raid_state_change` hook fires. |

## recipe_properties

| Method | Side | What |
|---|---|---|
| `mod_recipe_property_contains` | both | Whether a mod-created recipe property set accepts an item ID. |

## recipes

| Method | Side | What |
|---|---|---|
| `recipes_of_type` | both | Published asset/data read: |
| `recipe_types` | both | Published asset/data read: |
| `recipe_ingredient` | both | Published asset/data read: |
| `recipe_result` | both | Published asset/data read: |
| `known_recipes` | both | The `book_id`s of the recipes the player's recipe book holds now (the server's book on a server); empty outside a world. |
| `recipe_book_category` | both | Published asset/data read: |
| `panel_items` | client | Shows the panel beside container screens with these items (at most 8192), as the game's own slots in pages, with a search box; the player's clicks, searches and keys over items come back as `panel_event`. |
| `panel_style` | client | How mod `mod_id`'s item panel (`panel_items`) looks from now on: |
| `panel_search` | client | Replaces mod `mod_id`'s item panel search box text (cut to 50 characters). |
| `place_recipe` | client | Places a recipe in the open screen's grid as a click in the recipe book does (`ServerboundPlaceRecipePacket`): |
| `transfer_recipe` | client | Move available ingredients for a viewer recipe into the open crafting grid, without requiring the recipe to be learned. |
| `transfer_recipe_id` | client | A viewer's "+" for a recipe by its id, into the open menu: |
| `transfer_recipe_check` | client | What `transfer_recipe(book_id)` would do now, worked out by the server without moving anything: |
| `recipe_book_ids` | client | The `book_id`s of the recipe `recipe_id` (`minecraft:stick`), the ids `transfer_recipe`, `transfer_recipe_check`, `place_recipe` and `known_recipes` use: |
| `panel_recipes` | client | Shows these recipes in mod `mod_id`'s panel (`panel_items`) instead of its items, as many as fit a page, under `title` and a back button, with a row of `tabs` between them (each an icon; `tab` is the selected one). |

## recording

| Method | Side | What |
|---|---|---|
| `recording_status` | client | How the session's recording stands now, whoever started it (a mod or `/studio record`): |
| `recording_start` | client | Starts recording the world session's packets, as `/studio record start` does: |
| `recording_stop` | client | Stops the recording, whoever started it, and answers at once with its id, as `replay_open` takes it (empty for a recording started by `/studio record start` under a name no id can hold). |

## recordings

| Method | Side | What |
|---|---|---|
| `recordings` | client | The recordings saved in the game folder's `recordings/`, newest first (by their `date`, then by id): |
| `open_recordings_folder` | client | Opens the recordings folder in the desktop's file manager, creating it first, as the recordings browser's button does. |

## replay

| Method | Side | What |
|---|---|---|
| `replay_state` | client | The replay this window plays, if any, as its clock stands now; none while no replay plays. |
| `replay_open` | client | Asks to open the recording `recording` for playback. |
| `replay_close` | client | Closes the replay at the end of this frame, as Escape does: |
| `replay_pause` | client | Pauses the replay's clock now; pausing a paused replay changes nothing. |
| `replay_resume` | client | Starts the replay's clock again now. |
| `replay_set_speed` | client | Sets the playback speed now: |
| `replay_seek` | client | Moves the replay's clock to `ms` from the recording's start (at most its length) at the end of this frame. |
| `replay_markers` | client | Lists the open replay's ReplayMod bookmarks in timeline order. |
| `replay_add_marker` | client | Atomically adds a bookmark at the open replay's current position and returns it. |
| `replay_replace_markers` | client | Atomically replaces the open replay's bookmarks, ordered by time (ties keep their input order). |
| `replay_read_mod_data` | client | Reads this mod's one opaque entry in the open replay, bound to its package id by the host. |
| `replay_write_mod_data` | client | Atomically replaces this mod's opaque entry in the open replay. |

## resource_packs

| Method | Side | What |
|---|---|---|
| `reload_resource_packs` | client | Loads the client's resources again before the next frame, as F3+T does (`Minecraft.reloadResourcePacks`): |
| `selected_resource_packs` | client | The ids of the player's selected resource packs, the lowest first, as options.txt has them (`PackRepository.getSelectedIds` without the packs a server put on top): |
| `set_selected_resource_packs` | client | Selects the resource packs `ids`, the lowest first, before the next frame (`PackRepository.setSelected`): |
| `available_resource_packs` | client | The ids of every resource pack the player can select, selected or not (`PackRepository.getAvailableIds`): |
| `resource_pack_bytes` | client | The bytes of file `path` of resource pack `pack`, selected or not, as the pack ships it (`PackResources.getRootResource`, `getResource`): |
| `pack_screen_dir` | client | The folder of the pack screen that is up (`PackSelectionScreen.packDir`), where a pack put down shows in its list: |
| `pack_screen_packs` | client | The packs of the pack screen that is up, Resource Packs or Create World's Data Packs, selected or not (`PackSelectionScreen.repository`). |
| `pack_screen_selection` | client | The ids selected on the pack screen that is up, the lowest first. |
| `set_pack_screen_selection` | client | Selects the packs `ids`, the lowest first, on the pack screen that is up: |
| `apply_pack_screen_selection` | client | Applies what the Resource Packs screen that is up has selected and leaves it up: |
| `pack_screen_bytes` | client | As `resource_pack_bytes`, for a pack of the pack screen that is up: |

## resources

| Method | Side | What |
|---|---|---|
| `resource` | both | The winning bytes of resource `id` in `pack_type`'s stack, as `ResourceManager.getResource` answers it: |
| `resource_pack` | both | The pack the winning [`resource`](Self::resource) of `identifier` comes from, as Fabric's `Resource.getFabricPackSource` answers it: |
| `resource_list` | both | The files under folder `folder` of `namespace` in `pack_type`'s stack, those of its folders too, sorted, each as [`resource`](Self::resource) takes it (`ResourceManager.listResources`): |
| `resource_stack` | both | Every selected pack's copy of resource `identifier`, the lowest first, each with its pack's id (`ResourceManager.getResourceStack`): |

## scoreboard

| Method | Side | What |
|---|---|---|
| `team` | server | The team `name` (`Scoreboard.getPlayerTeam`), or None when there is none, for a name that is empty or has a space, and on a client. |
| `add_team` | server | `Scoreboard.addPlayerTeam`, as `/team add`: |
| `team_set_color` | server | `PlayerTeam.setColor`, as `/team modify <team> color`: |
| `team_join` | server | `Scoreboard.addPlayerToTeam`, as `/team join`: |
| `team_leave` | server | `Scoreboard.removePlayerFromTeam`, as `/team leave`: |
| `team_remove` | server | `Scoreboard.removePlayerTeam`, as `/team remove`: |
| `holder_team` | server | `Scoreboard.getPlayersTeam` (`Entity.getTeam`): |
| `team_info` | server | The team's name, colour, options and members (`PlayerTeam`), as `/team list` and `/team modify` show and set them. |

## screens

| Method | Side | What |
|---|---|---|
| `preset_editor` |  | The world-preset editor currently open over Create World, or none. |
| `preset_editor_dimensions` |  | A copy of the open preset editor's working dimension stems. |
| `set_preset_editor_dimensions` |  | Replace the open editor's working dimension stems. |
| `screen_pos` | client | The block of the mod screen that is open (`screen`), as the server named it when the block opened its menu type; None when no mod screen is open. |
| `screen_entity` | client | The mob whose inventory screen is open (`AbstractMountInventoryScreen.mount`): |
| `screen_extra_data` | client | What the block's mod wrote for the mod screen that is open (`menu_extra_data` on the server), empty when it wrote nothing; None when no mod screen is open. |
| `dimension_transition_cause` |  | What started this level load, while `screen` is its selected registered transition screen. |
| `screen_exclusion` | client | Where the open screen draws outside its `rect`, and where mods draw over it: |
| `screen_hovered_item` | client | The id of the item in the slot under the pointer on the open container screen (`AbstractContainerScreen.getHoveredSlot().getItem()`), None over no slot or an empty one. |
| `apply_screen_blur` | client | Requests vanilla's menu background blur for this frame, with a per-frame guard so blur is applied at most once per frame. |
| `menu_blur_radius` | client | The user's configured menu background blur radius (`menuBackgroundBlurriness` in options.txt, usually 0.0 to 10.0; default 5.0). |
| `set_cursor_image` | client | Shows `image` for the mouse pointer whenever it has the shape `shape`, whichever screen, widget or mod asks for it, or the system's own cursor again with `None`. |
| `menu_dragging_stack` | client | The stack a quick-craft drag is spreading over slots right now, as the open inventory screen draws it at the cursor (`AbstractContainerScreen.draggingItem` in the drag-split gesture): |
| `mod_screen_open` | client | Opens a screen of mod `mod_id`'s own over the world: |
| `mod_screen_set_pauses` | client | Makes mod `mod_id`'s own screen, while it is open, pause a single-player game as the pause menu does (`Screen.isPauseScreen`; `false` is the default, how it opens). |
| `mod_screen_close` | client | Closes mod `mod_id`'s own screen, if it is open. |
| `mod_screen_grab_pointer` | client | Grabs (`grab`) or frees the pointer over mod `mod_id`'s own screen, as the world grabs it: |
| `mod_screen_mouse_motion` | client | The motion the grabbed pointer made over mod `mod_id`'s own screen since that screen opened, summed: |
| `close_screen` | client | Closes the open screen as its Escape key does: |
| `open_pause_screen` | client | `Minecraft.setScreen(new PauseScreen(true))`: |
| `forget_slot_click` | client | Forgets the last click on a container screen's slot (`AbstractContainerScreen`'s `lastClickTime` and `doubleclick`): |
| `request_respawn` | client | `LocalPlayer.respawn`, as the death screen's Respawn button: |
| `request_client_quit` |  | Queues the primary window's normal Quit Game action after the current hook dispatch. |
| `preview_loading_overlay` |  | Shows the branded loading overlay over the current screen for `desired_ms` milliseconds starting with its first frame. |
| `open_inventory` | client | Opens the player's inventory as the inventory key does: |
| `open_player_inventory` | client | Opens the player's own inventory (the creative screen in creative), on a horse or a chest boat too, where `open_inventory` and the key open the vehicle's (`setScreen(new InventoryScreen(player))`). |
| `sign_editor` | client | The sign the sign editor is on, its block position and side; None when no sign editor is open or outside a world. |
| `editor_overlay` |  | Copies the active book or sign overlay's client-visible contents. |
| `mod_screen` | client | The mod whose own screen is open, if one is (Escape, or another screen replacing it, closes it). |
| `options_page` | client | Name of the active Options page (`"key_binds"`, `"controls"`, `"main"`, etc.) when `Screen::Options` is open, or `None` when another screen is active. |
| `choose_file` | client | Opens the desktop's own dialog to open or save a file, as `TinyFileDialogs`' does, and returns at once: |
| `open_options_page` | client | Opens a page of Options by the name `options_page` gives it (`"key_binds"`, `"video"`, `"skin"`, `"main"`...), as `setScreen(new KeyBindsScreen(parent, options))` does, over the title screen or in a world. |
| `open_mod_config_screen` | client | Opens the config screen of mod `mod_id`, any mod that has one of its own (`config_screen`), over the open screen, as `setScreen(factory.create(parent))` does with Mod Menu's or NeoForge's factory. |
| `screen_title` | client | The open menu's title (the block's name, or the one it was given), as plain text. |
| `window_focused` | client | The last window focus state reported by the window system. |
| `observed_screen_id` | client | The visible screen's identifier, as used by its render and input hooks. |
| `current_screen` |  | The topmost open screen, including dialogs and prompts, without needing a rendered view. |
| `is_key_down` | client | Whether a specific key is currently held down. |
| `request_screenshot` | client | Takes a screenshot as the screenshot key (F2) does (`Screenshot.grab`): |
| `title_splash` | client | The already selected splash text on the main title screen. |
| `anvil_name` | client | The text in the open anvil screen's name box (`AnvilScreen.name.getValue`). |
| `set_anvil_name` | client | Puts `name` in the open anvil screen's name box, as if the player had typed it over what was there (`EditBox` of 50, characters chat refuses left out): |
| `anvil_name_focused` | client | Whether the open anvil screen's name box has the keyboard (`AnvilScreen.name.isFocused`), as it does when the screen opens. |
| `set_anvil_name_focused` | client | Gives the open anvil screen's name box the keyboard or takes it away (`EditBox.setFocused`), for a text field a mod draws beside it. |
| `editing_book_slot` | client | The inventory slot of the book and quill the open book screen edits or signs: |
| `send_book_edit` | client | Saves `pages` in the book and quill of inventory slot `slot`, or with a `title` signs it, as Done and Sign and Close do (`BookEditScreen.saveChanges`): |

## services

| Method | Side | What |
|---|---|---|
| `commands` |  | The commands service. |
| `levels` |  | The levels service. Not on wasm: |
| `messages` |  | The messages service. |
| `players` |  | The players service. Not on wasm: |
| `profiles` |  | The profiles service. |
| `runtime_levels` |  | The runtime_levels service. |
| `instance_groups` |  | Persistent model groups. |
| `client_session` |  | The client_session service. |
| `render_assets` |  | The render_assets service. |
| `client_server` | client | The connected server, not a stale reconnect target. |
| `client_language` | client | The applied language code, not a pending options selection. |
| `client_latency` | client | The local player's latency in milliseconds as the tab list draws it (`PlayerInfo.getLatency`): |
| `client_tab_list` | client | The player list as the Tab overlay draws it: |
| `client_waypoints` | client | The locator bar's tracked waypoints: |
| `client_titles` | client | The title, subtitle and action bar on screen now. |
| `client_boss_bars` | client | The boss bars the window shows, in the order the server added them: |
| `client_fishing_hook` | client | The local player's fishing hook: |
| `client_frame_stats` | client | Existing local frame counters; None outside a logged-in client world. |
| `refresh_commands` | server | A mod changed the commands it registers (`register_commands`): |
| `feedback` | server | A command's success feedback, routed to its originating source using vanilla's silence, send-command-feedback and block/cart track-output rules. |
| `feedback_logged` | server | [`feedback`](Self::feedback) with `CommandSourceStack.sendSuccess`'s second argument: |
| `run_command` | server | Runs `line` (no slash) as the server's console does: |
| `run_command_with_output` | server | `run_command` with its feedback kept: |
| `detach_reply` | server | Keeps the source of the mod command whose `run_mod_command` listener is running, so the mod can answer it after the command has returned (`reply_later`): |
| `reply_later` | server | Answers the source `handle` kept with `line`, as `feedback` would have inside the command, by what the source is: |
| `command_info` | server | The command `label` names (Paper's `Server.getCommandMap().getCommand(label)`), a leading slash dropped: |
| `command_names` | server | The root names of every command the server answers, mods' and vanilla's (aliases included), sorted, each once. |
| `list_levels` | server | Loaded server levels, in vanilla dimension order. |
| `text_allowed` | server | Whether the server's chat filter (`server.toml` `[chat_filter]`) lets `text` through: |
| `broadcast` | server | A system line in every player's chat and the server's log. |
| `console_log` | server | Writes `line` to the server console and its log at `level` (`Logger.info`, `warning`, `severe`), prefixed with `[mod_id] ` so the line names the mod that wrote it; `mod_id` is the id the mod gives, as the other calls tak |
| `server_players` | server | The players on this server, in the order they joined; in single player that includes the world's owner, who joins its server like any player. |
| `player_by_name` | server | Find a connected player by their account name, case-insensitively. |
| `acting_player` | server | The player whose action or command a hook hears, as their state is swapped in (`run_mod_command`, `right_click_block`, `native_use_on`, `break_block`...): |
| `resolve_name` | server | Resolve a Minecraft account name (`Notch`) through the game's profile resolver: |
| `resolve_id` | server | Resolve an account's UUID through the game's profile resolver, as `resolve_name` does by name. |
| `open` | server | Open the level `id` (`mymod:instance/ab`), in the calling mod's namespace, as `level` describes. |
| `unload` | server | Save and close the level `id` the calling mod opened, keeping its folder, once this server tick's levels have ticked: |
| `delete` | server | Remove the level `id` the calling mod owns, folder and all, once this server tick's levels have ticked. |
| `is_open` | server | Whether the level `id` is open: |
| `reset_vanilla` | server | Regenerate the Overworld, the Nether and the End with `seed`, once this server tick's levels have ticked: |
| `model` | client | Published asset/data read: |
| `render_pipeline` | client | Published asset/data read: |
| `animation` | client | Published asset/data read: |
| `create_group` |  | Allocate up to 16,384 copies, initially length zero. |

## tags

| Method | Side | What |
|---|---|---|
| `tags` |  | The merged-tag service, using load-resolved item and tag keys. |
| `unresolved_fluid_id` | both | The saved name for an engine-issued unresolved fluid. |
| `block_in_tag` | both | Whether the resolved block is in the world's merged block tag, on a client the tag its server sent. |
| `state_outline` | both | The outline of `state` as `BlockState.getShape` answers it with an empty getter at the origin (`EmptyBlockGetter.INSTANCE`, `BlockPos.ZERO`): |
| `state_fluid_state` | both | The fluid state `state` holds (`BlockState.getFluidState`): |
| `fluid_in_tag` | both | Whether `fluid` is in the fluid tag `tag` (`FluidState.is(TagKey)`, `minecraft:water` or `water`), over the merged fluid tags, on a client those its server sent. |
| `fluid_is_same` | both | Whether `fluid` and `other` are the same fluid (`Fluid.isSame`): |
| `fluid_bucket` | both | The bucket item that picks `fluid` up (`Fluid.getBucket`), `minecraft:water_bucket` for water and flowing water. |
| `fluid_pickup_sound` | both | The sound event a bucket plays as it picks `fluid` up (`Fluid.getPickupSound`), `minecraft:item.bucket.fill_lava` for lava and flowing lava. |
| `fluid_empty_sound` | both | The sound event a bucket plays as it empties `fluid` (`BucketItem.playEmptySound`, the `BUCKET_EMPTY` sound of NeoForge's `FluidType`), `minecraft:item.bucket.empty_lava` for lava and flowing lava and `minecraft:item.buc |

## text

| Method | Side | What |
|---|---|---|
| `text_from_json` | both | Reads a text component as `/tellraw` and `ComponentSerialization.CODEC` take it: |
| `text_from_legacy` | both | Reads legacy formatting codes (`§a`, `§l`, `§r`...) as the font draws them (`Style.applyLegacyFormat`; Bukkit's `ChatColor` strings): |
| `text_to_nbt` | both | The text as item components and block entities store it (`ComponentSerialization` to NBT): |
| `text_from_nbt` | both | The text an item component or a block entity stores (`ComponentSerialization` from NBT): |
| `text_string` | server | `Component.getString()`: |

## title_request

| Method | Side | What |
|---|---|---|
| `request_title` | client | Asks the title for what its main page's buttons do, for a mod that draws its own page there (it cancels `screen_render_pre` on the `title` screen and takes the clicks in the screen input hooks): |
| `refresh_title_lists` | client | Fills the open world or server list again at the title's next frame, in the order `world_list_order` or `server_list_order` gives it then; the selection stays on its row. |

## window_icon

| Method | Side | What |
|---|---|---|
| `set_window_icon` | client | Puts `png` (an RGBA or palette PNG, read from the mod's own resources with `resource`) on the game window's title bar and, on Windows, the taskbar, as `Window.setIcon` does for a modpack's brand. |
| `set_fullscreen` | client | Sets the window mode, as `Window.setMode` leaves it: |
| `fullscreen_mode` | client | The window mode now (`Window.isFullscreen` and `isExclusiveFullscreen`): |

## world_edit

| Method | Side | What |
|---|---|---|
| `edit_blocks` | server | For a server mod: the runs made at once, straight into the chunks of the authoritative level `dimension` (the one being ticked, as for `native_set_block`), with what `fill ... |
| `upgrade_block_entity_nbt` | server | A block entity's data saved at `data_version` (a schematic's, a structure file's, an older world's), upgraded as the chunk loader upgrades a block entity of a chunk of that version: |
| `upgrade_entity_nbt` | server | An entity's data saved at `data_version`, upgraded as the entity chunk loader upgrades an entity of a chunk of that version: |
| `upgrade_block_state_nbt` | server | A block state's NBT (`{Name, Properties}`) saved at `data_version`, upgraded as the datafixers upgrade a block state of a chunk of that version: |
| `data_fix` | server | One saved value of `kind` at `from_version`, upgraded by the game's datafixers as `upgrade_block_state_nbt`, `upgrade_block_entity_nbt` and `upgrade_entity_nbt` do it. |
| `surface_heights` | server | For a server mod: each column's height by `heightmap` in the authoritative level `dimension` (the one being ticked), none for a column not loaded. |
| `read_columns` | server | For a server mod: `below` blocks under and `above` blocks from each column's height by `heightmap`, as a palette of complete `BlockState` values and indexes, with biome tints (air outside the column and in columns not lo |
| `terrain_surface` | server | For a server mod: what the generator makes at each of `columns` of the level `dimension` (the one being ticked) before its features are placed, whether or not the chunk is loaded: |
| `structure_template` | server | For a server mod: structure template `id` (`mymod:hut`, found as `StructureTemplateManager.get` finds it: |

## world_request

| Method | Side | What |
|---|---|---|
| `request_world` | client | Asks the player whether to open `saves/<folder>` the way the title screen's Play button does: |
