# Wanted Horizon APIs (gap list, ranked)

Built by `tools/import_hopper.py` from Hopper's `missing/` entries and survey ([Hopper](https://github.com/hopper-rust/hopper), MIT). Ranked by how many of the 100 most downloaded Fabric/NeoForge client mods (Modrinth, 26.x) Hopper's survey found needing them; use it to pick what `gap-reporter` writes first. Hopper targets upstream Horizon and Sunrise: `fork` says whether the Sunrise name it cites exists in the fork.

## Mapped, but no Horizon API

| mods | entry | what | Sunrise has | in the fork | notes | source |
|---|---|---|---|---|---|---|
| 4 | `missing/camera-is-detached` | `Camera.isDetached` |  |  | Mods that draw your own body in first person usually make the game think the camera is detached. Horizon has no hook for this: First Person Body patches the game with native mixins (own_body_in_view, player_model_geometr | hopper:library/missing/camera-is-detached.toml |
| 4 | `missing/packet-listener-connection` | `ClientPacketListener.getConnection` |  |  | No connection object: payloads are sent with their token and vanilla packets with host.send_packet. Packet counts and the remote address aren't there; host.client_session().client_server() has the address that was joined | hopper:library/missing/packet-listener-connection.toml |
| 4 | `missing/system-toast-add` | `SystemToast.add` | `host.add_toast` | no | Horizon has no host function to show a toast yet. toast_add only lets a mod change or cancel toasts the game shows. | hopper:library/missing/system-toast-add.toml |
| 4 | `mixins/particle-engine-create-particle` | `ParticleEngine.createParticle` | `client_particle_add` | no | Horizon has no hook when a particle is added to the client's world. | hopper:library/mixins/particle-engine-create-particle.toml |
| 3 | `missing/own-arm-with-item` | `FirstPersonHandsAndItemsRenderer.submitArmWithItem` |  |  | Drawing the player's own arm, with their skin, under a held item. Not in mod API 0.2: Living Hands patches hand_geometry to read the skin. The request was closed as done on 2026-11-24; recheck with the next SDK. | hopper:library/missing/own-arm-with-item.toml |
| 2 | `mixins/block-animate-tick` | `Block.animateTick` | `animate_tick` | yes | Horizon has no hook for a block's random display tick (its ambient particles and sounds). | hopper:library/mixins/block-animate-tick.toml |
| 2 | `mixins/humanoid-model-setup-anim` | `HumanoidModel.setupAnim` | `humanoid_setup_anim` | no | Horizon has no hook inside HumanoidModel.setupAnim: arm poses of the mod's own go through get_arm_pose and arm_pose_transform, and other part rotations can't be changed. | hopper:library/mixins/humanoid-model-setup-anim.toml |
| 1 | `missing/chat-history-limit` | `ChatComponent.addMessageToQueue` | `host.set_chat_history_limit` | no | Chat-history mods raise the 100-message cap these methods trim to. Horizon has no setting for it. | hopper:library/missing/chat-history-limit.toml |
| 1 | `missing/packet-listener-server-brand` | `ClientPacketListener.serverBrand` |  |  | No API gives the server's brand (vanilla, Paper, ...). | hopper:library/missing/packet-listener-server-brand.toml |
|  | `draw/gui-toast-manager` | `Gui.toastManager` | `host.add_toast` | no | Horizon has no host function to show a toast yet; toast_add only changes or cancels the game's own. | hopper:library/draw/gui-toast-manager.toml |
|  | `draw/player-advancements-award` | `PlayerAdvancements.award` | `host.player_award_advancement` | no | Horizon's API can read a player's advancement progress but not award one yet. | hopper:library/draw/player-advancements-award.toml |
|  | `events/neoforge-block-extension-is-scaffolding` | `IBlockExtension.isScaffolding` | `is_scaffolding` | yes | Horizon has no hook for a block that acts as scaffolding. | hopper:library/events/neoforge-block-extension-is-scaffolding.toml |
|  | `events/neoforge-block-extension-map-color` | `IBlockExtension.getMapColor` | `map_color` | yes | Horizon can read a block state's map colour but a mod can't change it. | hopper:library/events/neoforge-block-extension-map-color.toml |
|  | `events/neoforge-chunk-data-events` | `ChunkDataEvent.Load` | `chunk_data_load` | yes | Horizon has no hook for reading or writing a chunk's saved data. Chunk attachments with a codec save with the chunk. | hopper:library/events/neoforge-chunk-data-events.toml |
|  | `events/neoforge-custom-weather-tick-rain` | `CustomWeatherEffectRenderer.tickRain` | `tick_weather_effects` | no | Horizon has no hook to replace the rain's splash and sound tick. | hopper:library/events/neoforge-custom-weather-tick-rain.toml |
|  | `events/neoforge-item-extension-gaze-disguise` | `IItemExtension.isGazeDisguise` | `gaze_disguise` | no | Horizon has no hook for worn items that hide the player from endermen's and creakings' gaze. | hopper:library/events/neoforge-item-extension-gaze-disguise.toml |
|  | `events/neoforge-render-state-modifiers` | `RegisterRenderStateModifiersEvent` | `register_render_state_modifiers` | no | Horizon has no way to add your own data to an entity's render state. | hopper:library/events/neoforge-render-state-modifiers.toml |
|  | `mixins/player-model-setup-anim` | `PlayerModel.setupAnim` | `humanoid_setup_anim` | no | No hook inside PlayerModel.setupAnim: arm poses of the mod's own go through get_arm_pose and arm_pose_transform, render_living_post reads the posed parts to attach things, and other part rotations can't be changed. | hopper:library/mixins/player-model-setup-anim.toml |

## Classes the surveyed mods use that Hopper does not know

By number of mods. `our rows` is how many `java-map.tsv` rows the porter has for that class (0 means our translator has nothing either).

| mods | class | members used most | our rows |
|---|---|---|---|
| 49 | `net.minecraft.client.Minecraft` | `gameRenderer` (22), `getTextureManager` (21), `getDeltaTracker` (13), `isSameThread` (11), `keyboardHandler` (10), `getEntityRenderDispatcher` (9) | 0 |
| 26 | `net.minecraft.client.gui.GuiGraphicsExtractor` | `blit` (16), `requestCursor` (6), `textRendererForWidget` (3), `scissorStack` (3), `nextStratum` (3), `<init>` (3) | 0 |
| 26 | `net.minecraft.client.renderer.RenderPipelines` | `GUI_TEXTURED` (22), `GUI` (6), `TEXT` (4), `TEXT_POLYGON_OFFSET` (3), `TEXT_SEE_THROUGH` (3), `register` (3) | 0 |
| 24 | `net.minecraft.client.renderer.GameRenderer` | `mainCamera` (13), `mainRenderTarget` (10), `gameRenderState` (5), `lightmap` (3), `featureRenderDispatcher` (2), `getAppliedPostEffects` (2) | 0 |
| 20 | `net.minecraft.world.level.Level` | `registryAccess` (6), `dimensionTypeRegistration` (5), `getBlockEntity` (5), `getEntity` (5), `environmentAttributes` (4), `getChunkSource` (4) | 18 |
| 17 | `net.minecraft.client.gui.components.AbstractWidget` | `getMessage` (7), `active` (6), `extractRenderState` (6), `<init>` (6), `setMessage` (5), `setWidth` (5) | 0 |
| 16 | `net.minecraft.client.gui.Hud` | `getChat` (10), `setOverlayMessage` (6), `getBossOverlay` (3), `toggle` (3), `setTimes` (1), `resetTitleTimes` (1) | 0 |
| 15 | `com.mojang.blaze3d.Blaze3D` | `openUri` (10), `openPath` (3), `getTime` (3) | 0 |
| 15 | `com.mojang.blaze3d.systems.RenderSystem` | `getDevice` (14), `getSamplerCache` (9), `getDynamicUniforms` (8), `bindDefaultUniforms` (7), `getCompiledPipeline` (6), `getModelViewStack` (6) | 0 |
| 15 | `com.mojang.blaze3d.vertex.PoseStack` | `<init>` (10), `popPose` (10), `pushPose` (10), `translate` (9), `last` (7), `scale` (5) | 0 |
| 15 | `com.mojang.blaze3d.vertex.VertexConsumer` | `addVertex` (11), `setColor` (11), `setUv` (8), `setNormal` (7), `setLight` (5), `setLineWidth` (4) | 0 |
| 15 | `com.mojang.renderpearl.api.pipeline.RenderPipeline` | `builder` (10), `getLocation` (5), `getVertexFormatBinding` (4), `getVertexFormatBindings` (2), `getPrimitiveTopology` (2), `getColorTargetStates` (1) | 0 |
| 15 | `net.minecraft.client.Camera` | `position` (11), `attributeProbe` (6), `entity` (4), `xRot` (3), `rotation` (3), `getFluidInCamera` (2) | 0 |
| 15 | `net.minecraft.client.renderer.texture.AbstractTexture` | `getTextureView` (8), `getTexture` (6), `<init>` (4), `getSampler` (4), `close` (1), `releaseTextures` (1) | 0 |
| 15 | `net.minecraft.core.RegistryAccess` | `lookupOrThrow` (8), `EMPTY` (4), `createSerializationContext` (3), `equals` (1), `lookup` (1), `get` (1) | 0 |
| 14 | `net.fabricmc.fabric.api.resource.v1.ResourceLoader` | `get` (14), `registerReloadListener` (13), `addListenerOrdering` (3), `registerBuiltinPack` (2) | 0 |
| 13 | `com.mojang.renderpearl.api.device.GpuDevice` | `createCommandEncoder` (10), `createBuffer` (8), `getDeviceInfo` (6), `createTextureView` (4), `createTexture` (3), `createSampler` (2) | 0 |
| 13 | `net.minecraft.client.gui.components.Tooltip` | `create` (13) | 0 |
| 13 | `net.minecraft.client.gui.components.events.GuiEventListener` | `keyPressed` (4), `setFocused` (4), `mouseDragged` (2), `charTyped` (2), `keyReleased` (2), `getCurrentFocusPath` (1) | 0 |
| 13 | `net.minecraft.client.renderer.state.level.LevelRenderState` | `cameraRenderState` (8), `entityRenderStates` (5), `gameTime` (3), `skyRenderState` (3), `worldPartialTicks` (2), `<init>` (1) | 0 |
| 12 | `net.minecraft.client.gui.Gui` | `toastManager` (8), `overlay` (3), `setOverlay` (1), `openChatScreen` (1), `getChat` (1), `splashManager` (1) | 0 |
| 12 | `net.minecraft.client.gui.components.AbstractSelectionList` | `<init>` (3), `extractListItems` (1), `extractListBackground` (1), `extractListSeparators` (1), `getRowWidth` (1), `scrollBarX` (1) | 0 |
| 12 | `net.minecraft.client.gui.components.AbstractSelectionList$Entry` | `<init>` (2), `getContentBottom` (1), `getContentHeight` (1), `getContentRight` (1), `getContentWidth` (1), `getContentX` (1) | 2 |
| 12 | `net.minecraft.client.player.AbstractClientPlayer` | `getGameProfile` (2), `isScoping` (2), `getSkin` (2), `getId` (1), `isSpectator` (1), `getInventory` (1) | 0 |
| 12 | `net.minecraft.client.renderer.texture.TextureAtlasSprite` | `contents` (9), `getU0` (5), `getU1` (5), `getV0` (5), `getV1` (5), `getU` (4) | 0 |
| 12 | `net.minecraft.core.Direction$Axis` | `X` (10), `Y` (10), `Z` (10), `ordinal` (5), `values` (5), `isHorizontal` (2) | 7 |
| 12 | `net.minecraft.core.component.DataComponentMap` | `get` (6), `EMPTY` (4), `builder` (3), `hashCode` (2), `has` (2), `iterator` (1) | 0 |
| 12 | `net.minecraft.core.component.DataComponents` | `EQUIPPABLE` (5), `BUNDLE_CONTENTS` (4), `BLOCK_ENTITY_DATA` (3), `CONTAINER` (3), `ITEM_MODEL` (2), `ITEM_NAME` (2) | 0 |
| 12 | `net.minecraft.nbt.CompoundTag` | `<init>` (8), `contains` (6), `isEmpty` (6), `putString` (6), `getListOrEmpty` (6), `put` (6) | 28 |
| 12 | `net.minecraft.world.entity.player.Inventory` | `getItem` (5), `getNonEquipmentItems` (3), `getSelectedItem` (3), `player` (2), `setItem` (2), `isHotbarSlot` (2) | 0 |
| 12 | `net.minecraft.world.level.block.entity.BlockEntity` | `getBlockPos` (6), `getLevel` (6), `getType` (6), `getBlockState` (5), `<init>` (2), `loadWithComponents` (2) | 4 |
| 12 | `net.minecraft.world.phys.AABB` | `maxX` (7), `maxY` (7), `maxZ` (7), `minX` (7), `minY` (7), `minZ` (7) | 0 |
| 11 | `com.mojang.blaze3d.vertex.DefaultVertexFormat` | `BLOCK` (5), `POSITION_TEX` (5), `POSITION_COLOR` (4), `PARTICLE` (3), `POSITION` (3), `POSITION_TEX_COLOR` (3) | 0 |
| 11 | `net.minecraft.client.gui.navigation.ScreenRectangle` | `<init>` (10), `height` (5), `empty` (4), `width` (4), `intersection` (4), `bottom` (3) | 0 |
| 11 | `net.minecraft.client.renderer.rendertype.RenderType` | `hasBlending` (4), `isOutline` (3), `create` (3), `forceSolidModelPhase` (2), `format` (2), `toString` (2) | 0 |
| 11 | `net.minecraft.client.renderer.state.level.CameraRenderState` | `pos` (7), `projectionMatrix` (5), `viewRotationMatrix` (5), `depthFar` (4), `hudFov` (4), `entityRenderState` (3) | 0 |
| 11 | `net.minecraft.client.resources.model.geometry.BakedQuad` | `materialInfo` (6), `direction` (4), `<init>` (2), `packedUV` (2), `position0` (2), `position1` (2) | 0 |
| 11 | `net.minecraft.core.HolderLookup$Provider` | `lookup` (2), `lookupOrThrow` (2) | 0 |
| 11 | `net.minecraft.server.packs.resources.PreparableReloadListener` | `getName` (1), `prepareSharedState` (1), `reload` (1) | 0 |
| 11 | `net.minecraft.world.inventory.AbstractContainerMenu` | `slots` (8), `getCarried` (4), `containerId` (3), `getType` (3), `<init>` (1), `broadcastChanges` (1) | 0 |
| 10 | `com.mojang.blaze3d.vertex.PoseStack$Pose` | `pose` (6), `normal` (2), `set` (2), `transformNormal` (1), `translate` (1), `<init>` (1) | 0 |
| 10 | `com.mojang.datafixers.Products$P2` | `apply` (10) | 0 |
| 10 | `com.mojang.renderpearl.api.commands.CommandEncoder` | `createRenderPass` (7), `writeToBuffer` (4), `writeToTexture` (3), `clearColorAndDepthTextures` (3), `clearColorTexture` (3), `clearDepthTexture` (2) | 0 |
| 10 | `com.mojang.renderpearl.api.pipeline.RenderPipeline$Builder` | `build` (10), `withLocation` (10), `withColorTargetState` (9), `withBindGroupLayout` (8), `withDepthStencilState` (8), `withFragmentShader` (8) | 11 |
| 10 | `com.mojang.renderpearl.api.pipeline.RenderPipeline$Snippet` |  | 0 |
| 10 | `com.mojang.renderpearl.api.vertex.VertexFormat` | `getVertexSize` (8), `builder` (3), `getElements` (3), `getElement` (2), `contains` (1), `equals` (1) | 0 |
| 10 | `net.minecraft.client.gui.components.Button$CreateNarration` |  | 0 |
| 10 | `net.minecraft.client.gui.screens.inventory.AbstractContainerScreen` | `getMenu` (7), `<init>` (3), `charTyped` (1), `keyPressed` (1), `keyReleased` (1), `rebuildWidgets` (1) | 0 |
| 10 | `net.minecraft.client.renderer.block.dispatch.BlockStateModel` | `collectParts` (6), `particleMaterial` (3), `emitQuads` (2), `hasMaterialFlag` (1), `materialFlags` (1) | 0 |
| 10 | `net.minecraft.client.renderer.entity.EntityRenderer` | `<init>` (6), `createRenderState` (2), `extractRenderState` (2), `extractShadow` (1), `shouldShowName` (1), `submit` (1) | 0 |
| 10 | `net.minecraft.client.resources.sounds.SimpleSoundInstance` | `forUI` (10), `<init>` (1) | 0 |
| 10 | `net.minecraft.client.sounds.SoundEngine` |  | 0 |
| 10 | `net.minecraft.client.sounds.SoundEngine$PlayResult` |  | 0 |
| 10 | `net.minecraft.core.HolderLookup` | `get` (1) | 0 |
| 10 | `net.minecraft.network.chat.FormattedText` | `of` (4), `getString` (4), `visit` (3), `composite` (2), `EMPTY` (1), `STOP_ITERATION` (1) | 0 |
| 10 | `net.minecraft.server.packs.resources.PreparableReloadListener$PreparationBarrier` | `wait` (8) | 0 |
| 10 | `net.minecraft.server.packs.resources.PreparableReloadListener$SharedState` | `resourceManager` (8), `get` (3), `set` (2), `<init>` (2) | 0 |
| 10 | `net.minecraft.util.LightCoordsUtil` | `getLightCoords` (3), `pack` (3), `block` (2), `smoothBlend` (1), `smoothWeightedBlend` (1), `withBlock` (1) | 0 |
| 10 | `net.minecraft.world.InteractionHand` | `MAIN_HAND` (9), `OFF_HAND` (6), `values` (2), `hashCode` (1), `name` (1), `ordinal` (1) | 0 |
| 10 | `net.minecraft.world.entity.EquipmentSlot` | `HEAD` (7), `LEGS` (6), `CHEST` (6), `MAINHAND` (6), `FEET` (5), `OFFHAND` (5) | 0 |

## Mixin targets with no mapping

| mods | target |
|---|---|
| 10 | `net.minecraft.client.Minecraft` |
| 7 | `net.minecraft.client.gui.screens.inventory.AbstractContainerScreen` |
| 6 | `net.minecraft.client.renderer.GameRenderer` |
| 5 | `net.minecraft.client.renderer.LevelRenderer` |
| 4 | `net.minecraft.client.particle.Particle` |
| 4 | `net.minecraft.client.particle.ParticleEngine` |
| 4 | `net.minecraft.client.particle.ParticleEngine#tick` |
| 4 | `net.minecraft.client.renderer.entity.PaintingRenderer#submit` |
| 4 | `net.minecraft.client.renderer.extract.LevelExtractor#extract` |
| 4 | `net.minecraft.client.renderer.extract.LevelExtractor#extractVisibleEntities` |
| 4 | `net.minecraft.client.renderer.feature.ModelFeatureRenderer#prepareModel` |
| 4 | `net.minecraft.world.item.Item` |
| 3 | `com.mojang.blaze3d.vertex.BufferBuilder` |
| 3 | `net.minecraft.client.MouseHandler` |
| 3 | `net.minecraft.client.MouseHandler#grabMouse` |
| 3 | `net.minecraft.client.gui.Gui` |
| 3 | `net.minecraft.client.gui.components.AbstractWidget` |
| 3 | `net.minecraft.client.main.Main#main` |
| 3 | `net.minecraft.client.multiplayer.ClientChunkCache` |
| 3 | `net.minecraft.client.particle.ParticleEngine#extract` |
| 3 | `net.minecraft.client.renderer.PostChain` |
| 3 | `net.minecraft.client.renderer.entity.EntityRenderDispatcher` |
| 3 | `net.minecraft.client.renderer.entity.layers.WingsLayer#submit` |
| 3 | `net.minecraft.client.renderer.entity.state.EntityRenderState` |
| 3 | `net.minecraft.client.renderer.item.ItemStackRenderState$LayerRenderState#submit` |
| 3 | `net.minecraft.client.renderer.texture.SpriteContents` |
| 3 | `net.minecraft.client.renderer.texture.TextureAtlasSprite` |
| 2 | `com.mojang.blaze3d.platform.SDLEventHandler#handleMouseMotionEvent` |
| 2 | `com.mojang.blaze3d.platform.SDLEventHandler#handleTextEditingEvent` |
| 2 | `com.mojang.blaze3d.systems.RenderSystem` |

## Library mods ports would depend on

| mods | class |
|---|---|
| 3 | `dev.isxander.yacl3.gui.YACLScreen` |
| 3 | `me.shedaniel.autoconfig.event.ConfigSerializeEvent` |
| 3 | `me.shedaniel.autoconfig.event.ConfigSerializeEvent$Save` |
| 3 | `me.shedaniel.clothconfig2.gui.entries.BooleanListEntry` |
| 3 | `me.shedaniel.clothconfig2.impl.builders.IntSliderBuilder` |
| 3 | `me.shedaniel.clothconfig2.impl.builders.TextDescriptionBuilder` |
| 2 | `dev.isxander.yacl3.api.ButtonOption` |
| 2 | `dev.isxander.yacl3.api.ButtonOption$Builder` |
| 2 | `dev.isxander.yacl3.api.Controller` |
| 2 | `dev.isxander.yacl3.api.LabelOption` |
| 2 | `dev.isxander.yacl3.api.NameableEnum` |
| 2 | `dev.isxander.yacl3.api.OptionEventListener` |
| 2 | `dev.isxander.yacl3.api.OptionEventListener$Event` |
| 2 | `dev.isxander.yacl3.api.OptionGroup` |
| 2 | `dev.isxander.yacl3.api.controller.EnumControllerBuilder` |
| 2 | `dev.isxander.yacl3.api.utils.Dimension` |
| 2 | `dev.isxander.yacl3.config.v2.api.ConfigClassHandler` |
| 2 | `dev.isxander.yacl3.config.v2.api.ConfigClassHandler$Builder` |
| 2 | `dev.isxander.yacl3.config.v2.api.serializer.GsonConfigSerializerBuilder` |
| 2 | `dev.isxander.yacl3.gui.AbstractWidget` |
