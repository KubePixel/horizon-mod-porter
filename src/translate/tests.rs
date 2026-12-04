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
    assert!(rs.contains("pub fn new(start: i32) -> Self"), "{rs}");
    assert!(rs.contains("this.count = start;"), "{rs}");
    assert!(rs.contains("for i in 0..step"), "{rs}");
    assert!(rs.contains("total += i * 2;"), "{rs}");
    assert!(rs.contains("if self.count > Self::LIMIT {"), "{rs}");
    assert!(rs.contains("else if self.count < 0 {"), "{rs}");
    assert!(rs.contains("self.count += 1;"), "{rs}");
    assert!(rs.contains("while total > 100 {"), "{rs}");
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
    assert!(rs.contains("return pos[0] + [pos[0], pos[1] + 1, pos[2]][1];"), "{rs}");
    assert!(rs.contains("let mut s: BlockState = level.block_state(host, pos);"), "{rs}");
    assert!(rs.contains("host.block_states().is_air(s)"), "{rs}");
    assert!(rs.contains("todo!(\"java: e.teleportToSomewhere(3); horizon: unmapped"), "{rs}");
    assert!(md.contains("| `Entity.teleportToSomewhere` | 1 |"), "{md}");
    assert!(md.contains("| `Level.mystery` | 1 |"), "{md}");
    assert!(md.contains("| `Level.isLoaded` | 1 |"), "{md}");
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
    assert!(rule.contains("pub trait Rule") && rule.contains("fn apply(&self, x: i32) -> i32;"), "{rule}");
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
