// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The butted taps' check of a finished cell: each of the block's devices
//! at an outer end of a row of its fingers whose source is on its body's
//! net, against a tap butted there, in the sign-off report's findings. The
//! sign-off program runs it on a cell's fingers and taps (signoff/cells,
//! `Cells::butted_taps`); its tests of cells read this package's fixtures
//! (butted_taps_fixtures_test.rs; proposals/done/layout_in_rust.md, step 15j).
//!
//! GF180MCU's LU.8 asks that "Butted substrate contact to source is always
//! the best for latch-up immunity wherever possible", and its 14.3.4 item 3
//! to "Use butted source and substrate contacts as much as possible". The
//! check reads "wherever possible" as wherever the rows can butt a tap
//! (`row(..., butted=True)`, ledare/layout/devices/mos.py): at a row's outer
//! ends, the device nearest each, past any dummies, which the rows turn to
//! put its source there where they butt it, whichever of its terminals
//! stands there now; a source between gates, or at a mirrored row's axis,
//! they can't. It holds the block's own devices, the cell's own fingers (of
//! the path ""), as a placed block's rows are its own layout's, which its
//! own sign-off holds. A device is held where its source is on its body's
//! net, by the circuit, and it is at a row's outer end; it falls short
//! where no tap on that net abuts the row's diffusion there. The rows' own
//! check (`techniques::unbutted`, in `finish`) holds a row that states
//! its taps butted to drawing them, so a stated device never falls short
//! here.
//!
//! Its item is the device, by its name, as the well bias names one ("M3").
//! The rule states no figure, so a finding has value, limit and ratio 0,
//! and every one falls short; its `context` says which end and net, its
//! point (`x_um`, `y_um`) where a butted tap would stand at the first, and
//! its `devices` the device, so that the sign-off view can show it. The
//! descriptor's answer says whether it runs: by its rule; a hazard that a
//! deck answers is DRC's, and one that is unchecked the report lists
//! without a finding.
//!
//! A row is the fingers of one direction whose channels overlap across it,
//! ordered along it (`rows`). Each row's furthest reach across is kept as
//! it grows, and the taps are found by their net and their edge, so that a
//! long row and many taps cost their counts, not their products, as the
//! Python's did (`a_long_row_reads_each_finger_once`,
//! `many_ends_read_their_own_taps`).

use std::collections::{BTreeMap, HashMap};

use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Mosfet, Package, device, module};
use geometry::Rect;
use report_rust_proto::ledare::SignoffFinding;
use signoff_rust_proto::ledare::__buffa::oneof::butted_taps::Answer;
use signoff_rust_proto::ledare::ButtedTaps;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "butted_taps";

/// A finger as the check reads it: the path of the instances that place
/// its cell, "" of the block's own, its device, its gates' direction, "x"
/// or "y", its channel and its diffusion's run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub direction: String,
    pub channel: Rect,
    pub diffusion: Rect,
}

/// A row's outer end, its nearest device's source on its body's net: the
/// device, the net, the outermost run of diffusion, its side ("left" or
/// "right", "bottom" or "top" for gates along x), and whether a tap on the
/// net abuts the run there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub device: String,
    pub net: String,
    pub diffusion: Rect,
    pub side: &'static str,
    pub butted: bool,
}

/// Why the check can't measure a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The top module that the package doesn't have, by its name, where the
    /// Python's `modules[package.top]` raised a `KeyError`.
    Missing(String),
}

