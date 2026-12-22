//! Tests on small Java snippets written here (no mod code): parsing, statements, call mapping, wiring.
use super::*;

/// Translates `java` (one file, `package p;`) in a scratch crate and returns (the module's Rust, TRANSLATION.md).
fn translate(files: &[(&str, &str)], extra_map: Option<&str>) -> (String, String, std::path::PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("hmp-translate-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname = \"t\"\n\n[workspace]\n").unwrap();
    fs::write(dir.join("src/lib.rs"), "//! t\n").unwrap();
    for (name, src) in files {
        let p = dir.join("decompiled").join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, src).unwrap();
    }
    if let Some(m) = extra_map {
        fs::write(dir.join("java-map.tsv"), m).unwrap();
    }
    run(&dir, false, &[]).unwrap();
    let first = files[0].0.trim_end_matches(".java");
    let (pkgdir, stem) = first.rsplit_once('/').unwrap();
    let module = dir.join("src/ported").join(pkgdir).join(format!("{}.rs", snake(stem)));
    (fs::read_to_string(module).unwrap(), fs::read_to_string(dir.join("TRANSLATION.md")).unwrap(), dir)
}

#[test]
fn snake_case_and_keywords() {
    assert_eq!(snake("EntityBlockingLightBlock"), "entity_blocking_light_block");
    assert_eq!(snake("getXYZ"), "get_xyz");
    assert_eq!(snake("HTTPServer"), "http_server");
    assert_eq!(rust_ident("type"), "type_");
}

#[test]
fn class_fields_methods_and_statements() {
    let java = r#"package a.b;
import java.util.List;
import java.util.ArrayList;
public class Counter {
    private int count;
    private final List<String> names = new ArrayList<>();
    public static final int LIMIT = 10;
    public Counter(int start) { this.count = start; }
    public int next(int step) {
        int total = 0;
        for (int i = 0; i < step; i++) { total += i * 2; }
        if (count > LIMIT) { return total; } else if (count < 0) { count = 0; } else { count++; }
        while (total > 100) { total -= 1; }
        names.add("x" + count);
        return count + total;
    }
}
"#;
    let (rs, md, _) = translate(&[("a/b/Counter.java", java)], None);
    assert!(rs.contains("pub struct Counter"), "{rs}");
    assert!(rs.contains("pub count: i32,"), "{rs}");
    assert!(rs.contains("pub names: Vec<String>,"), "{rs}");
    assert!(rs.contains("pub const LIMIT: i32 = 10;"), "{rs}");
    assert!(rs.contains("pub fn new(mut start: i32) -> Self"), "{rs}");
    assert!(rs.contains("this.count = start;"), "{rs}");
    assert!(rs.contains("for i in 0..step"), "{rs}");
    assert!(rs.contains("total = total.wrapping_add(i.wrapping_mul(2_i32));"), "{rs}");
    assert!(rs.contains("if self.count > Self::LIMIT {"), "{rs}");
    assert!(rs.contains("else if self.count < 0 {"), "{rs}");
    assert!(rs.contains("self.count = self.count.wrapping_add(1);"), "{rs}");
    assert!(rs.contains("while total > 100 {"), "{rs}");
    assert!(rs.contains("total = total.wrapping_sub(1_i32);"), "{rs}");
    assert!(rs.contains("self.names.push(format!(\"x{}\", self.count));"), "{rs}");
    assert!(rs.contains("//~ java: return count + total;"), "{rs}");
    assert!(md.contains("`todo!` count | 0 |"), "{md}");
}

#[test]
fn calls_map_through_the_table_and_unmapped_ones_become_todos() {
    let java = r#"package a;
import net.minecraft.world.level.Level;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.entity.Entity;
public class Probe {
    boolean loaded(Level level, BlockPos pos) { return level.isLoaded(pos); }
    int px(BlockPos pos) { return pos.getX() + pos.above().getY(); }
    void odd(Entity e, Level level) { e.teleportToSomewhere(3); level.mystery(); }
    void state(Level level, BlockPos pos) { BlockState s = level.getBlockState(pos); boolean air = s.isAir(); }
}
"#;
    let (rs, md, _) = translate(&[("a/Probe.java", java)], None);
    assert!(rs.contains("return level.is_loaded(host, pos);"), "{rs}");
    assert!(rs.contains("return pos[0].wrapping_add([pos[0], pos[1] + 1, pos[2]][1]);"), "{rs}");
    assert!(rs.contains("let mut s: mod_api::BlockState = level.block_state(host, pos).unwrap();"), "{rs}");
    assert!(rs.contains("unverified guess"), "{rs}");
    assert!(rs.contains("todo!(\"java: e.teleportToSomewhere(3); horizon: unmapped"), "{rs}");
    assert!(md.contains("| `Entity.teleportToSomewhere` | 1 |"), "{md}");
    assert!(md.contains("| `Level.mystery` | 1 |"), "{md}");
    assert!(md.contains("| `Level.isLoaded` | 1 |"), "{md}");
}

#[test]
fn client_players_and_the_player_model_map_to_posed_parts_and_handles() {
    let java = r#"package a;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.model.PlayerModel;
import net.minecraft.world.InteractionHand;
import net.minecraft.util.Mth;
public class Anim {
    void pose(AbstractClientPlayer player, PlayerModel model, float t) {
        if (player.isCrouching() && player.getUsedItemHand() == InteractionHand.OFF_HAND) {
            model.leftArm.xRot = Mth.sin(t) + (float) player.getY();
        }
        boolean empty = player.getMainHandItem().isEmpty();
    }
}
"#;
    let (rs, md, _) = translate(&[("a/Anim.java", java)], None);
    assert!(rs.contains("player.entity().is_crouching(host)"), "{rs}");
    assert!(rs.contains("host.living(player.entity()).and_then(|l| l.used_item_hand(host)).unwrap_or(mod_api::Hand::Main) == mod_api::Hand::Off"), "{rs}");
    assert!(rs.contains("model.get_mut(mod_api::HumanoidPart::LeftArm).unwrap().pose.x_rot = crate::java_compat::mth_sin(t as f64)"), "{rs}");
    assert!(rs.contains("player.entity().position(host).unwrap_or_default()[1]"), "{rs}");
    assert!(rs.contains("host.living(player.entity()).and_then(|l| l.hand_item(host, mod_api::Hand::Main)).is_none()"), "{rs}");
    assert!(md.contains("| `todo!` count | 0 |"), "{md}");
}

