package com.example.fixturemod;

import net.minecraft.world.level.block.Block;

public class GlowBlock extends Block {
    @Override
    public int getLightEmission() {
        return 12;
    }
}
