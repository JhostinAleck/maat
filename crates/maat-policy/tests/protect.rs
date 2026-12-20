#![allow(clippy::unwrap_used)]

use maat_domain::PolicyId;
use maat_policy::{
    Date, FileDiff, FileStatus, Layer, Origin, PolicyError, ProtectedChange, ProtectedChanges,
    ResolvedProtection, Weakening, parse, protected_changes, resolve, weakenings,
};
use proptest::prelude::*;

fn protection(paths: &[&str], changes: ProtectedChanges) -> ResolvedProtection {
    ResolvedProtection {
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        changes,
        reason: "r".into(),
        origin: Origin {
            policy: PolicyId::repository(),
            source: "maat.toml".into(),
        },
    }
}

fn tests() -> Vec<ResolvedProtection> {
    vec![protection(&["tests/**"], ProtectedChanges::Weakening)]
}

fn diff(path: &str, status: FileStatus, removed: &[&str], added: &[&str]) -> FileDiff {
    FileDiff {
        path: path.into(),
        status,
        removed: removed.iter().map(|l| (*l).to_owned()).collect(),
        added: added.iter().map(|l| (*l).to_owned()).collect(),
        hunks: vec![],
    }
}

fn kinds(changes: &[ProtectedChange]) -> Vec<&'static str> {
    changes
        .iter()
        .map(|c| match c {
            ProtectedChange::Changed { .. } => "changed",
            ProtectedChange::MovedOut { .. } => "moved_out",
            ProtectedChange::SkipAdded { .. } => "skip_added",
            ProtectedChange::TestsRemoved { .. } => "tests_removed",
            ProtectedChange::AssertionsRemoved { .. } => "assertions_removed",
            ProtectedChange::ExpectedChanged { .. } => "expected_changed",
            ProtectedChange::SnapshotChanged { .. } => "snapshot_changed",
        })
        .collect()
}

#[test]
fn new_and_stronger_tests_need_no_approval() {
    let found = protected_changes(
        &tests(),
        &[
            diff(
                "tests/new.test.ts",
                FileStatus::Added,
                &[],
                &["test(\"pays\", () => {", "  expect(pay()).toBe(true);"],
            ),
            diff(
                "tests/old.rs",
                FileStatus::Modified,
                &["    assert_eq!(total, 3);"],
                &["    assert_eq!(total, 3);", "    assert!(paid);"],
            ),
        ],
    );
    assert_eq!(found, []);
}

#[test]
fn removed_assertions_and_tests_are_weakenings() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/order.rs",
            FileStatus::Modified,
            &[
                "#[test]",
                "fn pays() {",
                "    assert!(paid);",
                "    assert_eq!(total, 3);",
            ],
            &["    assert!(paid);"],
        )],
    );
    assert_eq!(kinds(&found), ["tests_removed", "assertions_removed"]);
    assert!(
        found[1]
            .to_string()
            .contains("2 assertions removed and 1 added in tests/order.rs")
    );
}

#[test]
fn deleting_a_test_file_is_a_weakening() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/order.test.ts",
            FileStatus::Deleted,
            &["it(\"pays\", () => {", "  expect(pay()).toBe(true);"],
            &[],
        )],
    );
    assert_eq!(kinds(&found), ["tests_removed", "assertions_removed"]);
}

#[test]
fn skipping_or_focusing_tests_is_a_weakening_but_moving_a_skip_is_not() {
    for marker in [
        "#[ignore]",
        "test.skip(\"pays\", () => {",
        "it.only(\"pays\", () => {",
        "describe.skipIf(ci)(\"x\", () => {",
        "xit(\"pays\", () => {",
        "@pytest.mark.skip",
    ] {
        let found = protected_changes(
            &tests(),
            &[diff("tests/a.ts", FileStatus::Modified, &[], &[marker])],
        );
        assert_eq!(kinds(&found), ["skip_added"], "{marker}");
    }
    let mentioned = protected_changes(
        &tests(),
        &[diff(
            "tests/a.rs",
            FileStatus::Modified,
            &[],
            &[
                "    repo.write(\"a.ts\", &code.replace(\"test(\", \"test.skip(\"));",
                "let s = `it.only(`;",
            ],
        )],
    );
    assert_eq!(
        mentioned,
        [],
        "markers inside string literals are not skips"
    );
    let escaped = protected_changes(
        &tests(),
        &[diff(
            "tests/a.ts",
            FileStatus::Modified,
            &[],
            &["log(\"\\\"\"); test.skip(\"x\", f);"],
        )],
    );
    assert_eq!(kinds(&escaped), ["skip_added"]);
    let moved = protected_changes(
        &tests(),
        &[
            diff("tests/a.rs", FileStatus::Modified, &["#[ignore]"], &[]),
            diff("tests/b.rs", FileStatus::Modified, &[], &["  #[ignore]"]),
        ],
    );
    assert_eq!(moved, []);
}

