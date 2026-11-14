//! The replay's refusals of what it can't read, and its check of each
//! row's axes and edges, which the Rust derives from the row's terms.

use super::*;

fn temporary(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").expect("a test's temporary directory");
    let path = Path::new(&root).join(name);
    std::fs::create_dir_all(&path).expect("made");
    path
}

#[test]
fn a_path_that_doesnt_exist_is_refused() {
    let found = temporary("found");
    std::fs::write(
        found.join("0.first.binpb"),
        trace::Trace::default().encode_to_vec(),
    )
    .expect("written");
    let missing = found.join("DOES_NOT_EXIST");
    let given = [found.display().to_string(), missing.display().to_string()];
    assert_eq!(
        selected(&given),
        Err(format!("{}: no such trace or directory", missing.display()))
    );
    assert_eq!(selected(&given[..1]).map(|p| p.len()), Ok(1));
}

#[test]
fn a_selection_without_a_trace_is_refused() {
    let empty = temporary("empty");
    std::fs::write(empty.join("notes.txt"), "not a trace").expect("written");
    let given = [empty.display().to_string()];
    assert_eq!(
        selected(&given),
        Err(format!("no trace in {}", empty.display()))
    );
}

fn model(axes: &[&str], edges: &[&str]) -> trace::Trace {
    let row = trace::Row {
        terms: vec![
            trace::Term {
                variable: "p.x".into(),
                coefficient: 1,
                ..Default::default()
            },
            trace::Term {
                variable: "$top".into(),
                coefficient: -1,
                ..Default::default()
            },
        ],
        lower: 0,
        reason: "p below the top".into(),
        axes: axes.iter().map(|a| a.to_string()).collect(),
        edges: edges.iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    };
    let model = trace::Model {
        variables: vec!["$top".into(), "p.x".into()],
        rows: vec![row],
        grid: 1,
        ..Default::default()
    };
    trace::Trace {
        entry: "first".into(),
        events: vec![trace::Event {
            kind: Some(Kind::Model(Box::new(model))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_rows_axes_and_edges_are_its_terms() {
    let mut tally = Tally::default();
    replay("right", &model(&["x", ""], &["", "top"]), &mut tally);
    assert_eq!(tally.differing, 0);
    for (axes, edges) in [(["y", ""], ["", "top"]), (["x", ""], ["", "bottom"])] {
        let mut tally = Tally::default();
        replay("altered", &model(&axes, &edges), &mut tally);
        assert_eq!((tally.differing, tally.traces_differing), (1, 1));
    }
}