/// `found`'s rows, each of fingers of one direction whose channels overlap
/// across the row, ordered along it, with their direction: those along y,
/// then x, each by where it starts across, as the Python ordered them.
pub fn rows(found: &[&Finger]) -> Vec<(&'static str, Vec<usize>)> {
    let mut rows = Vec::new();
    for along in ["y", "x"] {
        let across = |r: &Rect| {
            if along == "y" {
                (r.y0, r.y1)
            } else {
                (r.x0, r.x1)
            }
        };
        let mut lined: Vec<usize> = (0..found.len())
            .filter(|&i| found[i].direction == along)
            .collect();
        lined.sort_by_key(|&i| across(&found[i].channel));
        let mut clusters: Vec<(Vec<usize>, i64)> = Vec::new();
        for i in lined {
            count();
            let (low, high) = across(&found[i].channel);
            match clusters.last_mut() {
                Some((cluster, reach)) if low < *reach => {
                    cluster.push(i);
                    *reach = (*reach).max(high);
                }
                _ => clusters.push((vec![i], high)),
            }
        }
        for (mut cluster, _) in clusters {
            let key = |i: &usize| {
                let c = &found[*i].channel;
                if along == "y" { c.x0 } else { c.y0 }
            };
            cluster.sort_by_key(key);
            rows.push((along, cluster));
        }
    }
    rows
}

/// The taps of a cell, by their net and the edge that a run's side would
/// meet, a left side a tap's right edge and so on, each edge's taps by
/// where they start along it, with the furthest that any of them so far
/// reaches, so that whether one overlaps a run is a search.
struct Taps<'a> {
    by_edge: HashMap<(&'a str, &'static str, i64), Spans>,
}

/// Spans along an edge, by their starts, and the furthest end of each
/// prefix of them.
#[derive(Default)]
struct Spans {
    spans: Vec<(i64, i64)>,
    reach: Vec<i64>,
}

impl<'a> Taps<'a> {
    fn of(taps: &'a [(String, Rect)]) -> Self {
        let mut by_edge: HashMap<(&str, &'static str, i64), Spans> = HashMap::new();
        for (net, r) in taps {
            let along_y = (r.y0, r.y1);
            let along_x = (r.x0, r.x1);
            for (side, edge, span) in [
                ("left", r.x1, along_y),
                ("right", r.x0, along_y),
                ("bottom", r.y1, along_x),
                ("top", r.y0, along_x),
            ] {
                by_edge
                    .entry((net.as_str(), side, edge))
                    .or_default()
                    .spans
                    .push(span);
            }
        }
        for spans in by_edge.values_mut() {
            spans.spans.sort_unstable();
            let mut furthest = i64::MIN;
            spans.reach = spans
                .spans
                .iter()
                .map(|&(_, end)| {
                    furthest = furthest.max(end);
                    furthest
                })
                .collect();
        }
        Taps { by_edge }
    }

    /// Whether a tap on `net` abuts the run of diffusion `run` at its
    /// `side`: one on its edge that starts before the run's end along it and
    /// ends after its start, as the Python's `_abuts` held each.
    fn butt(&self, net: &str, run: &Rect, side: &'static str) -> bool {
        let (edge, (low, high)) = match side {
            "left" => (run.x0, (run.y0, run.y1)),
            "right" => (run.x1, (run.y0, run.y1)),
            "bottom" => (run.y0, (run.x0, run.x1)),
            _ => (run.y1, (run.x0, run.x1)),
        };
        let Some(spans) = self.by_edge.get(&(net, side, edge)) else {
            return false;
        };
        let before = spans.spans.partition_point(|&(start, _)| {
            count();
            start < high
        });
        before > 0 && spans.reach[before - 1] > low
    }
}

/// Each outer end of a row of the block's own fingers of `found`, whose
/// circuit is `package` and whose cell's own taps are `taps`, each by its
/// net, where the device nearest it, past any dummies, has its source on
/// its body's net, by the circuit, whichever of its terminals stands there:
/// by device, run and side, with whether a tap on that net abuts the row's
/// diffusion there.
pub fn ends(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
) -> Result<Vec<End>, Error> {
    let modules = Modules::of(package);
    let top = modules
        .get(&package.top)
        .ok_or_else(|| Error::Missing(package.top.clone()))?;
    let mut devices: HashMap<&str, &Mosfet> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for d in &netlist.devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                devices.insert(d.name.as_str(), m);
            }
        }
    }
    let taps = Taps::of(taps);
    let own: Vec<&Finger> = found.iter().filter(|f| f.path.is_empty()).collect();
    let mut out = Vec::new();
    for (along, row) in rows(&own) {
        let sides = if along == "y" {
            ["left", "right"]
        } else {
            ["bottom", "top"]
        };
        let reversed: Vec<usize> = row.iter().rev().copied().collect();
        for (side, order) in sides.into_iter().zip([&row, &reversed]) {
            let Some(end) = order
                .iter()
                .map(|&i| own[i])
                .find(|f| devices.contains_key(f.device.as_str()))
            else {
                continue;
            };
            let mosfet = devices[end.device.as_str()];
            let body = &mosfet.b;
            if (body != &mosfet.s && body != &mosfet.d) || mosfet.s == mosfet.d {
                continue;
            }
            let run = own[order[0]].diffusion;
            out.push(End {
                device: end.device.clone(),
                net: body.clone(),
                diffusion: run,
                side,
                butted: taps.butt(body, &run, side),
            });
        }
    }
    out.sort_by(|a, b| (&a.device, a.diffusion, a.side).cmp(&(&b.device, b.diffusion, b.side)));
    Ok(out)
}

