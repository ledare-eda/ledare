//! The curves of a check's calls (bench_view.proto, `Curves`): what each
//! call's simulations saved, read from the check's pool as its extraction
//! reads them, and kept small enough for a page.
//!
//! A call is named `<test>/<index>/<measure>/<sample>`; the pool's last plan
//! (`SimulationsInfo.manifest`, a `Preparation`) gives each call its last
//! stage's sessions, and each session's analyses are its outputs
//! `<seed>_<analysis>.raw` of its result, its own of a session of several
//! (`spec_runner::results`). Of each analysis that swept something, AC, a DC
//! sweep, a transient or noise, its plot (`raw_plot`) gives one curve of
//! each of its vectors: an AC vector its magnitude in dB and its phase in
//! degrees, a noise density itself and its rms summed up to each frequency.
//! An operating point gives none. Sampled calls give none: a statistic's
//! samples are its own tab.
//!
//! Nothing here knows the measurement's type: which vector a line reads,
//! and how, are the type's to say, later.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use buffa::Message;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedSession};
use session_rust_proto::ledare::sim::SessionResult;
use spec_runner::results::{member_result, simulation_result};

use crate::proto;

/// The most points that a curve keeps: a DC sweep's or a transient's are
/// thinned to it, each bucket's least and greatest values kept.
pub const MOST_POINTS: usize = 300;

/// The most bytes of curves and of its types' figures that a check keeps
/// (fill.rs), which a page of 1 or 2 MB holds well, as it travels over no
/// network: the Miller OTA's 45 conditions keep all of theirs, about 1.8 MB
/// a check, and the OTA's about 0.3 MB. Past it, only some of each line's
/// conditions keep theirs and their figures (`calls`), so that a pool of
/// long transients (the StrongARM's keeps about 1.8 GB after layout) makes
/// a page of a few MB, not of hundreds.
pub const BUDGET: usize = 2 * 1024 * 1024;

/// A check's pool as the view reads it: its last plan, binary, the
/// directories of its stages' results with the PDK's models, and its first
/// round's requests, each type's, which record each call's condition.
pub struct Pool {
    pub plan: Vec<u8>,
    pub results: Vec<PathBuf>,
    pub requests: Vec<spec_runner::protocol::Requests>,
}

/// A call that the view shows: its test, its condition's index on the page
/// and its measure, and the condition's index in the runner's order, by
/// which the pool names it (results.rs, `runner_index`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Call {
    pub test: String,
    pub condition: u32,
    pub measure: String,
    pub index: u32,
}

impl Call {
    /// Its id in the pool's plan, of its only sample.
    pub fn id(&self) -> String {
        format!("{}/{}/{}/0", self.test, self.index, self.measure)
    }
}

/// The values of a condition's axes, by axis: its corner, its passive
/// corner, its temperature, its supply and each of its own axes.
fn axis_values(condition: &proto::Condition) -> Vec<(String, String)> {
    let mut found = vec![
        ("corner".to_string(), condition.corner.clone()),
        ("passive".to_string(), condition.passive_corner.clone()),
        (
            "temperature".to_string(),
            format!("{}", condition.temperature_c),
        ),
        ("supply".to_string(), format!("{}", condition.supply_scale)),
    ];
    for swept in &condition.swept {
        let text = swept
            .value
            .as_option()
            .map(|v| v.text.clone())
            .unwrap_or_default();
        found.push((format!("swept:{}", swept.name), text));
    }
    found
}

