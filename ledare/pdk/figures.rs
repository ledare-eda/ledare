// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Require figures from a hazard's answer: the one judgment, and its words,
//! that `Tech` in Rust makes of the descriptor's answers and that figures.py
//! makes of any hazard's, by calling this through ledare.layout._core.
//! The caller reads the answer, as its type is its own: which field of its
//! oneof `answer` is set, and whether its `limits` hold any figure.

/// Ok where a hazard's answer gives figures: its oneof `answer` is
/// `limits` (`answer`, by the field's name, None where unanswered), and
/// they aren't empty (`empty_limits`). Otherwise the error's words, which
/// name the PDK and the hazard (`hazard`, as `HazardAnswers` names its field).
/// Unset messages, decks and unchecked answers are not figures; callers
/// that support those handle them before requiring figures. This judges
/// the answer's form, not its particular rules, which its reader judges.
pub fn required(
    pdk: &str,
    hazard: &str,
    answer: Option<&str>,
    empty_limits: bool,
) -> Result<(), String> {
    let name = format!("{pdk}'s {} (signoff.{hazard})", hazard.replace('_', " "));
    let how = match answer {
        Some("limits") if empty_limits => {
            return Err(format!(
                "{name} has empty figures; this reader requires figures"
            ));
        }
        Some("limits") => return Ok(()),
        None => "is unanswered".to_string(),
        Some("deck") => "is answered by a deck".to_string(),
        Some("unchecked") => "is answered as unchecked".to_string(),
        Some(kind) => format!("is answered by {kind}"),
    };
    Err(format!("{name} {how}; this reader requires figures"))
}

#[cfg(test)]
mod tests {
    use super::required;

    #[test]
    fn figures_are_required() {
        assert_eq!(
            required("toy", "tap_distance", Some("limits"), false),
            Ok(())
        );
    }

    #[test]
    fn each_other_answer_is_refused_in_its_words() {
        let start = "toy's tap distance (signoff.tap_distance)";
        let end = "; this reader requires figures";
        for (answer, how) in [
            (None, "is unanswered"),
            (Some("deck"), "is answered by a deck"),
            (Some("unchecked"), "is answered as unchecked"),
            (Some("table"), "is answered by table"),
        ] {
            assert_eq!(
                required("toy", "tap_distance", answer, false),
                Err(format!("{start} {how}{end}")),
            );
        }
        assert_eq!(
            required("toy", "tap_distance", Some("limits"), true),
            Err(format!("{start} has empty figures{end}")),
        );
    }

    #[test]
    fn a_hazard_is_named_in_words() {
        assert_eq!(
            required("toy", "high_voltage_wells", None, false),
            Err(
                "toy's high voltage wells (signoff.high_voltage_wells) is unanswered; \
                 this reader requires figures"
                    .to_string()
            ),
        );
    }
}
