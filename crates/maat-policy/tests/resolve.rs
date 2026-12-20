#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use maat_domain::{GateId, Requirement, RuleId};
use maat_policy::{Date, Layer, PolicyError, Weakening, parse, resolve, weakenings};
use proptest::prelude::*;

const ORG: &str = r#"
version = 1
id = "org.base"

[plugins.architecture]
command = ["maat-plugin-architecture"]

[rules."architecture.layers"]
plugin = "architecture"
requirement = "mandatory"
locked = true
config = { layers = { domain = "src/domain/**" } }

[rules."architecture.naming"]
plugin = "architecture"
requirement = "recommended"

[gates.merge]
require = ["architecture.layers"]
"#;

fn layer(source: &str, text: &str) -> Layer {
    Layer {
        source: source.into(),
        document: parse(source, text).unwrap(),
    }
}

fn today() -> Date {
    Date::parse("2026-12-09").unwrap()
}

fn rule(name: &str) -> RuleId {
    RuleId::new(name).unwrap()
}

#[test]
fn repository_can_tighten_an_unlocked_rule() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[rules.\"architecture.naming\"]\nrequirement = \"mandatory\"\n",
    );
    let policy = resolve(&[layer("org.toml", ORG), repo], today()).unwrap();
    let naming = &policy.rules[&rule("architecture.naming")];
    assert_eq!(naming.requirement, Requirement::Mandatory);
    assert_eq!(naming.defined_by.source, "org.toml");
    assert_eq!(naming.last_changed_by.source, "maat.toml");
}

#[test]
fn locked_rule_cannot_be_lowered() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[rules.\"architecture.layers\"]\nrequirement = \"recommended\"\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), repo], today()).unwrap_err();
    assert!(
        matches!(errors.as_slice(), [PolicyError::LockedRuleChanged { locked_by, .. }] if locked_by == "org.toml")
    );
}

#[test]
fn restating_a_locked_rule_identically_is_allowed() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[rules.\"architecture.layers\"]\nrequirement = \"mandatory\"\n",
    );
    assert!(resolve(&[layer("org.toml", ORG), repo], today()).is_ok());
}

#[test]
fn locked_rule_cannot_receive_exceptions() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[[exceptions]]\nrule = \"architecture.layers\"\npaths = [\"src/legacy/**\"]\nreason = \"x\"\nexpires = \"2030-01-01\"\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), repo], today()).unwrap_err();
    assert!(matches!(
        errors.as_slice(),
        [PolicyError::ExceptionOnLockedRule { .. }]
    ));
}

#[test]
fn expired_exceptions_stop_applying() {
    let repo = layer(
        "maat.toml",
        r#"version = 1
[[exceptions]]
rule = "architecture.naming"
paths = ["old/**"]
reason = "migration"
expires = "2026-12-08"

[[exceptions]]
rule = "architecture.naming"
paths = ["new/**"]
reason = "migration"
expires = "2026-12-09"
"#,
    );
    let policy = resolve(&[layer("org.toml", ORG), repo], today()).unwrap();
    let naming = &policy.rules[&rule("architecture.naming")];
    assert_eq!(naming.excluded_paths(), ["new/**"]);
    assert_eq!(naming.expired_exceptions.len(), 1);
}

#[test]
fn plugins_cannot_be_redefined() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[plugins.architecture]\ncommand = [\"true\"]\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), repo], today()).unwrap_err();
    assert!(matches!(
        errors.as_slice(),
        [PolicyError::PluginRedefined { .. }]
    ));
}

