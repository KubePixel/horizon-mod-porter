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
    /// Server: TEXT must be in the output since the previous command; waits for it up to the seconds given
    /// (`@expect[120] "..."`), else [`expect_wait`] of that command.
    Expect(String, Option<f64>),
    /// Server: TEXT must not appear in the log so far.
    Reject(String),
    /// Server and client: an error or warning log line containing TEXT is expected (the scenario provokes it); the log
    /// check does not report it.
    AllowError(String),
    /// `scenarios/<folder>/` is this run's `config/`, in place of `scenarios/config/`.
    Config(String),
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
    /// Client: a click at GUI pixel x y with the left button (empty), `right` or `middle`.
    Click(String, String, String),
    /// Client: N pictures of the world, the given ticks apart (`shots_of`).
    Shots(String, u32, u32),
    /// Client: the mouse pointer to GUI pixel x y.
    Hover(String, String),
    /// Client: tap a key.
    Key(String),
    Cmd(String),
    /// Server: start N Horizon bots (extra `horizon-bots` flags after the count) and wait until they joined.
    Bots(u32, Vec<String>),
    /// Server: count the entities of a type (or `#tag`) in a block box; optional check on the count.
    Count(Count),
    /// Client: click at screen pixel x y (converted to GUI pixels with the GUI scale).
    ClickUi(String, String, String),
    /// Client: aim at the centre of block x y z, re-aiming after a pause.
    LookBlock(i64, i64, i64),
    /// Client setup: a stone stage with air above it at this Y, the player on it.
    Stage(i32),
    /// Client: open mod MODID's config screen from Options > Mods (search, select, Config), run by `drive::run_client`.
    OpenModConfig(String),
    /// Client: the player's game mode from here on (`survival`, `creative`, `adventure`); the world starts creative.
    Gamemode(String),
    /// Client: the sound id (or `prefix*`) is in the client's `status` `heard` map by the end of the run.
    ExpectHeard(String),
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

/// `X Y [right|middle]`: the numbers and the button, empty for the left one.
fn click_args(arg: &str) -> Option<(String, String, String)> {
    let t: Vec<&str> = arg.split_whitespace().collect();
    let (at, button) = match t[..] {
        [x, y] => ([x, y], ""),
        [x, y, b @ ("right" | "middle")] => ([x, y], b),
        _ => return None,
    };
    at.iter().all(|n| n.parse::<f64>().is_ok()).then(|| (at[0].into(), at[1].into(), button.into()))
}

/// `NAME N [TICKS]` of an `@shots`: 2 to 100 pictures 1 (as given) to 20 ticks apart.
fn shots_of(arg: &str) -> Option<(String, u32, u32)> {
    let t: Vec<&str> = arg.split_whitespace().collect();
    let (name, n, ticks) = match t[..] {
        [name, n] => (name, n, "1"),
        [name, n, ticks] => (name, n, ticks),
        _ => return None,
    };
    let (n, ticks) = (n.parse().ok()?, ticks.parse().ok()?);
    (name.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)) && (2..=100).contains(&n) && (1..=20).contains(&ticks)).then(|| (name.to_owned(), n, ticks))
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

/// The text of `@expect "..."`: one pair of outer quotes off, `\"` and `\\` unescaped (a bare word stays as written).
fn unquote(s: &str) -> String {
    let s = s.trim();
    let inner = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|_| s.len() >= 2);
    match inner {
        Some(x) => x.replace("\\\\", "\u{0}").replace("\\\"", "\"").replace('\u{0}', "\\"),
        None => s.trim_matches('"').to_owned(),
    }
}

/// The log check's ignore list for a run of `steps`: `ignore` plus the texts of its `@allow-error` lines.
pub fn ignore_with(steps: &[Step], ignore: &[String]) -> Vec<String> {
    let allowed = steps.iter().filter_map(|s| if let Step::AllowError(t) = s { Some(t.clone()) } else { None });
    ignore.iter().cloned().chain(allowed).collect()
}

/// How long `@expect` waits for its text after `command` by default: commands whose answer comes late (a structure
/// search or placement: 30-90 s) get 120 s, everything else 10 s (a mod's own log lines arrive through its log file).
pub fn expect_wait(command: Option<&str>) -> f64 {
    let c = command.unwrap_or("").trim_start_matches('/');
    let slow = ["locate", "place", "worldgen"].iter().any(|w| c.starts_with(w)) || (c.starts_with("execute ") && (c.contains(" run locate") || c.contains(" run place")));
    if slow { 120.0 } else { 10.0 }
}

/// 26.3 serverbound play packet ids (horizon-protocol `ids::play::serverbound`) the bot actions send through `--raw`.
const USE_ITEM_ON: i32 = 66;
const CUSTOM_CLICK_ACTION: i32 = 68;
/// Ticks after joining of the first queued bot action, and between two of them.
const FIRST_ACTION: u64 = 60;
const ACTION_GAP: u64 = 20;

