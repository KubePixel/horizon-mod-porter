package com.example.fixturemod;

import net.minecraft.server.MinecraftServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;
import org.spongepowered.asm.mixin.gen.Invoker;

// An accessor Mixin: no injection, a field read and a method call the port needs a Horizon answer for.
@Mixin(MinecraftServer.class)
public interface FixtureAccessor {
    @Accessor("fixtureOnlyField")
    int fixture$getField();

    @Invoker
    void invokeFixtureOnlyCall();
}
