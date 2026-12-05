# Mixin target names across Minecraft versions

`../mixin-targets.tsv` is keyed by Minecraft 1.21.1 (canonical) Mojang names. Mojang renames things between
versions, but Fabric intermediary ids (`class_757`, `method_3192`) do not, so they bridge the versions:

    1.21.1 Mojang -> 1.21.1 obf -> intermediary -> V obf -> V Mojang

One file per version `<V>.tsv`, columns `v_class, v_member, v_descriptor, canonical_class, canonical_member, how, note`
(a row per class, `v_member` `*`, and per member overload; `name*` rows keep their pattern as the canonical member).

| how | meaning |
|---|---|
| `same` | same class and member name in V |
| `renamed` | same class, member renamed in V |
| `class_moved` | V's class name (package or name) differs, or V declares the member in another class |
| `missing` | not in V's mappings (the `note` says why; the V columns are empty or only name the class) |
| `same?`, `alias` | `26.x.tsv` only, see below |

`26.x.tsv`: Minecraft 26.x is unobfuscated; Mojang publishes no mappings and Fabric no intermediary for it. The file is
same-name matching (`same?`, unproven) plus `../mixin-aliases.tsv` (`alias`, hand-written). Its package names are assumed
unchanged. Versions between listed files use the nearest file of the same minor (see `pick_file` in `src/mixin_names.rs`).

Regenerate (downloads Mojang's official mappings from piston-meta and Fabric intermediary from maven.fabricmc.net,
hash-checked and cached; run after the table changes):

    cargo run -- mixin-names --canonical 1.21.1 \
      --versions 1.20.1,1.20.4,1.20.6,1.21,1.21.1,1.21.3,1.21.4,1.21.5,1.21.8,1.21.11,26.x \
      --out docs/porting/mixin-names

A new version also needs a line in `FILES` in `src/mixin_names.rs`. `extras::mixin_route_in` translates a mod's
target through these files, then looks it up in the table.
