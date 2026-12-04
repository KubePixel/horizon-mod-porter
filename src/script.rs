//! Test scripts: one step per line, `#` comments. `@wait N` seconds, `@shot NAME` (client: a
//! screenshot), `@expect TEXT` (server: the previous command's answer must contain TEXT); any
//! other line is a command (a server console command, or a `horizon-ctl` command for the client).
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Wait(f64),
    Shot(String),
    /// Server: TEXT must have appeared in the log since the previous `@expect` (or the start).
    Expect(String),
    /// Server: TEXT must not appear in the log so far.
    Reject(String),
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
            "restart" => Step::Restart,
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
            Step::Expect(_) | Step::Reject(_) | Step::Restart => {
                return Err("@expect, @reject and @restart are for server scripts".into());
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
    fn ctl_script_translates() {
        let steps = parse("give a:b 1\n@wait 1\n@shot s1\n").unwrap();
        let t = ctl_script(&steps, Path::new("out/shots")).unwrap();
        assert_eq!(t, "give a:b 1\nsleep 1\nscreenshot out/shots/s1.png\n");
        assert!(ctl_script(&parse("@expect x").unwrap(), Path::new(".")).is_err());
    }
}