fn varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        out.push(if v == 0 { b } else { b | 0x80 });
        if v == 0 {
            return;
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `@use X Y Z FACE [TICK]`: `ServerboundUseItemOnPacket` (main hand, the face's centre, sequence `seq`) as a `--raw` part.
fn use_on(arg: &str, seq: i32, tick: u64) -> Option<String> {
    let t: Vec<&str> = arg.split_whitespace().collect();
    let [x, y, z, face, rest @ ..] = &t[..] else { return None };
    let (x, y, z): (i64, i64, i64) = (x.parse().ok()?, y.parse().ok()?, z.parse().ok()?);
    let f = ["down", "up", "north", "south", "west", "east"].iter().position(|n| n == face)?;
    let tick = match rest { [] => tick, [t] => t.parse().ok()?, _ => return None };
    let cursor: [f32; 3] = [[0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [0.5, 0.5, 0.0], [0.5, 0.5, 1.0], [0.0, 0.5, 0.5], [1.0, 0.5, 0.5]][f];
    let mut b = vec![];
    varint(&mut b, 0);
    b.extend((((x & 0x3FF_FFFF) << 38) | ((z & 0x3FF_FFFF) << 12) | (y & 0xFFF)).to_be_bytes());
    varint(&mut b, f as i32);
    for c in cursor {
        b.extend(c.to_be_bytes());
    }
    b.extend([0, 0]); // inside, world border
    varint(&mut b, seq);
    Some(format!("{tick}:{USE_ITEM_ON}:{}", hex(&b)))
}

/// `@click-action ID SNBT [TICK]`: `ServerboundCustomClickActionPacket` (a dialog or text click's custom action) as a `--raw` part.
fn click_action(arg: &str, tick: u64) -> Result<String, String> {
    let (id, rest) = arg.split_once(char::is_whitespace).ok_or("@click-action needs ID SNBT [TICK]")?;
    let rest = rest.trim();
    // a trailing number after the SNBT is the tick
    let (snbt, tick) = match rest.rsplit_once(char::is_whitespace) {
        Some((s, t)) if t.parse::<u64>().is_ok() && !s.trim().is_empty() => (s.trim(), t.parse().unwrap()),
        _ => (rest, tick),
    };
    let mut p = Snbt { s: snbt.as_bytes(), i: 0 };
    let (ty, payload) = p.value()?;
    p.ws();
    if p.i != p.s.len() {
        return Err(format!("@click-action: unexpected text after the SNBT at {:?}", &snbt[p.i..]));
    }
    let id = if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") };
    let (mut b, mut nbt) = (vec![], vec![ty]);
    nbt.extend(payload);
    varint(&mut b, id.len() as i32);
    b.extend(id.as_bytes());
    varint(&mut b, nbt.len() as i32);
    b.extend(nbt);
    Ok(format!("{tick}:{CUSTOM_CLICK_ACTION}:{}", hex(&b)))
}

/// A small SNBT reader that writes network NBT: compounds, lists, `[B;..]`/`[I;..]`/`[L;..]`, quoted or bare
/// strings, numbers with `b s l f d` suffixes, `true`/`false`.
struct Snbt<'a> {
    s: &'a [u8],
    i: usize,
}

impl Snbt<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        let hit = self.s.get(self.i) == Some(&c);
        self.i += usize::from(hit);
        hit
    }
    /// A quoted string or a bare word (`:` only in a value: `minecraft:stone`, never in a key).
    fn word(&mut self, key: bool) -> Result<String, String> {
        self.ws();
        if let Some(&q @ (b'"' | b'\'')) = self.s.get(self.i) {
            self.i += 1;
            let mut out = vec![];
            while let Some(&c) = self.s.get(self.i) {
                self.i += 1;
                match c {
                    b'\\' => out.push(*self.s.get(self.i).ok_or("SNBT: a string ends in \\")?),
                    c if c == q => return String::from_utf8(out).map_err(|e| e.to_string()),
                    c => {
                        out.push(c);
                        continue;
                    }
                }
                self.i += 1;
            }
            return Err("SNBT: an unclosed string".into());
        }
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || b"_-.+".contains(c) || (!key && *c == b':')) {
            self.i += 1;
        }
        if start == self.i {
            return Err(format!("SNBT: a value expected at {:?}", String::from_utf8_lossy(&self.s[start..])));
        }
        Ok(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }
    fn str_payload(s: &str) -> Vec<u8> {
        let mut b = (s.len() as u16).to_be_bytes().to_vec();
        b.extend(s.as_bytes());
        b
    }
    /// (tag type, payload).
    fn value(&mut self) -> Result<(u8, Vec<u8>), String> {
        if self.eat(b'{') {
            let mut b = vec![];
            if !self.eat(b'}') {
                loop {
                    let k = self.word(true)?;
                    if !self.eat(b':') {
                        return Err(format!("SNBT: `:` expected after {k}"));
                    }
                    let (t, p) = self.value()?;
                    b.push(t);
                    b.extend(Self::str_payload(&k));
                    b.extend(p);
                    if self.eat(b'}') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err("SNBT: `,` or `}` expected".into());
                    }
                }
            }
            b.push(0);
            return Ok((10, b));
        }
        if self.eat(b'[') {
            let typed = [(b'B', 7u8, 1u8), (b'I', 11, 3), (b'L', 12, 4)].into_iter().find(|(c, ..)| self.s.get(self.i) == Some(c) && self.s.get(self.i + 1) == Some(&b';'));
            if typed.is_some() {
                self.i += 2;
            }
            let mut items: Vec<(u8, Vec<u8>)> = vec![];
            if !self.eat(b']') {
                loop {
                    items.push(self.value()?);
                    if self.eat(b']') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err("SNBT: `,` or `]` expected".into());
                    }
                }
            }
            let mut b = vec![];
            let (ty, elem) = match typed {
                Some((_, ty, elem)) => (ty, elem),
                None => (9, items.first().map_or(0, |x| x.0)),
            };
            if ty == 9 {
                b.push(elem);
            }
            b.extend((items.len() as i32).to_be_bytes());
            for (t, p) in items {
                // numbers in a typed array or a list take the element type (`[I;1,2]`, `[1b,2b]`)
                let p = if t == elem { p } else { Self::widen(t, &p, elem).ok_or("SNBT: mixed types in a list")? };
                b.extend(p);
            }
            return Ok((ty, b));
        }
        self.ws();
        let quoted = matches!(self.s.get(self.i), Some(b'"' | b'\''));
        let w = self.word(false)?;
        if quoted {
            return Ok((8, Self::str_payload(&w)));
        }
        Ok(match w.as_str() {
            "true" => (1, vec![1]),
            "false" => (1, vec![0]),
            _ => Self::number(&w).unwrap_or_else(|| (8, Self::str_payload(&w))),
        })
    }
    fn number(w: &str) -> Option<(u8, Vec<u8>)> {
        let (body, suf) = match w.chars().last()?.to_ascii_lowercase() {
            c @ ('b' | 's' | 'l' | 'f' | 'd') => (&w[..w.len() - 1], Some(c)),
            _ => (w, None),
        };
        Some(match suf {
            Some('b') => (1, vec![body.parse::<i8>().ok()? as u8]),
            Some('s') => (2, body.parse::<i16>().ok()?.to_be_bytes().to_vec()),
            Some('l') => (4, body.parse::<i64>().ok()?.to_be_bytes().to_vec()),
            Some('f') => (5, body.parse::<f32>().ok()?.to_be_bytes().to_vec()),
            Some('d') => (6, body.parse::<f64>().ok()?.to_be_bytes().to_vec()),
            _ if body.contains(['.', 'e', 'E']) => (6, body.parse::<f64>().ok()?.to_be_bytes().to_vec()),
            _ => (3, body.parse::<i32>().ok()?.to_be_bytes().to_vec()),
        })
    }
    /// An integer payload of type `from` as type `to` (1 byte, 3 int, 4 long).
    fn widen(from: u8, p: &[u8], to: u8) -> Option<Vec<u8>> {
        let v: i64 = match from {
            1 => p[0] as i8 as i64,
            2 => i16::from_be_bytes(p.try_into().ok()?) as i64,
            3 => i32::from_be_bytes(p.try_into().ok()?) as i64,
            4 => i64::from_be_bytes(p.try_into().ok()?),
            _ => return None,
        };
        match to {
            1 => Some(vec![i8::try_from(v).ok()? as u8]),
            3 => Some(i32::try_from(v).ok()?.to_be_bytes().to_vec()),
            4 => Some(v.to_be_bytes().to_vec()),
            _ => None,
        }
    }
}

/// The porter's own `@bots` flag for one `@interact` target; `drive` turns them into horizon-bots' `--interact`.
pub const INTERACT_TARGET: &str = "--interact-target";

pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    // `@use` / `@click-action` before a `@bots`: `--raw` packets those bots send after joining.
    let mut actions: Vec<String> = vec![];
    // `@interact` targets for the next `@bots` (`--interact-target T` pairs, resolved by `drive::resolve_interact`).
    let (mut interacts, mut interact_after): (Vec<String>, Option<f64>) = (vec![], None);
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |m: &str| format!("script line {}: {m}", n + 1);
        let Some(d) = line.strip_prefix('@') else {
            // 26.x has no `time query daytime` (an unknown command that only fails in the log, long after)
            if line.trim_start_matches('/').split_whitespace().take(3).eq(["time", "query", "daytime"]) {
                return Err(at("`time query daytime` is gone in 26.x: `time query day` answers \"Timeline minecraft:day is at N tick(s)\" (the time of day), `time query day repetition` the day count, `time query gametime` the game time"));
            }
            steps.extend(expand_region(line).into_iter().map(Step::Cmd));
            continue;
        };
        let (word, arg) = d.split_once(char::is_whitespace).unwrap_or((d, ""));
        let arg = arg.trim();
        // `@expect[120] "text"`: the seconds to wait for it
        let (word, expect_secs) = match word.strip_prefix("expect[").and_then(|w| w.strip_suffix(']')) {
            Some(n) => ("expect", Some(n.parse::<f64>().ok().filter(|s| (0.0..=3600.0).contains(s)).ok_or_else(|| at("@expect[N] needs seconds (0..3600)"))?)),
            None => (word, None),
        };
        let tick = FIRST_ACTION + ACTION_GAP * actions.len() as u64;
        match word {
            "use" => {
                actions.push(use_on(arg, actions.len() as i32 + 1, tick).ok_or_else(|| at("@use needs X Y Z FACE [TICK] (FACE: down up north south west east)"))?);
                continue;
            }
            "click-action" => {
                actions.push(click_action(arg, tick).map_err(|e| at(&e))?);
                continue;
            }
            "interact" => {
                // `@interact SELECTOR [AFTER]`: the next bots right-click it; a selector is resolved to UUIDs when they start.
                let mut t: Vec<&str> = arg.split_whitespace().collect();
                let after = t.last().filter(|_| t.len() > 1).and_then(|a| a.parse::<f64>().ok());
                if after.is_some() {
                    t.pop();
                }
                if t.is_empty() {
                    return Err(at("@interact needs a SELECTOR (`@e[type=villager,limit=1]`), a UUID or a player name, then optional seconds after joining"));
                }
                interacts.push(t.join(" "));
                if let Some(a) = after {
                    interact_after = Some(a);
                }
                continue;
            }
            _ => {}
        }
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
            "shots" => shots_of(arg).map(|(name, n, ticks)| Step::Shots(name, n, ticks)).ok_or_else(|| at("@shots needs NAME N [TICKS]: 2..100 pictures, 1..20 ticks apart"))?,
            "expect" if !arg.is_empty() => Step::Expect(unquote(arg), expect_secs),
            "allow-error" if !arg.is_empty() => Step::AllowError(unquote(arg)),
            "config" if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) => Step::Config(arg.into()),
            "config" => return Err(at("@config needs the name of a folder in scenarios/")),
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
            "click" => click_args(arg).map(|(x, y, b)| Step::Click(x, y, b)).ok_or_else(|| at("@click needs X Y [right|middle]"))?,
            "hover" => click_args(arg).filter(|a| a.2.is_empty()).map(|(x, y, _)| Step::Hover(x, y)).ok_or_else(|| at("@hover needs X Y"))?,
            "key" if !arg.is_empty() && !arg.contains(char::is_whitespace) => Step::Key(arg.to_owned()),
            "key" => return Err(at("@key needs one key name")),
            "bots" => {
                let mut t = arg.split_whitespace();
                let n = t.next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=64).contains(n)).ok_or_else(|| at("@bots needs a count 1..64, then optional horizon-bots flags (--goto X,Y,Z, --behaviour stand|goto|...)"))?;
                let mut extra: Vec<String> = t.map(str::to_owned).collect();
                if !actions.is_empty() {
                    extra.extend(["--raw".to_owned(), std::mem::take(&mut actions).join(",")]);
                }
                for t in std::mem::take(&mut interacts) {
                    extra.extend([INTERACT_TARGET.to_owned(), t]);
                }
                if let Some(a) = interact_after.take() {
                    extra.extend(["--interact-after".to_owned(), a.to_string()]);
                }
                Step::Bots(n, extra)
            }
            "count" => parse_count(arg).ok_or_else(|| at("@count needs TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N|<=N|=N] (TYPE: minecraft:zombie or zombie)"))?,
            "click-ui" => click_args(arg).map(|(x, y, b)| Step::ClickUi(x, y, b)).ok_or_else(|| at("@click-ui needs X Y (screen pixels of the window) [right|middle]"))?,
            "look-block" => match arg.split_whitespace().map(str::parse::<i64>).collect::<Result<Vec<_>, _>>().as_deref() {
                Ok([x, y, z]) => Step::LookBlock(*x, *y, *z),
                _ => return Err(at("@look-block needs X Y Z (whole block coordinates)")),
            },
            "open-mod-config" | "config-screen" if !arg.is_empty() && !arg.contains(char::is_whitespace) => Step::OpenModConfig(arg.to_owned()),
            "open-mod-config" | "config-screen" => return Err(at("@open-mod-config needs one mod id")),
            "gamemode" if matches!(arg, "survival" | "creative" | "adventure") => Step::Gamemode(arg.to_owned()),
            "gamemode" => return Err(at("@gamemode takes survival, creative or adventure")),
            "expect-heard" if !arg.is_empty() && !arg.contains(char::is_whitespace) => Step::ExpectHeard(arg.to_owned()),
            "expect-heard" => return Err(at("@expect-heard needs one sound id (`illagerblabber:pillager.ambient_talk.04`, or a prefix ending in `*`)")),
            "stage" if arg.is_empty() => Step::Stage(200),
            "stage" => Step::Stage(arg.parse().map_err(|_| at("@stage takes an optional Y (default 200)"))?),
            other => return Err(at(&format!("unknown directive @{other}"))),
        });
    }
    if !actions.is_empty() || !interacts.is_empty() {
        return Err("@use, @click-action and @interact are done by the bots of the next @bots line: put them before one".into());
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
/// A `#` is text, never a comment (`type #ff0000`, `command execute if block ~ ~ ~ #minecraft:logs`): horizon-ctl
/// would end the line at a word starting with `#`, so it is escaped outside quotes too.
/// A short key name (`alt`, `ctrl`, `shift`, `space`, `enter`, `esc`, `tab`, `f1`..`f12`, a letter or digit) as the game's
/// own name (`key.keyboard.left.alt`), which `horizon-ctl key` always knows; any other name is passed through.
pub fn key_name(k: &str) -> String {
    let low = k.to_ascii_lowercase();
    let short = match low.as_str() {
        "alt" | "lalt" => "left.alt",
        "ralt" => "right.alt",
        "ctrl" | "control" | "lctrl" => "left.control",
        "shift" | "lshift" => "left.shift",
        "esc" | "escape" => "escape",
        "enter" | "return" => "enter",
        "space" | "tab" | "end" | "home" | "backspace" | "delete" => low.as_str(),
        f if f.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n)) => f,
        c if c.len() == 1 && c.chars().all(|c| c.is_ascii_alphanumeric()) => c,
        _ => return k.to_owned(),
    };
    format!("key.keyboard.{short}")
}

