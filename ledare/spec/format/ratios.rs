// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spread by ratio, `greatest_to_least_ratio(...)`, the greatest over the
//! least where `peak_to_peak(...)` is the greatest less the least
//! (proposals/done/decibels_and_ratios.md, "A spread by ratio";
//! docs/bench_format.md): what its members may be and what it gives of
//! them, which the checker types and the runner evaluates alike, so that a
//! refusal says the same before a run and in it.

/// The word of an expectation's or a derived value's value of the greatest
/// over the least of several figures, one measurement:
/// `greatest_to_least_ratio(each_output.currents)`.
pub const GREATEST_TO_LEAST_RATIO: &str = "greatest_to_least_ratio";

/// What a spread by ratio is of, by its members' kind, which its first
/// member's unit says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RatioOf {
    /// Linear figures, numbers too: the greatest over the least, in the
    /// unit that the evaluator gives a quotient of their unit by itself,
    /// `mA/mA` of members in `mA`, `1` of members in `1`, and a number of
    /// numbers.
    Linear,
    /// Figures in dB or levels, ratios and magnitudes written as their
    /// logarithms: the greatest less the least, in dB, which is their ratio.
    Decibels,
}

impl RatioOf {
    /// Of members in `unit`, none of numbers; or why a spread by ratio takes
    /// none in it: a temperature in `degC`, whose ratio depends on where its
    /// zero is, and a compound unit with a logarithmic part, a slope or a
    /// density, which takes no arithmetic.
    pub fn of(unit: Option<&str>) -> Result<RatioOf, String> {
        let Some(unit) = unit else {
            return Ok(RatioOf::Linear);
        };
        if quantity::compound_logarithmic(unit).map_err(|error| error.to_string())? {
            return Err(format!(
                "{GREATEST_TO_LEAST_RATIO}(...) takes no figure in {unit}, a unit with a logarithmic part, which takes no arithmetic: greatest(...) and least(...), which only order, take one"
            ));
        }
        match quantity::kind(unit).map_err(|error| error.to_string())? {
            "absolute" => Err(format!(
                "{GREATEST_TO_LEAST_RATIO}(...) takes no temperature in {unit}, as a ratio of temperatures in degC depends on where their zero is: their spread is peak_to_peak(...), in K"
            )),
            "level" => Ok(RatioOf::Decibels),
            _ => Ok(RatioOf::Linear),
        }
    }

    /// The unit of the spread of members in `unit`: of linear members the
    /// quotient of `unit` by itself, as the evaluator gives it, `unit` itself
    /// where it is `1`; `dB` of members in dB or levels.
    pub fn unit(self, unit: &str) -> Result<String, String> {
        match self {
            RatioOf::Linear if unit == "1" => Ok(unit.to_string()),
            RatioOf::Linear => quantity::quotient(unit, unit).map_err(|error| error.to_string()),
            RatioOf::Decibels => quantity::difference_unit(unit).map_err(|error| error.to_string()),
        }
    }

    /// The spread of `greatest` and `least`, each in the first member's
    /// unit: their quotient of linear members, their difference in dB of
    /// members in dB or levels.
    pub fn spread(self, greatest: f64, least: f64) -> f64 {
        match self {
            RatioOf::Linear => greatest / least,
            RatioOf::Decibels => greatest - least,
        }
    }

    /// What a member of this kind is, as a refusal says it.
    fn is(self) -> &'static str {
        match self {
            RatioOf::Linear => "linear",
            RatioOf::Decibels => "in dB or a level",
        }
    }
}

/// `value` in `unit`, none of a number, as a refusal shows a member.
fn shown(value: f64, unit: Option<&str>) -> String {
    match (value.is_nan(), unit) {
        (true, _) => "no number".to_string(),
        (false, Some(unit)) => format!("{value} {unit}"),
        (false, None) => format!("{value}"),
    }
}

/// Why a member that a refusal names `member`, as
/// "greatest_to_least_ratio(...)'s figure of 1", of `value` in `unit`, none
/// of a number, can't be one of a spread of `of`, if it can't: a linear
/// figure that isn't positive and finite, and a figure in dB or a level that
/// isn't finite, -inf dB of a ratio of 0 too.
pub fn member_refusal(member: &str, value: f64, unit: Option<&str>, of: RatioOf) -> Option<String> {
    let is = shown(value, unit);
    match of {
        RatioOf::Linear if !value.is_finite() => Some(format!(
            "{member} is {is}, which isn't finite: {GREATEST_TO_LEAST_RATIO}(...) takes positive finite figures alone"
        )),
        RatioOf::Linear if value == 0.0 => Some(format!(
            "{member} is {is}, which isn't positive: of linear figures {GREATEST_TO_LEAST_RATIO}(...) takes positive ones alone, as the greatest over 0 has no value"
        )),
        RatioOf::Linear if value < 0.0 => Some(format!(
            "{member} is {is}, which isn't positive: of linear figures {GREATEST_TO_LEAST_RATIO}(...) takes positive ones alone, as the greatest over the least of -2 mA and -1 mA would be 0.5, under any limit of a spread; write {GREATEST_TO_LEAST_RATIO}(abs(...)) where their magnitudes are meant"
        )),
        RatioOf::Decibels if value == f64::NEG_INFINITY => Some(format!(
            "{member} is {is}, which isn't finite: of figures in dB and levels {GREATEST_TO_LEAST_RATIO}(...) takes finite ones alone, as -inf is the level of none, over which the greatest has no ratio"
        )),
        RatioOf::Decibels if !value.is_finite() => Some(format!(
            "{member} is {is}, which isn't finite: of figures in dB and levels {GREATEST_TO_LEAST_RATIO}(...) takes finite ones alone"
        )),
        RatioOf::Linear | RatioOf::Decibels => None,
    }
}

/// Why a member that a refusal names `member`, of `value` in `unit`, of
/// kind `found`, can't be one of a spread whose first member, `first` in
/// `first_unit`, is of kind `of`: a collection that mixes a level with
/// linear figures, which the other reductions convert into their first
/// member's unit, as the first would decide between the figures' quotient
/// and their difference in dB.
pub fn mixed_refusal(
    member: &str,
    (value, unit): (f64, &str),
    found: RatioOf,
    (first, first_unit): (f64, &str),
    of: RatioOf,
) -> String {
    format!(
        "{member} is {}, {}, where its first figure, {}, is {}: {GREATEST_TO_LEAST_RATIO}(...) takes figures of one kind, as the first would decide between their quotient and their difference in dB; convert them into one unit with to(...)",
        shown(value, Some(unit)),
        found.is(),
        shown(first, Some(first_unit)),
        of.is()
    )
}

/// Why the spread of `greatest` over `least`, `spread`, isn't one: it is
/// past the doubles' range.
pub fn spread_refusal(spread: f64, greatest: &str, least: &str) -> Option<String> {
    (!spread.is_finite()).then(|| {
        format!(
            "{GREATEST_TO_LEAST_RATIO}(...) of {greatest} over {least} is past the doubles' range"
        )
    })
}
