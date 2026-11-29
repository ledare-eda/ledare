// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The formula types of a `.schi` file's positions: the formulas crate's
//! `Bool` and `Int`, `Int?` for a resistor's width, and a matched group's
//! level, which `preset_match` takes.

use formulas::{Strings, Value, formula_type};

pub(crate) use formulas::types::{Bool, Int};

/// The names of `ledare.MatchGroup.Level` in lower case, which a
/// `preset_match`'s level is one of (proposals/done/schematic_format.md,
/// "Intents").
pub(crate) const LEVELS: &[&str] = &["level_unspecified", "minimal", "moderate", "precise"];

formula_type!(
    /// A matched group's level: a name of `ledare.MatchGroup.Level` in lower
    /// case, so that a field of that enum fits, and so does a literal or a
    /// table of them.
    Level, String, |v| match v { Value::Str(value) => Some(value.clone()), _ => None },
    |e| e.str = Some(Strings::Of(LEVELS)));

#[cfg(test)]
mod tests {
    use buffa::Enumeration;
    use circuit_rust_proto::ledare::match_group;

    use super::*;

    #[test]
    fn the_levels_are_the_enums_names_in_lower_case() {
        let mut names: Vec<String> = match_group::Level::values()
            .iter()
            .map(|level| level.proto_name().to_lowercase())
            .collect();
        names.sort();
        assert_eq!(names, LEVELS);
    }
}
