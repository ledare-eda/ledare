// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The control lines that the deck compiler writes and a session's startup
//! lines, each formatter beside its recognizer and both of the same pieces:
//! the lines that it writes as they are ([`FIXED`]), and those of operands
//! of their own, each operand of its formatter (numbers, counts, names and
//! files). [`is_control_line`] recognizes each line that a formatter writes,
//! and no other.

use crate::files::{File, is_output};
use crate::names::{
    is_noise_source, is_source, is_swept, is_vector, is_voltage, noise_source, swept, voltage,
};

/// The delimiters of a deck's control section, each a line of its own, and
/// the deck's last lines, the end of its control section and its own.
macro_rules! endc {
    () => {
        ".endc"
    };
}
pub const CONTROL: &str = ".control";
pub const ENDC: &str = endc!();
pub const DECK_END: &str = concat!(endc!(), "\n.end\n");

/// The capture's variables, its log, the device quantities that it lists,
/// and the vector of the mark of no operating point, each spelled once.
macro_rules! status {
    () => {
        "ledare_status"
    };
}
macro_rules! point {
    () => {
        "ledare_point"
    };
}
macro_rules! listed {
    () => {
        "ledare_listed"
    };
}
macro_rules! log {
    () => {
        "ledare_capture.log"
    };
}
macro_rules! listed_quantities {
    () => {
        concat!(
            "m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , ",
            "d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i"
        )
    };
}
macro_rules! no_point {
    () => {
        "no_operating_point"
    };
}

/// The options that the compiler sets of a gradient's operating point,
/// each spelled once.
macro_rules! gradient_reltol {
    () => {
        "option reltol=1e-9"
    };
}
macro_rules! gradient_vntol {
    () => {
        "option vntol=1e-12"
    };
}

/// The device quantities that every operating point's capture lists.
pub const LISTED: &str = listed_quantities!();

/// The file to which the capture's operating point sends its messages, and
/// ngspice's statements of it.
pub const CAPTURE_LOG: &str = log!();

/// The lines that the compiler writes as they are: its setup, each seed's
/// reload and each analysis's cleanup, the end of each analysis's output
/// commands, the options that it sets, a noise analysis's plots, the
/// read-back's and the capture's exactness, a switch's plain writes, and the
/// capture's lines.
pub const FILE_TYPE: &str = "set filetype=binary";
pub const OPTRAN_OFF: &str = "optran 1 1 1 0 0 0";
pub const MC_SOURCE: &str = "mc_source";
pub const DESTROY_ALL: &str = "destroy all";
/// The command of the pinned ngspice's own that a deck runs after each
/// analysis's output commands, which states their end on its error stream,
/// `ledare-status: end` (//third_party/ngspice:analysis_status.patch), so
/// that what ngspice says of an analysis that it aborts is bounded to the
/// analysis and its output commands (proposals/looks.md, "What the solve
/// program writes").
pub const ENDED: &str = "ledare_end";
pub const DELETE_ALL: &str = "delete all";
pub const OP: &str = "op";
pub const UNSET_SQUARED_NOISE: &str = "unset sqrnoise";
pub const NEXT_PLOT: &str = "setplot next";
pub const PREVIOUS_PLOT: &str = "setplot previous";
pub const SHOW_EXACT: &str = "set show_exact";
pub const UNSET_SHOW_EXACT: &str = "unset show_exact";
pub const PLAIN_WRITE: &str = "set plainwrite";
pub const UNSET_PLAIN_WRITE: &str = "unset plainwrite";
pub const KLU_OPTION: &str = "option klu";
pub const SPARSE_OPTION: &str = "option sparse";
pub const DEFAULT_RELTOL_OPTION: &str = "option reltol=1e-3";
pub const STATIC_RELTOL_OPTION: &str = "option reltol=1e-6";
/// The transient's truncation-error factor, ngspice's `trtol` (by default 7):
/// the step control's estimate of a step's local truncation error is held to
/// the tolerance itself.
pub const TRANSIENT_TRTOL_OPTION: &str = "option trtol=1";
pub const GRADIENT_RELTOL_OPTION: &str = gradient_reltol!();
pub const DEFAULT_VNTOL_OPTION: &str = "option vntol=1e-6";
pub const GRADIENT_VNTOL_OPTION: &str = gradient_vntol!();
pub const TRAPEZOIDAL_OPTION: &str = "option method=trap";
pub const GEAR_OPTION: &str = "option method=gear";
pub const KEEP_STATUS: &str = concat!("set ", status!(), " = $sim_status");
pub const CAPTURED_OP: &str = concat!("op >& ", log!());
pub const CAPTURED: &str = "if $sim_status = 0";
pub const WRITE_POINT: &str = concat!("write $", point!(), " all");
pub const SHOW_LISTED: &str = concat!("show ", listed_quantities!(), " > $", listed!());
pub const ELSE: &str = "else";
pub const NO_POINT: &str = concat!("let ", no_point!(), " = 1");
pub const NO_POINT_SCALE: &str = concat!("setscale ", no_point!());
pub const WRITE_NO_POINT: &str = concat!("write $", point!(), " ", no_point!());
pub const ECHO_NO_POINT: &str = concat!("echo no operating point > $", listed!());
pub const END: &str = "end";
pub const RESTORE_STATUS: &str = concat!("set sim_status = $", status!());
pub const UNSET_CAPTURE: &str = concat!("unset ", status!(), " ", point!(), " ", listed!());

