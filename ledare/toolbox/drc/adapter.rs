// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! DRC's report adapted for Ledare (proposals/done/layout_in_rust.md, step 15i):
//! the DRC package's report of a run of its decks (third_party/drc/report.proto), with
//! the layout's cells, made Ledare's `DrcReport`, as drc_check.py's `adapt`
//! made it, with no Python. Mandatory rules and guideline outputs stay
//! apart; each deck keeps its kind, its options and the rules that it
//! broke; and each guideline finding of a cut's landing on a conductor
//! names the source of the conductor under its marker, where the cells tell
//! it (`origin`). A refusal is Python's, by its class and its words
//! (`Raised`), as drc_check.py raised it, in its order.

use std::collections::{BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::{Shape, shape::Source};
use cell_tree::Tree;
use drc_report_rust_proto::ledare::{
    AntennaViolation, DirectPlacement, DrcDeck, DrcReport, DrcRule, GuidelineOrigin,
    drc_deck::Deck as Kind,
};
use geometry::Rect;
use placement_transform_rust_proto::ledare::PlacementTransform;
use report_rust_proto::drc::{self, Report, Violation};

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;

/// An error as the Python raised it: its class, by the name that a
/// traceback gives it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_owned(),
            words: words.into(),
        }
    }
}

/// The words of a coordinate that a `Rect` refused past 64 bits, the
/// binding's.
const PAST_64_BITS: &str = "a coordinate past the 64 bits that a Rect or a Transform holds";

/// The `RuleKind` of a mandatory rule, `rules_pb2.rule`, and of a guideline.
const RULE: i32 = 0;
const GUIDELINE: i32 = 1;

/// The deck's kind of each configuration ID that Ledare reads
/// (drc_check.py's `_KINDS`).
fn kind(id: &str) -> Option<Kind> {
    Some(match id {
        "magic_drc" => Kind::MAGIC_DRC,
        "klayout_drc" => Kind::KLAYOUT_DRC,
        "magic_antenna" => Kind::MAGIC_ANTENNA,
        "own" => Kind::OWN,
        _ => return None,
    })
}

/// A field of 64 bits that a count of the package's, of 64 unsigned,
/// fills, as protobuf's Python refused a value past it.
fn int64(value: u64) -> Result<i64, Raised> {
    i64::try_from(value)
        .map_err(|_| Raised::new("ValueError", format!("Value out of range: {value}")))
}

fn rect(rect: &drc::Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: rect.x0,
        y0: rect.y0,
        x1: rect.x1,
        y1: rect.y1,
        ..Default::default()
    }
}

/// Python's `Rect(x0, y0, x1, y1)`: refused where it is empty.
fn checked(x0: i64, y0: i64, x1: i64, y1: i64) -> Result<Rect, Raised> {
    Rect::checked(x0, y0, x1, y1).map_err(|empty| Raised::new("ValueError", empty.to_string()))
}

/// Python's `Rect.of(rect).grown(1)`.
fn grown(rect: &cell_rust_proto::ledare::Rect) -> Result<Rect, Raised> {
    checked(rect.x0, rect.y0, rect.x1, rect.y1)?
        .checked_grown(1, 1)
        .ok_or_else(|| Raised::new("OverflowError", PAST_64_BITS))?
        .map_err(|empty| Raised::new("ValueError", empty.to_string()))
}

/// The final file-name component of `path`, or `""` where `path` has none.
fn path_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
}