#[test]
fn a_crate_local_map_row_overrides_and_extends() {
    let java = "package a;\nimport net.minecraft.world.entity.Entity;\npublic class P { void f(Entity e) { e.wobble(1); } }\n";
    let (rs, md, _) = translate(&[("a/P.java", java)], Some("call\tEntity\twobble\t1\t$0.wobble_it($1)\tvoid\t\n"));
    assert!(rs.contains("e.wobble_it(1);"), "{rs}");
    assert!(md.contains("`todo!` count | 0 |"), "{md}");
}

#[test]
fn overrides_and_listeners_name_their_hook() {
    let block = "package a;\nimport net.minecraft.world.level.block.Block;\npublic class B extends Block {\n  @Override public void randomTick(int a) { }\n}\n";
    let (rs, md, _) = translate(&[("a/B.java", block)], None);
    assert!(rs.contains("//~ horizon: hook") && rs.contains("fn random_tick"), "{rs}");
    assert!(md.contains("| `a.B` | block part |"), "{md}");
    let ev = "package a;\npublic class L {\n  @SubscribeEvent public void onTick(ServerTickEvent.Post e) { }\n  @SubscribeEvent public void onWeird(NoSuchEvent e) { }\n}\n";
    let (rs, md, _) = translate(&[("a/L.java", ev)], None);
    assert!(rs.contains("hook `server_tick`"), "{rs}");
    assert!(md.contains("event:NoSuchEvent"), "{md}");
    assert!(md.contains("event listener (hooks)"), "{md}");
}

#[test]
fn enums_interfaces_switch_and_cross_class_calls() {
    let e = "package a;\npublic enum Mode { OFF, ON; public boolean live() { return this == ON; } }\n";
    let c = r#"package a;
public interface Rule { int apply(int x); default int twice(int x) { return apply(apply(x)); } }
"#;
    let u = r#"package a;
public class User {
    int f(Mode m, Rule r) {
        switch (m) { case OFF: return 0; case ON: return r.twice(3); default: return 1; }
    }
    static int s() { return new User().f(Mode.ON, null); }
}
"#;
    let (rs, _, dir) = translate(&[("a/User.java", u), ("a/Mode.java", e), ("a/Rule.java", c)], None);
    assert!(rs.contains("match m {"), "{rs}");
    assert!(rs.contains("Mode::OFF => {") && rs.contains("Mode::ON => {"), "{rs}");
    assert!(rs.contains("r.twice(3)"), "{rs}");
    assert!(rs.contains("User::new().f(Mode::ON, None)"), "{rs}");
    assert!(rs.contains("use crate::ported::a::mode::Mode;"), "{rs}");
    let mode = fs::read_to_string(dir.join("src/ported/a/mode.rs")).unwrap();
    assert!(mode.contains("pub enum Mode") && mode.contains("#[default]"), "{mode}");
    let rule = fs::read_to_string(dir.join("src/ported/a/rule.rs")).unwrap();
    assert!(rule.contains("pub trait Rule") && rule.contains("fn apply(&mut self, mut x: i32) -> i32 {"), "{rule}");
}

#[test]
fn wiring_adds_the_feature_and_module() {
    let (_, _, dir) = translate(&[("a/X.java", "package a;\npublic class X {}\n")], None);
    let cargo = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("[features]") && cargo.contains("ported = []"), "{cargo}");
    assert!(fs::read_to_string(dir.join("src/lib.rs")).unwrap().contains("#[cfg(feature = \"ported\")]\nmod ported;"));
    assert!(dir.join("src/ported/mod.rs").exists() && dir.join("src/ported/a/mod.rs").exists());
    // a second run refuses to clobber the edits, --force keeps them as src/ported.orig-1
    assert!(run(&dir, false, &[]).is_err());
    run(&dir, true, &[]).unwrap();
    assert!(dir.join("src/ported.orig-1").exists());
}

#[test]
fn skip_routes_leave_out_library_tutorial_datagen_and_compat_classes() {
    let own = "package a.b;\npublic class Own { void f() { } }\n";
    let ponder = "package a.b.ponder;\npublic class Scenes { void f() { this.missing(); } }\n";
    let gen_ = "package a.b.data;\nimport net.minecraft.data.DataGenerator;\npublic class Gen { }\n";
    let compat = "package a.b.compat.jei;\nimport mezz.jei.api.IModPlugin;\npublic class Plugin { }\n";
    let vanilla_compat = "package a.b.compat;\nimport net.minecraft.world.level.Level;\npublic class Vanilla { }\n";
    let mixin = "package a.b.mixin;\nimport org.spongepowered.asm.mixin.Mixin;\n@Mixin(Object.class)\npublic class M { void f() { this.missing(); } }\n";
    let packed = "package x.y;\npublic class Lib { void f() { this.missing(); } }\n";
    let shaded = "package a.b.kotlin_shaded.collections;\npublic class ArraysKt { void f() { this.missing(); } }\n";
    let files = [("a/b/Own.java", own), ("a/b/ponder/Scenes.java", ponder), ("a/b/data/Gen.java", gen_), ("a/b/compat/jei/Plugin.java", compat), ("a/b/compat/Vanilla.java", vanilla_compat), ("a/b/mixin/M.java", mixin), ("_jars/lib-1_0/x/y/Lib.java", packed), ("a/b/kotlin_shaded/collections/ArraysKt.java", shaded)];
    let (_, md, dir) = translate(&files, None);
    assert!(dir.join("src/ported/a/b/own.rs").exists());
    assert!(dir.join("src/ported/a/b/compat/vanilla.rs").exists(), "a compat package without a foreign import is the mod's own");
    for gone in ["a/b/kotlin_shaded/collections/arrays_kt.rs", "a/b/ponder/scenes.rs", "a/b/data/gen.rs", "a/b/compat/jei/plugin.rs", "a/b/mixin/m.rs", "x/y/lib.rs"] {
        assert!(!dir.join("src/ported").join(gone).exists(), "{gone} should be skipped");
    }
    assert!(md.contains("## Skipped classes (route `skip`)") && md.contains("tutorial (Ponder scenes)") && md.contains("datagen") && md.contains("compat module for another mod") && md.contains("mixin: route with mixin-porter") && md.contains("packed jar") && md.contains("shaded library (`kotlin_shaded`"), "{md}");
    // the translator can force them back in
    fs::remove_dir_all(dir.join("src/ported")).unwrap();
    run_with(&dir, &Opts { include_skipped: true, ..Default::default() }, &[]).unwrap();
    assert!(dir.join("src/ported/a/b/ponder/scenes.rs").exists());
    // and `translate-skip.txt` adds prefixes
    fs::write(dir.join("translate-skip.txt"), "a.b.compat\n").unwrap();
    fs::remove_dir_all(dir.join("src/ported")).unwrap();
    run(&dir, false, &[]).unwrap();
    assert!(!dir.join("src/ported/a/b/compat/vanilla.rs").exists());
}

