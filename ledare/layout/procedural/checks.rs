//! The checks after the run, on what a run that completes recorded
//! (proposals/procedural_layouts.md, "The rows are placed once"): the rows
//! placed, and each row's and gap's value that a word gave taken by
//! `place_rows`. Each failure is reported at the place of what fails, in
//! the order of the text.

use procedural_host::{Diagnostic, Place};

use crate::recorder::Recorder;

/// Every failure of the checks after a run of the script `text` that
/// recorded `recorder`, in the order of the text.
pub(crate) fn check(recorder: &Recorder, text: &str) -> Vec<Diagnostic> {
    let mut failures: Vec<(usize, Diagnostic)> = Vec::new();
    let mut fail = |place: &Place, message: String| {
        failures.push((place.call.start, Diagnostic::at(place, message)));
    };
    if recorder.placed.is_none() {
        fail(
            &Place::end(text),
            "the script places no rows: `place_rows([...])` is called once".to_string(),
        );
    }
    for row in recorder.rows.iter().filter(|row| !row.taken) {
        fail(
            &row.place,
            format!(
                "the row `{}` is in no `place_rows([...])`: a row's word states nothing until \
                 `place_rows` takes it",
                row.name
            ),
        );
    }
    for gap in recorder.gaps.iter().filter(|gap| !gap.taken) {
        fail(
            &gap.place,
            format!(
                "the gap between `{}` and `{}` is in no `place_rows(..., gaps = [...])`: a gap's \
                 word states nothing until `place_rows` takes it",
                gap.a, gap.b
            ),
        );
    }
    failures.sort_by_key(|(start, _)| *start);
    failures.into_iter().map(|(_, failure)| failure).collect()
}
