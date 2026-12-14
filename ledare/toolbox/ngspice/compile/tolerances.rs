// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tolerances to which ngspice converges each analysis of Ledare's decks
//! (port of `ledare/sim/tolerances.py`, Step 4f-1b).

use ledare_literals::quoted;

/// Relative tolerance option for static analyses (`Op` and `Dc`), of the
/// deck's words (`deck_words`), as each option line here.
pub const STATIC_RELTOL_OPTION: &str = deck_words::STATIC_RELTOL_OPTION;

/// Default relative tolerance option (`Ac`, `Tran`, `Noise`).
pub const DEFAULT_RELTOL_OPTION: &str = deck_words::DEFAULT_RELTOL_OPTION;

/// Truncation-error factor option of `Tran`, `trtol=1` in place of ngspice's
/// 7: the step control's estimate of a step's local truncation error is held
/// to the transient's tolerance, not seven times it.
pub const TRANSIENT_TRTOL_OPTION: &str = deck_words::TRANSIENT_TRTOL_OPTION;

/// Tightened relative and voltage tolerances for `Op` and `Dc` under a die
/// gradient.
pub const GRADIENT_STATIC_OPTIONS: &str = deck_words::GRADIENT_STATIC_OPTIONS;

/// Restores ngspice's default voltage tolerance (`vntol`) after a gradient
/// static analysis.
pub const DEFAULT_VNTOL_OPTION: &str = deck_words::DEFAULT_VNTOL_OPTION;

/// Numeric relative tolerance of `Op` and `Dc` (`STATIC_RELTOL`).
pub const STATIC_RELTOL: f64 = 1e-6;

/// Numeric relative tolerance of `Tran` (`TRANSIENT_RELTOL`).
pub const TRANSIENT_RELTOL: f64 = 1e-3;

/// Numeric relative tolerance of `DEFAULT_RELTOL_OPTION`: `Ac`, `Tran` and
/// `Noise`, and the operating point kept after them.
pub const DEFAULT_RELTOL: f64 = 1e-3;

/// Numeric relative tolerance of `GRADIENT_STATIC_OPTIONS`: `Op` and `Dc`
/// under a die gradient, and the operating point kept after them.
pub const GRADIENT_STATIC_RELTOL: f64 = 1e-9;

/// ngspice's default absolute voltage tolerance `vntol`, in volts (`VNTOL`).
pub const VNTOL: f64 = 1e-6;

/// The relative tolerance that `option`, `"option reltol=<value>"`, sets, and
/// nothing else (`tolerances.py`'s `reltol`).
pub fn reltol(option: &str) -> Result<f64, String> {
    let err = || format!("{} isn't an option that sets reltol alone", quoted(option));
    let Some(rest) = option.strip_prefix("option reltol=") else {
        return Err(err());
    };
    if rest.is_empty() || rest.chars().any(char::is_whitespace) {
        return Err(err());
    }
    rest.parse::<f64>().map_err(|_| err())
}
