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
//! alone ([`is_model_include`]), whose content it doesn't read: Ledare pins
//! them. The names, paths and files that a command holds are those of the
//! words that the compiler writes them through (`deck_words`, of the
//! circuit's names), so that whatever the compiler may write, the kernel
//! runs.

use deck_words::{File, is_model_include, is_node, is_output, is_source, is_vector};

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
/// ([`is_output`]); the capture's files; and the read-back of each finger's
/// stress to one. Its names, paths and files are those of the words that
/// the compiler writes them through (`deck_words`): a node's ([`is_node`]),
/// a source's ([`is_source`]), a vector's ([`is_vector`]) and a file's.
pub fn compiled_line(line: &str) -> bool {
    if COMPILED.contains(&line) || CAPTURE_LINES.contains(&line) {
        return true;
    }
    if let Some(path) = line.strip_prefix(SHOWN) {
        return is_output(path, File::Stress);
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
        ["alter", name, "dc", "=", value] => is_source(name) && number(value),
        ["save", vectors @ ..] => !vectors.is_empty() && vectors.iter().all(|word| is_vector(word)),
        ["dc", name, start, stop, step] => {
            name.starts_with('V')
                && is_source(name)
                && [start, stop, step].iter().all(|word| number(word))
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
                .is_some_and(is_node)
                && name.starts_with('V')
                && is_source(name)
                && integer(points)
                && number(start)
                && number(stop)
        }
        ["write", path, "all"] => is_output(path, File::Plot),
        ["set", "ledare_point", "=", path] => is_output(path, File::Point),
        ["set", "ledare_listed", "=", path] => is_output(path, File::Listed),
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
/// must include a file of the models as the compiler does
/// ([`is_model_include`]).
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
        if commands || (included && !is_model_include(line)) {
            return Some(refusal("the deck, outside its control section,", line));
        }
    }
    None
}
