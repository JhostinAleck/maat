use std::path::{Path, PathBuf};

use maat_domain::{Evidence, Subject};

use crate::check::evidence_id;
use crate::error::{EngineError, io};
use crate::workspace::EVIDENCE_DIR;

#[derive(Debug, Clone)]
pub struct EvidenceStore {
    dir: PathBuf,
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub evidence: Vec<Evidence>,
    pub rejected: Vec<String>,
}

impl EvidenceStore {
    pub fn open(root: &Path) -> Self {
        Self {
            dir: root.join(EVIDENCE_DIR),
        }
    }

    pub fn put(&self, evidence: &Evidence) -> Result<PathBuf, EngineError> {
        std::fs::create_dir_all(&self.dir).map_err(io(self.dir.display().to_string()))?;
        let name = evidence.id.as_str().replace(':', "-");
        let path = self.dir.join(format!("{name}.json"));
        let tmp = self.dir.join(format!(".{name}.tmp"));
        let json = serde_json::to_vec_pretty(evidence)?;
        std::fs::write(&tmp, json).map_err(io(tmp.display().to_string()))?;
        std::fs::rename(&tmp, &path).map_err(io(path.display().to_string()))?;
        Ok(path)
    }

    pub fn for_subject(&self, subject: &Subject) -> Result<Loaded, EngineError> {
        let mut loaded = Loaded::default();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(loaded),
            Err(e) => return Err(io(self.dir.display().to_string())(e)),
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let parsed = std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Evidence>(&bytes).ok());
            let shown = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            match parsed {
                Some(e) if evidence_id(&e) != e.id => {
                    loaded
                        .rejected
                        .push(format!("{shown}: content does not match its id"));
                }
                Some(e) if &e.subject == subject => loaded.evidence.push(e),
                Some(_) => {}
                None => loaded.rejected.push(format!("{shown}: not valid evidence")),
            }
        }
        Ok(loaded)
    }
}
