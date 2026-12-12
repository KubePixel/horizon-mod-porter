//! Test scripts: one step per line, `#` comments. `@wait N` seconds, `@shot NAME` (client: a
//! screenshot), `@expect TEXT` (server: the previous command's answer must contain TEXT); any
//! other line is a command (a server console command, or a `horizon-ctl` command for the client).
//! Server scenarios also take setup directives (`@world`, `@difficulty`, `@gamerule`, `@time`,
//! `@seed`, `@property`) applied before the first step, wherever they stand in the file.
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Wait(f64),
    Shot(String),
    /// Server: TEXT must have appeared in the log since the previous `@expect` (or the start).
    Expect(String),
    /// Server: TEXT must not appear in the log so far.
    Reject(String),
    /// Server: TEXT must not appear in the output since the previous command.
    RejectSince(String),
    /// Server setup: `normal` or `flat` world type.
    World(String),
    Difficulty(String),
    Gamerule(String, String),
    /// Server setup: the time of day, in ticks.
    Time(u32),
    Seed(String),
    /// Server setup: any `server.properties` key.
    Property(String, String),
    /// Server: `stop` and start again, to test persistence.
    Restart,
    /// Client: a click at GUI pixel x y.
    Click(String, String),
    /// Client: tap a key.
    Key(String),
    Cmd(String),
    /// Server: start N Horizon bots (extra `horizon-bots` flags after the count) and wait until they joined.
    Bots(u32, Vec<String>),
    /// Server: count the entities of a type (or `#tag`) in a block box; optional check on the count.
    Count(Count),
    /// Client: click at screen pixel x y (converted to GUI pixels with the GUI scale).
    ClickUi(String, String),
    /// Client: aim at the centre of block x y z, re-aiming after a pause.
    LookBlock(i64, i64, i64),
    /// Client setup: a stone stage with air above it at this Y, the player on it.
    Stage(i32),
}

/// `@count TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N|<=N|=N]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub what: String,
    pub a: [i64; 3],
    pub b: [i64; 3],
    /// `>=`, `<=` or `=` and the number the count must satisfy.
    pub check: Option<(String, u64)>,
}

/// The most blocks one `fill` (or `blocks`) may cover in a Minecraft server.
pub const REGION_LIMIT: i64 = 32768;

fn volume(a: [i64; 3], b: [i64; 3]) -> i64 {
    (0..3).map(|i| (a[i] - b[i]).abs() + 1).product()
}

/// `a`..`b` (inclusive corners) cut in boxes of at most `REGION_LIMIT` blocks, halving the longest axis.
pub fn split_box(a: [i64; 3], b: [i64; 3]) -> Vec<([i64; 3], [i64; 3])> {
    let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])], [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]);
    if volume(lo, hi) <= REGION_LIMIT {
        return vec![(lo, hi)];
    }
    let axis = (0..3).max_by_key(|&i| hi[i] - lo[i]).unwrap();
    let mid = lo[axis] + (hi[axis] - lo[axis]) / 2;
    let (mut h1, mut l2) = (hi, lo);
    h1[axis] = mid;
    l2[axis] = mid + 1;
    let mut v = split_box(lo, h1);
    v.extend(split_box(l2, hi));
    v
}

/// A `fill` or `blocks` line over more than `REGION_LIMIT` blocks as several lines; any other line as is.
fn expand_region(line: &str) -> Vec<String> {
    let t: Vec<&str> = line.split_whitespace().collect();
    let need = match t.first().map(|w| w.trim_start_matches('/')) {
        Some("fill") => 8,
        Some("blocks") => 7,
        _ => return vec![line.to_owned()],
    };
    let n: Vec<Option<i64>> = t.iter().skip(1).take(6).map(|x| x.parse().ok()).collect();
    if t.len() < need || n.len() < 6 || n.iter().any(Option::is_none) {
        return vec![line.to_owned()];
    }
    let n: Vec<i64> = n.into_iter().flatten().collect();
    let (a, b) = ([n[0], n[1], n[2]], [n[3], n[4], n[5]]);
    if volume(a, b) <= REGION_LIMIT {
        return vec![line.to_owned()];
    }
    let rest = t[7..].join(" ");
    split_box(a, b)
        .into_iter()
        .map(|(l, h)| format!("{} {} {} {} {} {} {} {rest}", t[0], l[0], l[1], l[2], h[0], h[1], h[2]).trim_end().to_owned())
        .collect()
}