/// The source of the conductor under a landing's marker, where the cells
/// tell it, as drc_check.py's `_origin` read it: of an output that the deck
/// names `<guideline>_<cut>_<conductor>`, as "DMF.5_Via1_Metal1", each place
/// of the violation's covered whole by the conductor's shapes of its cell
/// grown by 1 nm, as KLayout can round a marker's edge outward by 1 nm;
/// BLOCK where any of them is drawn by hand, GENERATED where all are made,
/// UNKNOWN where any is unknown or the cells don't tell.
fn origin(
    output: &str,
    violation: &Violation,
    cells: &HashMap<&str, Vec<Shape>>,
) -> Result<i32, Raised> {
    let unknown = Source::UNKNOWN as i32;
    let parts: Vec<&str> = output.split('_').collect();
    if parts.len() < 3 {
        return Ok(unknown);
    }
    let conductor = parts[parts.len() - 1];
    let layer = if conductor == "Poly2" {
        "poly".to_string()
    } else {
        format!("m{}", conductor.strip_prefix("Metal").unwrap_or(conductor))
    };
    if layer == "m" || violation.places.is_empty() {
        return Ok(unknown);
    }
    // Which sources the places' conductors have, as the Python's set kept
    // them, held as three flags rather than every contributing shape's,
    // decided once every place is read, so that a later place's error
    // comes first, as it did.
    let (mut unknowns, mut blocks) = (false, false);
    for place in &violation.places {
        let (Some(shapes), Some(bounds)) =
            (cells.get(place.cell.as_str()), place.bounds_nm.as_option())
        else {
            return Ok(unknown);
        };
        let cut = checked(bounds.x0, bounds.y0, bounds.x1, bounds.y1)?;
        let mut contributing: Vec<(i32, Rect)> = Vec::new();
        for shape in shapes.iter().filter(|s| s.layer == layer) {
            let grown = grown(&shape.rect.as_option().cloned().unwrap_or_default())?;
            if grown.overlaps(&cut) {
                contributing.push((shape.source.to_i32(), grown));
            }
        }
        let covered = contributing
            .iter()
            .map(|(_, b)| {
                checked(
                    b.x0.max(cut.x0),
                    b.y0.max(cut.y0),
                    b.x1.min(cut.x1),
                    b.y1.min(cut.y1),
                )
            })
            .collect::<Result<Vec<Rect>, Raised>>()?;
        let union = geometry::union_area(&covered)
            .ok_or_else(|| Raised::new("OverflowError", "an area past 128 bits"))?;
        let (width, height) = cut.spans();
        let area = width as u128 * height as u128;
        if u128::try_from(union).ok() != Some(area) {
            return Ok(unknown);
        }
        for (source, _) in &contributing {
            unknowns |= *source == unknown;
            blocks |= *source == Source::BLOCK as i32;
        }
    }
    if unknowns {
        return Ok(unknown);
    }
    if blocks {
        return Ok(Source::BLOCK as i32);
    }
    Ok(Source::GENERATED as i32)
}

/// The deck's name and its options, as drc_check.py's `_identity` gave
/// them.
fn identity(deck: &report_rust_proto::drc::DeckReport) -> Result<(String, Vec<String>), Raised> {
    use decks_rust_proto::drc::__buffa::oneof::deck::Runner;
    let config = deck.configuration.as_option();
    let runner = config.and_then(|c| c.runner.as_ref());
    match runner {
        Some(Runner::MagicDrc(magic)) => Ok((magic.style.clone(), Vec::new())),
        Some(Runner::MagicAntenna(antenna)) => Ok((
            "antennacheck".to_string(),
            vec![format!("style={}", antenna.style)],
        )),
        Some(Runner::KlayoutDrc(klayout)) => {
            // `config.deck or config.package_deck`, of a oneof: the one set,
            // or "" where neither is.
            use decks_rust_proto::drc::__buffa::oneof::klayout_drc::Source as Deck;
            let path = match &klayout.source {
                Some(Deck::Deck(deck)) => deck.as_str(),
                Some(Deck::PackageDeck(deck)) => deck.as_str(),
                None => "",
            };
            Ok((
                path_name(path).to_string(),
                klayout
                    .variables
                    .iter()
                    .map(|v| format!("{}={}", v.name, v.value))
                    .collect(),
            ))
        }
        None => Err(Raised::new(
            "ValueError",
            format!(
                "unknown DRC runner for {}",
                config.map_or("", |c| c.id.as_str())
            ),
        )),
    }
}

/// The rules of `rules`, each by its name, its description, its
/// violations' count and their places that have geometry (`placed`),
/// ordered by their descriptions, then their names (drc_check.py's
/// `_rules`).
fn rules_of<'a>(rules: impl Iterator<Item = &'a drc::Rule>) -> Vec<DrcRule> {
    let mut kept: Vec<&drc::Rule> = rules.filter(|r| r.kind.to_i32() == RULE).collect();
    kept.sort_by(|a, b| (&a.description, &a.name).cmp(&(&b.description, &b.name)));
    kept.into_iter()
        .map(|rule| DrcRule {
            name: rule.name.clone(),
            description: rule.description.clone(),
            violations: rule.violations.len() as i64,
            places: placed(&rule.violations),
            ..Default::default()
        })
        .collect()
}