/// The options that the compiler sets, each a line of its own.
pub const OPTIONS: [&str; 10] = [
    KLU_OPTION,
    SPARSE_OPTION,
    DEFAULT_RELTOL_OPTION,
    STATIC_RELTOL_OPTION,
    TRANSIENT_TRTOL_OPTION,
    GRADIENT_RELTOL_OPTION,
    DEFAULT_VNTOL_OPTION,
    GRADIENT_VNTOL_OPTION,
    TRAPEZOIDAL_OPTION,
    GEAR_OPTION,
];

/// Whether `line` is an option that the compiler sets ([`OPTIONS`]).
pub fn is_option(line: &str) -> bool {
    OPTIONS.contains(&line)
}

/// The two options of a gradient's operating point, on two lines.
pub const GRADIENT_STATIC_OPTIONS: &str = concat!(gradient_reltol!(), "\n", gradient_vntol!());

/// Every line that the compiler writes as it is.
pub const FIXED: [&str; 37] = [
    FILE_TYPE,
    OPTRAN_OFF,
    MC_SOURCE,
    DESTROY_ALL,
    ENDED,
    DELETE_ALL,
    OP,
    UNSET_SQUARED_NOISE,
    NEXT_PLOT,
    PREVIOUS_PLOT,
    SHOW_EXACT,
    UNSET_SHOW_EXACT,
    PLAIN_WRITE,
    UNSET_PLAIN_WRITE,
    KLU_OPTION,
    SPARSE_OPTION,
    DEFAULT_RELTOL_OPTION,
    STATIC_RELTOL_OPTION,
    TRANSIENT_TRTOL_OPTION,
    GRADIENT_RELTOL_OPTION,
    DEFAULT_VNTOL_OPTION,
    GRADIENT_VNTOL_OPTION,
    TRAPEZOIDAL_OPTION,
    GEAR_OPTION,
    KEEP_STATUS,
    CAPTURED_OP,
    CAPTURED,
    WRITE_POINT,
    SHOW_LISTED,
    ELSE,
    NO_POINT,
    NO_POINT_SCALE,
    WRITE_NO_POINT,
    ECHO_NO_POINT,
    END,
    RESTORE_STATUS,
    UNSET_CAPTURE,
];

/// The keywords of the lines of operands of their own, and the words between
/// their operands.
const SETSEED: &str = "setseed";
const ALTERPARAM: &str = "alterparam";
const ALTER: &str = "alter";
const SAVE: &str = "save";
const DC: &str = "dc";
const ACMAG: &str = "acmag";
const AC: &str = "ac";
const TRAN: &str = "tran";
const NOISE: &str = "noise";
const WRITE: &str = "write";
const SET: &str = "set";
const DECADE: &str = "dec";
const ALL: &str = "all";
const EQUALS: &str = "=";
const ASSIGN: char = '=';
const READ_BACK: &str = "show m :";
const TO: &str = ">";

/// The parameter of the sign of a sample's dealt mismatch, `ledare_sign`,
/// and the prefix of each dealt parameter's, `ledare_mm_<index>`
/// (ledare/toolbox/ngspice/compile/mismatch.rs).
pub const SIGN: &str = "ledare_sign";
const MISMATCH: &str = "ledare_mm_";

/// The signs of a sample's mismatch, as its sign's parameter takes them.
const SIGNS: [&str; 2] = ["1", "-1"];

/// The time from which a transient that a deck stores from its start
/// stores, as the compiler writes it.
const FROM_START: &str = "0";