#[test]
fn moving_tests_between_protected_files_is_not_a_weakening() {
    let found = protected_changes(
        &tests(),
        &[
            diff(
                "tests/a.rs",
                FileStatus::Modified,
                &["#[test]", "    assert!(x);"],
                &[],
            ),
            diff(
                "tests/b.rs",
                FileStatus::Added,
                &[],
                &["#[test]", "    assert!(x);"],
            ),
        ],
    );
    assert_eq!(found, []);
}

#[test]
fn moving_a_protected_file_out_of_protection_needs_approval() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "src/old_tests.rs",
            FileStatus::Renamed {
                from: "tests/order.rs".into(),
            },
            &[],
            &[],
        )],
    );
    assert_eq!(kinds(&found), ["moved_out"]);
    let renamed_inside = protected_changes(
        &tests(),
        &[diff(
            "tests/orders.rs",
            FileStatus::Renamed {
                from: "tests/order.rs".into(),
            },
            &[],
            &[],
        )],
    );
    assert_eq!(renamed_inside, []);
}

#[test]
fn any_change_to_a_strictly_protected_file_needs_approval_but_additions_do_not() {
    let fixtures = [protection(&["fixtures/**"], ProtectedChanges::Any)];
    let found = protected_changes(
        &fixtures,
        &[
            diff("fixtures/golden.json", FileStatus::Modified, &["1"], &["2"]),
            diff("fixtures/gone.json", FileStatus::Deleted, &["1"], &[]),
            diff("fixtures/new.json", FileStatus::Added, &[], &["3"]),
            diff("src/lib.rs", FileStatus::Modified, &["assert!(x)"], &[]),
        ],
    );
    assert_eq!(kinds(&found), ["changed", "changed"]);
}

proptest! {
    #[test]
    fn only_adding_lines_without_skips_never_needs_approval(
        added in prop::collection::vec("[ a-z()!_;.\"#\\[\\]]{0,30}", 0..20),
        changes in prop_oneof![Just(ProtectedChanges::Weakening), Just(ProtectedChanges::Any)],
    ) {
        let added: Vec<String> = added
            .into_iter()
            .filter(|l| !maat_policy::protect::is_skip_marker(l))
            .collect();
        let found = protected_changes(
            &[protection(&["tests/**"], changes)],
            &[FileDiff { path: "tests/x.rs".into(), status: FileStatus::Added, removed: vec![], added, hunks: vec![] }],
        );
        prop_assert_eq!(found, vec![]);
    }
}

fn policy(text: &str) -> Result<maat_policy::ResolvedPolicy, Vec<PolicyError>> {
    resolve(
        &[Layer {
            source: "maat.toml".into(),
            document: parse("maat.toml", text).unwrap(),
        }],
        Date::parse("2026-12-10").unwrap(),
    )
}

const PROTECTED: &str = "version = 1\n[[protected]]\npaths = [\"tests/**\", \"fixtures/**\"]\nchanges = \"any\"\nreason = \"evidence\"\n";

#[test]
fn protections_are_validated() {
    assert_eq!(policy(PROTECTED).unwrap().protected.len(), 1);
    for bad in [
        PROTECTED.replace("\"tests/**\", \"fixtures/**\"", ""),
        PROTECTED.replace("\"evidence\"", "\" \""),
        PROTECTED.replace("\"tests/**\"", "\"tests/[**\""),
    ] {
        let errors = policy(&bad).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [PolicyError::InvalidProtection { .. }]),
            "{bad}: {errors:?}"
        );
    }
}