#[test]
fn inherited_members_super_calls_static_imports_and_interface_impls_resolve_to_the_mods_own_items() {
    let base = "package a;\npublic class Base { protected int hp; public int heal(int n) { hp += n; return hp; } public static final int CAP = 20; }\n";
    let util = "package a;\npublic class Util { public static int triple(int x) { return x * 3; } public static final int LIMIT = 7; }\n";
    let rule = "package a;\npublic interface Rule { int apply(int x); default int twice(int x) { return apply(apply(x)); } }\n";
    let child = r#"package a;
import static a.Util.triple;
import static a.Util.LIMIT;
public class Child extends Base implements Rule {
    int more() { return hp + triple(3) + LIMIT + CAP; }
    @Override public int heal(int n) { return super.heal(n) + 1; }
    public int apply(int x) { return x + 1; }
    int viaDefault() { return twice(2); }
    Child() { super(); }
}
"#;
    let (rs, md, _) = translate(&[("a/Child.java", child), ("a/Base.java", base), ("a/Util.java", util), ("a/Rule.java", rule)], None);
    assert!(rs.contains("pub super_: Base,"), "the superclass is embedded: {rs}");
    assert!(rs.contains("self.super_.hp") && rs.contains("Util::triple(3)") && rs.contains("Util::LIMIT") && rs.contains("Base::CAP"), "{rs}");
    assert!(rs.contains("self.super_.heal(n)"), "super.m() calls the embedded parent: {rs}");
    assert!(rs.contains("this.super_ = Base::new();"), "{rs}");
    assert!(rs.contains("impl Rule for Child {") && rs.contains("fn apply(&mut self, mut x: i32) -> i32"), "the interface method moves into the trait impl: {rs}");
    assert!(rs.contains("use crate::ported::a::rule::Rule;"), "{rs}");
    assert!(!md.contains("| `ident` |"), "no unresolved identifier left: {md}");
}

#[test]
fn instanceof_becomes_a_downcast_and_binds_in_let_chains() {
    let foo = "package a;\npublic class Foo { public int v; }\n";
    let user = r#"package a;
public class User {
    int f(Foo x) {
        if (x instanceof Foo f && f.v > 1) { return f.v; }
        if (!(x instanceof Foo g)) { return 0; }
        return g.v;
    }
}
"#;
    let (rs, _, _) = translate(&[("a/User.java", user), ("a/Foo.java", foo)], None);
    assert!(rs.contains("if let Some(f) = x.as_any().downcast_ref::<Foo>() && (f.v > 1) {"), "{rs}");
    assert!(rs.contains("if !(x.as_any().is::<Foo>()) {") && rs.contains("let g = x.as_any().downcast_ref::<Foo>().unwrap();"), "{rs}");
}

#[test]
fn integer_arithmetic_wraps_like_java() {
    let java = "package a;\npublic class M { int f(int a, long b) { int c = a * 31 + 7; c += 1; c++; long d = b << 70; return (c >>> 3) / (a % 5) + (int) d; } }\n";
    let (rs, _, _) = translate(&[("a/M.java", java)], None);
    assert!(rs.contains("a.wrapping_mul(31_i32).wrapping_add(7_i32)"), "{rs}");
    assert!(rs.contains("c = c.wrapping_add(1_i32);") && rs.contains("c = c.wrapping_add(1);"), "{rs}");
    assert!(rs.contains("b.wrapping_shl((70) as u32)"), "shift counts are masked, never a panic: {rs}");
    assert!(rs.contains("(c as u32).wrapping_shr((3) as u32) as i32") && rs.contains("wrapping_div") && rs.contains("wrapping_rem"), "{rs}");
}

#[test]
fn nbt_maps_to_the_generated_prelude() {
    let java = r#"package a;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
public class N {
    CompoundTag save(int n, String s) {
        CompoundTag tag = new CompoundTag();
        tag.putInt("n", n);
        tag.putString("s", s);
        ListTag l = new ListTag();
        l.add(tag);
        tag.put("l", l);
        return tag;
    }
    int load(CompoundTag tag) { return tag.getInt("n") + tag.getCompound("c").getInt("x"); }
}
"#;
    let (rs, md, dir) = translate(&[("a/N.java", java)], None);
    assert!(rs.contains("let mut tag: CompoundTag = CompoundTag::new();"), "{rs}");
    assert!(rs.contains("tag.put_int("), "{rs}");
    assert!(rs.contains("tag.get_compound("), "{rs}");
    assert!(md.contains("`todo!` count | 0 |"), "{md}");
    let prelude = fs::read_to_string(dir.join("src/ported/prelude.rs")).unwrap();
    assert!(prelude.contains("pub struct CompoundTag") && prelude.contains("pub struct ConfigBuilder") && prelude.contains("pub trait AsAny"), "{prelude}");
}