/// A noise analysis's points per summary, which gives its totals' plot.
const SUMMARY: &str = "1";

/// The quantities of each finger that the read-back shows.
pub const READ_BACK_PARAMETERS: [&str; 7] = ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"];

/// The variable that a session's startup line sets to a word, and the one
/// that it sets alone: `set ngbehavior=<word>` and `set sqrnoise`.
pub const STARTUP_VARIABLE: &str = "ngbehavior";
pub const SQUARED_NOISE: &str = "sqrnoise";

/// `value` as the compiler writes a number (`ledare_literals::float`).
pub fn number(value: f64) -> String {
    ledare_literals::float(value)
}

/// Whether `word` is a finite number of [`number`]: of a value that it
/// writes as the word itself.
pub fn is_number(word: &str) -> bool {
    word.parse::<f64>()
        .is_ok_and(|value| value.is_finite() && number(value) == word)
}

/// `value` as the compiler writes a count: a seed, an index or points.
pub fn count(value: impl Into<u64>) -> String {
    value.into().to_string()
}

/// Whether `word` is a count of [`count`].
pub fn is_count(word: &str) -> bool {
    word.parse::<u64>().is_ok_and(|value| count(value) == word)
}

/// The words of `line` separated by single spaces.
fn words(line: &str) -> Vec<&str> {
    line.split(' ').collect()
}

/// The reload of `seed`'s random values, `setseed <seed>`.
pub fn setseed(seed: u32) -> String {
    format!("{SETSEED} {}", count(seed))
}

/// Whether `line` is a reload of [`setseed`].
pub fn is_setseed(line: &str) -> bool {
    matches!(words(line).as_slice(), [SETSEED, seed] if is_count(seed))
}

/// The name of dealt parameter `index`, `ledare_mm_<index>`.
pub fn mismatch_parameter(index: usize) -> String {
    format!("{MISMATCH}{index}")
}

/// Whether `name` is a dealt parameter's name of [`mismatch_parameter`].
pub fn is_mismatch_parameter(name: &str) -> bool {
    name.strip_prefix(MISMATCH).is_some_and(is_count)
}

/// The setting of a sample's mismatch's sign, negated where `negated`,
/// `alterparam ledare_sign=1` or `=-1`.
pub fn alterparam_sign(negated: bool) -> String {
    format!("{ALTERPARAM} {SIGN}{ASSIGN}{}", SIGNS[usize::from(negated)])
}

/// The setting of dealt parameter `parameter` ([`mismatch_parameter`]) to
/// `value`, `alterparam <parameter>=<value>`.
pub fn alterparam(parameter: &str, value: f64) -> String {
    format!("{ALTERPARAM} {parameter}{ASSIGN}{}", number(value))
}

/// Whether `line` is a setting of [`alterparam_sign`] or [`alterparam`].
pub fn is_alterparam(line: &str) -> bool {
    let words = words(line);
    let [ALTERPARAM, assignment] = words.as_slice() else {
        return false;
    };
    match assignment.split_once(ASSIGN) {
        Some((SIGN, sign)) => SIGNS.contains(&sign),
        Some((parameter, value)) => is_mismatch_parameter(parameter) && is_number(value),
        None => false,
    }
}

/// The setting of the DC value of `source`, a source's card's name of the
/// top module (`names::source`), to `value`, `alter <source> dc = <value>`.
pub fn alter(source: &str, value: f64) -> String {
    format!("{ALTER} {source} {DC} {EQUALS} {}", number(value))
}

/// Whether `line` is a setting of [`alter`].
pub fn is_alter(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [ALTER, source, DC, EQUALS, value] if is_source(source) && is_number(value)
    )
}

/// The setting of the AC magnitude of `source`, a source's card's name of
/// the top module (`names::source`), to `value`,
/// `alter <source> acmag = <value>`: of a break's probe, between the runs of
/// its analysis (ledare/toolbox/ngspice/docs/decisions.md, "A simulation that
/// breaks a loop runs its AC analysis twice in its deck, ...").
pub fn alter_ac(source: &str, value: f64) -> String {
    format!("{ALTER} {source} {ACMAG} {EQUALS} {}", number(value))
}

/// Whether `line` is a setting of [`alter_ac`].
pub fn is_alter_ac(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [ALTER, source, ACMAG, EQUALS, value] if is_source(source) && is_number(value)
    )
}

