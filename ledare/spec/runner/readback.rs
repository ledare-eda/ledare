// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What ngspice simulated of Ledare's estimate of each finger's stress,
//! read back from its own state after each seed's analyses, held to the
//! estimate before any result reaches a type's advance or extraction, and
//! before a sign-off pool's readings decode it (signoff/measure/prepared.rs
//! calls `checked`), and of the sessions simulated in process, through
//! `ledare.spec._readback` (preparation.py): the one implementation, in the
//! words of the Python check that it replaced: each BSIM4 instance's
//! delvto and mulu0 to `shift` of its own w, l, sa and sb at its session's
//! scale, within `TOLERANCE` of the size of the terms that give them, of a
//! Monte Carlo sample that deals mismatch the mean of its circuit's and its
//! circuit's with every dealt value negated, and ngspice's counts of
//! instances to those that the netlist wrote (ledare/sim/readback.py).

use std::collections::BTreeMap;

use ledare_literals::quoted;
use python_format::{format_g, format_general};

/// What an instance's record holds, as ngspice names its BSIM4 instance
/// parameters.
pub const PARAMETERS: [&str; 7] = ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"];

/// How far ngspice's delvto and mulu0 may be from `shift`'s, relative to
/// the size of the terms that give them, some 45 times a double's rounding.
pub const TOLERANCE: f64 = 1e-14;

/// The suffix of the tag of a sample's read-back of its circuit with every
/// dealt value negated.
pub const NEGATED: &str = "n";

/// The source that decks read back by, ngspice's `show`.
pub const SOURCE: &str = "show";

/// BSIM4's stress coefficients of one cell (`stress.Coefficients`): KVTH0
/// in V m, and KU0, WKVTH0, WKU0 and SAREF in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub kvth0: f64,
    pub ku0: f64,
    pub wkvth0: f64,
    pub wku0: f64,
    pub reference: f64,
}

/// The coefficients of `block`'s estimates of a finger's stress, by cell,
/// which what ngspice read back of its sessions is held to.
pub fn coefficients(block: &crate::BlockUnderTest) -> BTreeMap<String, Coefficients> {
    block
        .cells
        .iter()
        .map(|found| {
            (
                found.cell.clone(),
                Coefficients {
                    kvth0: found.kvth0,
                    ku0: found.ku0,
                    wkvth0: found.wkvth0,
                    wku0: found.wku0,
                    reference: found.reference,
                },
            )
        })
        .collect()
}

/// The rise of the Vth0 of a finger and the factor of its mobility, with
/// the coefficients times `scale`, as ledare/sim/stress.py's `shift`
/// computes them, operation for operation.
pub fn shift(c: &Coefficients, w: f64, l: f64, sa: f64, sb: f64, scale: f64) -> (f64, f64) {
    let od = 1.0 / (sa + l / 2.0) + 1.0 / (sb + l / 2.0);
    let reference = 2.0 / (c.reference + l / 2.0);
    let vth = scale * c.kvth0 / (1.0 + c.wkvth0 / w) * (od - reference);
    let ku0 = scale * c.ku0 / (1.0 + c.wku0 / w);
    (vth, (1.0 + ku0 * od) / (1.0 + ku0 * reference))
}

/// A BSIM4 instance as ngspice has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub name: String,
    pub device: String,
    pub model: String,
    pub w: f64,
    pub l: f64,
    pub sa: f64,
    pub sb: f64,
    pub nf: f64,
    pub delvto: f64,
    pub mulu0: f64,
}

impl Instance {
    fn get(&self, parameter: &str) -> f64 {
        match parameter {
            "w" => self.w,
            "l" => self.l,
            "sa" => self.sa,
            "sb" => self.sb,
            "nf" => self.nf,
            "delvto" => self.delvto,
            _ => self.mulu0,
        }
    }
}

