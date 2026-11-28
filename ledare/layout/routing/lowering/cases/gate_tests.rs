//! The parity gate's check of its cases' ids against the tests that it
//! ports (gate.rs's `strays`), on recordings of empty entries written here.

use std::path::PathBuf;

use lowering_cases::gate::strays;

/// The ids of a recording's entries: two modules', three classes'.
const RECORDED: [&str; 4] = [
    "pkg.a_test.ATest.test_one",
    "pkg.a_test.ATest.test_two",
    "pkg.a_test.BTest.test_one",
    "pkg.b_test.CTest.test_one",
];

/// A recording's directory of its own, named `name`, under the test's
/// temporary directory, its entries those of `ids`, each empty, as the
/// check reads their names alone.
fn recording(name: &str, ids: &[&str]) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = root.join(format!("gate.{name}.{}", std::process::id()));
    let tests = dir.join("tests");
    std::fs::create_dir_all(&tests).expect("the entries' directory");
    for id in ids {
        std::fs::write(tests.join(format!("{id}.binpb")), b"").expect("an entry");
    }
    dir
}

fn owned(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn the_ids_are_the_same_where_each_recorded_test_that_it_ports_is_a_case() {
    let dir = recording("same", &RECORDED);
    let cases = [
        "pkg.a_test.ATest.test_one",
        "pkg.a_test.ATest.test_two",
        "pkg.a_test.BTest.test_one",
    ];
    assert_eq!(
        strays(
            &dir,
            &["pkg.a_test.ATest", "pkg.a_test.BTest.test_one"],
            &cases
        ),
        (Vec::new(), Vec::new())
    );
    assert_eq!(
        strays(&dir, &["pkg.a_test"], &cases),
        (Vec::new(), Vec::new())
    );
}

/// Of a module, a class and a test that the gate ports, each recorded
/// entry that no case is.
#[test]
fn a_recorded_test_that_it_ports_and_no_case_is_said() {
    let dir = recording("uncased", &RECORDED);
    let cases = ["pkg.a_test.ATest.test_one"];
    assert_eq!(
        strays(&dir, &["pkg.a_test"], &cases),
        (
            Vec::new(),
            owned(&["pkg.a_test.ATest.test_two", "pkg.a_test.BTest.test_one"])
        )
    );
    assert_eq!(
        strays(&dir, &["pkg.a_test.ATest"], &cases),
        (Vec::new(), owned(&["pkg.a_test.ATest.test_two"]))
    );
    assert_eq!(
        strays(
            &dir,
            &["pkg.a_test.ATest.test_one", "pkg.b_test.CTest.test_one"],
            &cases
        ),
        (Vec::new(), owned(&["pkg.b_test.CTest.test_one"]))
    );
}

/// A name holds itself and what is under it alone: a test named
/// `test_on` holds no `test_one`, a module `pkg.a_tes` no `pkg.a_test`.
#[test]
fn a_case_of_no_test_that_it_ports_is_said() {
    let dir = recording("unported", &RECORDED);
    let cases = ["pkg.a_test.ATest.test_one", "pkg.b_test.CTest.test_one"];
    assert_eq!(
        strays(&dir, &["pkg.a_test.ATest.test_on", "pkg.b_test"], &cases),
        (owned(&["pkg.a_test.ATest.test_one"]), Vec::new())
    );
    assert_eq!(
        strays(&dir, &["pkg.a_tes", "pkg.b_test.CTest"], &cases),
        (owned(&["pkg.a_test.ATest.test_one"]), Vec::new())
    );
}

/// A recording of no entries' directory holds no stray entry: each case
/// is then said unrecorded.
#[test]
fn no_recording_holds_no_stray_entry() {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = root.join(format!("gate.none.{}", std::process::id()));
    assert_eq!(
        strays(&dir, &["pkg.a_test"], &["pkg.a_test.ATest.test_one"]),
        (Vec::new(), Vec::new())
    );
}
