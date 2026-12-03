package com.example.fixturemod;

import java.util.function.ToIntFunction;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.level.block.state.BlockState;
import net.neoforged.fml.config.ModConfig;
import net.neoforged.neoforge.common.ModConfigSpec;

public class FixtureConfig {
    public static final String FILE = "fixturemod-common.toml";
    public static final ModConfig.Type TYPE = ModConfig.Type.COMMON;
    public static final ModConfigSpec SPEC = new ModConfigSpec();
    public static final CreativeModeTab TAB = new CreativeModeTab();
    public static final ToIntFunction<BlockState> LIGHT = state -> 15;
}
