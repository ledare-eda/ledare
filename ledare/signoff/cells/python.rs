//! A failure of the cells' checks as the Python raised it, with no Python:
//! the error's class, by the name that Python's traceback gives it, and its
//! words, `str` of the error, as the binding raises them
//! (report_extension.rs's `cells_error`), for the sign-off program, which
//! reports them so (signoff/program, step 15g6).

use geometry::Rect;

use super::Failure;

/// The words of a coordinate past the 64 bits that a `Rect` holds.
pub const PAST_64_BITS: &str = "a coordinate past the 64 bits that a Rect or a Transform holds";

/// Python's `KeyError` of a str, whose words are the key's `repr`.
pub fn key_error(key: &str) -> (&'static str, String) {
    ("KeyError", python_format::repr(key))
}

/// One of the rules' errors as tech.py raised it: a missing rule tech.py's
/// TechError, the others Python's own.
pub fn tech_error(failure: &tech::Error) -> (&'static str, String) {
    let class = match failure {
        tech::Error::Rules(words) => return ("ledare.layout.tech.TechError", words.clone()),
        tech::Error::NoGrid => "ZeroDivisionError",
        tech::Error::Overflow => "OverflowError",
        tech::Error::NoStep => "IndexError",
    };
    (class, failure.to_string())
}

/// A drawing's error as the layout's extension raised it of no class of
/// its own (core_extension.rs's `drawn`).
pub fn drawn_error(failure: &devices::Error) -> (&'static str, String) {
    match failure {
        devices::Error::Tech(failure) => tech_error(failure),
        devices::Error::Mos(words) | devices::Error::Passives(words) => {
            ("ValueError", words.clone())
        }
        devices::Error::Key(key) => key_error(key),
        devices::Error::KeyInt(key) => ("KeyError", key.to_string()),
        devices::Error::Index(words) => ("IndexError", words.clone()),
        failure @ (devices::Error::Empty(_) | devices::Error::Value(_)) => {
            ("ValueError", failure.to_string())
        }
    }
}

/// A row's drawing's error as the rows' binding raised it
/// (placement_extension.rs's `Rules::fail`).
pub fn rows_error(failure: &rows::Error) -> (&'static str, String) {
    match failure {
        rows::Error::Devices(devices::Error::Mos(words)) => {
            ("ledare.layout.devices.mos.MosError", words.clone())
        }
        rows::Error::Devices(failure) => drawn_error(failure),
        rows::Error::Rows(words) => ("ledare.layout.rows.placed.RowsError", words.clone()),
        rows::Error::Assertion(words) => ("AssertionError", words.clone()),
        rows::Error::Overflow(words) => ("OverflowError", words.clone()),
    }
}

/// The error of Python's `Rect` made of `edges`, as the binding made it
/// again (report_extension.rs's `ring_error`): an edge past 64 bits, the
/// first, else an empty one.
fn made_error(edges: &[i128; 4]) -> (&'static str, String) {
    for edge in edges {
        if i64::try_from(*edge).is_err() {
            return (
                "OverflowError",
                format!("{edge}: an edge past the 64 bits that a Rect holds"),
            );
        }
    }
    let [x0, y0, x1, y1] = edges.map(|e| e as i64);
    match Rect::checked(x0, y0, x1, y1) {
        Err(empty) => ("ValueError", empty.to_string()),
        Ok(_) => (
            "ValueError",
            "a rectangle that the check refused was made".to_string(),
        ),
    }
}

/// The error of Python's `Rect.grown` of `rect` by `by`, as the binding
/// grew it again.
fn grown_error(rect: &Rect, by: i128) -> (&'static str, String) {
    // The binding's conversion of the growth to a C long, as PyO3 refuses
    // an int past 64 bits.
    let Ok(by) = i64::try_from(by) else {
        return (
            "OverflowError",
            "Python int too large to convert to C long".to_string(),
        );
    };
    match rect.checked_grown(by, by) {
        None => ("OverflowError", PAST_64_BITS.to_string()),
        Some(Err(empty)) => ("ValueError", empty.to_string()),
        Some(Ok(_)) => (
            "ValueError",
            "a rectangle that the check refused was made".to_string(),
        ),
    }
}