/// Whether `line` is a block's header, " <device>: <its title>", and its
/// device.
fn header(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(' ')?;
    let end = rest.find(char::is_whitespace)?;
    let device = rest[..end].strip_suffix(':')?;
    let after = &rest[end..];
    let mut chars = after.chars();
    (!device.is_empty()
        && chars.next() == Some(' ')
        && chars.next().is_some_and(|c| !c.is_whitespace()))
    .then_some(device)
}

/// A block's row, " <name> <value> ...", spaces between, after at least
/// one and before none: its name and its values.
fn row(line: &str) -> Option<(&str, Vec<&str>)> {
    let rest = line.trim_start_matches(' ');
    if rest.len() == line.len() || rest.ends_with(' ') {
        return None;
    }
    let parts: Vec<&str> = rest.split(' ').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 || parts.iter().any(|part| part.contains(char::is_whitespace)) {
        return None;
    }
    Some((parts[0], parts[1..].to_vec()))
}

/// Whether `value` is a number as `show` prints it with `show_exact`.
fn is_number(value: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
    let (mantissa, exponent) = match unsigned.split_once('e') {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let whole = match mantissa.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(mantissa),
    };
    whole && exponent.is_none_or(|exponent| exponent.strip_prefix(['-', '+']).is_some_and(digits))
}

/// The instances that `show m : <PARAMETERS>`, after `set show_exact`,
/// wrote in `text`, in blocks of instances of one device; or why it doesn't,
/// naming `what` and the line.
pub fn shown(text: &str, what: &str) -> Result<Vec<Instance>, String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let refused = |at: usize, why: &str| {
        let line = lines
            .get(at)
            .map_or_else(|| "its end".to_string(), |line| quoted(line));
        format!("{what}: line {}: {why}: {line}", at + 1)
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let device = header(lines[at]).ok_or_else(|| refused(at, "not a block's header"))?;
        at += 1;
        let mut values: BTreeMap<&str, (Vec<&str>, usize)> = BTreeMap::new();
        let mut count = 0;
        for name in ["device", "model"].into_iter().chain(PARAMETERS) {
            let read = lines.get(at).and_then(|line| row(line));
            let Some((first, given)) = read.filter(|(first, _)| *first == name) else {
                return Err(refused(at, &format!("not the block's row of {name}")));
            };
            debug_assert_eq!(first, name);
            if name == "device" {
                count = given.len();
            } else if given.len() != count {
                return Err(refused(at, "not a value of each of the block's instances"));
            }
            values.insert(name, (given, at));
            at += 1;
        }
        if lines.get(at) != Some(&"") {
            return Err(refused(at, "not the empty line that ends a block"));
        }
        at += 1;
        for name in PARAMETERS {
            let (given, start) = &values[name];
            for value in given {
                if !is_number(value) {
                    return Err(refused(*start, &format!("{} is no number", quoted(value))));
                }
            }
        }
        for column in 0..count {
            let number = |name: &str| -> f64 {
                values[name].0[column]
                    .parse()
                    .expect("a number that is_number takes parses")
            };
            found.push(Instance {
                name: values["device"].0[column].to_string(),
                device: device.to_string(),
                model: values["model"].0[column].to_string(),
                w: number("w"),
                l: number("l"),
                sa: number("sa"),
                sb: number("sb"),
                nf: number("nf"),
                delvto: number("delvto"),
                mulu0: number("mulu0"),
            });
        }
    }
    Ok(found)
}

/// The tags of a seed's read-backs: its own, and with `negated`, of a seed
/// above 0, its circuit's with every dealt value negated.
pub fn tags(seed: u32, negated: bool) -> Vec<String> {
    if negated && seed > 0 {
        vec![seed.to_string(), format!("{seed}{NEGATED}")]
    } else {
        vec![seed.to_string()]
    }
}