/// The conditions of a line that keep their curves and figures past the
/// budget: its worst in this check and in the other one, `theirs`, its
/// test's nominal one, and of every value of every axis of its test's
/// conditions the worst that has that value by the report's own order (its
/// cells' `rank`; results.rs, `worst_first`), so that every corner,
/// temperature and supply is seen at its worst.
pub fn kept_conditions(
    conditions: &[proto::Condition],
    line: &proto::Line,
    theirs: Option<&proto::Line>,
) -> BTreeSet<u32> {
    let mut kept = BTreeSet::new();
    for worst in [Some(line.worst), theirs.map(|l| l.worst)]
        .into_iter()
        .flatten()
    {
        if let Ok(worst) = u32::try_from(worst) {
            kept.insert(worst);
        }
    }
    if let Ok(nominal) = u32::try_from(crate::results_html::nominal(conditions)) {
        kept.insert(nominal);
    }
    let values: Vec<Vec<(String, String)>> = conditions.iter().map(axis_values).collect();
    let mut least: HashMap<(String, String), (u32, u32)> = HashMap::new();
    for cell in line.cells.iter().filter(|c| c.measured && c.rank > 0) {
        let Some(own) = values.get(cell.condition as usize) else {
            continue;
        };
        for value in own {
            let entry = least
                .entry(value.clone())
                .or_insert((cell.rank, cell.condition));
            if (cell.rank, cell.condition) < *entry {
                *entry = (cell.rank, cell.condition);
            }
        }
    }
    // Only of the axes that take more than one value.
    let mut per_axis: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for own in &values {
        for (axis, value) in own {
            per_axis.entry(axis).or_default().insert(value);
        }
    }
    for ((axis, _), (_, condition)) in &least {
        if per_axis.get(axis.as_str()).is_some_and(|v| v.len() > 1) {
            kept.insert(*condition);
        }
    }
    kept
}

/// The calls whose curves `view` shows of `lines`, a check's: of each test,
/// each measure that an expectation reads and that isn't a population's, at
/// each of the test's conditions; and those of them that keep their curves
/// whatever the budget, each line's `kept_conditions`, `theirs` the other
/// check's lines.
pub fn calls(
    view: &proto::BenchView,
    lines: &[proto::Line],
    theirs: &[proto::Line],
) -> (Vec<Call>, BTreeSet<Call>) {
    let mut all = Vec::new();
    let mut first = BTreeSet::new();
    for test in &view.tests {
        let conditions = test
            .conditions
            .as_option()
            .map(|c| c.conditions.as_slice())
            .unwrap_or_default();
        let single = |name: &String| {
            test.measures
                .iter()
                .any(|m| &m.name == name && m.population.is_empty())
        };
        let mut measures: Vec<&String> = Vec::new();
        for expectation in &test.expectations {
            for name in &expectation.measures {
                if single(name) && !measures.contains(&name) {
                    measures.push(name);
                }
            }
        }
        for i in 0..conditions.len() {
            for measure in &measures {
                all.push(Call {
                    test: test.name.clone(),
                    condition: u32::try_from(i).unwrap_or(u32::MAX),
                    measure: (*measure).clone(),
                    index: crate::results::runner_index(conditions, i),
                });
            }
        }
        for line in lines.iter().filter(|l| l.test == test.name) {
            let Some(expectation) = crate::results::line_expectation(test, line) else {
                continue;
            };
            let other = theirs
                .iter()
                .find(|l| l.test == line.test && l.label == line.label);
            for index in kept_conditions(conditions, line, other) {
                for name in expectation.measures.iter().filter(|n| single(n)) {
                    first.insert(Call {
                        test: test.name.clone(),
                        condition: index,
                        measure: name.clone(),
                        index: crate::results::runner_index(conditions, index as usize),
                    });
                }
            }
        }
    }
    (all, first)
}

/// Reads sessions' results from a pool's directories, one file at a time.
pub(crate) struct Reader<'a> {
    directories: &'a [PathBuf],
    // A member of a session of several: its session, its position, and the
    // outputs that its members share.
    members: HashMap<String, (String, usize, Vec<String>)>,
    last: Option<(String, SessionResult)>,
}

