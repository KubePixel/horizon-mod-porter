//! Where the user's prepared Horizon resources, a Horizon checkout and `horizon-ctl` are, and the
//! converted project the kit commands act on.
use crate::kit::Horizon;
use std::path::{Path, PathBuf};

/// Command-line overrides.
#[derive(Debug, Default, Clone)]
pub struct Overrides {
    pub resources: Option<PathBuf>,
    pub horizon_src: Option<PathBuf>,
    pub horizon_ctl: Option<PathBuf>,
    pub horizon_bots: Option<PathBuf>,
    pub target_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub resources: Option<PathBuf>,
    pub horizon_src: Option<PathBuf>,
    pub horizon_ctl: Option<PathBuf>,
    pub horizon_bots: Option<PathBuf>,
    /// The cargo target folder every mod's runner builds in, so Horizon compiles once.
    pub target_dir: PathBuf,
}

/// The default shared target folder: `.target` beside the crate folders (`out/.target` for `out/<mod id>`).
pub fn default_target_dir(project: &Path) -> PathBuf {
    let abs = crate::kit::canon(project).unwrap_or_else(|_| project.to_owned());
    abs.parent().unwrap_or(&abs).join(".target")
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `horizon-porter.toml` (keys `resources`, `horizon_src`, `horizon_ctl`) from
/// `$HORIZON_PORTER_CONFIG`, the working directory, the project's ancestors, or the home folder.
fn config_file(project: &Path) -> Option<toml::Table> {
    let mut candidates: Vec<PathBuf> = env_path("HORIZON_PORTER_CONFIG").into_iter().collect();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("horizon-porter.toml"));
    }
    let abs = crate::kit::canon(project).unwrap_or_else(|_| project.to_owned());
    candidates.extend(abs.ancestors().skip(1).map(|a| a.join("horizon-porter.toml")));
    if let Some(h) = env_path("USERPROFILE").or_else(|| env_path("HOME")) {
        candidates.push(h.join(".horizon-mod-porter.toml"));
    }
    candidates
        .iter()
        .find_map(|c| toml::from_str(&std::fs::read_to_string(c).ok()?).ok())
}

impl Settings {
    pub fn resolve(project: &Path, o: &Overrides) -> Settings {
        let cfg = config_file(project);
        let from_cfg = |k: &str| {
            cfg.as_ref()
                .and_then(|t| t.get(k)?.as_str().map(PathBuf::from))
        };
        let abs = crate::kit::canon(project).unwrap_or_else(|_| project.to_owned());
        // A `horizon-src` folder beside the project or any ancestor, or beside the working directory.
        let sibling = abs
            .ancestors()
            .skip(1)
            .map(|a| a.join("horizon-src"))
            .chain(std::env::current_dir().ok().map(|c| c.join("../horizon-src")))
            .find(|p| p.join("crates/horizon-client").is_dir());
        Settings {
            target_dir: o
                .target_dir
                .clone()
                .or_else(|| env_path("HORIZON_PORTER_TARGET"))
                .or_else(|| from_cfg("target_dir"))
                .unwrap_or_else(|| default_target_dir(project)),
            resources: o
                .resources
                .clone()
                .or_else(|| env_path("HORIZON_RESOURCES"))
                .or_else(|| from_cfg("resources")),
            horizon_src: o
                .horizon_src
                .clone()
                .or_else(|| env_path("HORIZON_SRC"))
                .or_else(|| from_cfg("horizon_src"))
                .or(sibling),
            horizon_ctl: o
                .horizon_ctl
                .clone()
                .or_else(|| env_path("HORIZON_CTL"))
                .or_else(|| from_cfg("horizon_ctl")),
            horizon_bots: o
                .horizon_bots
                .clone()
                .or_else(|| env_path("HORIZON_BOTS"))
                .or_else(|| from_cfg("horizon_bots")),
        }
    }

    /// The resources, or an error saying how to give them.
    pub fn need_resources(&self) -> Result<&Path, String> {
        let r = self.resources.as_deref().ok_or(
            "no prepared Horizon resources: pass --resources <dir>, set HORIZON_RESOURCES, or put `resources = \"<dir>\"` in horizon-porter.toml",
        )?;
        if r.join("horizon-resources.json").exists() || r.join("asset-index.json").exists() {
            Ok(r)
        } else {
            Err(format!("{} does not look like prepared Horizon resources (no horizon-resources.json or asset-index.json)", r.display()))
        }
    }

