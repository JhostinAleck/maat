use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use maat_policy::{Date, Layer, ResolvedPolicy, parse, resolve};

use crate::error::{EngineError, io};

pub const CONFIG_FILE: &str = ".maat/maat.toml";
pub const EVIDENCE_DIR: &str = ".maat/evidence";

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
}

impl Workspace {
    pub fn discover(start: &Path) -> Result<Self, EngineError> {
        let mut dir = start.to_path_buf();
        loop {
            if dir.join(CONFIG_FILE).is_file() {
                return Ok(Self { root: dir });
            }
            if !dir.pop() {
                return Err(EngineError::NotInitialized(start.to_path_buf()));
            }
        }
    }

    pub fn load_policy(&self, today: Date) -> Result<ResolvedPolicy, EngineError> {
        let root = self.root.clone();
        let layers = load_layers(&|rel| {
            std::fs::read_to_string(root.join(rel)).map_err(io(rel.to_owned()))
        })?;
        resolve(&layers, today).map_err(EngineError::Policy)
    }
}

pub fn today() -> Date {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    i64::try_from(days)
        .ok()
        .and_then(Date::from_unix_days)
        .unwrap_or(Date::EPOCH)
}

pub type ReadFile<'a> = dyn Fn(&str) -> Result<String, EngineError> + 'a;

pub fn load_layers(read: &ReadFile<'_>) -> Result<Vec<Layer>, EngineError> {
    let mut loader = Loader {
        read,
        layers: Vec::new(),
        loaded: BTreeSet::new(),
        stack: Vec::new(),
    };
    loader.load(CONFIG_FILE)?;
    Ok(loader.layers)
}

struct Loader<'r, 'a> {
    read: &'r ReadFile<'a>,
    layers: Vec<Layer>,
    loaded: BTreeSet<String>,
    stack: Vec<String>,
}

impl Loader<'_, '_> {
    fn load(&mut self, rel: &str) -> Result<(), EngineError> {
        if self.stack.iter().any(|s| s == rel) {
            return Err(EngineError::ExtendsCycle(rel.to_owned()));
        }
        if self.loaded.contains(rel) {
            return Ok(());
        }
        let text = (self.read)(rel)?;
        let document = parse(rel, &text)?;
        self.stack.push(rel.to_owned());
        let base = Path::new(rel).parent().unwrap_or_else(|| Path::new(""));
        for parent in &document.extends {
            let target = normalize(&base.join(parent))
                .ok_or_else(|| EngineError::OutsideRepository(parent.clone()))?;
            self.load(&target)?;
        }
        self.stack.pop();
        self.loaded.insert(rel.to_owned());
        self.layers.push(Layer {
            source: rel.to_owned(),
            document,
        });
        Ok(())
    }
}

pub(crate) fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(p) => parts.push(p.to_str()?.to_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}