fn parse_count(arg: &str) -> Option<Step> {
    let t: Vec<&str> = arg.split_whitespace().collect();
    if t.len() != 7 && t.len() != 8 {
        return None;
    }
    let n: Vec<i64> = t[1..7].iter().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let check = match t.get(7) {
        None => None,
        Some(c) => {
            let (op, num) = ["<=", ">=", "="].iter().find_map(|op| c.strip_prefix(op).map(|n| (*op, n)))?;
            Some((op.to_owned(), num.parse().ok()?))
        }
    };
    Some(Step::Count(Count { what: t[0].to_owned(), a: [n[0], n[1], n[2]], b: [n[3], n[4], n[5]], check }))
}

/// The console command that counts: `execute if entity @e[...]` answers `Test passed, count: N`.
pub fn count_command(c: &Count) -> String {
    let lo = [c.a[0].min(c.b[0]), c.a[1].min(c.b[1]), c.a[2].min(c.b[2])];
    let hi = [c.a[0].max(c.b[0]), c.a[1].max(c.b[1]), c.a[2].max(c.b[2])];
    let what = if c.what.contains(':') || c.what.starts_with('#') { c.what.clone() } else { format!("minecraft:{}", c.what) };
    // dx/dy/dz span whole blocks: the box is [lo, hi + 1).
    format!(
        "execute if entity @e[type={what},x={},y={},z={},dx={},dy={},dz={}]",
        lo[0], lo[1], lo[2], hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1
    )
}

/// The count in a console answer (`Test passed, count: 3` is 3, `Test failed` is 0).
pub fn parse_count_answer(lines: &[String]) -> Option<u64> {
    lines.iter().find_map(|l| {
        // the console says `Test passed. Count: 1` (and `Test failed`)
        if let Some(i) = l.to_ascii_lowercase().find("count: ") {
            l[i + 7..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
        } else if l.contains("Test failed") {
            Some(0)
        } else {
            None
        }
    })
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').to_owned()
}

pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |m: &str| format!("script line {}: {m}", n + 1);
        let Some(d) = line.strip_prefix('@') else {
            steps.extend(expand_region(line).into_iter().map(Step::Cmd));
            continue;
        };
        let (word, arg) = d.split_once(char::is_whitespace).unwrap_or((d, ""));
        let arg = arg.trim();
        steps.push(match word {
            "wait" => Step::Wait(
                arg.parse::<f64>()
                    .ok()
                    .filter(|s| (0.0..=3600.0).contains(s))
                    .ok_or_else(|| at("@wait needs seconds (0..3600)"))?,
            ),
            "shot" | "screenshot"
                if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) =>
            {
                Step::Shot(arg.to_owned())
            }
            "shot" | "screenshot" => return Err(at("@shot needs a name of letters, digits, _ - .")),
            "expect" if !arg.is_empty() => Step::Expect(unquote(arg)),
            "expect" => return Err(at("@expect needs text")),
            "reject" if !arg.is_empty() => Step::Reject(unquote(arg)),
            "reject" => return Err(at("@reject needs text")),
            "reject-since" if !arg.is_empty() => Step::RejectSince(unquote(arg)),
            "reject-since" => return Err(at("@reject-since needs text")),
            "restart" => Step::Restart,
            "world" if matches!(arg, "normal" | "flat") => Step::World(arg.into()),
            "world" => return Err(at("@world is `normal` or `flat`")),
            "difficulty" if matches!(arg, "peaceful" | "easy" | "normal" | "hard") => Step::Difficulty(arg.into()),
            "difficulty" => return Err(at("@difficulty is peaceful, easy, normal or hard")),
            "gamerule" => match arg.split_whitespace().collect::<Vec<_>>()[..] {
                [name, value] => Step::Gamerule(name.into(), value.into()),
                _ => return Err(at("@gamerule needs NAME VALUE")),
            },
            "time" => Step::Time(time_ticks(arg).ok_or_else(|| at("@time is day, noon, sunset, night, midnight, sunrise or ticks"))?),
            "seed" if arg.parse::<i64>().is_ok() => Step::Seed(arg.into()),
            "seed" => return Err(at("@seed needs a whole number")),
            "property" => match arg.split_whitespace().collect::<Vec<_>>()[..] {
                [k, v] if k.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) => Step::Property(k.into(), v.into()),
                _ => return Err(at("@property needs KEY VALUE (a server.properties key, e.g. spawn-animals true)")),
            },
            "click" => match arg.split_whitespace().collect::<Vec<_>>()[..] {
                [x, y] if x.parse::<f64>().is_ok() && y.parse::<f64>().is_ok() => Step::Click(x.into(), y.into()),
                _ => return Err(at("@click needs X Y")),
            },
            "key" if !arg.is_empty() && !arg.contains(char::is_whitespace) => Step::Key(arg.to_owned()),
            "key" => return Err(at("@key needs one key name")),
            "bots" => {
                let mut t = arg.split_whitespace();
                let n = t.next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=64).contains(n)).ok_or_else(|| at("@bots needs a count 1..64, then optional horizon-bots flags (--goto X,Y,Z, --behaviour stand|goto|...)"))?;
                Step::Bots(n, t.map(str::to_owned).collect())
            }
            "count" => parse_count(arg).ok_or_else(|| at("@count needs TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N|<=N|=N] (TYPE: minecraft:zombie or zombie)"))?,
            "click-ui" => match arg.split_whitespace().collect::<Vec<_>>()[..] {
                [x, y] if x.parse::<f64>().is_ok() && y.parse::<f64>().is_ok() => Step::ClickUi(x.into(), y.into()),
                _ => return Err(at("@click-ui needs X Y (screen pixels of the window)")),
            },
            "look-block" => match arg.split_whitespace().map(str::parse::<i64>).collect::<Result<Vec<_>, _>>().as_deref() {
                Ok([x, y, z]) => Step::LookBlock(*x, *y, *z),
                _ => return Err(at("@look-block needs X Y Z (whole block coordinates)")),
            },
            "stage" if arg.is_empty() => Step::Stage(200),
            "stage" => Step::Stage(arg.parse().map_err(|_| at("@stage takes an optional Y (default 200)"))?),
            other => return Err(at(&format!("unknown directive @{other}"))),
        });
    }
    Ok(steps)
}

