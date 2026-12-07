package com.example.fixturemod;

import net.minecraft.world.inventory.MenuType;
import net.neoforged.fml.common.Mod;

@Mod(FixtureMod.ID)
public class FixtureMod {
    public static final String ID = "fixturemod";
    // The porter declares a menu only when some class builds a `MenuType` for it.
    public static final MenuType<FixtureMenu> MENU = new MenuType<>(FixtureMenu.class);
}
