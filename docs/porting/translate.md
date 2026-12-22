# What `translate` produces, and how it models Java

`horizon-mod-porter translate <crate> [--force] [--include-skipped] [--check] [--map FILE]` turns `<crate>/decompiled/`
into `<crate>/src/ported/` (cargo feature `ported`) and `TRANSLATION.md`. It is a pre-translation: it keeps every Java
statement next to its Rust as a `//~ java:` comment and puts a `todo!("java: ...; horizon: ...")` where it has no
answer. The output holds decompiled lines and stays in `out/`.

## Whole-program resolution

All decompiled classes are indexed first (package, superclass, interfaces, fields, methods, constructors, nested types,
static imports). Everything below resolves through that index, so it points at the generated Rust items.

| Java | Rust |
|---|---|
| class | `struct` + `impl Default` + `impl` (instance and static members; a static that is not a constant lives in a per-thread cell: `X()` reads it (a primitive or `String` as a copy, any other type as the cell's `RefMut`, so `X().field = v` and `X().method()` change the one value), `set_X(v)` writes it, `x++`/`x += n` go through both; a `final` static that is not a collection is a plain getter. Using the same object static twice in one statement panics ("used twice in one statement"): read it into a `let` first) |
| `extends Base` (translated) | **struct embedding**: `pub super_: Base`. An inherited field is `self.super_.field`, an inherited method `self.super_.m()`, `super.m()` the same, `super(args)` in a constructor `this.super_ = Base::new(args)`. A call the subclass overrides still reaches the parent's version when the *parent's* code makes it (no virtual dispatch); say so in a port. |
| `extends Vanilla` (not translated) | no field; `super.m()` as a statement is a comment ("the vanilla default runs unless the hook overrides it"), `super.m()` as a value and inherited fields/methods are `todo!`s keyed `Vanilla.name` in the gap list |
| `interface` | `trait X: AsAny` (abstract methods have a `todo!` default body, so a missing implementation still compiles) + `XStatics` for statics |
| `implements X` | `impl X for Class { .. }` holding the methods that implement X's methods (and every super-interface's); `Box<dyn X>` is the type of an X value |
| `import static a.B.NAME` / `.*` | `B::NAME` / `B::m()` (an inherited member shadows a static import, as in Java); a static import of a mapped class goes through the table |
| nested class | its own struct named `Outer` + `Inner`; statics of enclosing classes resolve by simple name |
| `enum` with fields | `enum` + one accessor per field, a `match` over the constants' constructor arguments; `x.field` reads `x.field()` |
| generic method `<T> m(T)` | `T` erased to `JavaType` (generic methods would make the trait unusable as `dyn`) |
| anything with no Rust form | `JavaType` (in `src/ported/types.rs`) |

Methods take `&mut self` and `mut` parameters (Java mutates freely). Methods that use the hook's `host` (a template says
`host`), or call one that does, take `host: &mut dyn mod_api::ServerHost` (`ClientHost` in client classes) as first
parameter, and their callers pass it on. The fixpoint is by (name, arity), so an override and its interface method
agree. Constructors and initializers cannot take it: they bind `host` with a `todo!`.

## Language