/// The words of Python's `int` of `part`, which it refuses, with the
/// limit of `most` digits: a part of decimal digits past the limit, or one
/// of other digits (`signoff_items::NotAnInt`).
pub fn not_an_int(part: &str, most: usize, digits: &impl signoff_items::Digits) -> String {
    let decimal = part
        .chars()
        .all(|c| c.is_ascii_digit() || (!c.is_ascii() && digits.decimal(c).is_some()));
    if decimal {
        format!(
            "Exceeds the limit ({most} digits) for integer string conversion: value has {} \
             digits; use sys.set_int_max_str_digits() to increase the limit",
            part.chars().count()
        )
    } else {
        // CPython renders the part's `repr` at most 200 characters long
        // (`%.200R`), its closing quote dropped past them.
        let shown: String = python_format::repr(part).chars().take(200).collect();
        format!("invalid literal for int() with base 10: {shown}")
    }
}

impl Failure {
    /// The failure as the Python raised it: its class and its words, as
    /// the binding raises them, of names read as Python reads them
    /// (`signoff_items::Unicode`).
    pub fn python(&self) -> (&'static str, String) {
        let unicode = signoff_items::Unicode;
        match self {
            Failure::Overflow => ("OverflowError", PAST_64_BITS.to_string()),
            Failure::Unread(words) => ("ValueError", words.clone()),
            Failure::Tech(failure) => tech_error(failure),
            Failure::Empty(empty) => ("ValueError", empty.to_string()),
            Failure::Fingers(found) => ("ledare.layout.fingers.FingerError", found.to_string()),
            Failure::Cycle => (
                "RecursionError",
                "maximum recursion depth exceeded".to_string(),
            ),
            Failure::Missing(path, device) => (
                "KeyError",
                format!(
                    "({}, {})",
                    python_format::repr(path),
                    python_format::repr(device)
                ),
            ),
            Failure::NoModule(name) => key_error(name),
            Failure::ZeroDivision => ("ZeroDivisionError", "float division by zero".to_string()),
            Failure::NotAnInt(signoff_items::NotAnInt(part)) => (
                "ValueError",
                not_an_int(part, signoff_items::DEFAULT_MAX_DIGITS, &unicode),
            ),
            // A ValueError, as the matched cuts' Python's StripError was one,
            // which step 15j deleted with the Python.
            Failure::Strips(found) => ("ValueError", found.to_string()),
            Failure::Units(found) => {
                let problems: Vec<String> = found
                    .problems
                    .iter()
                    .map(|p| String::from_utf8_lossy(p).into_owned())
                    .collect();
                (
                    "ledare.signoff.passive_units.UnitError",
                    format!(
                        "{}: its passives aren't the schematic's resistors and capacitors:\n  {}",
                        found.cell,
                        problems.join("\n  ")
                    ),
                )
            }
            Failure::Area => ("OverflowError", "an area past 128 bits".to_string()),
            Failure::Key(key) => key_error(key),
            Failure::Drawn(failure) => drawn_error(failure),
            Failure::Rings(refused) => match refused {
                guard_rings::Error::Raised => ("ValueError", "the PDK refused a rule".to_string()),
                guard_rings::Error::Made(edges) => made_error(edges),
                guard_rings::Error::Grown(rect, by) => grown_error(rect, *by),
                guard_rings::Error::PastBits => ("OverflowError", PAST_64_BITS.to_string()),
            },
            Failure::Bias(refused) => bias_error(refused),
            Failure::CellEmpty(name) => {
                ("ledare.layout.cell.CellError", format!("{name} is empty"))
            }
            // A ValueError, as the source taps' Python's RebuildError was one,
            // which step 15j deleted with the Python.
            Failure::Rebuild(words) => ("ValueError", words.clone()),
            Failure::Rows(failure) => rows_error(failure),
            Failure::Assertion(words) => ("AssertionError", words.clone()),
            Failure::Value(words) => ("ValueError", words.clone()),
            Failure::Edge(words) => ("OverflowError", words.clone()),
            Failure::KeyRect(r) => (
                "KeyError",
                format!("Rect(x0={}, y0={}, x1={}, y1={})", r.x0, r.y0, r.x1, r.y1),
            ),
        }
    }
}

/// The well bias's error as the binding raised it (`bias_error`).
pub fn bias_error(refused: &well_bias::Error) -> (&'static str, String) {
    match refused {
        well_bias::Error::Bias(words) => (
            "ledare.signoff.well_bias.well_bias.WellBiasError",
            words.clone(),
        ),
        well_bias::Error::Missing(name) => key_error(name),
        well_bias::Error::Role(words) => ("ValueError", words.clone()),
        well_bias::Error::Recursion => (
            "RecursionError",
            "maximum recursion depth exceeded".to_string(),
        ),
    }
}