fn time_ticks(arg: &str) -> Option<u32> {
    Some(match arg {
        "day" => 1000,
        "noon" => 6000,
        "sunset" => 12000,
        "night" => 13000,
        "midnight" => 18000,
        "sunrise" => 23000,
        n => n.parse().ok()?,
    })
}

/// Game rules a Minecraft 26 server renamed; scripts may use the old spelling.
fn gamerule_name(name: &str) -> &str {
    match name {
        "doMobSpawning" => "spawn_mobs",
        "doDaylightCycle" => "advance_time",
        "doWeatherCycle" => "advance_weather",
        n => n,
    }
}

/// What a server scenario asks of the world before its first step.
#[derive(Debug, Default, PartialEq)]
pub struct Setup {
    /// `server.properties` keys to set (written before the server starts).
    pub props: Vec<(String, String)>,
    /// Console commands sent once the server is up.
    pub commands: Vec<String>,
}

/// The setup directives of `steps` and the remaining steps, in order.
pub fn split_setup(steps: &[Step]) -> (Setup, Vec<Step>) {
    let (mut setup, mut rest) = (Setup::default(), vec![]);
    for s in steps {
        match s {
            Step::World(w) => setup.props.push(("level-type".into(), format!("minecraft\\:{w}"))),
            Step::Difficulty(d) => setup.props.push(("difficulty".into(), d.clone())),
            Step::Seed(n) => setup.props.push(("level-seed".into(), n.clone())),
            Step::Property(k, v) => setup.props.push((k.clone(), v.clone())),
            Step::Gamerule(n, v) => setup.commands.push(format!("gamerule {} {v}", gamerule_name(n))),
            Step::Time(t) => setup.commands.push(format!("time set {t}")),
            other => rest.push(other.clone()),
        }
    }
    (setup, rest)
}

/// Adds `Property(key, value)` first unless the scenario already sets `key` (`server-pack` soaks must not run paused).
pub fn default_property(steps: &mut Vec<Step>, key: &str, value: &str) {
    if !steps.iter().any(|s| matches!(s, Step::Property(k, _) if k == key)) {
        steps.insert(0, Step::Property(key.into(), value.into()));
    }
}

