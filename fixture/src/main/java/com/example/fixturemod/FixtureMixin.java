package com.example.fixturemod;

import net.minecraft.server.MinecraftServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;

@Mixin(MinecraftServer.class)
public class FixtureMixin {
    private static int ticks;

    // Not empty: the porter reports an empty handler as nothing to port.
    @Inject(method = "tickServer", at = @At("TAIL"))
    private void afterTick() {
        ticks++;
    }
}
