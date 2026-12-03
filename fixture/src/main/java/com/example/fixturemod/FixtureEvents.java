package com.example.fixturemod;

import net.neoforged.bus.api.SubscribeEvent;
import net.neoforged.neoforge.capabilities.Capabilities;
import net.neoforged.neoforge.event.entity.player.PlayerEvent;
import net.neoforged.neoforge.event.tick.ServerTickEvent;

public class FixtureEvents {
    private int ticks;

    @SubscribeEvent
    public void onServerTick(ServerTickEvent.Post event) {
        ticks++;
    }

    @SubscribeEvent
    public void onLogin(PlayerEvent.PlayerLoggedInEvent event) {
        ticks = 0;
    }

    public Object itemCapability() {
        return Capabilities.ItemHandler.BLOCK;
    }
}