impl<'a> Reader<'a> {
    /// A reader of the results of `plan`'s sessions in `directories`.
    pub(crate) fn new(plan: &Preparation, directories: &'a [PathBuf]) -> Reader<'a> {
        let mut members = HashMap::new();
        for session in plan.combined.iter().filter(|s| !s.mismatch_models) {
            for (position, member) in session.members.iter().enumerate() {
                members.insert(
                    member.clone(),
                    (
                        session.digest.clone(),
                        position,
                        session.shared_outputs.clone(),
                    ),
                );
            }
        }
        Reader {
            directories,
            members,
            last: None,
        }
    }

    fn file(&mut self, digest: &str) -> Result<SessionResult, String> {
        if let Some((found, result)) = &self.last
            && found == digest
        {
            return Ok(result.clone());
        }
        for directory in self.directories {
            let path = directory.join(format!("{digest}.binpb"));
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            };
            let result = SessionResult::decode_from_slice(&bytes)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            self.last = Some((digest.to_string(), result.clone()));
            return Ok(result);
        }
        Err(format!("the pool holds no result of {digest}"))
    }

    /// The result of `session`, its own where a session of several ran it.
    pub(crate) fn result(&mut self, session: &PreparedSession) -> Result<SessionResult, String> {
        match self.members.get(&session.digest).cloned() {
            Some((whole, position, shared)) => {
                let result = self.file(&whole)?;
                Ok(member_result(&result, position, &session.digest, &shared))
            }
            None => self.file(&session.digest),
        }
    }
}

/// The curves of `calls` of `pool`, those of `first` first; the rest while
/// their bytes stay within `budget`, else none of them, which `note` says.
pub fn read(pool: &Pool, calls: &[Call], first: &BTreeSet<Call>, budget: usize) -> proto::Curves {
    let mut found = proto::Curves::default();
    let plan = match Preparation::decode_from_slice(&pool.plan) {
        Ok(plan) => plan,
        Err(error) => {
            found.note = format!("The pool's plan doesn't decode: {error}");
            return found;
        }
    };
    let invocations: HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation> =
        plan.invocations
            .iter()
            .map(|i| (i.id.as_str(), i))
            .collect();
    let mut reader = Reader::new(&plan, &pool.results);
    let mut axes = Axes::default();
    let (kept, rest): (Vec<&Call>, Vec<&Call>) = calls.iter().partition(|c| first.contains(*c));
    let mut out: Vec<proto::CallCurves> = Vec::new();
    for call in ordered(kept, &invocations, &plan) {
        out.push(call_curves(call, &invocations, &mut reader, &mut axes));
    }
    let before_rest = (out.len(), axes.values.len(), axes.bytes);
    let mut total = size(&out);
    let mut over = false;
    for call in ordered(rest, &invocations, &plan) {
        let curves = call_curves(call, &invocations, &mut reader, &mut axes);
        total += size(std::slice::from_ref(&curves));
        out.push(curves);
        if total + axes.bytes > budget {
            over = true;
            break;
        }
    }
    if over {
        out.truncate(before_rest.0);
        axes.truncate(before_rest.1, before_rest.2);
        found.budgeted = true;
        found.note = format!(
            "Curves and figures are kept for some conditions of each line only: its worst before and after layout, the nominal one, and for each value of each axis, its worst by the report's order; all of them would pass the page's budget of {} MB a check.",
            BUDGET / (1024 * 1024)
        );
    }
    out.sort_by(|a, b| (&a.test, a.condition, &a.measure).cmp(&(&b.test, b.condition, &b.measure)));
    found.calls = out;
    found.axes = axes.values;
    found
}

/// `calls` in the order of their sessions' files, so that a session of
/// several is read once for its members.
pub(crate) fn ordered<'c>(
    calls: Vec<&'c Call>,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    plan: &Preparation,
) -> Vec<&'c Call> {
    let mut keyed: Vec<(String, &'c Call)> = calls
        .into_iter()
        .map(|call| {
            let file = invocations
                .get(call.id().as_str())
                .and_then(|i| i.sessions.first())
                .map(|s| reader_key(plan, &s.digest))
                .unwrap_or_default();
            (file, call)
        })
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, call)| call).collect()
}

