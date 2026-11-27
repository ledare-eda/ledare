//! A table's parts of its slots, and where it is written, as table_test.py's
//! MainTest.test_it_writes_the_table_where_output_says holds table.py's.

use std::path::PathBuf;

use signoff_table_rust_proto::ledare::signoff::table::{Family, Rating};

use super::*;
use crate::lines::{Slot, layout_line, lvs_line, no_spec_line};
use crate::words::UNLISTED;

/// Rules always, Guidelines where a line is of them, each of its slots'
/// listed lines alone, in their order, and each part's heading's counts of
/// them.
#[test]
fn a_processs_parts() {
    let mut guideline = no_spec_line();
    guideline.basis = Basis::GUIDELINE.into();
    guideline.rating = Rating::NOT_OK.into();
    let slots = vec![
        Slot::line(layout_line()),
        Slot::unported(Family::DRC, "drc", Basis::RULE, vec!["DRC".to_string()]),
        Slot::line(Line {
            rating: UNLISTED.into(),
            ..lvs_line(&Default::default())
        }),
        Slot::line(guideline),
        Slot::line(no_spec_line()),
    ];
    let table = process_table("sky130A", &slots);
    assert_eq!(table.parts.len(), 2);
    let checks = |at: usize| -> Vec<&str> {
        table.parts[at]
            .lines
            .iter()
            .map(|l| l.check.as_str())
            .collect()
    };
    assert_eq!(checks(0), ["Layout", "Spec"]);
    assert_eq!(checks(1), ["Spec"]);
    assert_eq!(
        table.parts[1].lines[0].rating.as_known(),
        Some(Rating::NOT_FOLLOWED)
    );
    assert_eq!(
        (
            table.parts[0].summary.as_str(),
            table.parts[1].summary.as_str()
        ),
        ("2 Unchecked", "1 Not followed")
    );
    assert_eq!(
        table.parts[0]
            .counts
            .iter()
            .map(|count| (count.rating.as_known(), count.lines))
            .collect::<Vec<_>>(),
        [(Some(Rating::UNCHECKED), 2)]
    );
    let rules = process_table("sky130A", &slots[..1]);
    assert_eq!(rules.parts.len(), 1);
    assert_eq!(process_table("sky130A", &[]).parts.len(), 1);
}

fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let found = root.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("made");
    found
}

/// A path from where `bazel run` started, its directories made, the file
/// what would be printed; an absolute path as it is.
#[test]
fn it_writes_the_table_where_output_says() {
    let at = directory("written");
    write(b"table\n", "tables/blocks/toy/toy_signoff.md", Some(&at)).expect("written");
    assert_eq!(
        std::fs::read(at.join("tables/blocks/toy/toy_signoff.md")).expect("read"),
        b"table\n"
    );
    let absolute = at.join("absolute.md");
    write(
        b"x",
        absolute.to_str().expect("UTF-8"),
        Some(Path::new("/nowhere")),
    )
    .expect("written");
    assert_eq!(std::fs::read(&absolute).expect("read"), b"x");
    std::fs::write(at.join("file"), "").expect("written");
    assert_eq!(
        write(b"x", "file/below.md", Some(&at)),
        Err(format!(
            "[Errno 17] File exists: '{}'",
            at.join("file").display()
        ))
    );
}