#[test]
fn enum_fields_become_accessors_over_the_constants_arguments() {
    let java = "package a;\npublic enum Kind {\n  Small(\"s\", 1), Big(\"b\", 4);\n  public final String tag;\n  public final int size;\n  Kind(String tag, int size) { this.tag = tag; this.size = size; }\n  public int doubled() { return this.size * 2; }\n}\n";
    let (rs, _, _) = translate(&[("a/Kind.java", java)], None);
    assert!(rs.contains("pub fn size(&self) -> i32") && rs.contains("Self::Small => 1,") && rs.contains("Self::Big => 4,"), "{rs}");
    assert!(rs.contains("pub fn tag(&self) -> String") && rs.contains("Self::Big => \"b\".to_string(),"), "{rs}");
    assert!(rs.contains("self.size().wrapping_mul(2_i32)"), "a field access on an enum reads the accessor: {rs}");
}

#[test]
fn unverified_rows_are_only_a_hint_in_the_todo_text() {
    let java = "package a;\nimport net.minecraft.world.level.block.state.BlockState;\npublic class H { boolean f(BlockState s) { return s.isAir(); } }\n";
    let (rs, md, _) = translate(&[("a/H.java", java)], None);
    assert!(rs.contains("todo!(\"java: s.isAir(); horizon: unverified guess"), "{rs}");
    assert!(md.contains("| `BlockState.isAir` | 1 |"), "{md}");
}

#[test]
fn host_is_threaded_as_a_parameter_to_the_methods_that_need_it() {
    let java = "package a;\nimport net.minecraft.world.level.Level;\nimport net.minecraft.core.BlockPos;\npublic class T {\n  boolean ok(Level l, BlockPos p) { return l.isLoaded(p); }\n  boolean outer(Level l, BlockPos p) { return ok(l, p); }\n  int plain(int x) { return x; }\n}\n";
    let (rs, _, _) = translate(&[("a/T.java", java)], None);
    assert!(rs.contains("pub fn ok(&mut self, host: &mut dyn mod_api::ServerHost, mut l: mod_api::LevelRef, mut p: [i32; 3]) -> bool"), "{rs}");
    assert!(rs.contains("self.ok(host, l, p)"), "a caller passes it on: {rs}");
    assert!(rs.contains("pub fn plain(&mut self, mut x: i32) -> i32"), "{rs}");
    assert!(!rs.contains("thread the hook's host argument through"), "{rs}");
}

#[test]
fn check_quarantines_the_statement_a_rustc_error_points_at() {
    use super::check::quarantine_text;
    let src = "impl X {\n    pub fn f(&mut self) -> i32 {\n        //~ java: int a = 1;\n        let mut a: i32 = 1;\n        //~ java: foo(a);\n        foo(a);\n        if a > 0 {\n            bar(a);\n        }\n        return a;\n    }\n}\n";
    let mk = || src.lines().map(str::to_string).collect::<Vec<String>>();
    // an error on the call inside the `if` replaces only that statement
    let mut lines = mk();
    let r = quarantine_text(&mut lines, 7, "E0425", "cannot find function `bar`");
    assert_eq!(r.map(|x| (x.0, x.1)), Some((1, 0)));
    assert!(lines[7].trim().starts_with("todo!(\"quarantined: rustc E0425") && lines.iter().any(|l| l.contains("if a > 0 {")), "{lines:#?}");
    // a `let` keeps its declaration, so later statements still compile
    let mut lines = mk();
    quarantine_text(&mut lines, 3, "E0308", "mismatched types").unwrap();
    assert!(lines[3].contains("let mut a: i32 = todo!(\"quarantined: rustc E0308"), "{lines:#?}");
    // an error on the `if` header replaces the whole block
    let mut lines = mk();
    quarantine_text(&mut lines, 6, "E0308", "mismatched types").unwrap();
    assert!(!lines.iter().any(|l| l.contains("bar(a)")) && lines.iter().any(|l| l.contains("return a;")), "{lines:#?}");
    // an error in the signature comments the whole method out
    let mut lines = mk();
    let r = quarantine_text(&mut lines, 1, "E0053", "incompatible");
    assert_eq!(r.map(|x| (x.0, x.1)), Some((0, 1)));
    assert!(lines[1..=10].iter().all(|l| l.trim_start().starts_with("//")), "{lines:#?}");
    // a declaration keeps its type, until the type is the error
    let mut lines = vec!["impl A {".to_string(), "    fn f() {".into(), "        let mut a: Raw = g();".into(), "    }".into(), "}".into()];
    quarantine_text(&mut lines, 2, "E0308", "mismatched types");
    assert!(lines[2].trim().starts_with("let mut a: Raw = todo!(\"quarantined"), "{lines:#?}");
    quarantine_text(&mut lines, 2, "E0107", "missing generics for struct `Raw`");
    assert!(lines[2].trim().starts_with("let mut a: JavaType = todo!(\"quarantined: rustc E0107"), "{lines:#?}");
    // so does one in the signature of a one-line method whose body is a `todo!` already
    let mut lines = vec!["trait T {".to_string(), "    fn m(&mut self, a: Bad) { todo!(\"abstract or native method\") }".into(), "}".into()];
    assert_eq!(quarantine_text(&mut lines, 1, "E0782", "expected a type, found a trait").map(|x| (x.0, x.1)), Some((0, 1)));
    assert!(lines[1].trim_start().starts_with("//~ quarantined (rustc E0782): fn m("), "{lines:#?}");
}