/// The file that holds the session `digest`'s result: its session's, where
/// a session of several ran it.
fn reader_key(plan: &Preparation, digest: &str) -> String {
    plan.combined
        .iter()
        .find(|s| !s.mismatch_models && s.members.iter().any(|m| m == digest))
        .map_or_else(|| digest.to_string(), |s| s.digest.clone())
}

/// The bytes that `calls`' series hold.
fn size(calls: &[proto::CallCurves]) -> usize {
    calls
        .iter()
        .flat_map(|c| &c.analyses)
        .flat_map(|a| &a.series)
        .map(|s| match &s.values {
            Some(proto::series::Values::F32(bytes)) => bytes.len(),
            Some(proto::series::Values::Q16(q)) => q.values.len() + 16,
            _ => 8,
        })
        .sum()
}

/// The bytes that `curves` holds, its series and shared axes.
pub(crate) fn bytes(curves: &proto::Curves) -> usize {
    size(&curves.calls) + curves.axes.iter().map(Vec::len).sum::<usize>()
}

/// The abscissae that the analyses share, each once.
#[derive(Default)]
struct Axes {
    values: Vec<Vec<u8>>,
    index: HashMap<Vec<u8>, u32>,
    bytes: usize,
}

impl Axes {
    fn add(&mut self, values: &[f64]) -> u32 {
        let bytes = f32_bytes(values);
        if let Some(&found) = self.index.get(&bytes) {
            return found;
        }
        let at = u32::try_from(self.values.len()).unwrap_or(u32::MAX);
        self.bytes += bytes.len();
        self.index.insert(bytes.clone(), at);
        self.values.push(bytes);
        at
    }

    fn truncate(&mut self, count: usize, bytes: usize) {
        for dropped in self.values.drain(count..) {
            self.index.remove(&dropped);
        }
        self.bytes = bytes;
    }
}

fn call_curves(
    call: &Call,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    reader: &mut Reader,
    axes: &mut Axes,
) -> proto::CallCurves {
    let mut found = proto::CallCurves {
        test: call.test.clone(),
        condition: call.condition,
        measure: call.measure.clone(),
        ..Default::default()
    };
    let Some(invocation) = invocations.get(call.id().as_str()) else {
        found.error = "the pool's plan has no such call".to_string();
        return found;
    };
    for session in invocation.sessions.iter().filter(|s| !s.mismatch_models) {
        let analyses = reader
            .result(session)
            .and_then(|result| simulation_result(session, &result));
        match analyses {
            Ok(simulation) => {
                for analysis in &simulation.analyses {
                    match curves_of(&analysis.command, &analysis.raw, axes) {
                        Ok(curves) => found.analyses.extend(curves),
                        Err(why) => found.error = why,
                    }
                }
            }
            Err(why) => found.error = why,
        }
    }
    found
}

/// Bytes of `values` as float32 little-endian.
fn f32_bytes(values: &[f64]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|v| (*v as f32).to_le_bytes())
        .collect()
}

/// The uint16 of a quantized series that isn't a value: a gap, a point that
/// had none (js/data.mjs, `valuesOf`).
pub(crate) const GAP: u16 = u16::MAX;

/// `values` as a series: one number where they are all one, else as uint16
/// between their least and greatest finite values, 0 to 65534, a value
/// that isn't finite a gap, 65535, which the script draws as one; or
/// float32 where `exact`, which holds a NaN as it is.
fn series(vector: &str, unit: &str, part: &str, values: &[f64], exact: bool) -> proto::Series {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let values_of = if finite.is_empty() {
        proto::series::Values::Constant(f64::NAN)
    } else if low == high && finite.len() == values.len() {
        proto::series::Values::Constant(low)
    } else if exact {
        proto::series::Values::F32(f32_bytes(values))
    } else {
        let span = high - low;
        let bytes = values
            .iter()
            .flat_map(|v| {
                let q = if v.is_finite() {
                    ((v - low) / span * 65534.0).round().clamp(0.0, 65534.0) as u16
                } else {
                    GAP
                };
                q.to_le_bytes()
            })
            .collect();
        proto::series::Values::Q16(Box::new(proto::Quantized {
            low,
            high,
            values: bytes,
            ..Default::default()
        }))
    };
    proto::Series {
        vector: vector.to_string(),
        unit: unit.to_string(),
        part: part.to_string(),
        values: Some(values_of),
        ..Default::default()
    }
}