/// A `key KEY ...` or `hold KEY ...` line with its key name mapped by [`key_name`].
fn map_key_line(c: &str) -> String {
    let mut w = c.splitn(3, ' ');
    match (w.next(), w.next(), w.next()) {
        (Some(cmd @ ("key" | "hold")), Some(k), rest) => [cmd.to_owned(), key_name(k)].into_iter().chain(rest.map(str::to_owned)).collect::<Vec<_>>().join(" "),
        _ => c.to_owned(),
    }
}

/// A `type TEXT` line for horizon-ctl: each `\b` is the socket's backspace (`type \\b`, one per line: horizon-ctl's
/// splitting would make `\b` a `b`), and a key tap after the text, as a real keyboard's typing gives the screen
/// (a search box's list relists on the key, not on the text: Controlling's Key Binds search).
fn type_lines(c: &str) -> String {
    let text = c.strip_prefix("type").unwrap_or(c).trim_start();
    if text.starts_with("--") {
        return format!("{}\n", protect_snbt(c));
    }
    let mut out = String::new();
    for (i, seg) in text.split("\\b").enumerate() {
        if i > 0 {
            out += "type \\\\b\n";
        }
        if !seg.is_empty() {
            out += &format!("{}\n", protect_snbt(&format!("type {seg}")));
        }
    }
    out + TYPED_KEY + "\n"
}

/// The key tap [`type_lines`] adds after a text.
const TYPED_KEY: &str = "key key.keyboard.end tap";

/// A `command` or `chat` line goes to the game as text, so there a double-quoted string keeps its quotes and all in it
/// (`command title @p actionbar "Mana  11"`); in any other line it is one argument (`click-button "Key Binds"`).
fn protect_snbt(c: &str) -> String {
    let text = c.starts_with("command ") || c.starts_with("chat ");
    let (mut depth, mut quote, mut out) = (0u32, None::<char>, String::new());
    // in a string kept as it is, and after a backslash of it
    let (mut kept, mut escaped) = (false, false);
    for ch in c.chars() {
        if kept || (text && ch == '"' && depth == 0 && quote.is_none()) {
            if matches!(ch, '"' | '\'' | '\\' | '#') || ch.is_whitespace() {
                out.push('\\');
            }
            out.push(ch);
            kept = !kept || ch != '"' || escaped;
            escaped = ch == '\\' && !escaped;
            continue;
        }
        match ch {
            '{' | '[' if quote.is_none() => depth += 1,
            '}' | ']' if quote.is_none() => depth = depth.saturating_sub(1),
            '"' | '\'' | '\\' | '#' if depth > 0 => out.push('\\'),
            '"' | '\'' if quote == Some(ch) => quote = None,
            '"' | '\'' if quote.is_none() => quote = Some(ch),
            '#' if quote.is_none() => out.push('\\'),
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

/// The steps with every `@click-ui` as a `@click` in GUI pixels: `scale` is the window's scale at the start (the
/// largest that fits, as Auto picks), and an `options-set guiScale N` changes it for the clicks after it.
pub fn gui_clicks(steps: &[Step], scale: u32) -> Vec<Step> {
    let mut now = scale;
    let one = |s: &Step| match s {
        Step::ClickUi(x, y, b) => Step::Click(gui_pixel(x, now), gui_pixel(y, now), b.clone()),
        Step::Cmd(c) => {
            if let ["options-set", "guiScale", n] = c.split_whitespace().collect::<Vec<_>>()[..] {
                now = n.parse().ok().filter(|n| (1..=scale).contains(n)).unwrap_or(scale);
            }
            s.clone()
        }
        _ => s.clone(),
    };
    steps.iter().map(one).collect()
}

/// The stage prelude: a stone floor at `y` with air above it, the player standing on it.
fn stage_lines(y: i32) -> String {
    // Server commands: horizon-ctl's own `tp`/`fill` change only the client, and the server player falls through.
    // The first `tp` loads the chunks the fills need; the player falls meanwhile, so the second puts them on the floor.
    let tp = format!("command tp @p 0.5 {} 0.5\n", y + 1);
    format!(
        "{tp}wait 10\ncommand fill -16 {y} -16 16 {y} 16 minecraft:stone\ncommand fill -16 {} -16 16 {} 16 minecraft:air\n{tp}wait 10\n",
        y + 1,
        y + 8
    )
}

/// How an `@expect` stands in a client's ctl script.
pub const CLIENT_EXPECT: &str = "# @expect ";

/// How an `@shots` stands in a client's ctl script, for [`sync_points`].
const CLIENT_SHOTS: &str = "# @shots ";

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
    for s in &gui_clicks(steps, scale) {
        match s {
            Step::Wait(n) => out += &format!("sleep {n}\n"),
            Step::Shot(name) => {
                out += &format!("screenshot {}\n", shots.join(format!("{name}.png")).to_string_lossy().replace('\\', "/"))
            }
            Step::Cmd(c) => {
                let word = c.split_whitespace().next().unwrap_or("");
                out += &if word == "type" { type_lines(c) } else { format!("{}\n", protect_snbt(&map_key_line(c))) }
            }
            Step::Click(x, y, b) => out += &format!("{}\n", format!("click-at {x} {y} {b}").trim_end()),
            Step::Shots(name, n, ticks) => out += &format!("{CLIENT_SHOTS}{name} {n} {ticks}\n"),
            // no turn of the wheel: only the pointer moves
            Step::Hover(x, y) => out += &format!("scroll-at {x} {y} 0\n"),
            Step::LookBlock(x, y, z) => {
                let (cx, cy, cz) = (*x as f64 + 0.5, *y as f64 + 0.5, *z as f64 + 0.5);
                out += &format!("look-at {cx} {cy} {cz}\nwait 3\nlook-at {cx} {cy} {cz}\nwait 2\nlooking-at\n");
            }
            Step::Key(k) => out += &format!("key {} tap\n", key_name(k)),
            Step::Gamemode(m) => out += &format!("command gamemode {m}\nwait 2\n"),
            // the reply's `heard` map is read after the run (`heard_failures`)
            Step::ExpectHeard(_) => out += "status\n",
            // a comment to horizon-ctl; `pair_replies` keeps its place among the answers (`client_expect_failures`)
            Step::Expect(text, None) => out += &format!("{CLIENT_EXPECT}{text}\n"),
            Step::Expect(_, Some(_)) => {
                return Err("@expect[N] is for server scripts: a client command answers at once; `wait N` and run it again, then `@expect`".into());
            }
            Step::Stage(_) | Step::AllowError(_) | Step::Config(_) => {}
            Step::World(w) if w == "flat" || w == "normal" => {}
            Step::ClickUi(..) => unreachable!("gui_clicks made it a Click"),
            // `@bots` splits a client script (`drive::run_client`); it never reaches one part's text.
            Step::Bots(..) | Step::OpenModConfig(_) => return Err("@bots and @open-mod-config must be handled by the client run, not in a ctl script".into()),
            Step::Reject(_) | Step::RejectSince(_) | Step::Restart | Step::Count(_) => {
                return Err("@reject, @reject-since, @restart and @count are for server scripts".into());
            }
            Step::World(_) | Step::Difficulty(_) | Step::Gamerule(..) | Step::Time(_) | Step::Seed(_) | Step::Property(..) => {
                return Err("@difficulty, @gamerule, @time, @seed and @property are server directives; on a client use `command gamerule ...`, `time N` (`@world flat` and `@stage` build a stone stage)".into());
            }
        }
    }
    Ok(out)
}

/// What the client must show before a script goes on: `give` and `xp` answer from the server, the client sees them later
/// (~10 ticks, seconds on a loaded machine).
#[derive(Debug, PartialEq)]
pub enum Sync {
    /// Read the inventory's counts: `give`s that a `select` follows start here.
    Before,
    /// Those gives' items and counts must be in the inventory: the `select` is next.
    Given(std::collections::BTreeMap<String, i64>),
    /// The level the `xp` just run answered.
    Level,
    /// A middle click at this GUI pixel, in place of the line: `click-at` has none ([`middle_click`]).
    Middle(f64, f64),
    /// These pictures, in place of the line: name, how many and the ticks between two.
    Shots(String, u32, u32),
}

/// The `click` of the widget at GUI pixel `x y` in a `ui` reply, with the middle button: the smallest one there.
/// shortcut: horizon-ctl clicks its centre; pass the pixel on when the engine's `click-at` takes `middle`.
pub fn middle_click(ui: &str, x: f64, y: f64) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(ui).ok()?;
    let area = |w: &serde_json::Value| {
        let b: Vec<f64> = w["bounds"].as_array()?.iter().filter_map(serde_json::Value::as_f64).collect();
        let [left, top, width, height] = b[..] else { return None };
        (w["enabled"] != false && (left..left + width).contains(&x) && (top..top + height).contains(&y)).then_some(width * height)
    };
    let (_, w) = v["widgets"].as_array()?.iter().filter_map(|w| Some((area(w)?, w))).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(format!("click {} middle", w["id"].as_str()?))
}

/// A horizon-ctl script cut where the client must catch up (`Sync`), each part with what to wait for after it.
pub fn sync_points(script: &str) -> Vec<(String, Option<Sync>)> {
    // Lines that may stand between a `give` and its `select`: none of them uses up the item.
    const IDLE: [&str; 12] = ["#", "give", "xp", "wait", "sleep", "screenshot", "status", "state", "inventory", "look", "look-at", "command"];
    let word = |l: &str| l.split_whitespace().next().unwrap_or("").to_owned();
    let lines: Vec<&str> = script.lines().collect();
    let (mut out, mut part) = (vec![], String::new());
    let mut given = std::collections::BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        let w = word(l);
        let selected = || lines[i..].iter().map(|l| word(l)).find(|w| !IDLE.contains(&w.as_str())).is_some_and(|w| w == "select");
        if w == "give" && (!given.is_empty() || selected()) {
            if given.is_empty() {
                out.push((std::mem::take(&mut part), Some(Sync::Before)));
            }
            let mut args = l.split_whitespace().skip(1);
            let item = args.next().unwrap_or("");
            let item = if item.contains(':') { item.to_owned() } else { format!("minecraft:{item}") };
            *given.entry(item).or_insert(0) += args.next().and_then(|n| n.parse().ok()).unwrap_or(1);
        } else if w == "select" && !given.is_empty() {
            out.push((std::mem::take(&mut part), Some(Sync::Given(std::mem::take(&mut given)))));
        }
        if let ["click-at", x, y, "middle"] = l.split_whitespace().collect::<Vec<_>>()[..]
            && let (Ok(x), Ok(y)) = (x.parse(), y.parse())
        {
            out.push((std::mem::take(&mut part), Some(Sync::Middle(x, y))));
            continue;
        }
        if let Some((name, n, ticks)) = l.strip_prefix(CLIENT_SHOTS).and_then(shots_of) {
            out.push((std::mem::take(&mut part), Some(Sync::Shots(name, n, ticks))));
            continue;
        }
        part += &format!("{l}\n");
        if w == "xp" {
            out.push((std::mem::take(&mut part), Some(Sync::Level)));
        }
    }
    out.push((part, None));
    out
}