/// The save of `vectors`, `save <vector> ...`, or of none, `save `.
pub fn save<T: AsRef<str>>(vectors: &[T]) -> String {
    let vectors: Vec<&str> = vectors.iter().map(AsRef::as_ref).collect();
    format!("{SAVE} {}", vectors.join(" "))
}

/// Whether `line` is a save of [`save`] of vectors ([`is_vector`]), or of
/// none.
pub fn is_save(line: &str) -> bool {
    if line == save::<&str>(&[]) {
        return true;
    }
    match words(line).as_slice() {
        [SAVE, vectors @ ..] => !vectors.is_empty() && vectors.iter().all(|word| is_vector(word)),
        _ => false,
    }
}

/// A DC sweep of the voltage source `name` (`names::swept`) from `start`
/// to `stop` by `step`, `dc <source> <start> <stop> <step>`.
pub fn dc(name: &str, start: f64, stop: f64, step: f64) -> String {
    format!(
        "{DC} {} {} {} {}",
        swept(name),
        number(start),
        number(stop),
        number(step)
    )
}

/// Whether `line` is a sweep of [`dc`].
pub fn is_dc(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [DC, source, start, stop, step]
            if is_swept(source) && [start, stop, step].iter().all(|word| is_number(word))
    )
}

/// An AC analysis of `points` per decade from `start` to `stop`,
/// `ac dec <points> <start> <stop>`.
pub fn ac(points: u32, start: f64, stop: f64) -> String {
    format!(
        "{AC} {DECADE} {} {} {}",
        count(points),
        number(start),
        number(stop)
    )
}

/// Whether `line` is an analysis of [`ac`].
pub fn is_ac(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [AC, DECADE, points, start, stop]
            if is_count(points) && is_number(start) && is_number(stop)
    )
}

/// A transient of steps of `step` to `stop`, `tran <step> <stop>`, and,
/// where it states `stored`, from when ngspice stores it, its start where
/// none, and its greatest step: `tran <step> <stop> <from> <greatest>`.
pub fn tran(step: f64, stop: f64, stored: Option<(Option<f64>, f64)>) -> String {
    let mut line = format!("{TRAN} {} {}", number(step), number(stop));
    if let Some((from, greatest)) = stored {
        let from = from.map_or_else(|| FROM_START.to_string(), number);
        line = format!("{line} {from} {}", number(greatest));
    }
    line
}

/// Whether `line` is a transient of [`tran`].
pub fn is_tran(line: &str) -> bool {
    match words(line).as_slice() {
        [TRAN, step, stop] => is_number(step) && is_number(stop),
        [TRAN, step, stop, from, greatest] => {
            is_number(step)
                && is_number(stop)
                && (*from == FROM_START || is_number(from))
                && is_number(greatest)
        }
        _ => false,
    }
}

/// A noise analysis of the voltage of the node `output` (`names::voltage`)
/// from the source `source` of the top module (`names::noise_source`), of
/// `points` per decade from
/// `start` to `stop`, with its totals:
/// `noise v(<output>) <source> dec <points> <start> <stop> 1`.
pub fn noise(output: &str, source: &str, points: u32, start: f64, stop: f64) -> String {
    format!(
        "{NOISE} {} {} {DECADE} {} {} {} {SUMMARY}",
        voltage(output),
        noise_source(source),
        count(points),
        number(start),
        number(stop)
    )
}

/// Whether `line` is an analysis of [`noise`].
pub fn is_noise(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [NOISE, output, source, DECADE, points, start, stop, SUMMARY]
            if is_voltage(output)
                && is_noise_source(source)
                && is_count(points)
                && is_number(start)
                && is_number(stop)
    )
}

/// The write of the current plot to `path`, a file of the session's
/// (`files::plot`, `files::noise_plot`), `write <path> all`.
pub fn write_plot(path: &str) -> String {
    format!("{WRITE} {path} {ALL}")
}

/// Whether `line` is a write of [`write_plot`].
pub fn is_write_plot(line: &str) -> bool {
    matches!(words(line).as_slice(), [WRITE, path, ALL] if is_output(path, File::Plot))
}

/// The capture's setting of the file of its operating point to `path`
/// (`files::point`), `set ledare_point = <path>`.
pub fn set_point(path: &str) -> String {
    format!("{SET} {} {EQUALS} {path}", point!())
}

/// Whether `line` is a setting of [`set_point`].
pub fn is_set_point(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [SET, point!(), EQUALS, path] if is_output(path, File::Point)
    )
}

