// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A layout's sign-off report on a PDK (`SignoffReport` in
//! ledare/signoff/report.proto), begun with every hazard that the PDK's
//! catalogue answers as unchecked, with its reason, before any check adds
//! its findings (proposals/done/layout_in_rust.md, step 14a): the crate of the
//! sign-off report action's program, which begins its report so
//! (signoff/program/program.rs), as report.py began it until step 15j
//! deleted it. The hazards are the crate `signoff_hazards`', found from the
//! catalogue's descriptor, and their answers what it reads of them
//! (`Answer`).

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

    /// A field of a catalogue's bytes: `number`'s, of `payload`.
    fn field(number: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for mut value in [u64::from(number) << 3 | 2, payload.len() as u64] {
            while value >= 0x80 {
                out.push((value as u8) | 0x80);
                value >>= 7;
            }
            out.push(value as u8);
        }
        out.extend_from_slice(payload);
        out
    }

    /// A hazard's answer of the member `member`, its figures 1, a deck 2,
    /// unchecked 3, the last of `reason`.
    fn answer(member: u32, reason: Option<&[u8]>) -> Vec<u8> {
        field(member, &reason.map(|r| field(1, r)).unwrap_or_default())
    }

    /// The catalogue's fields of the hazards that the tests answer.
    const ANTENNA: u32 = 1;
    const TAP_DISTANCE: u32 = 2;
    const VOLTAGES: u32 = 4;
    const AGING: u32 = 11;

    fn unchecked_of(report: &SignoffReport) -> Vec<(&str, &str)> {
        report
            .unchecked
            .iter()
            .map(|u| (u.hazard.as_str(), u.reason.as_str()))
            .collect()
    }

    /// A catalogue of the test's own, some hazards answered each way, out
    /// of the catalogue's order, others unanswered, read as the program
    /// reads its answers file (`signoff_hazards::answered`): the report of
    /// it holds those that it answers as unchecked, with their reasons, in
    /// the catalogue's order, none that a deck or figures answer, and no
    /// finding.
    #[test]
    fn the_unchecked_hazards_with_their_reasons() {
        let toy = [
            field(AGING, &answer(3, Some(b"toy publishes nothing"))),
            field(ANTENNA, &answer(2, None)),
            field(TAP_DISTANCE, &answer(1, None)),
            field(
                VOLTAGES,
                &answer(3, Some(b"not built (signoff.md, step 6)")),
            ),
        ]
        .concat();
        let answers = signoff_hazards::answered(&toy).expect("the catalogue reads");
        let report = report("inverter", "toy", &answers);
        assert_eq!(
            (report.cell.as_str(), report.pdk.as_str()),
            ("inverter", "toy")
        );
        assert_eq!(
            unchecked_of(&report),
            [
                ("voltages", "not built (signoff.md, step 6)"),
                ("aging", "toy publishes nothing"),
            ]
        );
        assert!(report.findings.is_empty());
    }

    /// What the report reads of each hazard: the member that the catalogue
    /// sets, with an unchecked one's reason; a hazard set with no answer,
    /// or left out, none.
    #[test]
    fn what_the_report_reads_of_each_hazard() {
        let catalogue = [
            field(VOLTAGES, &answer(3, Some(b"not built"))),
            field(ANTENNA, &answer(2, None)),
            field(AGING, &[]),
        ]
        .concat();
        let answers = signoff_hazards::answered(&catalogue).expect("the catalogue reads");
        let of = |hazard: &str| {
            answers
                .iter()
                .find(|a| a.hazard == hazard)
                .map(|a| (a.member.clone(), a.reason.clone()))
        };
        assert_eq!(
            of("voltages"),
            Some((Some("unchecked".to_string()), "not built".to_string()))
        );
        assert_eq!(
            of("antenna"),
            Some((Some("deck".to_string()), String::new()))
        );
        assert_eq!(of("aging"), Some((None, String::new())));
        assert_eq!(of("tap_distance"), Some((None, String::new())));
    }

    /// A reason of UTF-8 bytes, which protobuf took, the report's as given;
    /// one of other bytes, which protobuf refused, refused with the
    /// catalogue.
    #[test]
    fn a_reason_as_protobuf_set_it() {
        for reason in [b"reason".as_slice(), "caf\u{e9}".as_bytes()] {
            let catalogue = field(AGING, &answer(3, Some(reason)));
            let answers = signoff_hazards::answered(&catalogue).expect("the catalogue reads");
            let words = std::str::from_utf8(reason).expect("UTF-8");
            assert_eq!(
                unchecked_of(&report("inv", "toy", &answers)),
                [("aging", words)]
            );
        }
        let catalogue = field(AGING, &answer(3, Some(b"\xff")));
        assert_eq!(signoff_hazards::answered(&catalogue), None);
    }

    /// The report's bytes, as protobuf wrote the report of names that it
    /// took: of an unset cell and a PDK, and of a cell past ASCII and an
    /// empty PDK, each name's UTF-8 bytes as given, none of an empty one,
    /// then the unchecked hazards, in the catalogue's order.
    #[test]
    fn the_reports_bytes_of_its_names() {
        use buffa::Message;
        let toy = [
            field(AGING, &answer(3, Some(b"toy publishes nothing"))),
            field(VOLTAGES, &answer(3, Some(b"not built"))),
        ]
        .concat();
        let answers = signoff_hazards::answered(&toy).expect("the catalogue reads");
        let unchecked = [
            field(4, &[field(1, b"voltages"), field(2, b"not built")].concat()),
            field(
                4,
                &[field(1, b"aging"), field(2, b"toy publishes nothing")].concat(),
            ),
        ]
        .concat();
        for (cell, pdk) in [("", "toy"), ("inv\u{e9}", "")] {
            let mut expected = Vec::new();
            for (number, name) in [(1, cell), (2, pdk)] {
                if !name.is_empty() {
                    expected.extend(field(number, name.as_bytes()));
                }
            }
            expected.extend(&unchecked);
            assert_eq!(
                report(cell, pdk, &answers).encode_to_vec(),
                expected,
                "{cell:?}, {pdk:?}"
            );
        }
    }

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