/// The sounds the client heard: the `heard` maps of its `status` replies (counts grow over the run: the largest is kept).
fn heard(replies: &[String]) -> std::collections::BTreeMap<String, u64> {
    let mut out = std::collections::BTreeMap::new();
    for r in replies {
        let json = r.split_once(" -> ").map_or(r.as_str(), |x| x.1).trim();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(json)
            && let Some(m) = v["heard"].as_object()
        {
            for (k, n) in m {
                let e = out.entry(k.clone()).or_insert(0);
                *e = (*e).max(n.as_u64().unwrap_or(1));
            }
        }
    }
    out
}

/// A failure per `@expect-heard` whose sound no `status` reply of the run lists.
pub fn heard_failures(steps: &[Step], replies: &[String]) -> Vec<String> {
    let heard = heard(replies);
    steps
        .iter()
        .filter_map(|s| match s {
            Step::ExpectHeard(id) => {
                let hit = match id.strip_suffix('*') {
                    Some(prefix) => heard.keys().any(|k| k.starts_with(prefix)),
                    None => heard.contains_key(id),
                };
                let some: Vec<&str> = heard.keys().take(12).map(String::as_str).collect();
                (!hit).then(|| format!("@expect-heard {id}: the client did not hear it (heard: {})", if some.is_empty() { "nothing".into() } else { some.join(", ") }))
            }
            _ => None,
        })
        .collect()
}

/// An answer that an `@expect` after it does not read.
fn passive(answer: &str) -> bool {
    ["wait ", "sleep ", "screenshot "].iter().any(|w| answer.starts_with(w))
}

/// A failure per client `@expect` whose text is not in the reply of the command before it (`wait`, `sleep` and
/// `screenshot` do not count as one). `answers`: `<command> -> <reply>` lines with the [`CLIENT_EXPECT`] lines between.
pub fn client_expect_failures(answers: &[String]) -> Vec<String> {
    let mut last: Option<&str> = None;
    let mut out = vec![];
    for a in answers {
        match a.strip_prefix(CLIENT_EXPECT) {
            // only the reply: the command's own words prove nothing
            Some(text) => {
                let (cmd, reply) = last.map_or(("the start of the script", ""), |l| l.split_once(" -> ").unwrap_or(("the last command", l)));
                // a reply is JSON: a quoted text is written there with its quotes escaped
                if !reply.contains(text) && !reply.contains(&text.replace('"', "\\\"")) {
                    out.push(format!("@expect {text:?}: not in the reply of `{cmd}`: {}", if reply.is_empty() { "(no reply)" } else { reply }));
                }
            }
            None if passive(a) => {}
            None => last = Some(a),
        }
    }
    out
}

