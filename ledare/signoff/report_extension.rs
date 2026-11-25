//! `ledare.signoff._report`: the sign-off report action's program's
//! extension, of the crate `signoff_report`, which report.py calls, and
//! through which step 15 calls the checks' crates
//! (proposals/layout_in_rust.md, step 14a). A catalogue's answers cross as
//! what the report reads of each hazard, which hazards.py's `answered`
//! reads, each a hazard's name, the member of its `answer` that the
//! catalogue sets or `None`, and its unchecked reason; a report crosses as
//! `ledare.SignoffReport`'s bytes.

#[pyo3::pymodule]
mod _report {
    use buffa::Message;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use signoff_report::Answer;

    /// A hazard's answer as hazards.py's `answered` gives it.
    type Answered = (String, Option<String>, String);

    fn answers(answered: Vec<Answered>) -> Vec<Answer> {
        answered
            .into_iter()
            .map(|(hazard, member, reason)| Answer {
                hazard,
                member,
                reason,
            })
            .collect()
    }

    /// Each hazard of `answered` answered as unchecked, and its reason, in
    /// their order, the catalogue's.
    #[pyfunction]
    fn unchecked(answered: Vec<Answered>) -> Vec<(String, String)> {
        signoff_report::unchecked(&answers(answered))
            .into_iter()
            .map(|u| (u.hazard, u.reason))
            .collect()
    }

    /// The report of `cell` on `pdk`, whose whole catalogue answers each
    /// hazard as `answered` says, before any check adds its findings: its
    /// bytes.
    #[pyfunction]
    fn report<'py>(
        py: Python<'py>,
        cell: &str,
        pdk: &str,
        answered: Vec<Answered>,
    ) -> Bound<'py, PyBytes> {
        let report = signoff_report::report(cell, pdk, &answers(answered));
        PyBytes::new(py, &report.encode_to_vec())
    }
}