/// Where a butted tap would stand at `end`: the middle of its run's outer
/// edge, in um in the top cell's frame.
pub fn point(end: &End) -> (f64, f64) {
    let r = &end.diffusion;
    let (x2, y2) = match end.side {
        "left" => (2 * r.x0, r.y0 + r.y1),
        "right" => (2 * r.x1, r.y0 + r.y1),
        "bottom" => (r.x0 + r.x1, 2 * r.y0),
        _ => (r.x0 + r.x1, 2 * r.y1),
    };
    // Twice the point in nm, exact, halved in one rounding.
    (x2 as f64 / 2000.0, y2 as f64 / 2000.0)
}

/// The butted taps' findings of the fingers `found` of a finished cell,
/// whose circuit is `package` and whose own taps are `taps`: each device at
/// a row's end (`ends`) that no tap butts, by its item, once, at the point
/// of its first such end (`point`), as a finding has one; none where the
/// PDK doesn't answer the hazard by its rule.
pub fn findings(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
    hazard: &ButtedTaps,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(rules)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let mut short: BTreeMap<String, Vec<End>> = BTreeMap::new();
    for end in ends(found, package, taps)? {
        if !end.butted {
            short.entry(end.device.clone()).or_default().push(end);
        }
    }
    Ok(short
        .into_iter()
        .map(|(device, ends)| {
            let mut sides: Vec<&str> = Vec::new();
            for end in &ends {
                if !sides.contains(&end.side) {
                    sides.push(end.side);
                }
            }
            // The first unbutted end alone, by run and side, where a
            // device unbutted at both its ends has two: a finding has one
            // point.
            let (x_um, y_um) = point(&ends[0]);
            SignoffFinding {
                hazard: HAZARD.to_owned(),
                devices: vec![device.clone()],
                item: device,
                x_um: Some(x_um),
                y_um: Some(y_um),
                source: hazard.source.clone(),
                guideline: hazard.guideline,
                context: format!(
                    "its source on {}, its body's net, stands at its row's {} end{}, where the \
                     rows can butt a tap, and none butts it there; {} asks for a butted tap \
                     wherever possible",
                    ends[0].net,
                    sides.join(" and "),
                    if ends.len() == 1 { "" } else { "s" },
                    rules.rule
                ),
                ..Default::default()
            }
        })
        .collect())
}

/// How many devices of the block the check holds (`ends`).
pub fn held(found: &[Finger], package: &Package, taps: &[(String, Rect)]) -> Result<usize, Error> {
    let ends = ends(found, package, taps)?;
    let mut devices: Vec<&str> = ends.iter().map(|e| e.device.as_str()).collect();
    devices.sort_unstable();
    devices.dedup();
    Ok(devices.len())
}

#[cfg(test)]
thread_local! {
    /// How many fingers the rows have read, and taps the ends, for the
    /// count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a finger read into a row, or a tap held to an end.
fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "butted_taps_tests.rs"]
mod tests;
