# Fixture mod

A tiny mod written for horizon-mod-porter's tests (`tests/convert.rs` builds it with `javac` and
`jar`; nothing here is committed as a jar).

- `stubs/`: stand-ins for the NeoForge and Minecraft classes the mod compiles against. They only
  give the mod's class files the right names in their constant pools and are left out of the jar.
- `src/main/java/`: the mod's own code (also used as its `--source` in the tests).
- `src/main/resources/`: `neoforge.mods.toml`, a blockstate, models, an item definition, a
  texture, a recipe, a loot table, a tag and a lang file.
- `lib/`: a second, data-only mod (`fixturelib`) the fixture mod requires, for the zip tests.
- `datapack/`: a plain data pack, for the data-pack zip test.