#[test]
fn check_handles_impl_headers_recursive_structs_and_lambda_blocks() {
    use super::check::quarantine_text;
    // an impl whose header fails becomes comments
    let mut lines: Vec<String> = "impl A for B {\n    fn f(&mut self) {}\n}\nimpl B {}\n".lines().map(str::to_string).collect();
    quarantine_text(&mut lines, 0, "E0277", "bound").unwrap();
    assert!(lines[0..3].iter().all(|l| l.starts_with("//~ quarantined")) && lines[3] == "impl B {}", "{lines:#?}");
    // a struct that holds itself boxes its bare struct fields
    let mut lines: Vec<String> = "pub struct A {\n    pub b: B,\n    pub n: i32,\n    pub s: String,\n}\n".lines().map(str::to_string).collect();
    quarantine_text(&mut lines, 0, "E0072", "recursive").unwrap();
    assert_eq!(lines[1], "    pub b: Option<Box<B>>,");
    assert_eq!(lines[2], "    pub n: i32,");
    // an error that points at the closing line of a multi-line statement replaces the whole statement
    let src = "impl X {\n    pub fn f(&mut self) {\n        run(|x| {\n            foo(x);\n        });\n        bar();\n    }\n}\n";
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    quarantine_text(&mut lines, 4, "E0308", "x").unwrap();
    assert!(!lines.iter().any(|l| l.contains("run(|x|")) && lines.iter().any(|l| l.contains("bar();")) && lines.iter().filter(|l| l.contains("todo!")).count() == 1, "{lines:#?}");
    // `else if` on its own line keeps its block
    let src = "impl X {\n    pub fn f(&mut self) {\n        if a {\n            b();\n        }\n        else if c {\n            d();\n        }\n    }\n}\n";
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    quarantine_text(&mut lines, 5, "E0308", "x").unwrap();
    assert!(lines[5].starts_with("        else if todo!(") && lines[5].ends_with('{') && lines[6].contains("d();"), "{lines:#?}");
    // an `if` whose header fails takes its `else` branches with it
    let src = "impl X {\n    pub fn f(&mut self) {\n        if a {\n            b();\n        }\n        //~ java: else if c\n        else if c {\n            d();\n        } else {\n            e();\n        }\n        g();\n    }\n}\n";
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    quarantine_text(&mut lines, 2, "E0308", "x").unwrap();
    assert!(!lines.iter().any(|l| l.contains("d();") || l.contains("e();") || l.contains("else")) && lines.iter().any(|l| l.contains("g();")), "{lines:#?}");
    // a lambda block closes at column 0 in older output: it is not the end of the method
    let src = "impl X {\n    pub fn f(&mut self) {\n        run(|x| {\n    foo(x);\n}));\n        bar();\n    }\n}\n";
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    let r = quarantine_text(&mut lines, 5, "E0425", "bar");
    assert_eq!(r.map(|x| (x.0, x.1)), Some((1, 0)), "{lines:#?}");
}

#[test]
fn client_classes_are_translated_like_the_rest() {
    let own = "package a.b;\npublic class Own { void f() { } }\n";
    let screen = "package a.b.client;\nimport net.minecraft.client.gui.screens.Screen;\npublic class MyScreen { void render() { } }\n";
    let imports = "package a.b;\nimport com.mojang.blaze3d.vertex.BufferBuilder;\npublic class Draw { void f() { } }\n";
    let (_, md, dir) = translate(&[("a/b/Own.java", own), ("a/b/client/MyScreen.java", screen), ("a/b/Draw.java", imports)], None);
    assert!(dir.join("src/ported/a/b/own.rs").exists() && dir.join("src/ported/a/b/client/my_screen.rs").exists() && dir.join("src/ported/a/b/draw.rs").exists());
    assert!(!md.contains("## Client classes") && !md.contains("Skipped classes"), "{md}");
}

#[test]
fn assigned_statics_live_in_a_cell_and_are_written_through_their_setter() {
    let java = r#"package a;
public class Cfg {
    public static Cfg INSTANCE = new Cfg();
    public static int count;
    public static String name = "x";
    public float speed = 0.5F;
    static void bump(float s) {
        INSTANCE = new Cfg();
        INSTANCE.speed = s;
        count++;
        count += 2;
        count = count * 3;
        name += "y";
    }
}
"#;
    let (rs, _, _) = translate(&[("a/Cfg.java", java)], None);
    assert!(rs.contains("pub fn INSTANCE() -> std::cell::RefMut<'static, Cfg> { thread_local!(static C: JavaStatic<Cfg> = const { JavaStatic::new() }); java_static(&C, || Cfg::new()) }"), "{rs}");
    assert!(rs.contains("pub fn count() -> i32 { Self::count_cell().clone() }") && rs.contains("pub fn set_count(v: i32) { *Self::count_cell() = v; }"), "{rs}");
    assert!(rs.contains("Self::set_INSTANCE(Cfg::new());") && rs.contains("Self::INSTANCE().speed = s;"), "{rs}");
    assert!(rs.contains("Self::set_count(Self::count().wrapping_add(1));"), "{rs}");
    assert!(rs.contains("Self::set_count(Self::count().wrapping_add(2_i32));"), "{rs}");
    assert!(rs.contains("Self::set_count(Self::count().wrapping_mul(3_i32));"), "{rs}");
    assert!(rs.contains("Self::set_name(Self::name() + &(\"y\"));"), "{rs}");
    assert!(!rs.contains("keep its value in a cell"), "{rs}");
}

#[test]
fn a_mapped_static_call_keeps_the_precedence_of_its_argument_and_equals_is_eq() {
    let java = r#"package a;
import net.minecraft.world.phys.Vec3;
public class M {
    float f(float a, float b) { return Math.abs(a - b); }
    boolean z(Vec3 v) { return v.equals(Vec3.ZERO); }
}
"#;
    let (rs, _, _) = translate(&[("a/M.java", java)], None);
    assert!(rs.contains("return (a - b).abs();"), "{rs}");
    assert!(rs.contains("return v == mod_api::Vec3::ZERO;"), "{rs}");
}

