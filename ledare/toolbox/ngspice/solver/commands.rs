// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The commands that the kernel lets ngspice run: those that Ledare's deck
//! compiler writes (ledare/toolbox/ngspice/compile: `deck.rs`'s deck, its
//! analyses' commands and `captured`, `readback.rs`, `stored.rs`'s startup
//! line, and the merge's member prefixes), as it writes them, line for line
//! (`refused`). The kernel refuses a request of any other before ngspice
//! runs, so that what ngspice states of each analysis (`STATUS`) reaches it,
//! as it rests on the decks that the compiler writes: a deck could otherwise
//! pause an analysis (`stop`), resume one (`resume`), send ngspice's
//! statements of one to a file (`>&`), print to its error stream itself
//! (`echo ... > /dev/stderr`, `shell`), or run another script (`source`) or
//! its netlist's analyses (`run`). It reads a deck as ngspice collects its
//! commands (src/frontend/inp.c, `inp_spsource`): of a line that begins,
//! past its indentation and whatever the case, with `.control`, `.endc`,
//! `*#`, `.title`, `.include`, `.inc` or `.lib`, and the deck's title, which
//! makes it a script where it begins with `*ng_script`. The files that a
//! deck includes are the pinned PDKs' models, which the compiler names
//! alone ([`model_file`]), whose content it doesn't read: Ledare pins them.

use super::{MODELS, OUTPUT};

/// The variable that a session's startup line sets to a word, as the deck
/// compiler writes it, `set ngbehavior=<word>` (`stored.rs`'s
/// `STARTUP_VARIABLE`, whose `startup_line` canonicalizes a PDK's line).
const STARTUP_VARIABLE: &str = "ngbehavior";

/// The other startup line that the deck compiler writes, as it writes it
/// (`stored.rs`'s `SQUARED_NOISE`).
const SQUARED_NOISE: &str = "set sqrnoise";

/// The capture of each seed's operating point, whose messages, and
/// ngspice's statements of it, go to a file of the session's, so that its
/// failure fails no session (`deck.rs`'s `captured`).
const CAPTURE: &str = "op >& ledare_capture.log";

/// The line after the capture's operating point and the options that
/// restore the deck's own, which writes it or the mark of none.
const CAPTURED: &str = "if $sim_status = 0";

/// The capture's listing of each device (`deck.rs`'s `LISTED`).
const LISTED: &str = concat!(
    "show m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , ",
    "d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i",
    " > $ledare_listed"
);

/// The read-back of each finger's stress, before the file that it is
/// written to (`readback.rs`'s `written`).
const SHOWN: &str = "show m : w l sa sb nf delvto mulu0 > ";

/// The control lines that the deck compiler writes as they are, among them
/// `save `, its save of no vector (`deck.rs`'s `analysis_saves`), and `set
/// plainwrite` and `unset plainwrite`, between which a deck that holds a
/// switch writes each of its plots.
const COMPILED: [&str; 34] = [
    "set filetype=binary",
    "optran 1 1 1 0 0 0",
    "mc_source",
    "save ",
    "destroy all",
    "delete all",
    "op",
    "unset sqrnoise",
    "setplot next",
    "setplot previous",
    "option klu",
    "option sparse",
    "option method=trap",
    "option method=gear",
    "option reltol=1e-3",
    "option reltol=1e-6",
    "option reltol=1e-9",
    "option vntol=1e-6",
    "option vntol=1e-12",
    "set show_exact",
    "unset show_exact",
    "set plainwrite",
    "unset plainwrite",
    "set ledare_status = $sim_status",
    CAPTURE,
    CAPTURED,
    "write $ledare_point all",
    "else",
    "let no_operating_point = 1",
    "setscale no_operating_point",
    "write $ledare_point no_operating_point",
    "echo no operating point > $ledare_listed",
    "end",
    "set sim_status = $ledare_status",
];

/// Of the capture, the lines that the compiler writes as they are besides
/// [`COMPILED`]: its listing and the end of its variables.
const CAPTURE_LINES: [&str; 2] = [LISTED, "unset ledare_status ledare_point ledare_listed"];