`instanceof T` is `x.as_any().is::<T>()`; with a binding it is a let chain in `if`/`while`/`?:` (`if let Some(t) = x.as_any().downcast_ref::<T>() && ..`),
a closure for `a instanceof T t && use(t)` elsewhere, and a `let t = ..unwrap();` after the `if` for the negated guard
form. Interfaces and unresolved types have no Rust type to test against: `todo!` keyed `instanceof.Type`. `x instanceof Player` (and `ServerPlayer`, `LocalPlayer`...) is an entity-type check, `host.entity_kind(x.into()).is_some_and(|k| host.entity_type_key_id(k) == "minecraft:player")`; a binding is the player found by the entity's UUID (`host.entity_uuid(x.into()).and_then(|u| host.player(u))`).
A vanilla block class Horizon tags (`docs/porting/block-classes.tsv`, a copy of the fork's `block-class-tags.md` table) is a tag
check instead: `block instanceof CropBlock` is `host.block_in_tag(block, "horizon:class/crop").unwrap_or(false)` (a binding: `.then_some(block)`).
`state.is(tag)` with a `TagKey` argument is `host.block_in_tag(..)` (the `is(TagKey)` row: an overload picked by argument types), and
`TagKey.create(registry, id)` is the id text; `ResourceLocation.fromNamespaceAndPath("a", "b")` of literals folds to `"a:b"`.
`int`/`long`/`short`/`byte` arithmetic wraps (`wrapping_add`, `wrapping_mul`, `wrapping_div`...), shifts mask their count
(`wrapping_shl`, `>>>` through `u32`/`u64`), `byte`/`short` promote to `int`, casts are `as` (`(char) i` is `char::from_u32`).
Lambdas and method references are closures, boxed (`Box::new(..)`) where the declared type is `Function`, `Supplier`...;
a method that can `return null;` returns `Option`, and `x == null` is `is_none()` on an `Option` and a constant on a value
this translation never holds as an `Option`. Ternaries are `if .. else ..`, string `+` is `format!`.

## Mapping tables

* `docs/porting/java-map.tsv`: every row names Rust that exists. The prelude (`src/ported/prelude.rs`, generated) supplies
  `CompoundTag`, `ListTag` (over `mod_api::Tag`), `ConfigBuilder`/`ConfigValue`/`ConfigSpec` (what `ModConfigSpec.Builder`
  collects; `ConfigSpec::to_toml` is the file skeleton), `AsAny` and `JavaType`. Handle types map to `mod_api::LevelRef`,
  `EntityRef`, `PlayerRef`, `BlockEntityRef`..., and their methods to the generated `impl LevelRef`... (checked in
  `crates/horizon-mod-vocab`, including the argument lists).
* `docs/porting/java-map.hopper.tsv` / `java-map.hopper.unverified.tsv`: rows imported from Hopper (MIT, see THIRD-PARTY-NOTICES.md) by `tools/import_hopper.py` and checked against the Horizon fork; loaded BEFORE `java-map.tsv`, so our hand rows win. The last column is the provenance (`hopper:<path>`). `docs/porting/event-map.tsv` and `mixin-map.tsv` (same origin) map Fabric event fields, NeoForge events and Mixin targets to hooks: `X.EVENT.register(lambda)` in a method names the hook and puts the method in its stub as a candidate. A method reference (`X.EVENT.register(Handler::onUse)`) puts the referenced method in the stub instead (the registering method only gets the note).
* `docs/porting/java-map.unverified.tsv`: guesses not checked yet. Never applied: the todo text shows them as
  "unverified guess". Move a row to the verified table after reading the Horizon signature. A crate-local
  `java-map.tsv` / `java-map.unverified.tsv` extends each.

## Skip routes

Library, tutorial, datagen, test and compat classes are not translated by default (they stay in the index as external
types): Ponder scenes (package `ponder`, or an import of `SceneBuilder`/`SceneBuildingUtil`/`PonderStoryBoard`), datagen
(package `datagen`; a `data` package or a `*Provider` class importing `net.minecraft.data`, `registrate.providers`...),
`gametest`/`test` packages, and `compat`/`integration`/`jei`/`emi`/`rei`/`kubejs` packages that import something outside
the platform and the mod itself. `TRANSLATION.md` lists them ("Skipped classes") with the `todo!`s they would hold.
Shaded libraries are skipped too (a package segment `kotlin`, `kotlinx`, `ktoml`, `shaded`, `shadow`, `relocated` or ending in
`_shaded`/`_shadedx`/`_shadow`: player_locator_plus packs `sh.sit.plp.kotlin_shaded` and `ktoml_shaded`, over 1,200 classes of library
code), and `convert` leaves them out of PORTING.md's checklist and the size triage reads.
`translate-skip.txt` in the crate adds package prefixes (one per line); `--include-skipped` translates everything.

**Client classes** (renderers, screens, keybinds, client-only mods) are translated like the rest since 2026-12-20: skipping them left the five client mods of a batch with nothing to start from (their config, commands, state and maths are plain Rust; the render calls become `todo!`s). `--include-client` is still accepted and does nothing.

**Candidates in `src/lib.rs`.** Every translated override or event listener that answers a hook is also written, commented (`//~ `), into that hook's stub in `src/lib.rs` between `//~ >>> translated candidate ...` and `//~ <<< end candidate` markers, with its reuse estimate (statements mechanical / all). The `//~ java:` lines are left out (lib.rs is the mod's own source); a hook without a stub gets its block at the end of the file. `translate --force` replaces the blocks. The per-class table in TRANSLATION.md has a `reuse estimate` column (usable statements / all, todo, quarantined).

## `--check`

Runs `cargo check --features ported` on the crate and replaces every statement with an error by
`todo!("quarantined: rustc E0599: ...")` (a `let` keeps its declaration, a match arm its pattern, a method with a signature
error becomes `//~ quarantined` comments), then checks again until the crate is clean (at most 30 rounds). The
`Type-check` section of `TRANSLATION.md` has the first-round error count and what was quarantined; search `quarantined`
in `src/ported/`. Needs `cargo` and the crate's dependencies. `HMP_CHECK_LOG=1` prints each first-round error with the
generated line, to find the next translation fix. `--check-only` runs just the check loop on a crate that is already
translated. On a translation cut down to the classes that translate fully (`convert --translate`, under half mechanical), a class
the check had to change is removed with those that use it (PORTING.md and TRANSLATION.md name them); `convert --translate --check` does so at once. rustc reports in phases (resolution and item errors first, then bodies), so a big crate shows its errors in
waves: the first-round count is a lower bound of what quarantining ends up replacing, and the `Type-check` section counts
every statement replaced in all rounds. When errors are still left after the last round, **`src/ported/` and the `mod ported;` line of `src/lib.rs` are left out** (TRANSLATION.md says so): a translation that does not type-check is no starting point. Port from `decompiled/`, or run `translate --force` without `--check` for the unchecked translation.