#[test]
fn dangling_references_are_errors() {
    let repo = layer(
        "maat.toml",
        "version = 1\n[gates.merge]\nrequire = [\"missing.rule\"]\n[hooks]\n\"commit.before\" = [\"other.missing\"]\n[rules.\"x.y\"]\nplugin = \"nope\"\nrequirement = \"mandatory\"\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), repo], today()).unwrap_err();
    assert_eq!(errors.len(), 3, "{errors:?}");
}

#[test]
fn unknown_fields_and_versions_are_rejected() {
    assert!(parse("a", "version = 1\nunknown = 1\n").is_err());
    assert!(parse("a", "version = 2\n").is_err());
}

#[test]
fn gate_spec_uses_resolved_requirements() {
    let policy = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    let gate = policy.gate_spec(&GateId::new("merge").unwrap()).unwrap();
    assert_eq!(gate.requires.len(), 1);
    assert_eq!(gate.requires[0].requirement, Requirement::Mandatory);
}

#[test]
fn identical_policies_have_no_weakenings() {
    let a = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    assert_eq!(weakenings(&a, &a), Vec::<Weakening>::new());
}

#[test]
fn weakenings_are_detected() {
    let base = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    let weaker = ORG
        .replace(
            "requirement = \"recommended\"",
            "requirement = \"recommended\"\nconfig = { x = 1 }",
        )
        .replace("require = [\"architecture.layers\"]", "require = []")
        .replace("[\"maat-plugin-architecture\"]", "[\"true\"]");
    let head = resolve(&[layer("org.toml", &weaker)], today()).unwrap();
    let found = weakenings(&base, &head);
    assert!(found.contains(&Weakening::RuleConfigChanged {
        rule: rule("architecture.naming")
    }));
    assert!(found.contains(&Weakening::GateRequirementRemoved {
        gate: GateId::new("merge").unwrap(),
        rule: rule("architecture.layers")
    }));
    assert!(found.contains(&Weakening::PluginChanged {
        plugin: maat_domain::PluginId::new("architecture").unwrap()
    }));
}

#[test]
fn lowering_and_new_exceptions_are_weakenings() {
    let base_text = ORG.replace("locked = true\n", "");
    let base = resolve(&[layer("org.toml", &base_text)], today()).unwrap();
    let repo = layer(
        "maat.toml",
        "version = 1\n[rules.\"architecture.layers\"]\nrequirement = \"recommended\"\n[[exceptions]]\nrule = \"architecture.naming\"\npaths = [\"a/**\"]\nreason = \"r\"\nexpires = \"2030-01-01\"\n",
    );
    let head = resolve(&[layer("org.toml", &base_text), repo], today()).unwrap();
    let found = weakenings(&base, &head);
    assert!(
        found
            .iter()
            .any(|w| matches!(w, Weakening::RequirementLowered { .. }))
    );
    assert!(
        found
            .iter()
            .any(|w| matches!(w, Weakening::ExceptionAdded { .. }))
    );
}

fn override_layer() -> impl Strategy<Value = String> {
    (
        prop::option::of(prop_oneof![Just("mandatory"), Just("recommended")]),
        prop::option::of(any::<bool>()),
        prop::option::of(0u8..3),
        any::<bool>(),
    )
        .prop_map(|(requirement, locked, config, exception)| {
            let mut text = String::from("version = 1\n[rules.\"architecture.layers\"]\n");
            if let Some(r) = requirement {
                let _ = writeln!(text, "requirement = \"{r}\"");
            }
            if let Some(l) = locked {
                let _ = writeln!(text, "locked = {l}");
            }
            if let Some(c) = config {
                let _ = writeln!(text, "config = {{ v = {c} }}");
            }
            if exception {
                text.push_str("[[exceptions]]\nrule = \"architecture.layers\"\npaths = [\"x/**\"]\nreason = \"r\"\nexpires = \"2099-01-01\"\n");
            }
            text
        })
}

proptest! {
    #[test]
    fn lower_layers_never_weaken_a_locked_rule(overrides in prop::collection::vec(override_layer(), 0..5)) {
        let base = resolve(&[layer("org.toml", ORG)], today()).unwrap();
        let mut layers = vec![layer("org.toml", ORG)];
        layers.extend(overrides.iter().enumerate().map(|(i, t)| layer(&format!("l{i}.toml"), t)));
        if let Ok(head) = resolve(&layers, today()) {
            let locked = rule("architecture.layers");
            prop_assert_eq!(&head.rules[&locked], &base.rules[&locked]);
        }
    }
}

#[test]
fn routines_are_collected_validated_and_immutable() {
    let base =
        format!("{ORG}\n[routines.nightly]\nrules = [\"architecture.layers\"]\nmax_attempts = 2\n");
    let policy = resolve(&[layer("org.toml", &base)], today()).unwrap();
    let nightly = &policy.routines[&maat_domain::RoutineId::new("nightly").unwrap()];
    assert_eq!(nightly.max_attempts, Some(2));

    let redefined = layer(
        "maat.toml",
        "version = 1\n[routines.nightly]\nrules = [\"architecture.naming\"]\n",
    );
    let errors = resolve(&[layer("org.toml", &base), redefined], today()).unwrap_err();
    assert!(matches!(
        errors.as_slice(),
        [PolicyError::RoutineRedefined { .. }]
    ));

    let dangling = layer(
        "maat.toml",
        "version = 1\n[routines.weekly]\nrules = [\"no.such-rule\"]\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), dangling], today()).unwrap_err();
    assert!(
        matches!(errors.as_slice(), [PolicyError::UnknownRule { context, .. }] if context == "routines.weekly")
    );
}

fn weakened(base: &str, head: &str) -> Vec<Weakening> {
    let base = resolve(&[layer("org.toml", ORG), layer("maat.toml", base)], today()).unwrap();
    let head = resolve(&[layer("org.toml", ORG), layer("maat.toml", head)], today()).unwrap();
    weakenings(&base, &head)
}

const EXCEPTION: &str = "version = 1\n[[exceptions]]\nrule = \"architecture.naming\"\npaths = [\"a/**\"]\nreason = \"r\"\nexpires = \"2030-01-01\"\n";

#[test]
fn extending_or_widening_an_exception_is_a_weakening() {
    let added = |found: &[Weakening]| {
        found
            .iter()
            .any(|w| matches!(w, Weakening::ExceptionAdded { .. }))
    };
    assert!(!added(&weakened(EXCEPTION, EXCEPTION)));
    assert!(!added(&weakened(
        EXCEPTION,
        &EXCEPTION.replace("2030-01-01", "2029-01-01")
    )));
    assert!(added(&weakened(
        EXCEPTION,
        &EXCEPTION.replace("2030-01-01", "2031-01-01")
    )));
    assert!(added(&weakened(
        EXCEPTION,
        &EXCEPTION.replace("\"a/**\"", "\"**\"")
    )));
    assert!(added(&weakened(
        EXCEPTION,
        &EXCEPTION.replace("reason = \"r\"", "reason = \"other\"")
    )));
}

#[test]
fn every_change_to_a_locked_rule_is_refused_but_restating_it_is_not() {
    let restated = "version = 1\n[rules.\"architecture.layers\"]\nplugin = \"architecture\"\nrequirement = \"mandatory\"\nlocked = true\nconfig = { layers = { domain = \"src/domain/**\" } }\n";
    assert!(
        resolve(
            &[layer("org.toml", ORG), layer("maat.toml", restated)],
            today()
        )
        .is_ok()
    );
    let extra_plugin = "version = 1\n[plugins.other]\ncommand = [\"true\"]\n";
    for change in [
        restated.replace("plugin = \"architecture\"", "plugin = \"other\""),
        restated.replace("locked = true", "locked = false"),
        restated.replace("src/domain/**", "src/**"),
    ] {
        let errors = resolve(
            &[
                layer("org.toml", ORG),
                layer("plugins.toml", extra_plugin),
                layer("maat.toml", &change),
            ],
            today(),
        )
        .unwrap_err();
        assert!(
            matches!(errors.as_slice(), [PolicyError::LockedRuleChanged { .. }]),
            "{change}: {errors:?}"
        );
    }
}

#[test]
fn a_later_layer_can_lock_a_rule_for_the_layers_after_it() {
    let lock = "version = 1\n[rules.\"architecture.naming\"]\nlocked = true\n";
    let lower = "version = 1\n[rules.\"architecture.naming\"]\nrequirement = \"mandatory\"\n";
    let errors = resolve(
        &[
            layer("org.toml", ORG),
            layer("team.toml", lock),
            layer("maat.toml", lower),
        ],
        today(),
    )
    .unwrap_err();
    assert!(
        matches!(errors.as_slice(), [PolicyError::LockedRuleChanged { locked_by, .. }] if locked_by == "team.toml")
    );
}

#[test]
fn restating_plugins_and_routines_identically_is_allowed() {
    let routine = "\n[routines.nightly]\nrules = [\"architecture.layers\"]\n";
    let base = format!("{ORG}{routine}");
    let again = format!(
        "version = 1\n[plugins.architecture]\ncommand = [\"maat-plugin-architecture\"]\n{routine}"
    );
    assert!(
        resolve(
            &[layer("org.toml", &base), layer("maat.toml", &again)],
            today()
        )
        .is_ok()
    );
}

#[test]
fn weakenings_and_hook_events_describe_themselves() {
    let base = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    let head = resolve(
        &[layer(
            "org.toml",
            &ORG.replace("require = [\"architecture.layers\"]", "require = []"),
        )],
        today(),
    )
    .unwrap();
    let text = weakenings(&base, &head)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    assert_eq!(
        text,
        ["gate `merge` no longer requires `architecture.layers`"]
    );
    assert_eq!(
        maat_policy::HookEvent::CommitBefore.as_str(),
        "commit.before"
    );
    assert_eq!(maat_policy::HookEvent::MergeBefore.as_str(), "merge.before");
}

#[test]
fn package_references_must_pin_a_commit_and_a_digest() {
    let ok = maat_policy::PackageRef {
        git: "https://github.com/org/policies".into(),
        rev: "a".repeat(40),
        path: "maat/base.toml".into(),
        sha256: "b".repeat(64),
    };
    assert_eq!(ok.validate(), Ok(()));
    assert_eq!(
        ok.source(),
        "https://github.com/org/policies@aaaaaaaaaaaa:maat/base.toml"
    );
    let broken = |f: &dyn Fn(&mut maat_policy::PackageRef)| {
        let mut p = ok.clone();
        f(&mut p);
        p.validate().unwrap_err()
    };
    assert!(broken(&|p| p.rev = "main".into()).contains("commit"));
    assert!(broken(&|p| p.rev = "A".repeat(40)).contains("commit"));
    assert!(broken(&|p| p.sha256 = "b".repeat(63)).contains("sha256"));
    assert!(broken(&|p| p.git = "--upload-pack=evil".into()).contains("git"));
    assert!(broken(&|p| p.git = "ext::sh -c evil".into()).contains("git"));
    assert!(broken(&|p| p.git = String::new()).contains("git"));
    assert!(broken(&|p| p.path = "../x.toml".into()).contains("path"));
    assert!(broken(&|p| p.path = "/etc/x.toml".into()).contains("path"));

    let doc = parse(
        "maat.toml",
        "version = 1\nextends = [\"local.toml\", { git = \"https://x\", rev = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", path = \"p.toml\", sha256 = \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\" }]\n",
    )
    .unwrap();
    assert!(matches!(&doc.extends[0], maat_policy::Extends::File(f) if f == "local.toml"));
    assert!(matches!(&doc.extends[1], maat_policy::Extends::Package(p) if p.path == "p.toml"));
    assert!(parse("maat.toml", "version = 1\nextends = [{ git = \"x\", rev = \"y\", path = \"z\", sha256 = \"w\", extra = 1 }]\n").is_err());
}

#[test]
fn policy_edits_preserve_the_file_and_resolve() {
    let original = "version = 1\nextends = [\"policies/organization.toml\"]\n\n[gates.merge]\nrequire = [\"architecture.naming\"]\n";
    let edited = maat_policy::apply_changes(
        original,
        &[
            maat_policy::PolicyChange::SetRequirement {
                rule: rule("architecture.naming"),
                requirement: Requirement::Mandatory,
            },
            maat_policy::PolicyChange::AddException {
                rule: rule("architecture.naming"),
                paths: vec!["legacy/**".into()],
                reason: "migration".into(),
                expires: Date::parse("2027-01-31").unwrap(),
            },
        ],
    )
    .unwrap();
    assert!(edited.starts_with(original), "{edited}");
    assert!(
        edited.contains("[rules.\"architecture.naming\"]\nrequirement = \"mandatory\""),
        "{edited}"
    );
    let doc = parse("maat.toml", &edited).unwrap();
    assert_eq!(
        doc.rules[&rule("architecture.naming")].requirement,
        Some(Requirement::Mandatory)
    );
    assert_eq!(doc.exceptions[0].paths, ["legacy/**"]);
    assert_eq!(doc.exceptions[0].expires.to_string(), "2027-01-31");
    let layers = [layer("org.toml", ORG), layer("maat.toml", &edited)];
    let policy = resolve(&layers, today()).unwrap();
    assert_eq!(
        policy.rules[&rule("architecture.naming")].requirement,
        Requirement::Mandatory
    );

    let again = maat_policy::apply_changes(
        &edited,
        &[maat_policy::PolicyChange::SetRequirement {
            rule: rule("architecture.naming"),
            requirement: Requirement::Recommended,
        }],
    )
    .unwrap();
    assert_eq!(again.matches("[rules.\"architecture.naming\"]").count(), 1);
    assert!(again.contains("requirement = \"recommended\""));

    let invalid = |change| maat_policy::apply_changes(original, &[change]).unwrap_err();
    assert!(
        invalid(maat_policy::PolicyChange::AddException {
            rule: rule("x.y"),
            paths: vec![],
            reason: "r".into(),
            expires: today()
        })
        .contains("path")
    );
    assert!(
        invalid(maat_policy::PolicyChange::AddException {
            rule: rule("x.y"),
            paths: vec!["a".into()],
            reason: " ".into(),
            expires: today()
        })
        .contains("reason")
    );
    assert!(
        maat_policy::apply_changes(
            "rules = 3\nversion = 1\n",
            &[maat_policy::PolicyChange::SetRequirement {
                rule: rule("x.y"),
                requirement: Requirement::Mandatory
            }]
        )
        .unwrap_err()
        .contains("not a table")
    );
    assert!(maat_policy::apply_changes("version = [", &[]).is_err());
}

#[test]
fn signing_requirements_only_tighten_across_layers_and_trusting_a_key_is_a_weakening() {
    let key = |c: char| format!("ed25519:{}", c.to_string().repeat(64));
    let org = format!(
        "{ORG}\n[signing]\nrequired = true\ntrusted_keys = [\"{}\"]\n",
        key('a')
    );
    let repo = format!(
        "version = 1\n[signing]\nrequired = false\ntrusted_keys = [\"{}\"]\n",
        key('b')
    );
    let policy = resolve(
        &[layer("org.toml", &org), layer("maat.toml", &repo)],
        today(),
    )
    .unwrap();
    assert!(
        policy.signing.required,
        "a later layer cannot turn signatures off"
    );
    assert_eq!(policy.signing.trusted_keys.len(), 2);

    let base = resolve(&[layer("org.toml", &org)], today()).unwrap();
    let found = weakenings(&base, &policy);
    assert!(found.contains(&Weakening::SignerTrusted { key: key('b') }));
    let unsigned = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    assert!(weakenings(&base, &unsigned).contains(&Weakening::SignaturesNoLongerRequired));
    assert_eq!(
        weakenings(&unsigned, &base),
        [],
        "requiring signatures and trusting nothing new is not a weakening"
    );

    let bad = layer(
        "maat.toml",
        "version = 1\n[signing]\ntrusted_keys = [\"ed25519:XYZ\"]\n",
    );
    let errors = resolve(&[layer("org.toml", ORG), bad], today()).unwrap_err();
    assert!(matches!(
        errors.as_slice(),
        [PolicyError::InvalidSigningKey { .. }]
    ));
}

#[test]
fn trusted_keys_require_both_the_length_and_the_alphabet() {
    use maat_policy::valid_key;

    assert!(valid_key(&format!("ed25519:{}", "09af".repeat(16))));
    assert!(!valid_key(&format!("ed25519:{}", "a".repeat(63))));
    assert!(!valid_key(&format!("ed25519:{}g", "a".repeat(63))));
}

#[test]
fn resolved_policies_omit_only_default_isolation_and_signing() {
    use maat_policy::ResolvedPolicy;

    let defaults = resolve(&[layer("org.toml", ORG)], today()).unwrap();
    let value = serde_json::to_value(&defaults).unwrap();
    assert!(value.get("signing").is_none());
    let spec = &value["plugins"]["architecture"]["spec"];
    assert!(spec.is_object());
    assert!(spec.get("isolation").is_none());
    assert_eq!(
        serde_json::from_value::<ResolvedPolicy>(value).unwrap(),
        defaults
    );

    let mut explicit = defaults;
    explicit.signing.required = true;
    for plugin in explicit.plugins.values_mut() {
        plugin.spec.isolation = maat_policy::Isolation::SandboxIfAvailable;
    }
    let value = serde_json::to_value(&explicit).unwrap();
    assert_eq!(value["signing"]["required"], true);
    assert_eq!(
        value["plugins"]["architecture"]["spec"]["isolation"],
        "sandbox_if_available"
    );
    assert_eq!(
        serde_json::from_value::<ResolvedPolicy>(value).unwrap(),
        explicit
    );
}
