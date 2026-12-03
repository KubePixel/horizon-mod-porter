package net.neoforged.neoforge.event.entity.player;

import net.neoforged.bus.api.Event;

public abstract class PlayerEvent extends Event {
    public static class PlayerLoggedInEvent extends PlayerEvent {}
}