#[test]
fn removing_or_relaxing_a_protection_is_a_policy_weakening() {
    let base = policy(PROTECTED).unwrap();
    let relaxed = |text: &str| {
        weakenings(&base, &policy(text).unwrap())
            .iter()
            .any(|w| matches!(w, Weakening::ProtectionRelaxed { .. }))
    };
    assert!(!relaxed(PROTECTED));
    assert!(!relaxed(&PROTECTED.replace(
        "\"tests/**\", \"fixtures/**\"",
        "\"fixtures/**\", \"tests/**\""
    )));
    assert!(relaxed("version = 1\n"));
    assert!(relaxed(&PROTECTED.replace("\"any\"", "\"weakening\"")));
    assert!(relaxed(&PROTECTED.replace(", \"fixtures/**\"", "")));
    let weak = policy(&PROTECTED.replace("\"any\"", "\"weakening\"")).unwrap();
    assert_eq!(weakenings(&weak, &base), []);
    assert!(
        weakenings(&base, &policy("version = 1\n").unwrap())[0]
            .to_string()
            .contains("tests/**, fixtures/**")
    );
}

#[test]
fn removing_helper_code_from_test_files_is_not_removing_tests() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/helpers.rs",
            FileStatus::Modified,
            &["fn setup() -> Repo {", "    Repo::new()", "}"],
            &["fn setup() -> Repo { Repo::new() }"],
        )],
    );
    assert_eq!(found, []);
}

#[test]
fn a_marker_after_a_closed_string_is_a_skip() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/a.ts",
            FileStatus::Modified,
            &[],
            &["const a = \"a\"; test.skip(\"x\", f);"],
        )],
    );
    assert_eq!(kinds(&found), ["skip_added"]);
}

#[test]
fn renames_are_judged_by_their_content_wherever_protection_applies() {
    let weakened = |from: &str, to: &str| {
        !protected_changes(
            &tests(),
            &[diff(
                to,
                FileStatus::Renamed { from: from.into() },
                &["    assert!(paid);"],
                &[],
            )],
        )
        .is_empty()
    };
    assert!(weakened("tests/a.rs", "tests/b.rs"));
    assert!(weakened("src/a.rs", "tests/a.rs"));
    assert!(!weakened("src/a.rs", "src/b.rs"));
}

#[test]
fn a_skip_counts_once_per_occurrence() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/a.rs",
            FileStatus::Modified,
            &["#[ignore]"],
            &["#[ignore]", "#[ignore]"],
        )],
    );
    assert_eq!(kinds(&found), ["skip_added"]);
}

#[test]
fn protection_applies_to_matching_paths_only() {
    let protections = [
        protection(&["tests/**"], ProtectedChanges::Weakening),
        protection(&["fixtures/*.json"], ProtectedChanges::Any),
    ];
    assert!(maat_policy::is_protected(&protections, "tests/a/b.rs"));
    assert!(maat_policy::is_protected(&protections, "fixtures/g.json"));
    assert!(!maat_policy::is_protected(&protections, "src/lib.rs"));
    assert!(!maat_policy::is_protected(&[], "tests/a.rs"));
}

fn hunk(path: &str, lines: &[&str]) -> FileDiff {
    let side = |mark: char| -> Vec<String> {
        lines
            .iter()
            .filter_map(|l| l.strip_prefix(mark).map(str::to_owned))
            .collect()
    };
    FileDiff {
        path: path.into(),
        status: FileStatus::Modified,
        removed: side('-'),
        added: side('+'),
        hunks: vec![lines.iter().map(|l| (*l).to_owned()).collect()],
    }
}

#[test]
fn changing_an_expected_value_is_a_weakening_in_every_supported_language() {
    for (path, before, after) in [
        (
            "tests/a.rs",
            "    assert_eq!(total, 3);",
            "    assert_eq!(total, 4);",
        ),
        (
            "tests/a.test.ts",
            "  expect(total).toBe(3);",
            "  expect(total).toBe(-3);",
        ),
        (
            "tests/a.test.ts",
            "  expect(state).toEqual(\"paid\");",
            "  expect(state).toEqual(\"cart\");",
        ),
        (
            "tests/test_a.py",
            "    assert total == 3.5",
            "    assert total == 3.0",
        ),
        (
            "tests/test_a.py",
            "    assert paid is True",
            "    assert paid is None",
        ),
        (
            "tests/a_test.go",
            "\tif got != 3 { t.Errorf(\"got %d\", got) }",
            "\tif got != 4 { t.Errorf(\"got %d\", got) }",
        ),
        (
            "tests/A.java",
            "        assertEquals(3, total);",
            "        assertEquals(4, total);",
        ),
    ] {
        let found = protected_changes(
            &tests(),
            &[diff(path, FileStatus::Modified, &[before], &[after])],
        );
        assert_eq!(kinds(&found), ["expected_changed"], "{before} -> {after}");
    }
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/a.rs",
            FileStatus::Modified,
            &["    assert_eq!(total, 3);"],
            &["    assert_eq!(total, 4);"],
        )],
    );
    assert_eq!(
        found[0].to_string(),
        "`tests/a.rs` changes the values its assertions expect: 3 became 4 (r)"
    );
}