    pub fn horizon(&self) -> Horizon {
        match &self.horizon_src {
            Some(p) if p.join("crates/horizon-client").is_dir() => Horizon::Path(p.clone()),
            _ => Horizon::Git,
        }
    }

    /// `horizon-ctl`: the override, a build in the Horizon checkout, or the PATH.
    pub fn ctl(&self) -> Result<PathBuf, String> {
        let exe = format!("horizon-ctl{}", std::env::consts::EXE_SUFFIX);
        if let Some(c) = &self.horizon_ctl {
            return if c.is_file() { Ok(c.clone()) } else { Err(format!("{} is not a file", c.display())) };
        }
        // The shared target folder first (`build` leaves one there), then a build in the checkout.
        let mut dirs = vec![self.target_dir.clone()];
        dirs.extend(self.horizon_src.as_ref().map(|s| s.join("target")));
        for d in &dirs {
            for p in ["fast", "release", "debug"] {
                let c = d.join(p).join(&exe);
                if c.is_file() {
                    return Ok(c);
                }
            }
        }
        if let Some(path) = std::env::var_os("PATH")
            && let Some(c) = std::env::split_paths(&path).map(|d| d.join(&exe)).find(|c| c.is_file())
        {
            return Ok(c);
        }
        Err("horizon-ctl not found: build it (`cargo build --release -p horizon-client-lib --bin horizon-ctl` in the Horizon checkout), or pass --horizon-ctl <exe> / set HORIZON_CTL".into())
    }
}

