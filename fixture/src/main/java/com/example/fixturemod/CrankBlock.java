package com.example.fixturemod;

import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.RenderShape;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;

public class CrankBlock extends Block {
    public static final Object WL = BlockStateProperties.WATERLOGGED;

    public void onPlace() {}

    public Object getShape() {
        return null;
    }

    public void animateTick() {}

    public RenderShape getRenderShape() {
        return RenderShape.ENTITYBLOCK_ANIMATED;
    }
}