/// Every place of `violations` that has geometry, a KLayout marker's
/// bounds or Magic's rectangle, in their order, its marker's string
/// (`value`) cleared (`DrcRule.places`).
fn placed(violations: &[Violation]) -> Vec<drc::Place> {
    violations
        .iter()
        .flat_map(|violation| &violation.places)
        .filter(|place| place.bounds_nm.is_set() || place.rect.is_set())
        .map(|place| drc::Place {
            value: String::new(),
            ..place.clone()
        })
        .collect()
}

/// The shapes of each cell of `tree` by its name, as their messages hold
/// them, the top's every shape flat in the top, as drc_check.py read them
/// of `from_library(cells).flat()`.
fn shapes_by_cell(tree: &Tree) -> Result<HashMap<&str, Vec<Shape>>, Raised> {
    let library = tree.library();
    let mut by_cell: HashMap<&str, Vec<Shape>> = HashMap::new();
    for cell in &library.cells {
        let shapes = match &cell.body {
            Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) => {
                geometry.shapes.clone()
            }
            _ => Vec::new(),
        };
        by_cell.insert(cell.name.as_str(), shapes);
    }
    let mut flat = Vec::new();
    for shape in tree.flat(0) {
        let shape = shape.map_err(|_| Raised::new("OverflowError", PAST_64_BITS))?;
        let message = shape.message(tree);
        flat.push(Shape {
            layer: message.layer.clone(),
            rect: cell_rust_proto::ledare::Rect {
                x0: shape.rect.x0,
                y0: shape.rect.y0,
                x1: shape.rect.x1,
                y1: shape.rect.y1,
                ..Default::default()
            }
            .into(),
            net: message.net.clone(),
            source: message.source,
            ..Default::default()
        });
    }
    by_cell.insert(library.top.as_str(), flat);
    Ok(by_cell)
}

/// Sorted distinct non-top cell names appearing anywhere in the subtree rooted
/// at `root` (including `tree.name(root)` itself).
fn subtree_cell_names(tree: &Tree, root: usize) -> Vec<String> {
    let mut visited: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = vec![root];
    let mut names: BTreeSet<String> = BTreeSet::new();
    while let Some(cell_idx) = stack.pop() {
        if !visited.insert(cell_idx) {
            continue;
        }
        let name = tree.name(cell_idx);
        if !name.is_empty() {
            names.insert(name.to_owned());
        }
        if let Some(cell) = tree.cells().get(cell_idx) {
            for child in &cell.instances {
                stack.push(child.cell);
            }
        }
    }
    names.into_iter().collect()
}

/// Direct (level-1) placements of `tree`'s top cell, sorted by instance name,
/// each carrying its transform and sorted distinct `subtree_cells`.
/// Empty for leaf cells with no placed children.
fn direct_placements(tree: &Tree) -> Vec<DirectPlacement> {
    let Some(top) = tree.cells().first() else {
        return Vec::new();
    };
    let mut placements: Vec<DirectPlacement> = top
        .instances
        .iter()
        .map(|inst| DirectPlacement {
            instance: inst.name.clone(),
            cell: tree.name(inst.cell).to_string(),
            transform: Some(PlacementTransform {
                x: inst.transform.x,
                y: inst.transform.y,
                rotation: inst.transform.rotation,
                mirror: inst.transform.mirror,
                ..Default::default()
            })
            .into(),
            subtree_cells: subtree_cell_names(tree, inst.cell),
            ..Default::default()
        })
        .collect();
    placements.sort_by(|a, b| a.instance.cmp(&b.instance));
    placements
}