/// The client's answers that say a command did not work ([`crate::verify::looks_failed`]), but for the words an `@expect` after
/// it waits for (`execute if block ..`, `@expect "Test failed"`).
pub fn failed_replies(answers: &[String]) -> Vec<String> {
    // each answer with its reply, less what was expected of it
    let mut left: Vec<(&String, String)> = vec![];
    for a in answers {
        match a.strip_prefix(CLIENT_EXPECT) {
            Some(text) => {
                let quoted = text.replace('"', "\\\"");
                if let Some((_, reply)) = left.iter_mut().rev().find(|(a, _)| !passive(a)) {
                    if crate::verify::refused(reply) && (reply.contains(text) || reply.contains(&quoted)) {
                        reply.clear();
                    } else if crate::verify::looks_failed(text) {
                        *reply = reply.replace(text, "").replace(&quoted, "");
                    }
                }
            }
            None => {
                let reply = a.split_once(" -> ").map_or(a.as_str(), |x| x.1);
                // the kit's own key after a `type` ([`type_lines`]): the title screen refuses every key
                let kits = a.starts_with(&format!("{TYPED_KEY} -> ")) && left.last().is_some_and(|(b, _)| b.starts_with("type "));
                if !(kits && crate::verify::refused(reply)) {
                    left.push((a, reply.to_owned()));
                }
            }
        }
    }
    left.into_iter().filter(|(_, reply)| crate::verify::looks_failed(reply)).map(|(a, _)| a.clone()).collect()
}

/// Vanilla's answer to a hostile `summon` in a peaceful world (`commands.summon.failed.peaceful`).
pub const PEACEFUL_SUMMON: &str = "Monsters cannot be summoned in Peaceful difficulty";

/// The failure to report when `lines` hold a summon refused under peaceful (the kit's worlds start peaceful).
pub fn peaceful_refusal(lines: &[String]) -> Option<String> {
    lines.iter().find(|l| l.contains(PEACEFUL_SUMMON)).map(|l| {
        format!("a hostile `summon` was refused: the test world is peaceful (`{}`); add `@difficulty easy` (server script) or `command difficulty easy` (client script) before it", l.trim())
    })
}

/// [`ctl_script_scaled`] at the GUI scale of a 1280 x 720 window (3).
pub fn ctl_script(steps: &[Step], shots: &Path) -> Result<String, String> {
    ctl_script_scaled(steps, shots, auto_gui_scale(1280, 720))
}