/// The unit of a variable of the type `kind` that the header gives.
fn unit_of(kind: &str) -> &'static str {
    match kind.split_whitespace().next().unwrap_or("") {
        "voltage" => "V",
        "current" => "A",
        "time" => "s",
        "frequency" => "Hz",
        _ => "",
    }
}

/// Which points of curves of `columns`, all of `n` points, a page keeps: all
/// of them up to `most`, else of each of as many buckets as keep at most
/// `most` points, each column's least and greatest, so that peaks and edges
/// survive; and the first and the last.
pub fn kept(columns: &[Vec<f64>], n: usize, most: usize) -> Vec<usize> {
    if n <= most {
        return (0..n).collect();
    }
    let mut buckets = most / 2;
    loop {
        let mut chosen = BTreeSet::from([0, n - 1]);
        for b in 0..buckets {
            let start = b * n / buckets;
            let end = ((b + 1) * n / buckets).max(start + 1);
            for column in columns {
                let slice = &column[start..end];
                let at = |better: fn(f64, f64) -> bool| {
                    let mut best = 0;
                    for (i, v) in slice.iter().enumerate() {
                        if v.is_finite() && (!slice[best].is_finite() || better(*v, slice[best])) {
                            best = i;
                        }
                    }
                    start + best
                };
                chosen.insert(at(|a, b| a < b));
                chosen.insert(at(|a, b| a > b));
            }
        }
        if chosen.len() <= most + 2 || buckets <= 1 {
            return chosen.into_iter().collect();
        }
        buckets = (buckets * 2 / 3).max(1);
    }
}

/// The rms of `density` summed from the first frequency up to each, as each
/// segment between two points a power law (exact of white and of 1/f
/// noise), or of a zero end linear in density.
pub fn summed(frequency: &[f64], density: &[f64]) -> Vec<f64> {
    let mut total = 0.0;
    let mut out = Vec::with_capacity(frequency.len());
    out.push(0.0);
    for k in 1..frequency.len().min(density.len()) {
        let (f0, f1, s0, s1) = (frequency[k - 1], frequency[k], density[k - 1], density[k]);
        total += segment_power(f0, f1, s0, s1);
        out.push(total.sqrt());
    }
    out
}

/// The integral of the density's square over one segment.
fn segment_power(f0: f64, f1: f64, s0: f64, s1: f64) -> f64 {
    if f1 <= f0 {
        return 0.0;
    }
    if s0 > 0.0 && s1 > 0.0 && f0 > 0.0 {
        // s(f) = s0 (f / f0)^a: the integral is s0² f0 ln(r) (e^x - 1) / x
        // with r = f1 / f0 and x = (2a + 1) ln(r) = 2 ln(s1 / s0) + ln(r).
        let log_r = (f1 / f0).ln();
        let x = 2.0 * (s1 / s0).ln() + log_r;
        let factor = if x.abs() < 1e-8 {
            1.0 + x / 2.0 + x * x / 6.0
        } else {
            x.exp_m1() / x
        };
        return s0 * s0 * f0 * log_r * factor;
    }
    (f1 - f0) / 3.0 * (s0 * s0 + s0 * s1 + s1 * s1)
}