/// Ledare's report of the package's `report`, with the layout's cells,
/// `tree`, where given, as drc_check.py's `adapt` made it.
pub fn adapt(report: &Report, tree: Option<&Tree>) -> Result<DrcReport, Raised> {
    let by_cell = match tree {
        Some(tree) => shapes_by_cell(tree)?,
        None => HashMap::new(),
    };
    let placements = match tree {
        Some(tree) => direct_placements(tree),
        None => Vec::new(),
    };
    let mut decks: Vec<DrcDeck> = Vec::new();
    let mut guidelines: Vec<drc::Rule> = Vec::new();
    let mut origins: Vec<GuidelineOrigin> = Vec::new();
    let mut combined: HashMap<(String, String), i64> = HashMap::new();
    let mut descriptions: Vec<String> = Vec::new();
    for found in &report.decks {
        let config = found.configuration.as_option();
        let id = config.map_or("", |c| c.id.as_str());
        if id == "guidelines" {
            for rule in found.rules.iter().filter(|r| r.kind.to_i32() == GUIDELINE) {
                guidelines.push(rule.clone());
                for violation in &rule.violations {
                    origins.push(GuidelineOrigin {
                        source: origin(&rule.name, violation, &by_cell)?.into(),
                        ..Default::default()
                    });
                }
            }
            continue;
        }
        let Some(kind) = kind(id) else {
            return Err(Raised::new(
                "ValueError",
                format!("unknown DRC deck id: {id}"),
            ));
        };
        let (name, options) = identity(found)?;
        for rule in &found.rules {
            if rule.kind.to_i32() == RULE && !rule.violations.is_empty() {
                *combined
                    .entry((rule.name.clone(), rule.description.clone()))
                    .or_default() += rule.violations.len() as i64;
            }
        }
        let mut antennas: Vec<AntennaViolation> = found
            .rules
            .iter()
            .flat_map(|rule| &rule.violations)
            .filter_map(|violation| violation.antenna.as_option())
            .map(|antenna| AntennaViolation {
                cell: antenna.cell.clone(),
                plane: antenna.plane.clone(),
                ratio: antenna.ratio,
                limit: antenna.limit,
                figure: antenna.figure,
                gate: rect(&antenna.gate.as_option().cloned().unwrap_or_default()).into(),
                antenna: rect(&antenna.antenna.as_option().cloned().unwrap_or_default()).into(),
                ..Default::default()
            })
            .collect();
        // The worst first, then by place, as Python's tuples compare, two
        // figures that are equal, -0.0 and 0.0 among them, tied; a NaN, which
        // Python's tuples leave unordered, after every other figure, so that
        // the order is a total one (`worst_first`).
        antennas.sort_by(|a, b| {
            worst_first(a.figure, b.figure)
                .then_with(|| a.cell.cmp(&b.cell))
                .then_with(|| a.plane.cmp(&b.plane))
                .then_with(|| corner(a.gate.as_option()).cmp(&corner(b.gate.as_option())))
                .then_with(|| corner(a.antenna.as_option()).cmp(&corner(b.antenna.as_option())))
        });
        let violations = int64(found.violations)?;
        decks.push(DrcDeck {
            kind: kind.into(),
            deck: name.clone(),
            options: options.clone(),
            violations,
            rules: rules_of(
                found
                    .rules
                    .iter()
                    .filter(|r| !r.violations.is_empty() || id == "own"),
            ),
            antennas,
            ..Default::default()
        });
        let klayout = matches!(
            config.and_then(|c| c.runner.as_ref()),
            Some(decks_rust_proto::drc::__buffa::oneof::deck::Runner::KlayoutDrc(_))
        );
        let mut description = vec![if klayout { "klayout" } else { "magic" }.to_string(), name];
        if klayout {
            description.extend(options);
        }
        descriptions.push(description.join(" "));
    }
    let mut rules: Vec<((String, String), i64)> = combined.into_iter().collect();
    rules.sort_by(|((an, ad), _), ((bn, bd), _)| (ad, an).cmp(&(bd, bn)));
    Ok(DrcReport {
        cell: report.cell.clone(),
        pdk: report.pdk.clone(),
        deck: descriptions.join("; "),
        violations: int64(report.violations)?,
        rules: rules
            .into_iter()
            .map(|((name, description), violations)| DrcRule {
                name,
                description,
                violations,
                ..Default::default()
            })
            .collect(),
        decks,
        guidelines,
        guideline_findings: int64(report.guideline_findings)?,
        guideline_origins: origins,
        placements,
        ..Default::default()
    })
}

/// Two antennas' figures, the larger first, equal ones tied as Python's
/// `==` ties them, and a NaN after every other figure, tied with another
/// NaN: a total order, where Python's tuples leave a NaN unordered and its
/// place timsort's own.
fn worst_first(a: f64, b: f64) -> std::cmp::Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal),
    }
}

/// A rectangle's lower left corner, by which antennas at one figure order.
fn corner(rect: Option<&cell_rust_proto::ledare::Rect>) -> (i64, i64) {
    rect.map_or((0, 0), |r| (r.x0, r.y0))
}
