//! The replay's refusals of what it can't read, its check of each row's
//! axes and edges, which the metric's row derives from its terms, and the
//! limits at which it builds each metric again.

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

#[test]
fn an_anchored_value_past_64_bits_is_read_in_decimal() {
    // x at least -5: a point within the box has x at 3 or at 0, none at
    // 2^63 - 1, past half the box, nor at 2^64 - 2, past 64 bits, which the
    // trace writes in decimal (`Term.wide`), its coefficient 0; each
    // replayed as the traced answer says.
    let row = |terms: Vec<trace::Term>, lower: i64, upper: Option<i64>, reason: &str| trace::Row {
        terms,
        lower,
        upper,
        reason: reason.into(),
        axes: vec![String::new()],
        edges: vec![String::new()],
        ..Default::default()
    };
    let term = |variable: &str, coefficient: i64, wide: &str| trace::Term {
        variable: variable.into(),
        coefficient,
        wide: wide.into(),
        ..Default::default()
    };
    let model = trace::Model {
        variables: vec!["$zero".into(), "x".into()],
        rows: vec![
            row(vec![term("x", 1, "")], -5, None, "x past -5"),
            row(vec![term("$zero", 1, "")], 0, Some(0), "o"),
        ],
        grid: 1,
        ..Default::default()
    };
    let mut metric = metric_of(&model);
    for (coefficient, wide, held) in [
        (3, "", true),
        (0, "", true),
        (i64::MAX, "", false),
        (0, "18446744073709551614", false),
    ] {
        let recorded = Kind::Anchored(Box::new(trace::Anchored {
            values: vec![term("x", coefficient, wide)],
            result: Some(anchored::Result::Anchored(held)),
            ..Default::default()
        }));
        assert_eq!(
            replayed(&mut metric, &recorded),
            recorded,
            "{coefficient} {wide}"
        );
    }
}

#[test]
fn a_metric_is_built_again_at_its_traced_limits() {
    // A model event holds its metric's limits, each double as its bits
    // (traces.rs's `model`): the replay builds the metric at them, which
    // its calls' budget and limits follow from, and one of a trace written
    // before a model held them at a build's, the only limits there were.
    let mut model = trace::Model {
        variables: vec!["a".into()],
        grid: 1,
        ..Default::default()
    };
    assert_eq!(metric_of(&model).limits, Limits::DEFAULT);
    model.limits = buffa::MessageField::some(trace::Limits {
        work: 20.0_f64.to_bits(),
        conflicts: 5_000,
        budget: 30.0_f64.to_bits(),
        ..Default::default()
    });
    assert_eq!(
        metric_of(&model).limits,
        Limits {
            work: 20.0,
            conflicts: 5_000,
            budget: 30.0,
        }
    );
}