/// The cell of a model as ngspice names it: without its bin's suffix.
pub fn cell(model: &str) -> &str {
    match model.rsplit_once('.') {
        Some((cell, bin)) if !bin.is_empty() && bin.bytes().all(|b| b.is_ascii_digit()) => cell,
        _ => model,
    }
}

/// What read-backs showed: how many BSIM4 instances they read, how many of
/// them took a stress, the scales that their delvto shows, each once, and
/// each problem, naming the instance and what ngspice had.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    pub instances: usize,
    pub fingers: usize,
    pub scales: Vec<f64>,
    pub problems: Vec<String>,
}

impl Checked {
    fn problem(problem: String) -> Checked {
        Checked {
            problems: vec![problem],
            ..Checked::default()
        }
    }

    /// `other` added to it: its counts summed, its scales each once, as a
    /// set of them holds them, and its problems after.
    pub fn add(&mut self, other: Checked) {
        self.instances += other.instances;
        self.fingers += other.fingers;
        for scale in other.scales {
            if !self.scales.iter().any(|s| s.to_bits() == scale.to_bits()) {
                self.scales.push(scale);
            }
        }
        self.problems.extend(other.problems);
    }
}

/// The seeds whose analyses a result's outputs, by their `names`, hold, each
/// once, in increasing order: each output `<seed>_<index>.raw`
/// (preparation.py's `seeds`).
pub fn seeds<'a>(names: impl IntoIterator<Item = &'a String>) -> Vec<u32> {
    let mut found: Vec<u32> = names
        .into_iter()
        .filter_map(|name| {
            let (seed, rest) = name.strip_suffix(".raw")?.split_once('_')?;
            let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
            (digits(seed) && digits(rest)).then(|| seed.parse().ok())?
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Holds a session's read-backs, `read` by their tags, of each of `seeds`,
/// to the estimate at its netlist's one scale, by `cells`' coefficients.
pub fn check(
    read: &BTreeMap<String, Vec<Instance>>,
    seeds: &[u32],
    negated: bool,
    scales: &[f64],
    cells: &BTreeMap<String, Coefficients>,
    mosfets: Option<u32>,
    fingers: Option<u32>,
) -> Checked {
    let mut distinct: Vec<f64> = Vec::new();
    for &scale in scales {
        if !distinct.contains(&scale) {
            distinct.push(scale);
        }
    }
    distinct.sort_by(f64::total_cmp);
    if distinct.len() > 1 {
        let shown: Vec<String> = distinct.iter().map(|s| format_g(*s)).collect();
        return Checked::problem(format!(
            "its netlist carries the estimate's scales {}, which the read-back can't tell apart: one a session",
            shown.join(" and ")
        ));
    }
    let scale = distinct.first().copied();
    let mut found = Checked::default();
    for &seed in seeds {
        let wanted = tags(seed, negated);
        let dealt = wanted.len() > 1;
        if let Some(missing) = wanted.iter().find(|tag| !read.contains_key(*tag)) {
            found.add(Checked::problem(format!(
                "seed {seed}: no read-back {}",
                quoted(missing)
            )));
            continue;
        }
        let own = &read[&wanted[0]];
        let other = if dealt { &read[&wanted[1]] } else { own };
        let names = |instances: &[Instance]| -> Vec<String> {
            instances.iter().map(|i| i.name.clone()).collect()
        };
        if names(own) != names(other) {
            found.add(Checked::problem(format!(
                "seed {seed}: its circuit with the dealt values negated has other instances"
            )));
            continue;
        }
        let bsim4: Vec<&Instance> = own
            .iter()
            .filter(|i| i.device.starts_with("BSIM4"))
            .collect();
        let applies = bsim4
            .iter()
            .filter(|i| i.sa > 0.0 && i.sb > 0.0 && i.nf == 1.0)
            .count();
        if let Some(mosfets) = mosfets
            && bsim4.len() != mosfets as usize
        {
            found.add(Checked::problem(format!(
                "seed {seed}: ngspice built {} BSIM4 instances, where the netlist writes {mosfets} MOSFETs",
                bsim4.len()
            )));
        }
        if let Some(fingers) = fingers
            && applies != fingers as usize
        {
            found.add(Checked::problem(format!(
                "seed {seed}: the stress applies to {applies} of ngspice's instances, by their sa, sb and nf, where the netlist writes {fingers} such fingers"
            )));
        }
        for (a, b) in own.iter().zip(other) {
            found.add(instance(seed, a, dealt.then_some(b), scale, cells));
        }
    }
    found
}

/// Python's `repr` of a float, as the check's words have always written one.
fn r(value: f64) -> String {
    ledare_literals::float(value)
}

fn instance(
    seed: u32,
    own: &Instance,
    negated: Option<&Instance>,
    scale: Option<f64>,
    cells: &BTreeMap<String, Coefficients>,
) -> Checked {
    let one = |problem: String| Checked {
        instances: 1,
        problems: vec![problem],
        ..Checked::default()
    };
    let at = format!("seed {seed}: {} ({})", own.name, own.model);
    if !own.device.starts_with("BSIM4") {
        return one(format!("{at} is a {} instance, not BSIM4's", own.device));
    }
    let Some(coefficients) = cells.get(cell(&own.model)) else {
        return one(format!("{at}: its model is no MOSFET class's cell's"));
    };
    let other = negated.unwrap_or(own);
    for (instance, negation) in [(own, ""), (other, " with the dealt values negated")] {
        for p in PARAMETERS {
            let value = instance.get(p);
            if !value.is_finite() {
                return one(format!("{at}: {p} {}{negation}, not finite", r(value)));
            }
        }
    }
    let mut problems: Vec<String> = ["w", "l", "sa", "sb", "nf"]
        .iter()
        .filter(|p| own.get(p) != other.get(p))
        .map(|p| {
            format!(
                "{at}: {p} {}, and {} with the dealt values negated",
                r(own.get(p)),
                r(other.get(p))
            )
        })
        .collect();
    let finger = own.sa > 0.0 && own.sb > 0.0 && own.nf == 1.0;
    if finger && scale.is_none() {
        problems.push(format!(
            "{at} has sa and sb, but its session's netlist carries no scale of the estimate"
        ));
        return Checked {
            instances: 1,
            fingers: 1,
            scales: Vec::new(),
            problems,
        };
    }
    // Python's `scale or 0.0`: a scale of -0.0 is 0.0.
    let given = match scale {
        Some(scale) if scale != 0.0 => scale,
        _ => 0.0,
    };
    let (vth, mobility, unit, terms) = if finger {
        let (vth, mobility) = shift(coefficients, own.w, own.l, own.sa, own.sb, given);
        let (unit, _) = shift(coefficients, own.w, own.l, own.sa, own.sb, 1.0);
        (vth, mobility, unit, self::terms(coefficients, own))
    } else {
        (0.0, 1.0, 0.0, 0.0)
    };
    // Of a sample, the mean of its circuit's and its circuit's with the
    // dealt values negated, which is the stress alone.
    let delvto = (own.delvto + other.delvto) / 2.0;
    let mulu0 = (own.mulu0 + other.mulu0) / 2.0;
    let place = if finger {
        format!("at scale {}", format_g(given))
    } else {
        "where it takes none".to_string()
    };
    let mut failed = Vec::new();
    for (what, got, want, size) in [
        (
            "delvto",
            delvto,
            vth,
            terms * given.abs() + own.delvto.abs() + other.delvto.abs(),
        ),
        (
            "mulu0",
            mulu0,
            mobility,
            mobility.abs() + own.mulu0.abs() + other.mulu0.abs(),
        ),
    ] {
        let had = match negated {
            None => r(own.get(what)),
            Some(_) => format!(
                "{} and {} with the dealt values negated",
                r(own.get(what)),
                r(other.get(what))
            ),
        };
        let bound = TOLERANCE * size;
        if ![got, want, bound].iter().all(|x| x.is_finite()) {
            problems.push(format!(
                "{at}: {what} {had}, which holds no finite comparison with the estimate {place}, {}",
                r(want)
            ));
            failed.push(what);
        } else if (got - want).abs() > bound {
            problems.push(format!(
                "{at}: {what} {had}, where the estimate {place} gives {}",
                r(want)
            ));
            failed.push(what);
        }
    }
    let rounding = TOLERANCE * (terms + own.delvto.abs() + other.delvto.abs());
    // `not abs(unit) > rounding`, as Python compares it, so that a NaN
    // shows no scale.
    let shows = finger && unit.abs() > rounding;
    let scales = if !shows {
        Vec::new()
    } else if !failed.contains(&"delvto") {
        vec![given + 0.0]
    } else {
        let ratio = delvto / unit;
        if ratio.is_finite() {
            let written = format_general(ratio, 12);
            let parsed: f64 = written.parse().expect("Python's format of a finite float");
            vec![parsed + 0.0]
        } else {
            Vec::new()
        }
    };
    Checked {
        instances: 1,
        fingers: usize::from(finger),
        scales,
        problems,
    }
}

/// The size of the terms of the rise of a finger's Vth0 at scale 1, against
/// which its rounding is held: |KVTH0 / (1 + WKVTH0 / W)| (OD + OD_ref).
fn terms(c: &Coefficients, i: &Instance) -> f64 {
    let od = 1.0 / (i.sa + i.l / 2.0) + 1.0 / (i.sb + i.l / 2.0);
    let reference = 2.0 / (c.reference + i.l / 2.0);
    (c.kvth0 / (1.0 + c.wkvth0 / i.w)).abs() * (od + reference)
}

/// `check` of a session's result, its `outputs` by their names, which the
/// source called `read_back` wrote, each `stress_<tag>.show`; or why it
/// can't be read.
#[allow(clippy::too_many_arguments)]
pub fn checked(
    outputs: &BTreeMap<String, Vec<u8>>,
    read_back: &str,
    seeds: &[u32],
    negated: bool,
    scales: &[f64],
    cells: &BTreeMap<String, Coefficients>,
    mosfets: Option<u32>,
    fingers: Option<u32>,
) -> Result<Checked, String> {
    if read_back != SOURCE {
        return Err(format!(
            "the session was read back by {}, which isn't this run's source of ngspice's instances ({})",
            quoted(read_back),
            quoted(SOURCE)
        ));
    }
    let mut read = BTreeMap::new();
    for &seed in seeds {
        for tag in tags(seed, negated) {
            let output = format!("stress_{tag}.show");
            let bytes = outputs
                .get(&output)
                .ok_or_else(|| format!("the result has no {output}"))?;
            let text = std::str::from_utf8(bytes)
                .map_err(|error| format!("{output} isn't UTF-8: {error}"))?;
            read.insert(tag, shown(text, &output)?);
        }
    }
    Ok(check(
        &read, seeds, negated, scales, cells, mosfets, fingers,
    ))
}

/// The error of `found`'s problems, of `session`, where it has any, which
/// preparation.py raises as ledare/sim/readback.py's `ReadbackError`.
pub fn problems(found: &Checked, session: &str) -> Option<String> {
    refusal(&found.problems, session)
}

/// The error of `problems`, what a session's read-backs found wrong of what
/// its netlist states (its records'), of `session`, where there are any: the
/// first, the rest counted.
pub fn refusal(problems: &[String], session: &str) -> Option<String> {
    let first = problems.first()?;
    let more = problems.len() - 1;
    Some(format!(
        "{session}: ngspice didn't simulate Ledare's estimate of each finger's stress as its netlist states it: {first}{}",
        if more > 0 {
            format!(" (and {more} more)")
        } else {
            String::new()
        }
    ))
}
