use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use maat_domain::{Evidence, EvidenceSignature};

use crate::check::evidence_id;
use crate::error::EngineError;

pub const KEY_ENV: &str = "MAAT_SIGNING_KEY";
pub const KEY_FILE_ENV: &str = "MAAT_SIGNING_KEY_FILE";
const CONTEXT: &[u8] = b"maat-evidence-v1:";

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn failure(message: impl Into<String>) -> EngineError {
    EngineError::Signing(message.into())
}

pub fn public_id(key: &VerifyingKey) -> String {
    format!("ed25519:{}", hex(key.as_bytes()))
}

pub fn default_key_file() -> PathBuf {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var(KEY_FILE_ENV)
        .or_else(|| var("XDG_CONFIG_HOME").map(|d| d.join("maat").join("signing.key")))
        .or_else(|| var("APPDATA").map(|d| d.join("maat").join("signing.key")))
        .or_else(|| var("HOME").map(|d| d.join(".config").join("maat").join("signing.key")))
        .unwrap_or_else(|| PathBuf::from("signing.key"))
}

#[derive(Debug)]
pub struct EvidenceSigner {
    key: SigningKey,
    public: String,
}

impl EvidenceSigner {
    fn from_secret(secret: &str) -> Result<Self, EngineError> {
        let seed = unhex::<32>(secret.trim().trim_start_matches("ed25519-secret:"))
            .ok_or_else(|| failure("the signing key must be 64 hex characters"))?;
        let key = SigningKey::from_bytes(&seed);
        let public = public_id(&key.verifying_key());
        Ok(Self { key, public })
    }

    pub fn public(&self) -> &str {
        &self.public
    }

    pub fn sign(&self, evidence: &mut Evidence) {
        let message = [CONTEXT, evidence.id.as_str().as_bytes()].concat();
        evidence.signature = Some(EvidenceSignature {
            key: self.public.clone(),
            signature: hex(&self.key.sign(&message).to_bytes()),
        });
    }
}

pub fn load_signer() -> Result<Option<EvidenceSigner>, EngineError> {
    if let Some(secret) = std::env::var_os(KEY_ENV).filter(|v| !v.is_empty()) {
        return EvidenceSigner::from_secret(&secret.to_string_lossy()).map(Some);
    }
    let path = default_key_file();
    match std::fs::read_to_string(&path) {
        Ok(text) => EvidenceSigner::from_secret(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failure(format!("{}: {e}", path.display()))),
    }
}

pub fn generate(path: &Path, force: bool) -> Result<String, EngineError> {
    if path.exists() && !force {
        return Err(failure(format!(
            "{} already exists; use --force to replace it",
            path.display()
        )));
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| failure(format!("no system randomness: {e}")))?;
    let signer = EvidenceSigner::from_secret(&hex(&seed))?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| failure(format!("{}: {e}", dir.display())))?;
    }
    write_private(path, &format!("{}\n", hex(&seed)))?;
    Ok(signer.public)
}

#[cfg(unix)]
fn write_private(path: &Path, text: &str) -> Result<(), EngineError> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let _ = std::fs::remove_file(path);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| failure(format!("{}: {e}", path.display())))
}

#[cfg(not(unix))]
fn write_private(path: &Path, text: &str) -> Result<(), EngineError> {
    std::fs::write(path, text).map_err(|e| failure(format!("{}: {e}", path.display())))
}

