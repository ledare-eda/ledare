//! A layout's sign-off report on a PDK (`SignoffReport` in
//! ledare/signoff/report.proto), begun with every hazard that the PDK's
//! catalogue answers as unchecked, with its reason, before any check adds
//! its findings, as report.py began it (proposals/layout_in_rust.md, step
//! 14a): the crate of the sign-off report action's program, which
//! report.py reaches through `ledare.signoff._report`, and to which step 15
//! adds the checks' crates. The hazards are the crate `signoff_hazards`',
//! found from the catalogue's descriptor, and their answers what it reads
//! of them (`Answer`).

use report_rust_proto::ledare::{SignoffReport, UncheckedHazard};

pub use signoff_hazards::Answer;

/// Each hazard of `answers`, each hazard's of a PDK's whole catalogue
/// (`signoff.load`) in its order, that it answers as unchecked, with its
/// reason.
pub fn unchecked(answers: &[Answer]) -> Vec<UncheckedHazard> {
    signoff_hazards::unchecked(answers)
        .map(|(hazard, reason)| UncheckedHazard {
            hazard: hazard.to_owned(),
            reason: reason.to_owned(),
            ..Default::default()
        })
        .collect()
}

/// The report of `cell`, a layout's top cell, on `pdk`, whose whole
/// catalogue's answers are `answers`, before any check adds its findings:
/// the hazards that it answers as unchecked.
pub fn report(cell: &str, pdk: &str, answers: &[Answer]) -> SignoffReport {
    SignoffReport {
        cell: cell.to_owned(),
        pdk: pdk.to_owned(),
        unchecked: unchecked(answers),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_begun_with_the_unchecked_hazards() {
        let answers = [
            Answer {
                hazard: "antenna".to_owned(),
                member: Some("deck".to_owned()),
                reason: String::new(),
            },
            Answer {
                hazard: "aging".to_owned(),
                member: Some("unchecked".to_owned()),
                reason: "toy publishes nothing".to_owned(),
            },
        ];
        let report = report("inverter", "toy", &answers);
        assert_eq!(
            (report.cell.as_str(), report.pdk.as_str()),
            ("inverter", "toy")
        );
        assert_eq!(
            report
                .unchecked
                .iter()
                .map(|u| (u.hazard.as_str(), u.reason.as_str()))
                .collect::<Vec<_>>(),
            [("aging", "toy publishes nothing")]
        );
        assert!(report.findings.is_empty());
    }
}