/// What an analysis is, of its plot's name, and its title.
fn kind_of(plot: &str, command: &str) -> Option<(&'static str, String)> {
    let name = plot.to_ascii_lowercase();
    if name.starts_with("ac analysis") {
        Some(("ac", "AC analysis".to_string()))
    } else if name.starts_with("dc transfer") {
        // The swept source, of the analysis's `dc <source> ...`.
        let source = command
            .lines()
            .find_map(|line| line.trim().strip_prefix("dc "))
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap_or("its source");
        Some(("dc", format!("DC sweep of {source}")))
    } else if name.starts_with("transient") {
        Some(("tran", "Transient analysis".to_string()))
    } else if name.starts_with("noise spectral density") {
        Some(("noise", "Noise analysis".to_string()))
    } else {
        None
    }
}

/// The curves of one analysis's output, `raw`, run by `command`.
fn curves_of(
    command: &str,
    raw: &[u8],
    axes: &mut Axes,
) -> Result<Vec<proto::AnalysisCurve>, String> {
    let plots = raw_plot::read(raw).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for plot in &plots {
        let Some((kind, title)) = kind_of(&plot.name, command) else {
            continue;
        };
        if plot.variables.len() < 2 || plot.points < 2 {
            continue;
        }
        let x = plot.real(&plot.variables[0].name).unwrap_or_default();
        let (x_name, x_unit) = match kind {
            "dc" => (
                title.trim_start_matches("DC sweep of ").to_string(),
                unit_of(&plot.variables[0].kind).to_string(),
            ),
            "tran" => ("time".to_string(), "s".to_string()),
            _ => ("frequency".to_string(), "Hz".to_string()),
        };
        // Each vector's columns as stored, before thinning.
        let mut columns: Vec<(String, String, String, Vec<f64>, bool)> = Vec::new();
        for (index, variable) in plot.variables.iter().enumerate().skip(1) {
            match plot.vector(index) {
                raw_plot::Vector::Complex(values) => {
                    let unit = unit_of(&variable.kind).to_string();
                    let db: Vec<f64> = values
                        .iter()
                        .map(|(re, im)| 20.0 * re.hypot(*im).max(1e-30).log10())
                        .collect();
                    columns.push((
                        variable.name.clone(),
                        format!("dB{unit}"),
                        "db".into(),
                        db,
                        false,
                    ));
                    columns.push((
                        variable.name.clone(),
                        "°".into(),
                        "phase".into(),
                        unwrapped(&values),
                        false,
                    ));
                }
                raw_plot::Vector::Real(values) if kind == "noise" => {
                    columns.push((
                        variable.name.clone(),
                        "V/Hz^(1/2)".into(),
                        String::new(),
                        values.clone(),
                        true,
                    ));
                    columns.push((
                        variable.name.clone(),
                        "V".into(),
                        "sum".into(),
                        summed(&x, &values),
                        true,
                    ));
                }
                raw_plot::Vector::Real(values) => {
                    columns.push((
                        variable.name.clone(),
                        unit_of(&variable.kind).to_string(),
                        String::new(),
                        values,
                        false,
                    ));
                }
            }
        }
        let all: Vec<Vec<f64>> = columns.iter().map(|c| c.3.clone()).collect();
        let points = kept(&all, x.len(), MOST_POINTS);
        let pick = |values: &[f64]| points.iter().map(|&i| values[i]).collect::<Vec<f64>>();
        let axis = axes.add(&pick(&x));
        out.push(proto::AnalysisCurve {
            kind: kind.to_string(),
            title,
            x_name,
            x_unit,
            axis,
            series: columns
                .iter()
                .map(|(vector, unit, part, values, exact)| {
                    series(vector, unit, part, &pick(values), *exact)
                })
                .collect(),
            ..Default::default()
        });
    }
    Ok(out)
}

/// The phase of `values` in degrees, unwrapped along the sweep.
fn unwrapped(values: &[(f64, f64)]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(values.len());
    for (re, im) in values {
        let mut phase = im.atan2(*re).to_degrees();
        if let Some(previous) = out.last() {
            while phase - previous > 180.0 {
                phase -= 360.0;
            }
            while phase - previous < -180.0 {
                phase += 360.0;
            }
        }
        out.push(phase);
    }
    out
}

#[cfg(test)]
#[path = "curves_tests.rs"]
mod tests;
