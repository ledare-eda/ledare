//! An [`Expanded`] as text, one line for each node, segment, access and
//! name's provenance, which the fixtures' golden file holds
//! (proposals/stick_blocks.md, "Where the tests go"). Each field is
//! written out, a pin's native area and an access's envelope among them,
//! so that the golden pins them explicitly; and first, [`problems`], what
//! an expansion must never give.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{native_access, node, pin, segment};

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
    // What later steps add, which 2b's fixtures hold none of.
    let others = [
        ("orders", graph.orders.len()),
        ("correspondences", graph.correspondences.len()),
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
/// name that a segment, an access or a via's `at` or `on` names that no
/// node has, an export of what is no segment or pin, a
/// name that two nodes, segments or accesses share, and a name of the graph
/// without its provenance, or with two.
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
    let segments: BTreeSet<&str> = graph.segments.iter().map(|s| s.name.as_str()).collect();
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
