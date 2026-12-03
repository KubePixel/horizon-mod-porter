package net.neoforged.neoforge.event.tick;

import net.neoforged.bus.api.Event;

public abstract class ServerTickEvent extends Event {
    public static class Post extends ServerTickEvent {}
}
