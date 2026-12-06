// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What ngspice stores of a transient whose readers read it from a later
//! time (`Tran.read_from`): from two of its greatest steps before that time,
//! with the whole transient's solution, or all of it.

/// The relative error, with ample room, of ngspice's reading of a number
/// that Ledare writes within `READ_RANGE` (`ledare_literals::float`, at most
/// 17 significant digits): a mantissa of those digits times a power of
/// ten, each normal there (inpeval.c), within a few units of the last place
/// of the number.
pub const READ_ERROR: f64 = 1e-12;

/// Where ngspice's reading of a number that Ledare writes is within
/// `READ_ERROR` of it, which it isn't near the ends of a double's range:
/// there its power of ten is subnormal, or the number itself, and its
/// reading can be off by orders, or 0.
pub const READ_RANGE: std::ops::RangeInclusive<f64> = 1e-250..=1e250;

/// The ngspice variable that a startup line may set, its value a word of
/// lower-case letters, under which a transient read from a later time is
/// stored from before it: `ngbehavior`, the compatibility in which ngspice
/// reads a deck, which the pinned PDKs set and which changes neither its
/// steps nor what it stores. Any other line stores every transient whole,
/// as a variable can change what ngspice stores of one stored from a later
/// time: `interp` writes it at multiples of its step from there (outitf.c),
/// `nostepsizelimit` makes its default greatest step a fiftieth of the
/// stored span (traninit.c), and `autostop` with a measurement can end it
/// before it stores a point; and ngspice reads a name through escapes
/// (`nostep\sizelimit`) and commands that Ledare doesn't read. A PDK's
/// model files set no option but those that
/// ledare/toolbox/ngspice/models/models.py allows.
pub const STARTUP_VARIABLE: &str = "ngbehavior";

/// The other variable that a startup line may set, alone: `sqrnoise`, under
/// which ngspice gives a noise analysis's spectra as power densities, which
/// each noise analysis unsets (deck.rs, `Analysis::command_under`), so that
/// they are amplitude densities whatever a PDK sets.
pub const SQUARED_NOISE: &str = "sqrnoise";

/// A PDK's startup line as the deck compiler writes it into a request, of
/// the startup lines that Ledare supports: `set ngbehavior=<word>`, of a line
/// that sets [`STARTUP_VARIABLE`] to a word of lower-case letters and digits,
/// and `set sqrnoise` ([`SQUARED_NOISE`]), each of `set` and the variable,
/// `=` and the word, with any whitespace between them, as ngspice reads one
/// assignment (`set ngbehavior = hsa` too); or why it is neither. The kernel
/// runs a session of these forms of them alone
/// (ledare/toolbox/ngspice/solver/commands.rs, `compiled_startup`), so that
/// what the compiler writes and what the kernel runs agree.
pub fn startup_line(line: &str) -> Result<String, String> {
    let set = line
        .trim()
        .strip_prefix("set")
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(str::trim);
    if set == Some(SQUARED_NOISE) {
        return Ok(format!("set {SQUARED_NOISE}"));
    }
    let assignment = set
        .and_then(|rest| rest.split_once('='))
        .map(|(name, word)| (name.trim(), word.trim()))
        .filter(|(name, word)| {
            *name == STARTUP_VARIABLE
                && !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    match assignment {
        Some((name, word)) => Ok(format!("set {name}={word}")),
        None => Err(format!(
            "{} isn't a startup line that Ledare supports, set {STARTUP_VARIABLE}=<word> or set \
             {SQUARED_NOISE}",
            ledare_literals::quoted(line)
        )),
    }
}

/// What of a transient ngspice stores: from when, ngspice's tstart, and the
/// greatest step that the transient then states, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stored {
    pub from_s: Option<f64>,
    pub max_step_s: Option<f64>,
}

/// Whether `line`, a line of a session's startup file, is one under which
/// a transient read from a later time is stored from before it: `set
/// ngbehavior=<word>`, as it stands, its word of lower-case letters and
/// digits (`STARTUP_VARIABLE`).
pub fn keeps_storing(line: &str) -> bool {
    line.strip_prefix("set ")
        .and_then(|rest| rest.strip_prefix(STARTUP_VARIABLE))
        .and_then(|rest| rest.strip_prefix('='))
        .is_some_and(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// What ngspice stores of a transient of steps of `step_s`, stopping at
/// `stop_s`, of steps of at most `max_step_s` where it states one, whose
/// readers read it from `read_from_s` on, under the startup lines
/// `spiceinit`: from two of its greatest steps before `read_from_s`, with
/// the same solution as the whole transient's, or from 0 as it states it.
///
/// ngspice stores each accepted time point at or after the time from which
/// it stores (dctran.c), and no step exceeds the greatest, so a point falls
/// within a greatest step after it, before `read_from_s`, at which the
/// readers interpolate (signoff/measure/extract.rs's `period`). That holds
/// of ngspice's readings of the numbers, which aren't exact (inpeval.c), so
/// this stores from a later time only where every number is within
/// `READ_RANGE` and holds by more than `READ_ERROR` of each; the second
/// step is that margin. A transient that states no greatest step takes
/// ngspice's, which depends on the time from which it stores: the step,
/// where below a fiftieth of the stored span, else that fiftieth
/// (traninit.c). Where the whole transient's is its step, by more than
/// `READ_ERROR`, this states it as the step, which ngspice reads as it
/// reads the step, to the bit; where it may be the fiftieth, which ngspice
/// computes of its reading of the stop and no written number is sure to
/// read back as, ngspice stores the whole transient, as it does where the
/// margin doesn't hold, where a stated greatest step isn't above 0, and
/// where a line of `spiceinit` isn't one that it knows to keep what ngspice
/// stores (`keeps_storing`).
pub fn stored(
    step_s: f64,
    stop_s: f64,
    max_step_s: Option<f64>,
    read_from_s: Option<f64>,
    spiceinit: &[String],
) -> Stored {
    let whole = Stored {
        from_s: None,
        max_step_s,
    };
    let Some(start_s) = read_from_s else {
        return whole;
    };
    if !spiceinit.iter().all(|line| keeps_storing(line)) {
        return whole;
    }
    let read = |x: f64| READ_RANGE.contains(&x);
    let (below, above) = (1.0 - READ_ERROR, 1.0 + READ_ERROR);
    if !(read(step_s) && read(stop_s) && max_step_s.is_none_or(read)) {
        return whole;
    }
    let greatest = match max_step_s {
        Some(stated) => stated,
        None if step_s * above < stop_s * below / 50.0 => step_s,
        None => return whole,
    };
    let from = start_s - 2.0 * greatest;
    // ngspice's first stored point is below its reading of `from` plus its
    // reading of the greatest step, which is at most `start_s`; and it
    // refuses a time from which it stores at or after its stop.
    if !(read(from)
        && (from + greatest) * (1.0 + 2.0 * READ_ERROR) <= start_s
        && from * above < stop_s * below)
    {
        return whole;
    }
    Stored {
        from_s: Some(from),
        max_step_s: Some(greatest),
    }
}
