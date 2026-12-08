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
//! them. It knows no line of the compiler's of its own: each control line,
//! each startup line and each include is one of a recognizer of the crate
//! of words through whose formatters the compiler writes it (`deck_words`,
//! of the circuit's names), formatter beside recognizer, so that whatever
//! the compiler may write, the kernel runs; it holds only where ngspice
//! reads commands, and the order of the capture's lines.

use deck_words::{
    CAPTURED, CAPTURED_OP, CONTROL, ENDC, is_control_line, is_model_include, is_option, is_startup,
};

/// Why the kernel refuses to run a request of `deck` and the startup lines
/// `startup`, before ngspice runs: a line that runs a command, or that makes
/// ngspice run one, that the deck compiler doesn't write as it writes it;
/// none of a deck that the compiler wrote. Each startup line must be one
/// that it writes ([`is_startup`]). The deck's title must not make it
/// a script (`*ng_script`). Outside its control section, a line that begins,
/// past its indentation and whatever the case, with `.control` must be
/// `.control` itself, which begins it; with `.endc`, `*#` (which ngspice
/// runs as a command, as it does a `pre_` command before it parses the
/// circuit), or `.title` is refused; and with `.include`, `.inc` or `.lib`
/// must include a file of the models as the compiler does
/// ([`is_model_include`]).
/// Within it, a line that begins with `.endc` must be `.endc` itself, which
/// ends it, and each other line must be blank or one that the compiler
/// writes ([`is_control_line`]), whole, of no other whitespace; and the
/// capture's operating point ([`CAPTURED_OP`]) must be followed, past its
/// options ([`is_option`]), by [`CAPTURED`].
pub fn refused(deck: &str, startup: &[String]) -> Option<String> {
    let refusal = |place: &str, line: &str| {
        format!(
            "the kernel runs no command that Ledare's deck compiler doesn't write, and {place} \
             has one: {line}"
        )
    };
    if let Some(line) = startup.iter().find(|line| !is_startup(line)) {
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
            if card.starts_with(ENDC) {
                if line != ENDC {
                    return Some(refusal("the deck's control section", line));
                }
                control = false;
                continue;
            }
            if line.is_empty() {
                continue;
            }
            if !is_control_line(line) {
                return Some(refusal("the deck's control section", line));
            }
            if line == CAPTURED_OP {
                let next = lines[at + 1..]
                    .iter()
                    .find(|next| !is_option(next))
                    .copied();
                if next != Some(CAPTURED) {
                    return Some(refusal(
                        "the deck's control section",
                        &format!("{CAPTURED_OP}, which no {CAPTURED} follows"),
                    ));
                }
            }
            continue;
        }
        if card.starts_with(CONTROL) {
            if line != CONTROL {
                return Some(refusal("the deck, outside its control section,", line));
            }
            control = true;
            continue;
        }
        let included = [".include", ".inc", ".lib"]
            .iter()
            .any(|word| card.starts_with(word));
        let commands = [ENDC, ".title"].iter().any(|word| card.starts_with(word))
            || line.trim_start().starts_with("*#");
        if commands || (included && !is_model_include(line)) {
            return Some(refusal("the deck, outside its control section,", line));
        }
    }
    None
}
