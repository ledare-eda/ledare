// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checking ngspice's stress read-back `show` outputs against a
//! `SessionRequest`'s `ReadBack` specification and producing
//! `ledare.sim.Record`s (`proposals/done/pdk_packages.md`, "The read-back's
//! record").
//!
//! Parsing (`shown`), arithmetic (`shift`, `terms`, `TOLERANCE`), scale
//! formatting, and problem wording match `ledare/spec/runner/readback.rs`
//! operation for operation and word for word.

use std::collections::{BTreeMap, BTreeSet};

use ledare_literals::quoted;
use python_format::{format_g, format_general};
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{Output, ReadBack as ProtoReadBack, output};
use result_rust_proto::ledare::sim::{Count, Record, Values};

use crate::ConvertError;

/// What an instance's read-back holds, as ngspice names its BSIM4 instance
/// parameters.
pub const PARAMETERS: [&str; 7] = ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"];

/// How far ngspice's `delvto` and `mulu0` may be from [`shift`]'s, relative to
/// the size of the terms that give them, some 45 times a double's rounding.
pub const TOLERANCE: f64 = 1e-14;

/// The suffix of the tag of a sample's read-back of its circuit with every
/// dealt value negated.
pub const NEGATED: &str = "n";

/// The source that decks read back by, ngspice's `show`.
pub const SOURCE: &str = "show";

/// BSIM4's stress coefficients of one cell: `kvth0` in V m, and `ku0`,
/// `wkvth0`, `wku0`, and `reference` (`SAREF` = `SBREF`) in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub kvth0: f64,
    pub ku0: f64,
    pub wkvth0: f64,
    pub wku0: f64,
    pub reference: f64,
}

/// The rise of the Vth0 of a finger and the factor of its mobility, with the
/// coefficients times `scale`, operation for operation with
/// `ledare/spec/runner/readback.rs`'s `shift`.
#[must_use]
pub fn shift(c: &Coefficients, w: f64, l: f64, sa: f64, sb: f64, scale: f64) -> (f64, f64) {
    let od = 1.0 / (sa + l / 2.0) + 1.0 / (sb + l / 2.0);
    let reference = 2.0 / (c.reference + l / 2.0);
    let vth = scale * c.kvth0 / (1.0 + c.wkvth0 / w) * (od - reference);
    let ku0 = scale * c.ku0 / (1.0 + c.wku0 / w);
    (vth, (1.0 + ku0 * od) / (1.0 + ku0 * reference))
}

/// A BSIM4 instance as ngspice's `show` prints it.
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

/// Whether `line` is a block's header, `" <device>: <its title>"`, and its
/// device word.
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

/// A block's row, `" <name> <value> ..."`, spaces between, after at least one
/// and before none: its name and its values.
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

/// Parses the instances written by `show m : <PARAMETERS>` after
/// `set show_exact`, in blocks of instances of one device, or explains why the
/// text is rejected, naming `what` and the 1-based line number.
///
/// # Errors
///
/// Returns the parser's human-readable rejection string (stored in
/// `Record.unread`).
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
#[must_use]
pub fn tags(seed: u32, negated: bool) -> Vec<String> {
    if negated && seed > 0 {
        vec![seed.to_string(), format!("{seed}{NEGATED}")]
    } else {
        vec![seed.to_string()]
    }
}

/// The cell of a model as ngspice names it: without its bin's suffix.
#[must_use]
pub fn cell(model: &str) -> &str {
    match model.rsplit_once('.') {
        Some((cell, bin)) if !bin.is_empty() && bin.bytes().all(|b| b.is_ascii_digit()) => cell,
        _ => model,
    }
}

/// What read-backs showed: how many instances were read, how many took a
/// stress, the distinct scales shown by their `delvto`, and each problem.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    pub instances: usize,
    pub fingers: usize,
    pub scales: Vec<f64>,
    pub problems: Vec<String>,
}

impl Checked {
    fn problem(problem: String) -> Self {
        Self {
            problems: vec![problem],
            ..Self::default()
        }
    }