#[test]
fn an_expected_value_on_its_own_line_is_judged_by_its_assertion() {
    let multi_line = hunk(
        "tests/a.rs",
        &[
            " fn pays() {",
            "     assert_eq!(",
            "         order.state(),",
            "-        \"paid\",",
            "+        \"cart\",",
            "     );",
        ],
    );
    assert_eq!(
        kinds(&protected_changes(&tests(), &[multi_line])),
        ["expected_changed"]
    );
    let inline_snapshot = hunk(
        "tests/a.test.ts",
        &[
            "   expect(order).toMatchInlineSnapshot(`",
            "     {",
            "-      \"total\": 3,",
            "+      \"total\": 4,",
            "     }",
            "   `);",
        ],
    );
    assert_eq!(
        kinds(&protected_changes(&tests(), &[inline_snapshot])),
        ["expected_changed"]
    );
    let removed_element = hunk(
        "tests/a.rs",
        &[
            "     assert_eq!(items, [",
            "         1,",
            "-        2,",
            "     ]);",
        ],
    );
    assert_eq!(
        kinds(&protected_changes(&tests(), &[removed_element])),
        ["expected_changed"]
    );
    let setup = hunk(
        "tests/a.rs",
        &[
            "     assert!(ready);",
            "     let order = Order::new(",
            "-        3,",
            "+        4,",
            "     );",
        ],
    );
    assert_eq!(
        protected_changes(&tests(), &[setup]),
        [],
        "values outside a still open assertion are inputs, not expectations"
    );
}

#[test]
fn refactors_that_keep_expected_values_need_no_approval() {
    let found = protected_changes(
        &tests(),
        &[
            diff(
                "tests/a.rs",
                FileStatus::Modified,
                &[
                    "    assert_eq!(total, 3);",
                    "    assert!(paid, \"must pay\");",
                ],
                &[
                    "    assert_eq!(order_total, 3);",
                    "    assert!(",
                    "        paid,",
                    "        \"must pay\"",
                    "    );",
                ],
            ),
            diff(
                "tests/b.test.ts",
                FileStatus::Modified,
                &["test(\"pays\", () => {", "  const total = 3;"],
                &["test(\"pays twice\", () => {", "  const total = 6;"],
            ),
            diff(
                "tests/c.rs",
                FileStatus::Modified,
                &["    assert_eq!(a, \"x\");"],
                &[],
            ),
            diff(
                "tests/d.rs",
                FileStatus::Added,
                &[],
                &["    assert_eq!(a, \"x\");", "    assert_eq!(b, 5);"],
            ),
        ],
    );
    assert_eq!(found, [], "{found:?}");
}

#[test]
fn deleting_a_whole_assertion_is_reported_as_a_removal_not_a_value_change() {
    let found = protected_changes(
        &tests(),
        &[diff(
            "tests/a.rs",
            FileStatus::Modified,
            &["    assert_eq!(total, 3);"],
            &[],
        )],
    );
    assert_eq!(kinds(&found), ["assertions_removed"]);
}

#[test]
fn changing_or_deleting_a_recorded_snapshot_is_a_weakening_but_adding_one_is_not() {
    let found = protected_changes(
        &tests(),
        &[
            diff(
                "tests/snapshots/a__order.snap",
                FileStatus::Modified,
                &["total: 3"],
                &["total: 4"],
            ),
            diff(
                "tests/__snapshots__/b.test.ts.snap",
                FileStatus::Deleted,
                &["exports[`b 1`] = `3`;"],
                &[],
            ),
            diff(
                "tests/__snapshots__/c.ambr",
                FileStatus::Modified,
                &[],
                &["# name: test_new", "  3"],
            ),
            diff(
                "tests/snapshots/d.snap",
                FileStatus::Added,
                &[],
                &["total: 3"],
            ),
        ],
    );
    assert_eq!(kinds(&found), ["snapshot_changed", "snapshot_changed"]);
    assert!(found[0].to_string().starts_with("snapshot `tests/"));
}