/// horizon-ctl splits a script line like a shell and eats quotes, so the quotes and backslashes of an SNBT or JSON
/// argument (inside `{}` or `[]`) are escaped; quotes outside them keep their shell meaning (`say "a b"`).
fn protect_snbt(c: &str) -> String {
    let (mut depth, mut out) = (0u32, String::new());
    for ch in c.chars() {
        match ch {
            '{' | '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            '"' | '\'' | '\\' | '#' if depth > 0 => out.push('\\'),
            _ => {}
        }
        out.push(ch);
    }
    out
}

/// The GUI scale Minecraft picks on its own: the largest whole number that leaves 320 x 240 GUI pixels.
pub fn auto_gui_scale(width: u32, height: u32) -> u32 {
    (width / 320).min(height / 240).max(1)
}

/// Screen pixels of the window to the GUI pixels `click-at` takes.
pub fn gui_pixel(screen: &str, scale: u32) -> String {
    let v = screen.parse::<f64>().unwrap_or(0.0) / f64::from(scale.max(1));
    format!("{v:.1}")
}

/// The stage prelude: a stone floor at `y` with air above it, the player standing on it.
fn stage_lines(y: i32) -> String {
    // Server commands: horizon-ctl's own `tp`/`fill` change only the client, and the server player falls through.
    format!(
        "command tp @p 0.5 {} 0.5\nwait 10\ncommand fill -16 {y} -16 16 {y} 16 minecraft:stone\ncommand fill -16 {} -16 16 {} 16 minecraft:air\nwait 10\n",
        y + 1,
        y + 1,
        y + 8
    )
}

/// The same steps as a `horizon-ctl script` file; screenshots go to `shots/<name>.png`.
/// `scale` is the window's GUI scale (for `@click-ui`).
pub fn ctl_script_scaled(steps: &[Step], shots: &Path, scale: u32) -> Result<String, String> {
    let mut out = String::new();
    // `@stage` (and `@world flat`, which a client cannot generate) goes first, wherever it stands.
    let stage = steps.iter().find_map(|s| match s {
        Step::Stage(y) => Some(*y),
        Step::World(w) if w == "flat" => Some(200),
        _ => None,
    });
    if let Some(y) = stage {
        out += &stage_lines(y);
    }
    // A `give` is not seen in the inventory for ~10 ticks: a `select` right after it waits.
    let mut fresh_give = false;
    for s in steps {
        match s {
            Step::Wait(n) => {
                fresh_give &= *n < 0.6;
                out += &format!("sleep {n}\n")
            }
            Step::Shot(name) => {
                out += &format!("screenshot {}\n", shots.join(format!("{name}.png")).to_string_lossy().replace('\\', "/"))
            }
            Step::Cmd(c) => {
                let word = c.split_whitespace().next().unwrap_or("");
                match word {
                    "give" => fresh_give = true,
                    "select" if fresh_give => {
                        out += "wait 12\n";
                        fresh_give = false;
                    }
                    "wait" if c.split_whitespace().nth(1).and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 12) => fresh_give = false,
                    _ => {}
                }
                out += &format!("{}\n", protect_snbt(c))
            }
            Step::Click(x, y) => out += &format!("click-at {x} {y}\n"),
            Step::ClickUi(x, y) => out += &format!("click-at {} {}\n", gui_pixel(x, scale), gui_pixel(y, scale)),
            Step::LookBlock(x, y, z) => {
                let (cx, cy, cz) = (*x as f64 + 0.5, *y as f64 + 0.5, *z as f64 + 0.5);
                out += &format!("look-at {cx} {cy} {cz}\nwait 3\nlook-at {cx} {cy} {cz}\nwait 2\nlooking-at\n");
            }
            Step::Key(k) => out += &format!("key {k} tap\n"),
            Step::Stage(_) => {}
            Step::World(w) if w == "flat" || w == "normal" => {}
            // `@bots` splits a client script (`drive::run_client`); it never reaches one part's text.
            Step::Bots(..) => return Err("@bots must be handled by the client run, not in a ctl script".into()),
            Step::Expect(_) | Step::Reject(_) | Step::RejectSince(_) | Step::Restart | Step::Count(_) => {
                return Err("@expect, @reject, @reject-since, @restart and @count are for server scripts".into());
            }
            Step::World(_) | Step::Difficulty(_) | Step::Gamerule(..) | Step::Time(_) | Step::Seed(_) | Step::Property(..) => {
                return Err("@difficulty, @gamerule, @time, @seed and @property are server directives; on a client use `command gamerule ...`, `time N` (`@world flat` and `@stage` build a stone stage)".into());
            }
        }
    }
    Ok(out)
}