    /// Accumulates `other` into `self`: counts summed, scales deduplicated by
    /// bit pattern in encounter order, and problems appended.
    pub fn add(&mut self, other: Self) {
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

/// Holds a session's read-backs (`read` by tag) for `seeds` to the estimate at
/// its netlist's one scale, by `cells`' coefficients.
#[must_use]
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

/// Python's `repr` of a float, matching `ledare/spec/runner/readback.rs`.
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
/// which its rounding is held: `|KVTH0 / (1 + WKVTH0 / W)| (OD + OD_ref)`.
fn terms(c: &Coefficients, i: &Instance) -> f64 {
    let od = 1.0 / (i.sa + i.l / 2.0) + 1.0 / (i.sb + i.l / 2.0);
    let reference = 2.0 / (c.reference + i.l / 2.0);
    (c.kvth0 / (1.0 + c.wkvth0 / i.w)).abs() * (od + reference)
}

/// Extracts BSIM4 stress coefficients by cell name from a request's `ReadBack`.
///
/// # Errors
///
/// Returns [`ConvertError`] if any cell entry has an empty or duplicate cell
/// name.
pub fn coefficients_from_proto(
    spec: &ProtoReadBack,
) -> Result<BTreeMap<String, Coefficients>, ConvertError> {
    let mut cells = BTreeMap::new();
    for entry in &spec.cells {
        if entry.cell.is_empty() {
            return Err(ConvertError(
                "read_back.cells contains an entry with an empty cell name".to_string(),
            ));
        }
        let coeff = Coefficients {
            kvth0: entry.kvth0,
            ku0: entry.ku0,
            wkvth0: entry.wkvth0,
            wku0: entry.wku0,
            reference: entry.reference,
        };
        if cells.insert(entry.cell.clone(), coeff).is_some() {
            return Err(ConvertError(format!(
                "read_back.cells repeats cell {:?}",
                entry.cell
            )));
        }
    }
    Ok(cells)
}

/// Builds the whole-netlist [`Record`] (`spec.whole`, e.g. `"read_back"`).
///
/// Holds the multi-scale problem when `spec.scales` carries more than one
/// distinct scale, and nothing else otherwise.
///
/// # Errors
///
/// Returns [`ConvertError`] if `spec.whole` is empty.
pub fn whole_record(spec: &ProtoReadBack) -> Result<Record, ConvertError> {
    if spec.whole.is_empty() {
        return Err(ConvertError(
            "read_back.whole must be non-empty".to_string(),
        ));
    }
    let found = check(
        &BTreeMap::new(),
        &[],
        false,
        &spec.scales,
        &BTreeMap::new(),
        None,
        None,
    );
    Ok(Record {
        name: spec.whole.clone(),
        problems: found.problems,
        ..Default::default()
    })
}

/// Builds one seed's [`Record`] named `name` from its read-back `show` text(s).
///
/// Matches `proposals/done/pdk_packages.md` ("The read-back's record") and
/// `ledare/spec/gate/held.rs`:
/// - `shown` is run first with `"stress_<seed>.show"` (and then
///   `"stress_<seed>n.show"` when `negated_text` is `Some`), even if the whole
///   netlist's record has a problem. If either fails to parse, the record
///   carries `unread` alone and nothing else.
/// - Otherwise, if `whole_has_problems` is true, the record carries `name`
///   alone (no counts, values, or problems), as `check` visits no seed then.
/// - Otherwise, `check` runs for `seed` and populates `counts` (`fingers`,
///   `instances` in name order), `values` (`scale`, when non-empty), and
///   `problems`.
/// # Errors
///
/// Returns [`ConvertError`] if `seed == 0` is given a `negated_text` (seed 0
/// has no dealt mismatch to negate).
pub fn seed_record(
    name: &str,
    seed: u32,
    own_text: &str,
    negated_text: Option<&str>,
    spec: &ProtoReadBack,
    cells: &BTreeMap<String, Coefficients>,
    whole_has_problems: bool,
) -> Result<Record, ConvertError> {
    if seed == 0 && negated_text.is_some() {
        return Err(ConvertError(format!(
            "read-back record {name:?}: seed 0 cannot have a negated read-back"
        )));
    }
    let mut instances = BTreeMap::new();
    let own_tag = seed.to_string();
    match shown(own_text, &format!("stress_{own_tag}.show")) {
        Ok(found) => {
            instances.insert(own_tag, found);
        }
        Err(words) => {
            return Ok(Record {
                name: name.to_string(),
                unread: words,
                ..Default::default()
            });
        }
    }
    if let Some(neg_text) = negated_text {
        let neg_tag = format!("{seed}{NEGATED}");
        match shown(neg_text, &format!("stress_{neg_tag}.show")) {
            Ok(found) => {
                instances.insert(neg_tag, found);
            }
            Err(words) => {
                return Ok(Record {
                    name: name.to_string(),
                    unread: words,
                    ..Default::default()
                });
            }
        }
    }
    if whole_has_problems {
        return Ok(Record {
            name: name.to_string(),
            ..Default::default()
        });
    }
    let found = check(
        &instances,
        &[seed],
        negated_text.is_some(),
        &spec.scales,
        cells,
        Some(spec.mosfets),
        Some(spec.fingers),
    );
    let counts = vec![
        Count {
            name: "fingers".to_string(),
            count: found.fingers as u64,
            ..Default::default()
        },
        Count {
            name: "instances".to_string(),
            count: found.instances as u64,
            ..Default::default()
        },
    ];
    let values = if found.scales.is_empty() {
        Vec::new()
    } else {
        vec![Values {
            name: "scale".to_string(),
            values: found
                .scales
                .into_iter()
                .map(|value| Quantity {
                    value: Some(value),
                    unit: Some("1".to_string()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }]
    };
    Ok(Record {
        name: name.to_string(),
        problems: found.problems,
        counts,
        values,
        ..Default::default()
    })
}

/// A seed's read-backs that a request declares: the record's name, its
/// seed, and the names of its own read-back's output and its negated one's.
struct SeedGroup {
    result: String,
    seed: u32,
    own: String,
    negated: Option<String>,
}

/// The read-backs that a request declares, checked as a whole before the
/// session runs: what they are held to, its cells' coefficients, the whole
/// netlist's record, and each seed's read-backs in the outputs' first-seen
/// order.
struct Declared<'a> {
    spec: &'a ProtoReadBack,
    cells: BTreeMap<String, Coefficients>,
    whole: Record,
    groups: Vec<SeedGroup>,
}

/// The read-backs that `outputs` declare, held to `spec`, or none where it
/// declares none; or why the declaration is wrong, which needs no text of
/// the session's.
fn declared<'a>(
    spec: Option<&'a ProtoReadBack>,
    outputs: &[Output],
) -> Result<Option<Declared<'a>>, ConvertError> {
    let read_back_outputs: Vec<&Output> = outputs
        .iter()
        .filter(|out| out.kind.as_known() == Some(output::Kind::READ_BACK))
        .collect();
    let Some(spec) = spec else {
        if let Some(first) = read_back_outputs.first() {
            return Err(ConvertError(format!(
                "read-back output {:?} without request.read_back",
                first.name
            )));
        }
        return Ok(None);
    };
    if read_back_outputs.is_empty() {
        return Err(ConvertError(
            "request.read_back is set, but outputs contains no READ_BACK output".to_string(),
        ));
    }
    let cells = coefficients_from_proto(spec)?;
    let whole = whole_record(spec)?;

    struct Slots {
        result: String,
        seed: u32,
        own: Option<String>,
        negated: Option<String>,
    }

    let mut order: Vec<String> = Vec::new();
    let mut slots: BTreeMap<String, Slots> = BTreeMap::new();
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    for out in read_back_outputs {
        if out.name.is_empty() {
            return Err(ConvertError(
                "read-back output has an empty name".to_string(),
            ));
        }
        if !seen_names.insert(out.name.as_str()) {
            return Err(ConvertError(format!(
                "duplicate read-back output name {:?}",
                out.name
            )));
        }
        if out.result.is_empty() {
            return Err(ConvertError(format!(
                "read-back output {:?} has an empty result record name",
                out.name
            )));
        }
        if out.result == spec.whole {
            return Err(ConvertError(format!(
                "read-back output {:?} collides with read_back.whole {:?}",
                out.name, spec.whole
            )));
        }
        if out.negated && out.seed == 0 {
            return Err(ConvertError(format!(
                "read-back output {:?} marks seed 0 as negated",
                out.name
            )));
        }
        let group = slots.entry(out.result.clone()).or_insert_with(|| {
            order.push(out.result.clone());
            Slots {
                result: out.result.clone(),
                seed: out.seed,
                own: None,
                negated: None,
            }
        });
        if group.seed != out.seed {
            return Err(ConvertError(format!(
                "read-back record {:?} mixes seed {} and seed {}",
                out.result, group.seed, out.seed
            )));
        }
        let slot = if out.negated {
            &mut group.negated
        } else {
            &mut group.own
        };
        if slot.is_some() {
            return Err(ConvertError(format!(
                "read-back record {:?} repeats negated={} (output {:?})",
                out.result, out.negated, out.name
            )));
        }
        *slot = Some(out.name.clone());
    }
    let mut groups = Vec::with_capacity(order.len());
    for result_name in order {
        let Some(group) = slots.remove(&result_name) else {
            continue;
        };
        let Some(own) = group.own else {
            return Err(ConvertError(format!(
                "read-back record {:?} (seed {}) has a negated read-back without its non-negated read-back",
                group.result, group.seed
            )));
        };
        groups.push(SeedGroup {
            result: group.result,
            seed: group.seed,
            own,
            negated: group.negated,
        });
    }
    Ok(Some(Declared {
        spec,
        cells,
        whole,
        groups,
    }))
}

/// Checks the `READ_BACK` outputs of a `SessionRequest` and what they are
/// held to, `spec`, as [`convert_read_backs`] would, before the session
/// runs: so that a request that declares them wrongly is refused as its
/// caller's mistake, never after ngspice ran.
///
/// # Errors
///
/// As [`convert_read_backs`], but for a missing text.
pub fn check_read_backs(
    spec: Option<&ProtoReadBack>,
    outputs: &[Output],
) -> Result<(), ConvertError> {
    declared(spec, outputs).map(|_| ())
}

/// The names of the records that `outputs`' read-backs publish, held to
/// `spec`: the whole netlist's and each seed's, or none where the request
/// reads nothing back.
#[must_use]
pub fn read_back_names(spec: Option<&ProtoReadBack>, outputs: &[Output]) -> Vec<String> {
    let mut names: Vec<String> = spec.map(|spec| spec.whole.clone()).into_iter().collect();
    for out in outputs {
        if out.kind.as_known() == Some(output::Kind::READ_BACK) && !names.contains(&out.result) {
            names.push(out.result.clone());
        }
    }
    names
}

/// Converts every `READ_BACK` output of a `SessionRequest` into the session
/// result's `Vec<Record>`: first the whole-netlist record, then each seed's
/// record in the outputs' first-seen order.
///
/// When `spec` is `None`, `outputs` must contain no `READ_BACK` output and an
/// empty `Vec` is returned.
///
/// # Errors
///
/// Returns [`ConvertError`] if `spec` is absent while `READ_BACK` outputs are
/// present, `spec` is present while `outputs` contains no `READ_BACK` output,
/// `spec` is malformed, two `READ_BACK` outputs disagree on their seed or
/// duplicate a `(result, negated)` slot, a negated read-back has `seed == 0`
/// or lacks its non-negated companion, or any declared `READ_BACK` output's
/// text is missing from `texts`.
pub fn convert_read_backs(
    spec: Option<&ProtoReadBack>,
    outputs: &[Output],
    texts: &BTreeMap<String, &str>,
) -> Result<Vec<Record>, ConvertError> {
    let Some(declared) = declared(spec, outputs)? else {
        return Ok(Vec::new());
    };
    let whole_has_problems = !declared.whole.problems.is_empty();
    let mut records = Vec::with_capacity(1 + declared.groups.len());
    records.push(declared.whole.clone());
    for group in &declared.groups {
        let own_text = texts.get(&group.own).copied().ok_or_else(|| {
            ConvertError(format!("missing text for read-back output {:?}", group.own))
        })?;
        let negated_text = match group.negated.as_deref() {
            Some(neg_name) => {
                let text = texts.get(neg_name).copied().ok_or_else(|| {
                    ConvertError(format!("missing text for read-back output {neg_name:?}"))
                })?;
                Some(text)
            }
            None => None,
        };
        records.push(seed_record(
            &group.result,
            group.seed,
            own_text,
            negated_text,
            declared.spec,
            &declared.cells,
            whole_has_problems,
        )?);
    }
    Ok(records)
}