#[test]
fn literals_are_scanned_outside_comments() {
    use maat_policy::expected::scan;
    let s = scan("assert_eq!(f(x.0, 'a'), [-1, 2.5e3, 0x1F], \"a\\\"b\", None); // 9");
    assert_eq!(
        s.literals,
        ["'a'", "-1", "2.5e3", "0x1F", "\"a\\\"b\"", "None"]
    );
    assert_eq!(s.depth, 0);
    assert_eq!(scan("x - 1").literals, ["1"], "subtraction is not a sign");
    assert_eq!(scan("fn f<'a>(x: &'a str) {").depth, 1);
    assert_eq!(scan("expect(x).toMatchInlineSnapshot(`").depth, 1);
    assert_eq!(scan("v1 = item2").literals, Vec::<String>::new());
}

proptest! {
    #[test]
    fn a_changed_literal_in_an_assertion_always_needs_approval(
        ident in "[a-z][a-z_]{0,8}",
        before in -1000i64..1000,
        after in -1000i64..1000,
    ) {
        prop_assume!(before != after);
        let line = |n: i64| format!("    assert_eq!({ident}, {n});");
        let found = protected_changes(
            &tests(),
            &[diff("tests/a.rs", FileStatus::Modified, &[&line(before)], &[&line(after)])],
        );
        prop_assert_eq!(kinds(&found), vec!["expected_changed"]);
    }

    #[test]
    fn renaming_what_an_assertion_checks_never_needs_approval(
        old in "[a-z][a-z_]{0,8}",
        new in "[a-z][a-z_]{0,8}",
        value in -1000i64..1000,
        text in "[a-z ]{0,10}",
    ) {
        let line = |ident: &str| format!("    assert_eq!({ident}.get(\"{text}\"), {value});");
        let found = protected_changes(
            &tests(),
            &[diff("tests/a.rs", FileStatus::Modified, &[&line(&old)], &[&line(&new)])],
        );
        prop_assert_eq!(found, vec![]);
    }
}

#[test]
fn quotes_lifetimes_and_comments_keep_distinct_boundaries() {
    use maat_policy::expected::scan;

    assert_eq!(
        scan("<'abc, 'z'> &'q 'a' 'δ' 4").literals,
        ["'z'", "'a'", "'δ'", "4"]
    );
    assert_eq!(scan("for 'life> 'β' 'label: (42)").literals, ["'β'", "42"]);
    assert_eq!(scan("x = 'a").literals, Vec::<String>::new());
    assert_eq!(
        scan("12 / 3 + 5 / 2 // (99").literals,
        ["12", "3", "5", "2"]
    );
    assert_eq!(scan("// 1").literals, Vec::<String>::new());
    let quoted = scan(r#""\\" 9 ']' "a // (\"z" [ "end) // 12"#);
    assert_eq!(
        quoted.literals,
        [r#""\\""#, "9", "']'", r#""a // (\"z""#, r#""end) // 12"#]
    );
    assert_eq!(quoted.depth, 1);
}

#[test]
fn decimal_points_signs_and_identifiers_have_distinct_boundaries() {
    use maat_policy::expected::scan;

    assert_eq!(
        scan("-12.25 + n-3 + (-1) / 2.").literals,
        ["-12.25", "3", "-1", "2"]
    );
    assert_eq!(
        scan("data.0 3.abs() 3.5e9 0xff_u32 true.0").literals,
        ["3", "3.5e9", "0xff_u32", "true"]
    );
    assert_eq!(
        scan("Δ4 _true true_ false1 None nil true").literals,
        ["None", "nil", "true"]
    );
}

#[test]
fn moving_one_copy_does_not_mask_changes_to_duplicate_assertions() {
    use maat_policy::expected::value_changes;

    let same = "    assert_eq!(actual, 1);";
    let changed = "    assert_eq!(actual, 2);";
    let duplicate = diff(
        "tests/a.rs",
        FileStatus::Modified,
        &[same, same],
        &[same, changed],
    );
    let found = value_changes(&[&duplicate]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].before, ["1"]);
    assert_eq!(found[0].after, ["2"]);
}

#[test]
fn snapshot_directories_are_recognized_even_without_a_snapshot_extension() {
    use maat_policy::expected::is_snapshot;

    assert!(is_snapshot("__snapshots__/invoice.txt"));
    assert!(is_snapshot(r"ui\__snapshots__\invoice.txt"));
    assert!(is_snapshot("folder/invoice.AMBR"));
    assert!(is_snapshot("invoice.SNAP"));
    assert!(!is_snapshot("folder/old__snapshots__/invoice.txt"));
}