/// [`ctl_script_scaled`] at the GUI scale of a 1280 x 720 window (3).
pub fn ctl_script(steps: &[Step], shots: &Path) -> Result<String, String> {
    ctl_script_scaled(steps, shots, auto_gui_scale(1280, 720))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snbt_quotes_survive_horizon_ctl_and_shell_quotes_do_not_change() {
        assert_eq!(protect_snbt(r#"data merge block 1 2 3 {id:"x",a:'y'}"#), r#"data merge block 1 2 3 {id:\"x\",a:\'y\'}"#);
        assert_eq!(protect_snbt(r#"say "a b""#), r#"say "a b""#);
        let out = ctl_script(&parse(r#"data merge {Items:[{id:"minecraft:stone"}]}"#).unwrap(), Path::new("s")).unwrap();
        assert_eq!(out, "data merge {Items:[{id:\\\"minecraft:stone\\\"}]}\n");
    }

    #[test]
    fn default_property_is_added_unless_set() {
        let mut v = parse("say hi
").unwrap();
        default_property(&mut v, "pause-when-empty-seconds", "-1");
        assert_eq!(v[0], Step::Property("pause-when-empty-seconds".into(), "-1".into()));
        let mut w = parse("@property pause-when-empty-seconds 60
").unwrap();
        default_property(&mut w, "pause-when-empty-seconds", "-1");
        assert_eq!(w, vec![Step::Property("pause-when-empty-seconds".into(), "60".into())]);
    }

    #[test]
    fn parses_steps_and_skips_comments() {
        let s = parse("# hi\n\nsay x\n@wait 2.5\n  @shot a_1 \n@expect Changed\n").unwrap();
        assert_eq!(
            s,
            vec![
                Step::Cmd("say x".into()),
                Step::Wait(2.5),
                Step::Shot("a_1".into()),
                Step::Expect("Changed".into())
            ]
        );
    }

    #[test]
    fn rejects_bad_lines_with_their_number() {
        assert!(parse("say x\n@wait soon").unwrap_err().contains("line 2"));
        assert!(parse("@shot ../x").is_err());
        assert!(parse("@jump").unwrap_err().contains("unknown"));
        assert!(parse("@wait -1").is_err());
    }

    #[test]
    fn setup_directives_are_hoisted() {
        let steps = parse("say hi
@world normal
@difficulty hard
@gamerule doMobSpawning true
@time midnight
@seed 7
@property spawn-animals true
@expect hi
").unwrap();
        let (setup, rest) = split_setup(&steps);
        assert_eq!(rest, vec![Step::Cmd("say hi".into()), Step::Expect("hi".into())]);
        assert!(setup.props.contains(&("level-type".into(), "minecraft\\:normal".into())));
        assert!(setup.props.contains(&("difficulty".into(), "hard".into())));
        assert!(setup.props.contains(&("level-seed".into(), "7".into())));
        assert_eq!(setup.commands, vec!["gamerule spawn_mobs true", "time set 18000"]);
        assert!(parse("@world nether").is_err() && parse("@gamerule x").is_err() && parse("@time soon").is_err());
        assert!(ctl_script(&parse("@seed 3").unwrap(), Path::new(".")).is_err());
    }

    #[test]
    fn ctl_script_translates() {
        let steps = parse("give a:b 1\n@wait 1\n@shot s1\n").unwrap();
        let t = ctl_script(&steps, Path::new("out/shots")).unwrap();
        assert_eq!(t, "give a:b 1\nsleep 1\nscreenshot out/shots/s1.png\n");
        assert!(ctl_script(&parse("@expect x").unwrap(), Path::new(".")).is_err());
    }

    fn cmds(t: &str) -> Vec<String> {
        parse(t).unwrap().into_iter().filter_map(|s| if let Step::Cmd(c) = s { Some(c) } else { None }).collect()
    }

    #[test]
    fn big_fills_are_split_under_the_limit_and_cover_the_box() {
        assert_eq!(cmds("fill 0 0 0 31 31 31 stone"), vec!["fill 0 0 0 31 31 31 stone"]);
        let v = cmds("fill -50 60 -50 50 70 50 minecraft:glass replace");
        assert!(v.len() > 1);
        let mut total = 0i64;
        for l in &v {
            let n: Vec<i64> = l.split_whitespace().skip(1).take(6).map(|x| x.parse().unwrap()).collect();
            let vol = (n[3] - n[0] + 1) * (n[4] - n[1] + 1) * (n[5] - n[2] + 1);
            assert!(vol <= REGION_LIMIT && vol > 0, "{l}");
            assert!(l.ends_with("minecraft:glass replace"));
            total += vol;
        }
        assert_eq!(total, 101 * 11 * 101);
        assert_eq!(cmds("fill ~ ~ ~ ~100 ~100 ~100 stone").len(), 1);
        assert!(cmds("blocks 0 0 0 99 99 99").len() > 1);
    }

    #[test]
    fn bots_count_and_client_directives_parse() {
        assert_eq!(parse("@bots 2 --goto 1.5,70,2.5").unwrap(), vec![Step::Bots(2, vec!["--goto".into(), "1.5,70,2.5".into()])]);
        assert!(parse("@bots 0").is_err() && parse("@bots x").is_err());
        let c = match &parse("@count zombie 0 -60 0 15 -50 15 >=2").unwrap()[0] {
            Step::Count(c) => c.clone(),
            s => panic!("{s:?}"),
        };
        assert_eq!(c.check, Some((">=".into(), 2)));
        assert_eq!(count_command(&c), "execute if entity @e[type=minecraft:zombie,x=0,y=-60,z=0,dx=16,dy=11,dz=16]");
        assert!(parse("@count zombie 0 0 0 1 1 1 >2").is_err() && parse("@count zombie 1 2").is_err());
        assert_eq!(parse_count_answer(&["Test passed, count: 12".into()]), Some(12));
        assert_eq!(parse_count_answer(&["[02:10:13] [Server thread/INFO]: System chat: Test passed. Count: 1".into()]), Some(1));
        assert_eq!(parse_count_answer(&["Test failed".into()]), Some(0));
        assert_eq!(parse_count_answer(&["nothing".into()]), None);
        assert!(parse("@click-ui 640 360").is_ok() && parse("@click-ui 1").is_err());
    }

    #[test]
    fn client_directives_translate() {
        assert_eq!(auto_gui_scale(1280, 720), 3);
        assert_eq!(auto_gui_scale(1920, 1080), 4);
        let t = ctl_script(&parse("@click-ui 640 360").unwrap(), Path::new(".")).unwrap();
        assert_eq!(t, "click-at 213.3 120.0\n");
        let t = ctl_script_scaled(&parse("@click-ui 640 360").unwrap(), Path::new("."), 2).unwrap();
        assert_eq!(t, "click-at 320.0 180.0\n");
        let t = ctl_script(&parse("@look-block 3 64 -2").unwrap(), Path::new(".")).unwrap();
        assert!(t.starts_with("look-at 3.5 64.5 -1.5\n") && t.ends_with("looking-at\n"));
        let t = ctl_script(&parse("give a:b 1\nselect a:b\n@wait 1\ngive a:c 1\nselect 0").unwrap(), Path::new(".")).unwrap();
        assert_eq!(t, "give a:b 1\nwait 12\nselect a:b\nsleep 1\ngive a:c 1\nwait 12\nselect 0\n");
        let t = ctl_script(&parse("give a:b 1\n@wait 2\nselect a:b").unwrap(), Path::new(".")).unwrap();
        assert!(!t.contains("wait 12"));
        let t = ctl_script(&parse("say x\n@stage 100").unwrap(), Path::new(".")).unwrap();
        assert!(t.starts_with("command tp @p 0.5 101 0.5\n") && t.contains("command fill -16 100 -16 16 100 16 minecraft:stone") && t.ends_with("say x\n"));
        assert!(ctl_script(&parse("@world flat").unwrap(), Path::new(".")).unwrap().contains("minecraft:stone"));
        assert!(ctl_script(&parse("@bots 1").unwrap(), Path::new(".")).is_err());
    }
}
