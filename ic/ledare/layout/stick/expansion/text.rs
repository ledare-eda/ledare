//! An [`Expanded`] as text, one line for each node, segment, access, order,
//! correspondence and its pairs, statement and name's provenance, which the
//! fixtures' golden file holds
//! (proposals/stick_blocks.md, "Where the tests go"). Each field is
//! written out, a pin's native area, an access's envelope and an order's
//! layers and label among them, so that the golden pins them explicitly;
//! and first, [`problems`], what an expansion must never give.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{
    correspondence, native_access, node, pin, segment, spatial_order,
};
use statements_rust_proto::ledare::statement;

/// `expanded`, of a diagram of `text` in the file named `file`, as text: its
/// provenance's ranges as `file:line:column` of their starts.
pub fn describe(expanded: &Expanded, file: &str, text: &str) -> String {
    let mut out = String::new();
    for problem in problems(expanded) {
        let _ = writeln!(out, "problem: {problem}");
    }
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    out.push_str("nodes:\n");
    for n in &graph.nodes {
        let line = match &n.kind {
            Some(node::Kind::Pin(p)) => {
                let area = match p.native_area.as_known() {
                    Some(pin::NativeArea::OFF) => "off",
                    Some(pin::NativeArea::REQUIRED) => "required",
                    Some(pin::NativeArea::AUTO) => "auto",
                    _ => "unspecified",
                };
                format!("pin {} source {} native_area {area}", p.name, p.source)
            }
            Some(node::Kind::Junction(j)) => format!(
                "junction {} on {}{}",
                j.name,
                j.layer,
                if j.reaching { " reaching" } else { "" }
            ),
            Some(node::Kind::Via(v)) => {
                let mut line = format!("via {} {} to {}", v.name, v.bottom, v.top);
                if let Some(at) = &v.at {
                    let _ = write!(line, " at {at}");
                }
                if let Some(on) = v.on.as_option() {
                    let _ = write!(line, " on {} {}", on.first, on.second);
                }
                line
            }
            Some(node::Kind::Boundary(b)) => {
                format!("boundary {} on {} side {:?}", b.name, b.layer, b.side)
            }
            None => "unset".to_string(),
        };
        let _ = writeln!(out, "  {line}");
    }
    out.push_str("segments:\n");
    for s in &graph.segments {
        let direction = match s.direction.as_known() {
            Some(segment::Direction::RIGHT) => "right",
            Some(segment::Direction::LEFT) => "left",
            Some(segment::Direction::UP) => "up",
            Some(segment::Direction::DOWN) => "down",
            _ => "unspecified",
        };
        let _ = write!(
            out,
            "  {} on {}: {} {direction} to {}",
            s.name, s.layer, s.start, s.end
        );
        if s.width != 0 {
            let _ = write!(out, ", {} nm wide", s.width);
        }
        if s.continues {
            out.push_str(", continues");
        }
        out.push('\n');
    }
    out.push_str("accesses:\n");
    for a in &graph.accesses {
        let side = match a.side.as_known() {
            Some(native_access::Side::UP) => "up",
            Some(native_access::Side::DOWN) => "down",
            _ => "unspecified",
        };
        let _ = writeln!(
            out,
            "  {} of {} at {} {side}, envelope [{}]",
            a.name,
            a.pin,
            a.landing,
            a.envelope.join(", ")
        );
    }
    if !graph.exports.is_empty() {
        out.push_str("exports:\n");
        for e in &graph.exports {
            let run = if e.run {
                ", its whole straight run"
            } else {
                ""
            };
            let _ = writeln!(out, "  {} at {}{run}", e.net, e.segment);
        }
    }
    if !graph.orders.is_empty() {
        out.push_str("orders:\n");
        for o in &graph.orders {
            let word = match o.direction.as_known() {
                Some(spatial_order::Direction::LEFT_TO_RIGHT) => "left of",
                Some(spatial_order::Direction::TOP_TO_BOTTOM) => "above",
                Some(spatial_order::Direction::BOTTOM_TO_TOP) => "below",
                _ => "unspecified",
            };
            let _ = write!(out, "  {}: {}", o.name, o.items.join(&format!(" {word} ")));
            if !o.layers.is_empty() {
                let _ = write!(out, " on {}", o.layers.join(", "));
            }
            if o.own {
                out.push_str(", own");
            }
            let _ = writeln!(out, ", labelled {}", o.label);
        }
    }
    if !graph.correspondences.is_empty() {
        out.push_str("correspondences:\n");
        for c in &graph.correspondences {
            let transform = match c.transform.as_known() {
                Some(correspondence::Transform::MIRROR_X) => "mirror_x",
                Some(correspondence::Transform::MIRROR_Y) => "mirror_y",
                Some(correspondence::Transform::HALF_TURN) => "half_turn",
                _ => "unspecified",
            };
            let about = c
                .about
                .as_option()
                .map_or(String::new(), |a| format!("{}, {}", a.first, a.second));
            let free: Vec<&str> = c
                .free
                .iter()
                .map(|axis| match axis.as_known() {
                    Some(correspondence::Axis::X) => "x",
                    Some(correspondence::Axis::Y) => "y",
                    _ => "unspecified",
                })
                .collect();
            let _ = write!(out, "  {}: {transform} about {about}", c.name);
            if !free.is_empty() {
                let _ = write!(out, ", free in {}", free.join(", "));
            }
            out.push('\n');
            for pair in &c.pairs {
                let _ = writeln!(out, "    {} ~ {}", pair.first, pair.second);
            }
        }
    }
    if !expanded.statements.is_empty() {
        out.push_str("statements:\n");
        for st in &expanded.statements {
            match &st.kind {
                Some(statement::Kind::Alike(alike)) => {
                    let gaps: Vec<String> = alike
                        .gaps
                        .iter()
                        .map(|g| format!("{}-{}", g.upper, g.lower))
                        .collect();
                    let _ = writeln!(out, "  alike {}: {}", gaps.join(", "), alike.why);
                }
                _ => {
                    let _ = writeln!(out, "  {st:?}");
                }
            }
        }
    }
    // What later steps add, which 2e's fixtures hold none of.
    let others = [
        ("spacings", graph.spacings.len()),
        ("widths", graph.widths.len()),
        ("same metals", graph.same_metals.len()),
    ];
    for (what, count) in others {
        if count > 0 {
            let _ = writeln!(out, "{what}: {count}");
        }
    }
    out.push_str("provenance:\n");
    for o in &expanded.provenance {
        let _ = writeln!(
            out,
            "  {}: {}: {}",
            o.name,
            place(file, text, o.start),
            o.what
        );
    }
    out
}

