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
            steps.push(Step::Cmd(line.to_owned()));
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

/// The same steps as a `horizon-ctl script` file; screenshots go to `shots/<name>.png`.
pub fn ctl_script(steps: &[Step], shots: &Path) -> Result<String, String> {
    let mut out = String::new();
    for s in steps {
        match s {
            Step::Wait(n) => out += &format!("sleep {n}\n"),
            Step::Shot(name) => {
                out += &format!("screenshot {}\n", shots.join(format!("{name}.png")).to_string_lossy().replace('\\', "/"))
            }
            Step::Cmd(c) => out += &format!("{c}\n"),
            Step::Click(x, y) => out += &format!("click-at {x} {y}\n"),
            Step::Key(k) => out += &format!("key {k} tap\n"),
            Step::Expect(_) | Step::Reject(_) | Step::RejectSince(_) | Step::Restart => {
                return Err("@expect, @reject, @reject-since and @restart are for server scripts".into());
            }
            Step::World(_) | Step::Difficulty(_) | Step::Gamerule(..) | Step::Time(_) | Step::Seed(_) | Step::Property(..) => {
                return Err("@world, @difficulty, @gamerule, @time, @seed and @property are server directives; on a client use `command gamerule ...`, `time N`".into());
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(ctl_script(&parse("@world flat").unwrap(), Path::new(".")).is_err());
    }

    #[test]
    fn ctl_script_translates() {
        let steps = parse("give a:b 1\n@wait 1\n@shot s1\n").unwrap();
        let t = ctl_script(&steps, Path::new("out/shots")).unwrap();
        assert_eq!(t, "give a:b 1\nsleep 1\nscreenshot out/shots/s1.png\n");
        assert!(ctl_script(&parse("@expect x").unwrap(), Path::new(".")).is_err());
    }
}
