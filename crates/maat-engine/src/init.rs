use std::path::{Path, PathBuf};

use crate::error::{EngineError, io};
use crate::subject::git;
use crate::workspace::{CONFIG_FILE, EVIDENCE_DIR};

pub const TEMPLATE: &str = r#"version = 1

[plugins.architecture]
command = ["maat", "plugin", "exec", "architecture"]
isolation = "sandbox_if_available"

[rules."architecture.layers"]
plugin = "architecture"
requirement = "mandatory"

[rules."architecture.layers".config.layers]
domain = "src/domain/**"
application = "src/application/**"
infrastructure = "src/infrastructure/**"

[rules."architecture.layers".config.allow]
application = ["domain"]
infrastructure = ["domain", "application"]

[gates.merge]
require = ["architecture.layers"]

[hooks]
"commit.before" = ["architecture.layers"]
"merge.before" = ["architecture.layers"]
"#;

pub fn init(root: &Path, force: bool) -> Result<Vec<PathBuf>, EngineError> {
    let config = root.join(CONFIG_FILE);
    if config.exists() && !force {
        return Err(EngineError::AlreadyInitialized(CONFIG_FILE.into()));
    }
    let dir = config.parent().unwrap_or(root);
    std::fs::create_dir_all(dir).map_err(io(dir.display().to_string()))?;
    std::fs::write(&config, TEMPLATE).map_err(io(CONFIG_FILE))?;
    let mut written = vec![config];

    let gitignore = root.join(".gitignore");
    let current = std::fs::read_to_string(&gitignore).unwrap_or_default();
    let entries = [format!("/{EVIDENCE_DIR}/"), "/.maat/ledger/".to_owned()];
    let missing: Vec<&String> = entries
        .iter()
        .filter(|e| !current.lines().any(|l| l.trim() == e.as_str()))
        .collect();
    if !missing.is_empty() {
        let entry = missing
            .iter()
            .map(|e| e.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let separator = if current.is_empty() || current.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        std::fs::write(&gitignore, format!("{current}{separator}{entry}\n"))
            .map_err(io(".gitignore"))?;
        written.push(gitignore);
    }
    Ok(written)
}

pub fn install_hook(root: &Path, force: bool) -> Result<PathBuf, EngineError> {
    let hooks = git(root, &["rev-parse", "--git-path", "hooks"])?;
    let hooks = root.join(String::from_utf8_lossy(&hooks).trim());
    std::fs::create_dir_all(&hooks).map_err(io(hooks.display().to_string()))?;
    let path = hooks.join("pre-commit");
    if path.exists() && !force {
        return Err(EngineError::AlreadyInitialized(path.display().to_string()));
    }
    std::fs::write(&path, "#!/bin/sh\nexec maat hook run commit.before\n")
        .map_err(io(path.display().to_string()))?;
    #[cfg(unix)]
    make_executable(&path)?;
    Ok(path)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), EngineError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(io(path.display().to_string()))
}