impl Settings {
    /// `horizon-bots`: the override, the `porter-bots` the runner build leaves in the shared target
    /// folder (built from a local Horizon checkout), a build in the checkout, or the PATH.
    pub fn bots(&self) -> Result<PathBuf, String> {
        let sfx = std::env::consts::EXE_SUFFIX;
        if let Some(c) = &self.horizon_bots {
            return if c.is_file() { Ok(c.clone()) } else { Err(format!("{} is not a file", c.display())) };
        }
        let newest = |c: Vec<PathBuf>| c.into_iter().filter_map(|c| Some((c.metadata().ok()?.modified().ok()?, c))).max_by_key(|(t, _)| *t).map(|(_, c)| c);
        // The runner's `porter-bots` is built from the very Horizon the runner links: a server refuses bots of an older
        // build ("older Horizon build"), so any other horizon-bots, however new its file, only stands in when there is none.
        if let Some(c) = newest(["debug", "fast", "release"].iter().map(|p| self.target_dir.join(p).join(format!("porter-bots{sfx}"))).collect()) {
            return Ok(c);
        }
        let mut candidates: Vec<PathBuf> = vec![];
        if let Some(src) = &self.horizon_src {
            for profile in ["debug", "fast", "release"] {
                candidates.push(src.join("target").join(profile).join(format!("horizon-bots{sfx}")));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            candidates.extend(std::env::split_paths(&path).map(|d| d.join(format!("horizon-bots{sfx}"))));
        }
        // The newest build wins (a stale debug one must not hide a fresh release one).
        newest(candidates)
            .ok_or_else(|| "horizon-bots not found: `horizon-mod-porter build <crate>` builds it (porter-bots in the shared target folder) when a Horizon checkout is used; or pass --horizon-bots <exe> / set HORIZON_BOTS".into())
    }
}

/// A converted crate folder (`out/<mod id>/`).
#[derive(Debug, Clone)]
pub struct Project {
    pub dir: PathBuf,
    pub id: String,
    pub name: String,
    pub version: String,
}

impl Project {
    pub fn open(dir: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(dir.join("horizon-mod.toml"))
            .map_err(|e| format!("{}: not a converted crate ({e}); run `convert` first", dir.display()))?;
        let id = crate::kit::manifest_field(&text, "id").ok_or("horizon-mod.toml has no id")?;
        Ok(Project {
            name: crate::kit::manifest_field(&text, "name").unwrap_or_else(|| id.clone()),
            version: crate::kit::manifest_field(&text, "version").unwrap_or_else(|| "0.0.0".into()),
            id,
            // Absolute: client runs start horizon-ctl in the client folder, where `out/<id>/target/kit/...` would resolve wrong.
            dir: std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned()),
        })
    }
    pub fn run(&self) -> PathBuf {
        crate::kit::kit_dir(&self.dir).join("run")
    }
    pub fn test(&self) -> PathBuf {
        crate::kit::kit_dir(&self.dir).join("test")
    }
    pub fn exe(&self) -> PathBuf {
        self.run().join(format!("{}-runner{}", self.id, std::env::consts::EXE_SUFFIX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_opened_by_a_relative_path_has_an_absolute_folder() {
        // relative to the test's working folder (the package root); `target/` is git-ignored
        let rel = PathBuf::from(format!("target/porter-proj-test-{}", std::process::id()));
        std::fs::create_dir_all(&rel).unwrap();
        std::fs::write(rel.join("horizon-mod.toml"), "id = \"m\"\n").unwrap();
        let p = Project::open(&rel);
        let _ = std::fs::remove_dir_all(&rel);
        let p = p.unwrap();
        assert!(p.dir.is_absolute() && p.test().is_absolute() && p.dir.ends_with(&rel), "{}", p.dir.display());
    }

    #[test]
    fn overrides_win_and_missing_resources_error_clearly() {
        let t = crate::convert::Scratch::new("set").unwrap();
        let s = Settings::resolve(&t.0, &Overrides { resources: Some(t.0.join("nope")), ..Overrides::default() });
        assert!(s.need_resources().unwrap_err().contains("does not look like"));
        std::fs::write(t.0.join("asset-index.json"), "{}").unwrap();
        let s = Settings::resolve(&t.0, &Overrides { resources: Some(t.0.clone()), ..Overrides::default() });
        assert!(s.need_resources().is_ok());
        let none = Settings { resources: None, horizon_src: None, horizon_ctl: None, horizon_bots: None, target_dir: t.0.join(".target") };
        assert!(none.need_resources().unwrap_err().contains("--resources"));
        assert_eq!(none.horizon(), Horizon::Git);
    }

    #[test]
    fn the_target_folder_is_shared_beside_the_crates_unless_overridden() {
        let t = crate::convert::Scratch::new("tgt").unwrap();
        let krate = t.0.join("out/tm");
        std::fs::create_dir_all(&krate).unwrap();
        let d = Settings::resolve(&krate, &Overrides::default()).target_dir;
        assert_eq!(d.file_name().unwrap(), ".target");
        assert_eq!(d.parent().unwrap().file_name().unwrap(), "out");
        let o = Settings::resolve(&krate, &Overrides { target_dir: Some(t.0.join("T")), ..Overrides::default() });
        assert_eq!(o.target_dir, t.0.join("T"));
    }

    #[test]
    fn project_reads_the_manifest() {
        let t = crate::convert::Scratch::new("proj").unwrap();
        assert!(Project::open(&t.0).is_err());
        std::fs::write(t.0.join("horizon-mod.toml"), "id = \"tm\"\nname = \"T\"\nversion = \"3\"\n").unwrap();
        let p = Project::open(&t.0).unwrap();
        assert_eq!((p.id.as_str(), p.version.as_str()), ("tm", "3"));
        assert!(p.exe().ends_with(format!("tm-runner{}", std::env::consts::EXE_SUFFIX)));
    }

    #[test]
    fn bots_are_found_from_an_override_the_shared_target_or_the_checkout() {
        let t = crate::convert::Scratch::new("botsfind").unwrap();
        let sfx = std::env::consts::EXE_SUFFIX;
        let mut s = Settings { resources: None, horizon_src: Some(t.0.join("hz")), horizon_ctl: None, horizon_bots: None, target_dir: t.0.join(".target") };
        assert!(s.bots().unwrap_err().contains("horizon-bots not found"));
        let in_src = t.0.join("hz/target/debug").join(format!("horizon-bots{sfx}"));
        std::fs::create_dir_all(in_src.parent().unwrap()).unwrap();
        std::fs::write(&in_src, "x").unwrap();
        assert_eq!(s.bots().unwrap(), in_src);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let in_target = t.0.join(".target/debug").join(format!("porter-bots{sfx}"));
        std::fs::create_dir_all(in_target.parent().unwrap()).unwrap();
        std::fs::write(&in_target, "x").unwrap();
        assert_eq!(s.bots().unwrap(), in_target);
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(&in_src, "newer, but maybe another rev").unwrap();
        assert_eq!(s.bots().unwrap(), in_target, "the runner's own bots win over a newer checkout build");
        s.horizon_bots = Some(t.0.join("nope"));
        assert!(s.bots().unwrap_err().contains("not a file"));
    }
}