#[test]
fn gson_and_system_clocks_are_mapped() {
    let java = r#"package a;
import com.google.gson.JsonObject;
public class J {
    int f(JsonObject json) { return json.has("w") ? json.get("w").getAsInt() : 0; }
    long t() { return System.currentTimeMillis(); }
}
"#;
    let (rs, _, _) = translate(&[("a/J.java", java)], None);
    assert!(rs.contains("json: serde_json::Value"), "{rs}");
    assert!(rs.contains(r#"json.get(&"w".to_string()).is_some()"#), "{rs}");
    assert!(rs.contains("as_f64().unwrap_or_default() as i32"), "{rs}");
    assert!(rs.contains("std::time::SystemTime::now()"), "{rs}");
    assert!(!rs.contains("todo!("), "{rs}");
}

#[test]
fn translated_overrides_land_in_the_hook_stubs_of_lib_rs_without_decompiled_lines() {
    let block = "package a;\nimport net.minecraft.world.level.block.Block;\npublic class B extends Block {\n  @Override public void randomTick(int a) { int k = a + 1; }\n}\n";
    let (_, md, dir) = translate(&[("a/B.java", block)], None);
    // no stub in the scratch crate's lib.rs: the candidate goes to the end, as comments only
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(lib.contains("//~ >>> translated candidate for `random_tick` from `a.B::randomTick` (reuse estimate:") && lib.contains("//~ <<< end candidate"), "{lib}");
    assert!(lib.contains("pub fn random_tick(") && !lib.contains("//~ java:") && !lib.contains("//~ //~"), "{lib}");
    assert!(md.contains("reuse estimate") && md.contains("(1 without a stub there"), "{md}");
    // a rerun replaces the block instead of stacking another
    fs::remove_dir_all(dir.join("src/ported")).unwrap();
    run(&dir, false, &[]).unwrap();
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert_eq!(lib.matches(">>> translated candidate").count(), 1, "{lib}");
}

#[test]
fn candidates_in_lib_rs_carry_no_decompiled_expression() {
    let l = r#"let mut c = X::new(todo!("java: switch (e.getResult()) {{ case A -> \"q\"; }}; horizon: unmapped (try `get_result`)"), todo!("java: foo(); horizon: none"));"#;
    let out = without_java_text(l);
    assert!(!out.contains("switch") && !out.contains("foo()") && out.contains("unmapped (try `get_result`)") && out.ends_with("));"), "{out}");
    assert_eq!(without_java_text("let a = 1;"), "let a = 1;");
    assert!(without_java_text(r#"todo!("java: only")"#).contains("java call left out"));
}

#[test]
fn place_candidates_puts_the_block_under_the_stub_signature() {
    let dir = std::env::temp_dir().join(format!("hmp-cand-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    let stub = "impl Hooks for Mod {\n    // Ported from X.\n    //~ fn server_tick(&self, host: &mut dyn ServerHost);\n\n    //~ fn other(&self);\n}\n";
    fs::write(dir.join("src/lib.rs"), stub).unwrap();
    let c = Candidate { hook: "server_tick".into(), class: "a.L".into(), method: "onTick".into(), code: "    //~ horizon: hook x\n    //~ java: tick();\n    pub fn on_tick(&mut self) {\n        tick();\n    }\n".into(), stmts: 2, stmts_ok: 1 };
    let r = ClassReport { candidates: vec![c], ..Default::default() };
    assert_eq!(place_candidates(&dir, &[r]).unwrap(), (1, 0));
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    let (sig, block, other) = (lib.find("//~ fn server_tick").unwrap(), lib.find(">>> translated candidate").unwrap(), lib.find("//~ fn other").unwrap());
    assert!(sig < block && block < other, "{lib}");
    assert!(lib.contains("(reuse estimate: 1 of 2 statements mechanical, 1 need work)") && lib.contains("    //~     pub fn on_tick") || lib.contains("//~     pub fn on_tick"), "{lib}");
    assert!(!lib.contains("java: tick") && !lib.contains("horizon: hook x"), "{lib}");
    assert_eq!(strip_candidates(&lib), stub);
}

#[test]
fn fabric_event_registration_becomes_a_hook_candidate() {
    let java = r#"package a;
public class Ticker {
    private int ticks;
    public void init() {
        ServerTickEvents.END_SERVER_TICK.register(server -> { this.ticks = this.ticks + 1; });
    }
}
"#;
    let (rs, _, dir) = translate(&[("a/Ticker.java", java)], None);
    assert!(rs.contains("//~ horizon: Fabric event `ServerTickEvents.END_SERVER_TICK` -> hook `server_tick`"), "{rs}");
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(lib.contains("translated candidate") && lib.contains("server_tick"), "{lib}");
}

#[test]
fn a_listener_registered_by_method_reference_is_the_candidate() {
    let main = "package a;\npublic class Main {\n    public void init() {\n        ServerTickEvents.END_SERVER_TICK.register(Handler::onTick);\n    }\n}\n";
    let handler = "package a;\npublic class Handler {\n    static int ticks;\n    public static void onTick(Object server) { ticks = ticks + 1; }\n}\n";
    let (rs, _, dir) = translate(&[("a/Main.java", main), ("a/Handler.java", handler)], None);
    assert!(rs.contains("listener `Handler::onTick`"), "{rs}");
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(lib.contains("from `a.Handler::onTick`") && !lib.contains("from `a.Main::init`"), "{lib}");
}

#[test]
fn library_event_registrations_and_calls_are_mapped() {
    let java = r#"package a;
import dev.architectury.event.EventResult;
import dev.architectury.platform.Platform;
public class Clicks {
    public void init() {
        PlayerInteractEvents.USE_ENTITY.register((player, level, hand, entity) -> EventResult.pass());
        CollectiveBlockEvents.BLOCK_RIGHT_CLICK.register((level, player, hand, pos, hit) -> true);
    }
    boolean dev() { return Platform.isDevelopmentEnvironment(); }
    EventResult pass() { return EventResult.pass(); }
}
"#;
    let (rs, _, _) = translate(&[("a/Clicks.java", java)], None);
    assert!(rs.contains("Library event `PlayerInteractEvents.USE_ENTITY` -> hook `entity_interact`"), "{rs}");
    assert!(rs.contains("Library event `CollectiveBlockEvents.BLOCK_RIGHT_CLICK` -> hook `right_click_block`"), "{rs}");
    assert!(rs.contains("mod_api::Flow::Continue") && rs.contains("false"), "{rs}");
}

#[test]
fn the_other_loaders_classes_are_skipped() {
    assert_eq!(other_loader_roots("//! X for Horizon, generated by horizon-mod-porter from `x` 1.0 (fabric).\n"), ["net.neoforged.", "net.minecraftforge."]);
    assert_eq!(other_loader_roots("//! X, ported from `x` 1.0 (neoforge): ...\n"), ["net.fabricmc."]);
    assert!(other_loader_roots("//! t\n").is_empty());
}

#[test]
fn a_client_only_mod_is_translated_and_an_all_skipped_one_runs_to_the_end() {
    let screen = "package a.b;\nimport net.minecraft.client.Minecraft;\npublic class Hud { void f() { } }\n";
    let crate_with = |env: &str| {
        let dir = std::env::temp_dir().join(format!("hmp-client-only-{}-{}", std::process::id(), env.len()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"t\"\n\n[workspace]\n").unwrap();
        fs::write(dir.join("src/lib.rs"), "//! t\n").unwrap();
        fs::create_dir_all(dir.join("decompiled/a/b")).unwrap();
        fs::write(dir.join("decompiled/a/b/Hud.java"), screen).unwrap();
        fs::write(dir.join("decompiled/fabric.mod.json"), format!("{{\"id\": \"x\", \"environment\": \"{env}\"}}")).unwrap();
        run(&dir, false, &[]).unwrap();
        dir
    };
    let both = crate_with("*");
    assert!(both.join("src/ported/a/b/hud.rs").exists(), "a client class is translated in a mod for both sides");
    assert!(crate_with("client").join("src/ported/a/b/hud.rs").exists(), "a client-only mod's classes are translated");
    let mixin = crate_with("mixin-only");
    fs::remove_dir_all(mixin.join("src/ported")).unwrap();
    fs::write(mixin.join("decompiled/a/b/Hud.java"), "package a.b;\nimport org.spongepowered.asm.mixin.Mixin;\npublic class Hud { void f() { } }\n").unwrap();
    run(&mixin, false, &[]).unwrap();
    assert!(!mixin.join("src/ported/a/b/hud.rs").exists() && mixin.join("src/ported/types.rs").exists(), "translate runs to the end even when every class is skipped");
}

#[test]
fn block_tags_and_vanilla_block_classes_become_tag_checks() {
    let java = r#"package a;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.TagKey;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.CropBlock;
import net.minecraft.world.level.block.state.BlockState;
public class Harvest {
    public static final TagKey<Block> CROPS = TagKey.create(Registries.BLOCK, ResourceLocation.fromNamespaceAndPath("rch", "crops"));
    public boolean ok(BlockState state, Block block) {
        if (state.is(CROPS)) { return true; }
        if (state.is(Blocks.STONE)) { return false; }
        if (block instanceof CropBlock crop) { return crop != null; }
        return state.getBlock() instanceof CropBlock;
    }
}
"#;
    let (rs, _, _) = translate(&[("a/Harvest.java", java)], None);
    assert!(rs.contains("pub fn CROPS() -> String { \"rch:crops\".to_string() }"), "{rs}");
    assert!(rs.contains("host.block_in_tag(state.block(), &Self::CROPS()).unwrap_or(false)"), "{rs}");
    assert!(rs.contains("state.block() == "), "{rs}");
    assert!(rs.contains("let Some(crop) = host.block_in_tag(block, \"horizon:class/crop\").unwrap_or(false).then_some(block)"), "{rs}");
    assert!(rs.contains("host.block_in_tag(state.block(), \"horizon:class/crop\").unwrap_or(false)"), "{rs}");
}

#[test]
fn instanceof_player_checks_the_entity_type() {
    let java = r#"package a;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
public class Touch {
    public boolean ok(Entity entity) {
        if (entity instanceof Player player) { return player != null; }
        return entity instanceof Player;
    }
}
"#;
    let (rs, _, _) = translate(&[("a/Touch.java", java)], None);
    assert!(rs.contains("let Some(player) = host.entity_uuid(entity.into()).and_then(|u| host.player(u))"), "{rs}");
    assert!(rs.contains("host.entity_kind(entity.into()).is_some_and(|k| host.entity_type_key_id(k) == \"minecraft:player\")"), "{rs}");
    assert!(!rs.contains("is::<mod_api::PlayerRef>"), "{rs}");
}

#[test]
fn entity_box_queries_use_the_level_handle() {
    let java = r#"package a;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
public class Near {
    public int count(Level world, double x) {
        return world.getEntitiesOfClass(Entity.class, new AABB(x, 0, 0, x, 1, 1).inflate(1.0)).size();
    }
}
"#;
    let (rs, _, _) = translate(&[("a/Near.java", java)], None);
    assert!(rs.contains("world.entities_in(host, ") && !rs.contains("host.level_entities_in"), "{rs}");
    assert!(rs.contains("[x as f64, 0 as f64, 0 as f64]"), "{rs}");
}

#[test]
fn force_reconvert_keeps_an_unedited_translation_in_place() {
    let t = crate::convert::Scratch::new("adopt").unwrap();
    let (dir, backup) = (t.0.join("m"), t.0.join("m/src.orig-1"));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(backup.join("ported")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname = \"m\"\n\n[workspace]\n").unwrap();
    for d in [dir.join("src"), backup.clone()] {
        fs::write(d.join("content.rs"), "pub struct Keys;\n").unwrap();
    }
    fs::write(dir.join("src/lib.rs"), "fn hook() {}\n").unwrap();
    let translated = "fn hook() {}\n    //~ >>> translated candidate for `x`\n    //~ y();\n    //~ <<< end candidate\n\n#[cfg(feature = \"ported\")]\nmod ported;\n";
    fs::write(backup.join("lib.rs"), translated).unwrap();
    fs::write(backup.join("ported/a.rs"), "edited by hand\n").unwrap();
    // another difference: the backup stays
    fs::write(backup.join("content.rs"), "changed\n").unwrap();
    assert!(!adopt_translation(&dir, &backup).unwrap() && backup.is_dir());
    fs::write(backup.join("content.rs"), "pub struct Keys;\n").unwrap();
    assert!(adopt_translation(&dir, &backup).unwrap());
    assert!(!backup.exists());
    assert_eq!(fs::read_to_string(dir.join("src/ported/a.rs")).unwrap(), "edited by hand\n");
    assert_eq!(fs::read_to_string(dir.join("src/lib.rs")).unwrap(), translated);
    assert!(fs::read_to_string(dir.join("Cargo.toml")).unwrap().contains("ported = []"));
}

#[test]
fn a_translation_that_fails_its_check_is_left_out_of_the_crate() {
    let (_, _, dir) = translate(&[("a/Own.java", "package a;\npublic class Own { void f() { } }\n")], None);
    let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(lib.contains("mod ported;") && dir.join("src/ported").is_dir());
    unwire(&dir).unwrap();
    assert!(!dir.join("src/ported").exists());
    assert_eq!(fs::read_to_string(dir.join("src/lib.rs")).unwrap(), "//! t\n");
}

#[test]
fn drop_removes_the_translation_and_its_feature_and_a_low_share_drops_it_at_convert() {
    let java = "package a;\npublic class Own { void f() { Foo.bar(); Baz.qux(); } void g() { Unknown.call(); } }\n";
    let (_, _, dir) = translate(&[("a/Own.java", java)], None);
    fs::write(dir.join("Cargo.toml"), "[package]\nname = \"t\"\n\n[features]\n# the annotated pre-translation of the decompiled Java (src/ported/); enable it module by module\nported = []\n\n[workspace]\n").unwrap();
    assert!(drop_translation(&dir).unwrap());
    assert!(!dir.join("src/ported").exists() && !fs::read_to_string(dir.join("src/lib.rs")).unwrap().contains("mod ported;"));
    assert_eq!(fs::read_to_string(dir.join("Cargo.toml")).unwrap(), "[package]\nname = \"t\"\n\n[workspace]\n");
    assert!(!drop_translation(&dir).unwrap(), "nothing left to drop");
    // convert's run: every method has a todo!, so the translation is left out and PORTING.md says so
    fs::write(dir.join("PORTING.md"), "# Porting t\n").unwrap();
    let s = run_with(&dir, &Opts { force: true, drop_when_low: true, ..Default::default() }, &[]).unwrap();
    assert!(s.dropped_low && !dir.join("src/ported").exists(), "mechanical {} of {}", s.mech_methods, s.methods);
    assert!(fs::read_to_string(dir.join("PORTING.md")).unwrap().contains("## Pre-translation left out"));
    assert!(fs::read_to_string(dir.join("TRANSLATION.md")).unwrap().contains("was left out"));
}

#[test]
fn a_low_share_keeps_the_classes_that_translate_fully() {
    let order = "package a;\npublic class Order { int limit; int cmp(int x, int y) { return x - y; } boolean below(Shape s) { return s.area() < this.limit; } }\n";
    let shape = "package a;\npublic interface Shape { int area(); }\n";
    let user = "package a;\npublic class User { Broken b; int f() { return 1; } }\n";
    let broken = "package a;\npublic class Broken { void f() { Foo.bar(); } void g() { Foo.baz(); } void h() { Foo.x(); } void i() { Foo.y(); } static class Inner { int two() { return 2; } } }\n";
    let more = "package a;\npublic class More { void f() { Foo.bar(); } void g() { Foo.baz(); } }\n";
    let (_, _, dir) = translate(&[("a/Order.java", order), ("a/Shape.java", shape), ("a/User.java", user), ("a/Broken.java", broken), ("a/More.java", more)], None);
    fs::write(dir.join("PORTING.md"), "# Porting t\n").unwrap();
    let s = run_with(&dir, &Opts { force: true, drop_when_low: true, ..Default::default() }, &[]).unwrap();
    assert!(s.dropped_low, "mechanical {} of {}", s.mech_methods, s.methods);
    let mut kept = s.kept.clone();
    kept.sort();
    assert_eq!(kept, ["a.Broken.Inner", "a.Order", "a.Shape"], "User holds a Broken, so it goes with it");
    let ported = dir.join("src/ported");
    let read = |f: &str| fs::read_to_string(ported.join(f)).unwrap();
    assert!(read("a/order.rs").contains("pub fn cmp(") && read("a/order.rs").contains("use crate::ported::a::shape::Shape;"));
    assert!(read("a/broken.rs").contains("fn two(") && !read("a/broken.rs").contains("Foo"), "{}", read("a/broken.rs"));
    assert!(!ported.join("a/user.rs").exists() && !ported.join("a/more.rs").exists());
    assert_eq!(read("a/mod.rs"), "pub mod broken;\npub mod order;\npub mod shape;\n");
    assert!(fs::read_to_string(dir.join("src/lib.rs")).unwrap().contains("mod ported;"));
    for f in ["PORTING.md", "TRANSLATION.md"] {
        let t = fs::read_to_string(dir.join(f)).unwrap();
        assert!(t.contains("only the 3 classes that translate fully") && t.contains("`a.Order`"), "{f}: {t}");
    }
    // `--check` quarantined a statement of Shape: it goes, and Order, which uses it; Broken's inner class stays
    let before = check::class_files(&dir);
    assert_eq!(check::drop_changed(&dir, &before).unwrap(), Vec::<String>::new());
    fs::write(ported.join("a/shape.rs"), read("a/shape.rs") + "// todo!(\"quarantined: rustc E0061: x\")\n").unwrap();
    assert_eq!(check::drop_changed(&dir, &before).unwrap(), ["a.Order", "a.Shape"]);
    assert_eq!(read("a/mod.rs"), "pub mod broken;\n");
    fs::write(ported.join("a/broken.rs"), "changed").unwrap();
    check::drop_changed(&dir, &before).unwrap();
    assert!(!ported.exists() && !fs::read_to_string(dir.join("src/lib.rs")).unwrap().contains("mod ported;"), "nothing left: no translation");
}

#[test]
fn a_translatable_with_arguments_takes_them_as_texts() {
    let java = "package a;\nimport net.minecraft.network.chat.Component;\npublic class L {\n   static Component one(String k) { return Component.translatable(k); }\n   static Component some(String k, int n, Component c) { return Component.translatable(k, n, \"x\", c); }\n   static Component passed(String k, Object... args) { return Component.translatable(k, args); }\n}\n";
    let (rs, _, _) = translate(&[("a/L.java", java)], None);
    assert!(rs.contains("mod_api::Text::translate(k") && rs.contains(", vec![])"), "{rs}");
    assert!(rs.contains("vec![mod_api::Text::literal((n).to_string()), mod_api::Text::literal((\"x\".to_string()).to_string()), c"), "{rs}");
    assert_eq!(rs.matches("Text::translate(").count(), 2, "an array passed on is a todo: {rs}");
}
