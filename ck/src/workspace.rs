//! Workspace discovery via `cargo metadata`. Targets are packages under `<root>/targets/`.
use kontra_core::orchestrate::ToolError;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct Target {
    /// Cargo package name (for `-p`).
    pub name: String,
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Config {
    /// Files (relative to the workspace root) allowed to contain `allow(unsafe_code)`.
    #[serde(default)]
    pub unsafe_allow: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub targets: Vec<Target>,
    pub config: Config,
}

impl Workspace {
    #[must_use]
    pub fn kontra_dir(&self) -> PathBuf {
        self.root.join("target").join("kontra")
    }
    #[must_use]
    pub fn lock_path(&self) -> PathBuf {
        self.root.join("kontra.lock")
    }
}

#[derive(Deserialize)]
struct Meta {
    workspace_root: PathBuf,
    packages: Vec<Pkg>,
    workspace_members: Vec<String>,
}
#[derive(Deserialize)]
struct Pkg {
    id: String,
    name: String,
    manifest_path: PathBuf,
}

fn tool(message: impl Into<String>) -> ToolError {
    ToolError {
        tier: None,
        message: message.into(),
    }
}

/// # Errors
/// `cargo metadata` failing (not in a cargo workspace, broken manifest) or a bad `kontra.toml`.
pub fn discover(path: &Path) -> Result<Workspace, ToolError> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(path)
        .output()
        .map_err(|e| tool(format!("cannot run cargo: {e}")))?;
    if !out.status.success() {
        return Err(tool(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let meta: Meta = serde_json::from_slice(&out.stdout)
        .map_err(|e| tool(format!("cargo metadata output: {e}")))?;
    let root = meta
        .workspace_root
        .canonicalize()
        .unwrap_or(meta.workspace_root);
    let targets_dir = root.join("targets");
    let mut targets: Vec<Target> = meta
        .packages
        .into_iter()
        .filter(|p| meta.workspace_members.contains(&p.id))
        .filter_map(|p| {
            let dir = p.manifest_path.parent()?.canonicalize().ok()?;
            if !dir.starts_with(&targets_dir) {
                return None;
            }
            Some(Target { name: p.name, dir })
        })
        .collect();
    targets.sort_by(|a, b| a.name.cmp(&b.name));
    let members: Vec<PathBuf> = targets.iter().map(|t| t.dir.clone()).collect();
    if let Some(d) = unlisted_targets(&targets_dir, &members).first() {
        return Err(tool(format!(
            "{} has a Cargo.toml but is not a workspace member, so ck would never check it: add it to `members`",
            d.display()
        )));
    }
    let config = match std::fs::read_to_string(root.join("kontra.toml")) {
        Ok(text) => toml::from_str(&text).map_err(|e| tool(format!("kontra.toml: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(tool(format!("kontra.toml: {e}"))),
    };
    Ok(Workspace {
        root,
        targets,
        config,
    })
}

/// Directories `targets/*` with a `Cargo.toml` that are not in `members`.
fn unlisted_targets(targets_dir: &Path, members: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(targets_dir) else {
        return vec![];
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("Cargo.toml").is_file())
        .filter_map(|p| p.canonicalize().ok())
        .filter(|p| !members.contains(p))
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_finds_targets() {
        let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ws");
        let ws = discover(&fx).unwrap();
        assert_eq!(ws.root, fx.canonicalize().unwrap());
        assert_eq!(ws.targets.len(), 1, "{:?}", ws.targets);
        assert_eq!(ws.targets[0].name, "fx-a");
        assert!(ws.targets[0].dir.ends_with("targets/a"));
        assert_eq!(ws.config.unsafe_allow, ["targets/a/src/raw.rs"]);
    }

    #[test]
    fn target_dirs_outside_the_workspace_are_found() {
        let d = std::env::temp_dir().join(format!("ck-unlisted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for t in ["a", "b"] {
            std::fs::create_dir_all(d.join(t)).unwrap();
            std::fs::write(d.join(t).join("Cargo.toml"), "").unwrap();
        }
        std::fs::create_dir_all(d.join("notes")).unwrap();
        let a = d.join("a").canonicalize().unwrap();
        let unlisted = unlisted_targets(&d, &[a]);
        assert_eq!(unlisted, [d.join("b").canonicalize().unwrap()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn discover_outside_cargo_is_tool_error() {
        assert!(discover(std::path::Path::new("/")).is_err());
    }
}