/// What `expanded` must never hold (stick_blocks.md, "The MRs", 2a): a
/// name that a segment, an access, a via's `at` or `on` or a
/// correspondence's pair names that no node has, an export of what is no
/// segment or pin, an order's item that is no node or segment and has no
/// provenance, as a rows' object that an order names has, an order of fewer
/// than two items, a name that two nodes, segments, accesses, orders or
/// correspondences share, and a name of the graph without its provenance,
/// or with two.
pub fn problems(expanded: &Expanded) -> Vec<String> {
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    let nodes: Vec<&str> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) => p.name.as_str(),
            Some(node::Kind::Junction(j)) => j.name.as_str(),
            Some(node::Kind::Via(v)) => v.name.as_str(),
            Some(node::Kind::Boundary(b)) => b.name.as_str(),
            None => "",
        })
        .collect();
    let mut found = Vec::new();
    let known: BTreeSet<&str> = nodes.iter().copied().collect();
    let mut dangling = |what: &str, name: &str| {
        if !known.contains(name) {
            found.push(format!("{what} names {name:?}, which no node is"));
        }
    };
    for s in &graph.segments {
        dangling(&s.name, &s.start);
        dangling(&s.name, &s.end);
    }
    for a in &graph.accesses {
        dangling(&a.name, &a.pin);
        dangling(&a.name, &a.landing);
        for v in &a.envelope {
            dangling(&a.name, v);
        }
    }
    for n in &graph.nodes {
        if let Some(node::Kind::Via(v)) = &n.kind {
            if let Some(at) = &v.at {
                dangling(&v.name, at);
            }
            if let Some(on) = v.on.as_option() {
                dangling(&v.name, &on.first);
                dangling(&v.name, &on.second);
            }
        }
    }
    for c in &graph.correspondences {
        for pair in &c.pairs {
            dangling(&c.name, &pair.first);
            dangling(&c.name, &pair.second);
        }
    }
    let segments: BTreeSet<&str> = graph.segments.iter().map(|s| s.name.as_str()).collect();
    let traced: BTreeSet<&str> = expanded
        .provenance
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    // The rows' objects that the orders name, which are no node or segment.
    let mut objects: BTreeSet<&str> = BTreeSet::new();
    for o in &graph.orders {
        if o.items.len() < 2 {
            found.push(format!("{} orders fewer than two items", o.name));
        }
        for item in &o.items {
            let item = item.as_str();
            if known.contains(item) || segments.contains(item) {
                continue;
            }
            if traced.contains(item) {
                objects.insert(item);
            } else {
                found.push(format!(
                    "{} names {item:?}, which no node, segment or object is",
                    o.name
                ));
            }
        }
    }
    let pins: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) => Some(p.name.as_str()),
            _ => None,
        })
        .collect();
    for e in &graph.exports {
        if !segments.contains(e.segment.as_str()) && !pins.contains(e.segment.as_str()) {
            found.push(format!(
                "an export names {:?}, which no segment or pin is",
                e.segment
            ));
        }
    }
    let names: Vec<&str> = nodes
        .iter()
        .copied()
        .chain(graph.segments.iter().map(|s| s.name.as_str()))
        .chain(graph.accesses.iter().map(|a| a.name.as_str()))
        .chain(graph.orders.iter().map(|o| o.name.as_str()))
        .chain(graph.correspondences.iter().map(|c| c.name.as_str()))
        .chain(objects.iter().copied())
        .collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for name in &names {
        if !seen.insert(name) {
            found.push(format!("{name:?} names two things"));
        }
    }
    let mut origins: BTreeMap<&str, usize> = BTreeMap::new();
    for o in &expanded.provenance {
        *origins.entry(o.name.as_str()).or_default() += 1;
    }
    for name in &seen {
        match origins.get(name) {
            Some(1) => {}
            Some(_) => found.push(format!("{name:?} has two provenances")),
            None => found.push(format!("{name:?} has no provenance")),
        }
    }
    for name in origins.keys() {
        if !seen.contains(name) {
            found.push(format!(
                "the provenance names {name:?}, which the graph doesn't"
            ));
        }
    }
    found
}

/// Byte `at` of `text` as `file:line:column`, each from 1, the column in
/// characters.
fn place(file: &str, text: &str, at: u32) -> String {
    let at = (at as usize).min(text.len());
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..at].matches('\n').count() + 1;
    let column = text[line_start..at].chars().count() + 1;
    format!("{file}:{line}:{column}")
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