/// Whether `word` is a number as the deck compiler writes one
/// (`ledare_literals::float`, or an integer): an optional minus, digits,
/// optionally a point and digits, and optionally `e`, a sign or none, and
/// digits.
fn number(word: &str) -> bool {
    let unsigned = word.strip_prefix('-').unwrap_or(word);
    let (mantissa, exponent) = match unsigned.split_once('e') {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    integer(whole)
        && fraction.is_none_or(integer)
        && exponent
            .is_none_or(|exponent| integer(exponent.strip_prefix(['-', '+']).unwrap_or(exponent)))
}

/// Whether `word` is a nonnegative integer, of decimal digits.
fn integer(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether `word` is a name as the netlister writes one: letters, digits
/// and underscores.
fn identifier(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Whether `word` is a node's path, names separated by points, each of
/// letters, digits, underscores and, past its first character, `#`.
fn node(word: &str) -> bool {
    word.split('.').all(|name| {
        name.bytes().next().is_some_and(|first| first != b'#')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'#')
    })
}

/// The vectors of its own that a noise analysis saves (`deck.rs`'s
/// `NOISE_VECTORS`).
const NOISE_VECTORS: [&str; 4] = [
    "onoise_spectrum",
    "inoise_spectrum",
    "onoise_total",
    "inoise_total",
];

/// Whether `word` is a vector that the compiler saves: a node's voltage,
/// `v(<node>)`, a source's current, `i(<node>)`, one of a noise analysis's
/// own ([`NOISE_VECTORS`]), or a device's noise total,
/// `onoise_total.<device>` or `onoise_total_<device>` and the totals of its
/// parts, `.id` and `.1overf` (`deck.rs`'s `noise_totals`). A probe is a
/// node's voltage (ledare/sim/compile/probed.rs).
fn vector(word: &str) -> bool {
    if NOISE_VECTORS.contains(&word) {
        return true;
    }
    let inner = word
        .strip_prefix("v(")
        .or_else(|| word.strip_prefix("i("))
        .and_then(|rest| rest.strip_suffix(')'))
        .or_else(|| word.strip_prefix("onoise_total."))
        .or_else(|| word.strip_prefix("onoise_total_"));
    inner.is_some_and(node)
}

/// Whether `word` is a source's name, as the compiler alters and sweeps one:
/// `V` or `I` and the netlister's name.
fn source(word: &str) -> bool {
    word.strip_prefix(['V', 'I'])
        .is_some_and(|name| name.is_empty() || identifier(name))
}

/// The files of a session's directory that the compiler writes, each by
/// its own command ([`output`]).
#[derive(Clone, Copy)]
enum File {
    /// A seed's plot of an analysis, `<seed>_<index>.raw`, or a noise
    /// analysis's totals, `<seed>_<index>_noise.raw`, by `write`.
    Plot,
    /// A seed's operating point, `<seed>_op.raw`, the capture's
    /// `ledare_point`.
    Point,
    /// A seed's listing of each device, `<seed>_devices.show`, the capture's
    /// `ledare_listed`.
    Listed,
    /// The read-back of a seed's stress, `stress_<seed>.show`, or of its
    /// negated mismatch, `stress_<seed>n.show`, by `show`.
    Stress,
}

/// Whether `path` is a file of the session's directory, `file`, as the
/// compiler names it: [`OUTPUT`], a separator, a merged session's member's
/// prefix, `m<position>_`, or none, and the file's name.
fn output(path: &str, file: File) -> bool {
    let Some(name) = path
        .strip_prefix(OUTPUT)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    let name = name
        .strip_prefix('m')
        .and_then(|rest| rest.split_once('_'))
        .filter(|(position, _)| integer(position))
        .map_or(name, |(_, rest)| rest);
    match file {
        File::Plot => name
            .strip_suffix("_noise.raw")
            .or_else(|| name.strip_suffix(".raw"))
            .and_then(|both| both.split_once('_'))
            .is_some_and(|(seed, index)| integer(seed) && integer(index)),
        File::Point => name.strip_suffix("_op.raw").is_some_and(integer),
        File::Listed => name.strip_suffix("_devices.show").is_some_and(integer),
        File::Stress => name
            .strip_prefix("stress_")
            .and_then(|rest| rest.strip_suffix(".show"))
            .is_some_and(|tag| integer(tag.strip_suffix('n').unwrap_or(tag))),
    }
}

/// Whether `line`, a whole line of a deck's control section, is one that
/// the deck compiler writes, as it writes it: one of [`COMPILED`] or
/// [`CAPTURE_LINES`], or a command of words of its own, each of the shape
/// that the compiler gives it: a seed's `setseed <seed>`, `alterparam
/// ledare_sign=1` or `=-1` and `alterparam ledare_mm_<index>=<value>`; a
/// shared session's `alter <source> dc = <value>`; a `save` of vectors; an
/// analysis, `dc <source> <start> <stop> <step>`, `ac dec
/// <points> <start> <stop>`, `tran <step> <stop>` or `tran <step> <stop>
/// <from> <greatest step>`, and `noise v(<node>) <source> dec <points>
/// <start> <stop> 1`; a `write` of a plot to a file of the session's
/// ([`output`]); the capture's files; and the read-back of each finger's
/// stress to one.
pub fn compiled_line(line: &str) -> bool {
    if COMPILED.contains(&line) || CAPTURE_LINES.contains(&line) {
        return true;
    }
    if let Some(path) = line.strip_prefix(SHOWN) {
        return output(path, File::Stress);
    }
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        ["setseed", seed] => integer(seed),
        ["alterparam", assignment] => match assignment.split_once('=') {
            Some(("ledare_sign", sign)) => sign == "1" || sign == "-1",
            Some((name, value)) => {
                name.strip_prefix("ledare_mm_").is_some_and(integer) && number(value)
            }
            None => false,
        },
        ["alter", name, "dc", "=", value] => source(name) && number(value),
        ["save", vectors @ ..] => !vectors.is_empty() && vectors.iter().all(|word| vector(word)),
        ["dc", name, start, stop, step] => {
            source(name) && [start, stop, step].iter().all(|word| number(word))
        }
        ["ac", "dec", points, start, stop] => integer(points) && number(start) && number(stop),
        ["tran", step, stop] => number(step) && number(stop),
        ["tran", step, stop, from, greatest] => {
            [step, stop, from, greatest].iter().all(|word| number(word))
        }
        ["noise", measured, name, "dec", points, start, stop, "1"] => {
            measured
                .strip_prefix("v(")
                .and_then(|rest| rest.strip_suffix(')'))
                .is_some_and(node)
                && source(name)
                && integer(points)
                && number(start)
                && number(stop)
        }
        ["write", path, "all"] => output(path, File::Plot),
        ["set", "ledare_point", "=", path] => output(path, File::Point),
        ["set", "ledare_listed", "=", path] => output(path, File::Listed),
        _ => false,
    }
}

/// Whether `line` is a session's startup line as the deck compiler writes
/// one: `set ngbehavior=<word>`, its word of lower-case letters and digits,
/// or `set sqrnoise`.
pub fn compiled_startup(line: &str) -> bool {
    line == SQUARED_NOISE
        || line
            .strip_prefix("set ")
            .and_then(|rest| rest.strip_prefix(STARTUP_VARIABLE))
            .and_then(|rest| rest.strip_prefix('='))
            .is_some_and(|word| {
                !word.is_empty()
                    && word
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
}

/// Whether `line`, outside a control section, is a card by which the deck
/// compiler includes a file of the pinned models: `.include
/// "@LEDARE_MODELS@/<path>"`, its path of names, none `.` or `..`, of
/// letters, digits and `_.+-`.
fn model_file(line: &str) -> bool {
    line.strip_prefix(".include \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .and_then(|path| path.strip_prefix(MODELS))
        .and_then(|path| path.strip_prefix('/'))
        .is_some_and(|path| {
            path.split('/').all(|name| {
                !name.is_empty()
                    && name != "."
                    && name != ".."
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte))
            })
        })
}

/// Why the kernel refuses to run a request of `deck` and the startup lines
/// `startup`, before ngspice runs: a line that runs a command, or that makes
/// ngspice run one, that the deck compiler doesn't write as it writes it;
/// none of a deck that the compiler wrote. Each startup line must be one
/// that it writes ([`compiled_startup`]). The deck's title must not make it
/// a script (`*ng_script`). Outside its control section, a line that begins,
/// past its indentation and whatever the case, with `.control` must be
/// `.control` itself, which begins it; with `.endc`, `*#` (which ngspice
/// runs as a command, as it does a `pre_` command before it parses the
/// circuit), or `.title` is refused; and with `.include`, `.inc` or `.lib`
/// must include a file of the models as the compiler does ([`model_file`]).
/// Within it, a line that begins with `.endc` must be `.endc` itself, which
/// ends it, and each other line must be blank or one that the compiler
/// writes ([`compiled_line`]), whole, of no other whitespace; and the
/// capture's operating point must be followed, past its options, by
/// [`CAPTURED`].
pub fn refused(deck: &str, startup: &[String]) -> Option<String> {
    let refusal = |place: &str, line: &str| {
        format!(
            "the kernel runs no command that Ledare's deck compiler doesn't write, and {place} \
             has one: {line}"
        )
    };
    if let Some(line) = startup.iter().find(|line| !compiled_startup(line)) {
        return Some(refusal("the session's .spiceinit", line));
    }
    let lines: Vec<&str> = deck.split('\n').collect();
    if lines[0]
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("*ng_script")
    {
        return Some(refusal("the deck's title", lines[0]));
    }
    let mut control = false;
    for (at, &line) in lines.iter().enumerate().skip(1) {
        let card = line.trim_start().to_ascii_lowercase();
        if control {
            if card.starts_with(".endc") {
                if line != ".endc" {
                    return Some(refusal("the deck's control section", line));
                }
                control = false;
                continue;
            }
            if line.is_empty() {
                continue;
            }
            if !compiled_line(line) {
                return Some(refusal("the deck's control section", line));
            }
            if line == CAPTURE {
                let next = lines[at + 1..]
                    .iter()
                    .find(|next| !next.starts_with("option "))
                    .copied();
                if next != Some(CAPTURED) {
                    return Some(refusal(
                        "the deck's control section",
                        &format!("{CAPTURE}, which no {CAPTURED} follows"),
                    ));
                }
            }
            continue;
        }
        if card.starts_with(".control") {
            if line != ".control" {
                return Some(refusal("the deck, outside its control section,", line));
            }
            control = true;
            continue;
        }
        let included = [".include", ".inc", ".lib"]
            .iter()
            .any(|word| card.starts_with(word));
        let commands = [".endc", ".title"]
            .iter()
            .any(|word| card.starts_with(word))
            || line.trim_start().starts_with("*#");
        if commands || (included && !model_file(line)) {
            return Some(refusal("the deck, outside its control section,", line));
        }
    }
    None
}