/// The capture's setting of the file of its listing to `path`
/// (`files::listing`), `set ledare_listed = <path>`.
pub fn set_listed(path: &str) -> String {
    format!("{SET} {} {EQUALS} {path}", listed!())
}

/// Whether `line` is a setting of [`set_listed`].
pub fn is_set_listed(line: &str) -> bool {
    matches!(
        words(line).as_slice(),
        [SET, listed!(), EQUALS, path] if is_output(path, File::Listed)
    )
}

/// The read-back of each finger's quantities ([`READ_BACK_PARAMETERS`]) to
/// `path` (`files::stress`), `show m : w l ... > <path>`.
pub fn read_back(path: &str) -> String {
    format!("{READ_BACK} {} {TO} {path}", READ_BACK_PARAMETERS.join(" "))
}

/// Whether `line` is a read-back of [`read_back`].
pub fn is_read_back(line: &str) -> bool {
    line.strip_prefix(&read_back(""))
        .is_some_and(|path| is_output(path, File::Stress))
}

/// Whether `line` is a control line that a formatter of this module
/// writes, whole: one of [`FIXED`], or of [`setseed`], [`alterparam_sign`],
/// [`alterparam`], [`alter`], [`alter_ac`], [`save`], [`dc`], [`ac`],
/// [`tran`], [`noise`], [`write_plot`], [`set_point`], [`set_listed`] or
/// [`read_back`].
pub fn is_control_line(line: &str) -> bool {
    FIXED.contains(&line)
        || [
            is_setseed,
            is_alterparam,
            is_alter,
            is_alter_ac,
            is_save,
            is_dc,
            is_ac,
            is_tran,
            is_noise,
            is_write_plot,
            is_set_point,
            is_set_listed,
            is_read_back,
        ]
        .iter()
        .any(|is| is(line))
}

/// A session's startup line that sets ngspice's compatibility to `word`,
/// `set ngbehavior=<word>`, its word of lower-case letters and digits: the
/// form of [`behaviour_of`] without whitespace around its `=`.
pub fn startup_behaviour(word: &str) -> String {
    format!("{SET} {STARTUP_VARIABLE}{ASSIGN}{word}")
}

/// The startup line that sets [`SQUARED_NOISE`], `set sqrnoise`.
pub fn startup_squared_noise() -> String {
    format!("{SET} {SQUARED_NOISE}")
}

/// Whether `word` is a word of [`startup_behaviour`]: lower-case letters
/// and digits.
pub fn is_behaviour(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

/// Whether `c` is horizontal whitespace, a space or a tab, which a startup
/// line may hold between `set` and its variable and around its `=`, as
/// ngspice reads one assignment.
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// `line` past `set` and the horizontal whitespace after it, where it
/// begins so.
fn after_set(line: &str) -> Option<&str> {
    line.strip_prefix(SET)?
        .strip_prefix(is_blank)
        .map(|rest| rest.trim_start_matches(is_blank))
}

/// `line` without the horizontal whitespace at its edges, which ngspice
/// reads a line past: the line that a startup line's recognizers read
/// ([`behaviour_of`], [`is_startup`]), where the compiler writes it as it
/// is, to the byte, and decides what ngspice stores by it as it is.
fn trimmed(line: &str) -> &str {
    line.trim_matches(is_blank)
}

/// The word to which `line`, a session's startup line, sets
/// [`STARTUP_VARIABLE`], where it does: past horizontal whitespace at its
/// edges ([`trimmed`]), `set`, horizontal whitespace, the variable, `=` with
/// horizontal whitespace or none around it, and the word ([`is_behaviour`])
/// (`set ngbehavior=hsa`, `set ngbehavior = hsa`, `  set ngbehavior = hsa\t`).
pub fn behaviour_of(line: &str) -> Option<&str> {
    let rest = after_set(trimmed(line))?
        .strip_prefix(STARTUP_VARIABLE)?
        .trim_start_matches(is_blank);
    let word = rest.strip_prefix(ASSIGN)?.trim_start_matches(is_blank);
    is_behaviour(word).then_some(word)
}

/// Whether `line` is a session's startup line of the forms that Ledare
/// supports, which the compiler writes as a PDK gives it and the kernel
/// runs: past horizontal whitespace at its edges ([`trimmed`]), one of
/// [`behaviour_of`], or `set`, horizontal whitespace and [`SQUARED_NOISE`]
/// ([`startup_squared_noise`]).
pub fn is_startup(line: &str) -> bool {
    after_set(trimmed(line)) == Some(SQUARED_NOISE) || behaviour_of(line).is_some()
}