pub fn verify(evidence: &Evidence, trusted: &BTreeSet<String>) -> Result<(), String> {
    let Some(signature) = &evidence.signature else {
        return Err("not signed".into());
    };
    if !trusted.contains(&signature.key) {
        return Err(format!(
            "signed by `{}`, which the policy does not trust",
            signature.key
        ));
    }
    if evidence_id(evidence) != evidence.id {
        return Err("content does not match its id".into());
    }
    let key = signature
        .key
        .strip_prefix("ed25519:")
        .and_then(unhex::<32>)
        .and_then(|bytes| VerifyingKey::from_bytes(&bytes).ok())
        .ok_or("the signing key is malformed")?;
    let bytes = unhex::<64>(&signature.signature).ok_or("the signature is malformed")?;
    let message = [CONTEXT, evidence.id.as_str().as_bytes()].concat();
    key.verify(&message, &Signature::from_bytes(&bytes))
        .map_err(|_| "the signature does not match".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use maat_domain::{
        Assurance, Digest, Outcome, PluginId, PolicyId, PolicyRef, RuleId, Scope, Subject,
        VerifierRef,
    };

    fn evidence(outcome: Outcome) -> Evidence {
        let mut e = Evidence {
            schema_version: 1,
            id: Digest::from_sha256(&[0; 32]),
            rule: RuleId::new("tests.unit").unwrap_or_else(|_| unreachable!()),
            policy: PolicyRef {
                id: PolicyId::repository(),
                digest: Digest::from_sha256(&[1; 32]),
            },
            verifier: VerifierRef {
                plugin: PluginId::new("command").unwrap_or_else(|_| unreachable!()),
                version: "1".into(),
                engine: None,
            },
            subject: Subject::GitCommit {
                sha: "ab".repeat(20),
            },
            inputs: Digest::from_sha256(&[2; 32]),
            outcome,
            assurance: Some(Assurance::Tested),
            scope: Scope::default(),
            duration_ms: 1,
            recorded_at_ms: 1,
            diagnostics: Vec::new(),
            artifacts: Vec::new(),
            reproduce: None,
            signature: None,
        };
        e.id = evidence_id(&e);
        e
    }

    fn signer(seed: u8) -> EvidenceSigner {
        EvidenceSigner::from_secret(&hex(&[seed; 32])).unwrap_or_else(|_| unreachable!())
    }

    #[test]
    fn signed_evidence_verifies_only_for_trusted_untampered_content() {
        let alice = signer(1);
        let trusted = BTreeSet::from([alice.public().to_owned()]);
        let mut e = evidence(Outcome::Passed);
        let id = e.id.clone();
        assert_eq!(verify(&e, &trusted), Err("not signed".into()));
        alice.sign(&mut e);
        assert_eq!(e.id, id, "signing does not change the id");
        assert_eq!(evidence_id(&e), id);
        assert_eq!(verify(&e, &trusted), Ok(()));

        let mut tampered = e.clone();
        tampered.outcome = Outcome::Failed;
        tampered.id = evidence_id(&tampered);
        assert_eq!(
            verify(&tampered, &trusted),
            Err("the signature does not match".into())
        );

        let mut edited = e.clone();
        edited.duration_ms = 2;
        assert_eq!(
            verify(&edited, &trusted),
            Err("content does not match its id".into())
        );

        let mut forged = e.clone();
        if let Some(s) = forged.signature.as_mut() {
            let flipped = if s.signature.starts_with('0') {
                "1"
            } else {
                "0"
            };
            s.signature.replace_range(0..1, flipped);
        }
        assert_eq!(
            verify(&forged, &trusted),
            Err("the signature does not match".into())
        );

        let mut other = evidence(Outcome::Passed);
        signer(2).sign(&mut other);
        assert!(verify(&other, &trusted).is_err_and(|m| m.contains("does not trust")));
    }

    #[test]
    fn keys_are_parsed_strictly_and_generated_from_system_randomness() {
        assert!(EvidenceSigner::from_secret("abc").is_err());
        assert!(
            EvidenceSigner::from_secret(&format!("ed25519-secret:{}", "0a".repeat(32))).is_ok()
        );
        let dir = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
        let path = dir.path().join("k");
        let first = generate(&path, false).unwrap_or_else(|_| unreachable!());
        assert!(maat_policy::valid_key(&first));
        assert!(generate(&path, false).is_err());
        let second = generate(&path, true).unwrap_or_else(|_| unreachable!());
        assert_ne!(first, second);
    }
}