/// `cmd` with `{located}` as the position the last `locate` answered in `log` (`x y z`; a structure's has no height: 70). An
/// error when it found nothing.
pub fn at_located(cmd: &str, log: &[String]) -> Result<String, String> {
    if !cmd.contains("{located}") {
        return Ok(cmd.to_owned());
    }
    let last = log.iter().rev().find(|l| l.contains(" is at [") || l.contains("Could not find a"));
    let at = last.and_then(|l| l.split_once(" is at [")?.1.split_once(']')).map(|(at, _)| at.replace('~', "70").replace(',', ""));
    at.map(|at| cmd.replace("{located}", &at)).ok_or_else(|| format!("`{cmd}`: no `locate` before it found a position"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_takes_the_last_located_position() {
        let found = "[1] [Server thread/INFO]: System chat: The nearest m:camp is at [-32, ~, 96] (101 blocks away)".to_owned();
        let none = "[1] [Server thread/INFO]: System chat: Could not find a structure of type \"m:pit\" nearby".to_owned();
        let cmd = "execute positioned {located} run forceload add ~ ~";
        assert_eq!(at_located(cmd, &[found.clone(), "x".into()]).unwrap(), "execute positioned -32 70 96 run forceload add ~ ~");
        assert!(at_located(cmd, &[found, none]).is_err());
        assert_eq!(at_located("list", &[]).unwrap(), "list");
    }

    #[test]
    fn a_commands_own_quotes_are_kept() {
        assert_eq!(protect_snbt(r#"command title @p actionbar "Mana  #1""#), r#"command title @p actionbar \"Mana\ \ \#1\""#);
        assert_eq!(protect_snbt(r#"command say "a \"b" c {t:"d"}"#), r#"command say \"a\ \\\"b\" c {t:\"d\"}"#);
        // already protected by hand, and an argument of the porter's own words
        for same in [r#"command datapack enable '"mod/m:data/m/x"'"#, r#"click-button "Key Binds""#] {
            assert_eq!(protect_snbt(same), same);
        }
    }

    #[test]
    fn shots_are_the_drivers_part_of_a_script() {
        let text = ctl_script(&parse("wait 1\n@shots swing 5 2\n@shots a 3\nui").unwrap(), Path::new("s")).unwrap();
        let parts = sync_points(&text);
        assert_eq!(parts[0], ("wait 1\n".to_owned(), Some(Sync::Shots("swing".into(), 5, 2))));
        assert_eq!(parts[1], (String::new(), Some(Sync::Shots("a".into(), 3, 1))));
        assert_eq!(parts[2], ("ui\n".to_owned(), None));
        for bad in ["@shots a", "@shots a 1", "@shots a/b 3", "@shots a 3 0"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_click_takes_a_button_and_the_pointer_moves_alone() {
        let steps = parse("@click 10 20 right\n@click-ui 30 60\n@hover 5 6\n@click 1 2 middle\nui").unwrap();
        let text = ctl_script(&steps, Path::new("s")).unwrap();
        assert_eq!(text, "click-at 10 20 right\nclick-at 10.0 20.0\nscroll-at 5 6 0\nclick-at 1 2 middle\nui\n");
        for bad in ["@click 1", "@click 1 2 left", "@hover 1 2 right", "@click-ui a b"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let parts = sync_points(&text);
        assert_eq!(parts[0].1, Some(Sync::Middle(1.0, 2.0)));
        assert_eq!(parts[1], ("ui\n".to_owned(), None), "the click itself is the driver's");
        let ui = r#"{"widgets":[{"id":"panel","bounds":[0,0,100,100],"enabled":true},{"id":"slot-3","bounds":[10,10,16,16],"enabled":true},{"id":"off","bounds":[12,12,2,2],"enabled":false}]}"#;
        assert_eq!(middle_click(ui, 13.0, 13.0).as_deref(), Some("click slot-3 middle"));
        assert_eq!(middle_click(ui, 200.0, 13.0), None);
    }

    #[test]
    fn snbt_quotes_survive_horizon_ctl_and_shell_quotes_do_not_change() {
        assert_eq!(protect_snbt(r#"data merge block 1 2 3 {id:"x",a:'y'}"#), r#"data merge block 1 2 3 {id:\"x\",a:\'y\'}"#);
        assert_eq!(protect_snbt(r#"say "a b""#), r#"say "a b""#);
        // `#` is text: horizon-ctl would cut the line at it
        assert_eq!(protect_snbt("type #ff0000"), r"type \#ff0000");
        // `\b` is a backspace each, and the typing ends with a key tap the screen's list hears
        assert_eq!(type_lines(r"type ab\b\bc"), "type ab\ntype \\\\b\ntype \\\\b\ntype c\nkey key.keyboard.end tap\n");
        assert_eq!(type_lines("type key:space"), "type key:space\nkey key.keyboard.end tap\n");
        assert_eq!(type_lines("type --field seed 12"), "type --field seed 12\n");
        assert_eq!(parse("@open-mod-config tm\n@config-screen tm").unwrap(), [Step::OpenModConfig("tm".into()), Step::OpenModConfig("tm".into())]);
        assert!(parse("@open-mod-config").is_err());
        assert_eq!(protect_snbt("command execute if block 0 0 0 #minecraft:logs"), r"command execute if block 0 0 0 \#minecraft:logs");
        assert_eq!(protect_snbt(r#"type "a #b" '#c'"#), r#"type "a #b" '#c'"#);
        let out = ctl_script(&parse(r#"data merge {Items:[{id:"minecraft:stone"}]}"#).unwrap(), Path::new("s")).unwrap();
        assert_eq!(out, "data merge {Items:[{id:\\\"minecraft:stone\\\"}]}\n");
    }

    #[test]
    fn expect_heard_reads_the_status_replies_and_a_peaceful_summon_says_why() {
        let steps = parse("@expect-heard illagerblabber:pillager.ambient_talk.04\n@expect-heard illagerblabber:evoker.*\n@expect-heard m:x*\n").unwrap();
        assert_eq!(ctl_script(&steps, Path::new("s")).unwrap(), "status\nstatus\nstatus\n");
        let replies = vec![
            r#"status -> {"fps":60,"heard":{"illagerblabber:pillager.ambient_talk.04":1}}"#.to_owned(),
            r#"{"heard":{"illagerblabber:evoker.idle.01":2,"minecraft:block.trial_spawner.ambient":13}}"#.to_owned(),
        ];
        let f = heard_failures(&steps, &replies);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].starts_with("@expect-heard m:x*: the client did not hear it (heard: illagerblabber:evoker.idle.01, "), "{f:?}");
        assert!(parse("@expect-heard").is_err());
        let refused = vec!["[12:00:00] [Server thread/INFO]: Monsters cannot be summoned in Peaceful difficulty".to_owned()];
        assert!(peaceful_refusal(&refused).unwrap().contains("@difficulty easy"));
        assert_eq!(peaceful_refusal(&["Summoned new Zombie".to_owned()]), None);
    }

    #[test]
    fn short_key_names_become_the_games_names() {
        let out = ctl_script(&parse("@key alt\nkey alt down\nhold ctrl 1.5\nkey F5 tap\nkey key.keyboard.left.alt up\nkey comma tap\n@key e").unwrap(), Path::new("s")).unwrap();
        assert_eq!(out, "key key.keyboard.left.alt tap\nkey key.keyboard.left.alt down\nhold key.keyboard.left.control 1.5\nkey key.keyboard.f5 tap\nkey key.keyboard.left.alt up\nkey comma tap\nkey key.keyboard.e tap\n");
        assert_eq!(key_name("f13"), "f13");
        assert_eq!(key_name("esc"), "key.keyboard.escape");
        assert_eq!(key_name("7"), "key.keyboard.7");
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
                Step::Expect("Changed".into(), None)
            ]
        );
        // a per-line wait, and quotes inside the text
        let s = parse("@expect[90] \"Located \\\"x\\\" at\"\n").unwrap();
        assert_eq!(s, vec![Step::Expect("Located \"x\" at".into(), Some(90.0))]);
        assert!(parse("@expect[x] a\n").is_err());
        let s = parse("@allow-error \"Bad config value\"\n").unwrap();
        assert_eq!(ignore_with(&s, &["x".into()]), ["x", "Bad config value"]);
        let e = parse("say a\n/time query daytime\n").unwrap_err();
        assert!(e.contains("line 2") && e.contains("time query day"), "{e}");
        assert_eq!(parse("time query day\n").unwrap(), vec![Step::Cmd("time query day".into())]);
        assert_eq!(expect_wait(Some("locate structure mvs:x")), 120.0);
        assert_eq!(expect_wait(Some("execute in minecraft:the_end run place structure a:b 0 60 0")), 120.0);
        assert_eq!(expect_wait(Some("say hi")), 10.0);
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
        assert_eq!(rest, vec![Step::Cmd("say hi".into()), Step::Expect("hi".into(), None)]);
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
        assert!(ctl_script(&parse("@reject x").unwrap(), Path::new(".")).is_err());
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
    fn bot_actions_become_raw_packets_of_the_next_bots() {
        let s = parse("@use 3 -60 3 up\n@click-action deathfinder:teleport {uuid:[I;0,0,0,0],dimension:\"minecraft:overworld\",pos:[I;1,2,3]}\n@bots 1 --goto 3,-58,3\n").unwrap();
        // the same bytes as the hand-written packet scripts ports used before (use_item_on 66, custom_click_action 68)
        let use_on = "60:66:00000000c000003fc4013f0000003f8000003f000000000001";
        let click = "80:68:14646561746866696e6465723a74656c65706f7274540a0b000475756964000000040000000000000000000000000000000008000964696d656e73696f6e00136d696e6563726166743a6f766572776f726c640b0003706f730000000300000001000000020000000300";
        assert_eq!(s, vec![Step::Bots(1, vec!["--goto".into(), "3,-58,3".into(), "--raw".into(), format!("{use_on},{click}")])]);
        assert!(parse("@use 1 2 3 sideways\n@bots 1").is_err() && parse("@use 1 2 3 up\n").is_err());
        assert!(parse("@use 1 2 3 up 200\n@bots 1").unwrap()[0] == Step::Bots(1, vec!["--raw".into(), use_on_part(200)]));
        let s = parse("@interact @e[type=villager,limit=1] 2\n@interact Steve\n@bots 1 --goto 0,80,0\n").unwrap();
        assert_eq!(s, vec![Step::Bots(1, ["--goto", "0,80,0", INTERACT_TARGET, "@e[type=villager,limit=1]", INTERACT_TARGET, "Steve", "--interact-after", "2"].map(String::from).to_vec())]);
        assert!(parse("@interact @e[type=villager]").unwrap_err().contains("next @bots"));
        assert!(parse("@interact\n@bots 1").is_err());
        assert!(parse("@click-action a {x:1\n@bots 1").is_err());
        // lists widen numbers to their first element's type; bare words are strings
        let (t, p) = Snbt { s: b"[1b,2b]", i: 0 }.value().unwrap();
        assert_eq!((t, p), (9, vec![1, 0, 0, 0, 2, 1, 2]));
        assert_eq!(Snbt { s: b"{a:'x y',b:true}", i: 0 }.value().unwrap().1, [8, 0, 1, b'a', 0, 3, b'x', b' ', b'y', 1, 0, 1, b'b', 1, 0]);
    }

    fn use_on_part(tick: u64) -> String {
        use_on("1 2 3 up", 1, tick).unwrap()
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
    fn an_expected_failure_does_not_fail_a_client_run() {
        let run = |s: &str| failed_replies(&s.lines().map(str::to_owned).collect::<Vec<_>>());
        let answer = r#"command execute if block 0 0 0 stone -> {"chat":["Test failed"],"ok":true}"#;
        assert_eq!(run(answer), [answer]);
        assert!(run(&format!("{answer}\nwait 2 -> {{\"ok\":true}}\n# @expect Test failed")).is_empty());
        assert_eq!(run(&format!("{answer}\n# @expect ok")).len(), 1, "another text excuses nothing");
        assert_eq!(run(&format!("{answer}\n{answer}\n# @expect Test failed")).len(), 1, "only the command before it");
        assert_eq!(run("say x -> {\"chat\":[\"Test failed\",\"Unknown item 'm:x'\"],\"ok\":true}\n# @expect Test failed").len(), 1);
        assert!(run("give m:x -> {\"error\":\"Unknown item \\\"m:x\\\"\"}\n# @expect Unknown item \"m:x\"").is_empty());
        let refused = "key down tap -> {\"error\":\"no world open; use: open WORLD\",\"line\":18}";
        assert_eq!(run(refused), [refused]);
        assert_eq!(run(&format!("{refused}\n# @expect ok")).len(), 1);
        assert!(run(&format!("{refused}\n# @expect no world open")).is_empty());
        let typed = "key key.keyboard.end tap -> {\"error\":\"no world open; use: open WORLD\",\"line\":19}";
        assert!(run(&format!("type ab -> {{\"ok\":true}}\n{typed}")).is_empty(), "the kit's own key after a text");
        assert_eq!(run(typed), [typed], "the scenario's own key");
        assert_eq!(run("script failed: no socket"), ["script failed: no socket"]);
    }

    #[test]
    fn a_client_expect_reads_the_last_commands_reply() {
        let steps = parse("attack\n@shot a\n@expect \"hit\"\n@expect hit\":true").unwrap();
        let text = ctl_script(&steps, Path::new("s")).unwrap();
        assert!(text.ends_with("a.png\n# @expect hit\n# @expect hit\":true\n"), "{text}");
        let answers = |reply: &str| crate::drive::pair_replies(&text, &[reply.to_owned(), "{\"ok\":true}".to_owned()]);
        assert_eq!(client_expect_failures(&answers("{\"hit\":true}")), [""; 0]);
        let bad = client_expect_failures(&answers("{\"ok\":true,\"target\":null}"));
        assert!(bad.len() == 2 && bad[0].contains("not in the reply of `attack`"), "{bad:?}");
        assert_eq!(client_expect_failures(&["say hit -> {}".into(), "# @expect hit".into()]).len(), 1);
        assert_eq!(client_expect_failures(&["# @expect hit".into()]).len(), 1);
        assert!(ctl_script(&parse("@expect[5] x").unwrap(), Path::new("s")).is_err());
        // an `@expect` between a `give` and its `select` keeps the wait
        assert_eq!(sync_points("give stone\n# @expect x\nselect 0\n").len(), 3);
    }

    #[test]
    fn a_script_is_cut_where_the_client_must_catch_up() {
        let given = |v: &[(&str, i64)]| Some(Sync::Given(v.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()));
        assert_eq!(
            sync_points("say x\ngive stone 8\ngive a:b\ngive stone\nwait 5\nselect a:b\nselect 1\n"),
            [
                ("say x\n".to_owned(), Some(Sync::Before)),
                ("give stone 8\ngive a:b\ngive stone\nwait 5\n".to_owned(), given(&[("a:b", 1), ("minecraft:stone", 9)])),
                ("select a:b\nselect 1\n".to_owned(), None),
            ]
        );
        assert_eq!(sync_points("xp 5\nscreenshot a.png\n"), [("xp 5\n".to_owned(), Some(Sync::Level)), ("screenshot a.png\n".to_owned(), None)]);
        // the given stack may be used up before the select, or never selected: nothing to wait for
        for s in ["give stone\nplace 0 80 0\nselect a:b\n", "give stone\nwait 5\n"] {
            assert_eq!(sync_points(s), [(s.to_owned(), None)]);
        }
    }

    #[test]
    fn client_directives_translate() {
        assert_eq!(auto_gui_scale(1280, 720), 3);
        assert_eq!(auto_gui_scale(1920, 1080), 4);
        let t = ctl_script(&parse("@click-ui 640 360").unwrap(), Path::new(".")).unwrap();
        assert_eq!(t, "click-at 213.3 120.0\n");
        let t = ctl_script_scaled(&parse("@click-ui 640 360").unwrap(), Path::new("."), 2).unwrap();
        assert_eq!(t, "click-at 320.0 180.0\n");
        // Another GUI scale set on the way counts from there on; 0 is Auto, and none goes over what fits.
        let t = ctl_script(&parse("options-set guiScale 2\n@click-ui 640 360\noptions-set guiScale 0\n@click-ui 640 360").unwrap(), Path::new(".")).unwrap();
        assert_eq!(t, "options-set guiScale 2\nclick-at 320.0 180.0\noptions-set guiScale 0\nclick-at 213.3 120.0\n");
        let t = ctl_script(&parse("@look-block 3 64 -2").unwrap(), Path::new(".")).unwrap();
        assert!(t.starts_with("look-at 3.5 64.5 -1.5\n") && t.ends_with("looking-at\n"));
        let t = ctl_script(&parse("give a:b 1\nselect a:b\n@wait 1\ngive a:c 1\nselect 0").unwrap(), Path::new(".")).unwrap();
        assert_eq!(t, "give a:b 1\nselect a:b\nsleep 1\ngive a:c 1\nselect 0\n");
        let t = ctl_script(&parse("say x\n@stage 100").unwrap(), Path::new(".")).unwrap();
        assert!(t.starts_with("command tp @p 0.5 101 0.5\n") && t.contains("command fill -16 100 -16 16 100 16 minecraft:stone") && t.ends_with("say x\n"));
        // The player is teleported again after the fills: the first teleport's fall left them below the floor.
        assert!(t.contains("minecraft:air\ncommand tp @p 0.5 101 0.5\nwait 10\n"), "{t}");
        assert!(ctl_script(&parse("@world flat").unwrap(), Path::new(".")).unwrap().contains("minecraft:stone"));
        assert!(ctl_script(&parse("@bots 1").unwrap(), Path::new(".")).is_err());
        let t = ctl_script(&parse("@stage\n@gamemode survival\nsay x").unwrap(), Path::new(".")).unwrap();
        assert!(t.contains("minecraft:stone") && t.ends_with("command gamemode survival\nwait 2\nsay x\n"), "{t}");
        assert!(parse("@gamemode hardcore").is_err());
    }
}
