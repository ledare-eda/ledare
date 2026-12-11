// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `expanded_text`: an [`Expanded`] as text, one line for each
//! node, segment, access, order, correspondence and its pairs, spacing,
//! width, same metal, within, statement, pin's place and name's
//! provenance, with a line for each of its callers where a script's
//! place has any, the abutting edges, the pins passed through, the meets,
//! the fill's exclusions, the cells' pins that no symmetry statement gives
//! an image, the copper groups, the construction sites with each of their
//! alternatives' items and images and the constructions made, and whether
//! the layout asks for fill mirrored across the middle
//! row, or, of several frames, what each frame asks of its fill and what
//! establishes its axis height, which the fixtures' golden file holds
//! (proposals/done/stick_blocks.md, "Where the tests go"). Each field is
//! written out, a pin's native area, an access's envelope and an order's
//! layers and label among them, so that the golden pins them explicitly;
//! and first, [`problems`], what an expansion must never give.
//!
//! It reads the message alone, so it is a crate of its own beside Stick's
//! expansion, which links it, as the procedural layouts' host does, which
//! writes an `Expanded` too and links no code of the expansion's
//! (proposals/done/procedural_layouts.md, "The output's contract (3a)").

#![deny(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{
    CopperGroup, CoverEdge, NativeAccess, Node, Segment, Site, correspondence, cover_edge,
    native_access, node, pin, same_metal, segment, spatial_order, within,
};
use statements_rust_proto::ledare::{Statement, cut_choices, ordered, statement, two_cuts};
use units_rust_proto::ledare::length;

/// `expanded`, of a diagram or a script of `text` in the file named `file`,
/// as text: its provenance's ranges and their callers' as `file:line:column`
/// of their starts, each caller on a line of its own after its place, the
/// innermost first.
pub fn describe(expanded: &Expanded, file: &str, text: &str) -> String {
    let mut out = String::new();
    for problem in problems(expanded) {
        let _ = writeln!(out, "problem: {problem}");
    }
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    out.push_str("nodes:\n");
    for n in &graph.nodes {
        let _ = writeln!(out, "  {}", node_line(n));
    }
    out.push_str("segments:\n");
    for s in &graph.segments {
        let _ = writeln!(out, "  {}", segment_line(s));
    }
    out.push_str("accesses:\n");
    for a in &graph.accesses {
        let _ = writeln!(out, "  {}", access_line(a));
    }
    if !graph.copper_groups.is_empty() {
        out.push_str("copper groups:\n");
        for g in &graph.copper_groups {
            let _ = writeln!(out, "  {}", group_line(g));
        }
    }
    if !graph.sites.is_empty() {
        out.push_str("sites:\n");
        for site in &graph.sites {
            site_lines(&mut out, site);
        }
    }
    if !expanded.constructions.is_empty() {
        let _ = writeln!(out, "constructions: {}", expanded.constructions.join(", "));
    }
    if !graph.exports.is_empty() {
        out.push_str("exports:\n");
        for e in &graph.exports {
            let run = if e.run {
                ", its whole straight run"
            } else {
                ""
            };
            let parts = if e.parts.is_empty() {
                String::new()
            } else {
                format!(", with {}", e.parts.join(", "))
            };
            let _ = writeln!(out, "  {} at {}{run}{parts}", e.net, e.segment);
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
    if !graph.head_pairs.is_empty() {
        out.push_str("head pairs:\n");
        for h in &graph.head_pairs {
            let _ = writeln!(out, "  {}:", h.name);
            for pair in &h.heads {
                let _ = writeln!(out, "    {} ~ {}", pair.first, pair.second);
            }
        }
    }
    if !graph.spacings.is_empty() {
        out.push_str("spacings:\n");
        for sp in &graph.spacings {
            let _ = writeln!(
                out,
                "  {}: [{}] from [{}] times {}, labelled {}",
                sp.name,
                sp.a.join(", "),
                sp.b.join(", "),
                sp.times,
                sp.label
            );
        }
    }
    if !graph.widths.is_empty() {
        out.push_str("widths:\n");
        for w in &graph.widths {
            let _ = write!(out, "  {}: [{}] {} nm", w.name, w.nets.join(", "), w.nm);
            if !w.layers.is_empty() {
                let _ = write!(out, " on {}", w.layers.join(", "));
            }
            let _ = writeln!(out, ", labelled {}", w.label);
        }
    }
    if !graph.same_metals.is_empty() {
        out.push_str("same metals:\n");
        for m in &graph.same_metals {
            let coverage = match m.coverage.as_known() {
                Some(same_metal::Coverage::NONE) => "none",
                Some(same_metal::Coverage::EQUAL) => "equal",
                _ => "unspecified",
            };
            let _ = writeln!(
                out,
                "  {}: [{}] coverage {coverage}",
                m.name,
                m.members.join(", ")
            );
        }
    }
    if !graph.withins.is_empty() {
        out.push_str("withins:\n");
        for w in &graph.withins {
            let end = match w.end.as_known() {
                Some(within::End::NEITHER) => "",
                Some(within::End::LEFT) => ", at its left end",
                Some(within::End::RIGHT) => ", at its right end",
                _ => ", at an unspecified end",
            };
            let _ = write!(out, "  {}: {} within {}{end}", w.name, w.item, w.object);
            if !w.layers.is_empty() {
                let _ = write!(out, " on {}", w.layers.join(", "));
            }
            if w.points {
                out.push_str(", by its points");
            }
            let _ = writeln!(out, ", labelled {}", w.label);
        }
    }
    if !graph.distances.is_empty() {
        out.push_str("distances:\n");
        for d in &graph.distances {
            let across = if d.across_y { " up and down" } else { "" };
            let _ = writeln!(
                out,
                "  {}: {} and {} at most {} nm apart{across}, labelled {}",
                d.name, d.first, d.second, d.most, d.label
            );
        }
    }
    if !expanded.statements.is_empty() {
        out.push_str("statements:\n");
        for st in &expanded.statements {
            let _ = writeln!(out, "  {}", statement_text(st));
        }
    }
    if !expanded.abut.is_empty() {
        let _ = writeln!(out, "abut: {}", expanded.abut.join(", "));
    }
    if !expanded.pins_at.is_empty() {
        out.push_str("pins at:\n");
        for pin in &expanded.pins_at {
            let at = match pin.at.as_option().and_then(|l| l.value.as_ref()) {
                Some(length::Value::Nm(nm)) => format!("{nm} nm"),
                Some(length::Value::Um(um)) => format!("{um} um"),
                None => "nowhere".to_string(),
            };
            let _ = writeln!(out, "  {} at {at}", pin.port);
        }
    }
    if !expanded.passed.is_empty() {
        out.push_str("passes through:\n");
        for passed in &expanded.passed {
            let _ = writeln!(out, "  {}: {}", passed.port, passed.contacts.join(", "));
        }
    }
    if !expanded.meets.is_empty() {
        out.push_str("meets:\n");
        for meet in &expanded.meets {
            let _ = writeln!(
                out,
                "  {}: {} with {}, of {:?}, at {}",
                meet.name,
                meet.a.join(", "),
                meet.b.join(", "),
                meet.net,
                place(file, text, meet.start)
            );
        }
    }
    if !expanded.fill_exclusions.is_empty() {
        out.push_str("excluded from the fill:\n");
        for excluded in &expanded.fill_exclusions {
            let target = match (excluded.members.is_empty(), excluded.rows.is_empty()) {
                (_, true) => excluded.members.join(", "),
                (true, false) => format!("rows {}", excluded.rows.join(", ")),
                (false, false) => format!(
                    "{}; rows {}",
                    excluded.members.join(", "),
                    excluded.rows.join(", ")
                ),
            };
            let _ = writeln!(out, "  {target}: {}", excluded.why);
        }
    }
    if !expanded.unpaired.is_empty() {
        out.push_str("unpaired pins:\n");
        for unpaired in &expanded.unpaired {
            let _ = if unpaired.reason.is_empty() {
                writeln!(
                    out,
                    "  {} under {}, taken at {}",
                    unpaired.contact,
                    unpaired.statement,
                    place(file, text, unpaired.start)
                )
            } else {
                writeln!(
                    out,
                    "  {} under {}, taken at {} ({})",
                    unpaired.contact,
                    unpaired.statement,
                    place(file, text, unpaired.start),
                    unpaired.reason
                )
            };
        }
    }
    if !expanded.cell_pin_pairs.is_empty() {
        out.push_str("paired cell pins:\n");
        for paired in &expanded.cell_pin_pairs {
            let _ = writeln!(out, "  {}:", paired.name);
            for pair in &paired.pins {
                let _ = writeln!(out, "    {} ~ {}", pair.first, pair.second);
            }
        }
    }
    if expanded.top_to_bottom {
        out.push_str("top to bottom: asks for fill mirrored across the middle row\n");
    }
    // Of a layout of several frames, each frame whose statements ask
    // anything of its fill, as `FrameFill` holds it.
    let asking: Vec<_> = (expanded.frame_fills.iter())
        .filter(|f| f.left_to_right || !f.top_to_bottom.is_empty())
        .collect();
    if !asking.is_empty() {
        out.push_str("frames' fill:\n");
        for frame in asking {
            if frame.left_to_right {
                let _ = writeln!(out, "  {}: mirrored left to right", frame.frame);
            }
            for axis in &frame.top_to_bottom {
                let mut sources: Vec<String> = Vec::new();
                if !axis.correspondence.is_empty() {
                    sources.push(format!("correspondence {}", axis.correspondence));
                }
                sources.extend(axis.rails.iter().map(|rail| format!("rail {rail}")));
                sources.extend(
                    (axis.images.iter())
                        .map(|pair| format!("rows {} and {}", pair.upper, pair.lower)),
                );
                sources.extend(
                    (axis.cells.iter()).map(|row| format!("the subcell of the row of cells {row}")),
                );
                let _ = writeln!(
                    out,
                    "  {}: mirrored top to bottom by {} at {}, its axis from {}",
                    frame.frame,
                    axis.statement,
                    place(file, text, axis.start),
                    if sources.is_empty() {
                        "nothing".to_string()
                    } else {
                        sources.join(", ")
                    }
                );
            }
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
        for caller in &o.callers {
            let _ = writeln!(out, "    called at {}", place(file, text, caller.start));
        }
    }
    out
}

/// A node as a line of text.
fn node_line(n: &Node) -> String {
    match &n.kind {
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
            "junction {} on {}{}{}",
            j.name,
            j.layer,
            if j.reaching { " reaching" } else { "" },
            if j.joint { " joint" } else { "" }
        ),
        Some(node::Kind::Via(v)) => {
            let mut line = format!("via {} {} to {}", v.name, v.bottom, v.top);
            if let Some(at) = &v.at {
                let _ = write!(line, " at {at}");
            }
            if let Some(on) = v.on.as_option() {
                let _ = write!(line, " on {} {}", on.first, on.second);
                if !on.layer.is_empty() {
                    let _ = write!(line, " of {}", on.layer);
                }
            }
            line
        }
        Some(node::Kind::Boundary(b)) => {
            format!("boundary {} on {} side {:?}", b.name, b.layer, b.side)
        }
        None => "unset".to_string(),
    }
}

/// A segment as a line of text.
fn segment_line(s: &Segment) -> String {
    let direction = match s.direction.as_known() {
        Some(segment::Direction::RIGHT) => "right",
        Some(segment::Direction::LEFT) => "left",
        Some(segment::Direction::UP) => "up",
        Some(segment::Direction::DOWN) => "down",
        _ => "unspecified",
    };
    let mut line = format!(
        "{} on {}: {} {direction} to {}",
        s.name, s.layer, s.start, s.end
    );
    if s.width != 0 {
        let _ = write!(line, ", {} nm wide", s.width);
    }
    if s.continues {
        line.push_str(", continues");
    }
    if s.start_overhang {
        line.push_str(", may stand past its start");
    }
    if s.end_overhang {
        line.push_str(", may stand past its end");
    }
    line
}

/// An access as a line of text.
fn access_line(a: &NativeAccess) -> String {
    let side = match a.side.as_known() {
        Some(native_access::Side::UP) => "up",
        Some(native_access::Side::DOWN) => "down",
        _ => "unspecified",
    };
    format!(
        "{} of {} at {} {side}, envelope [{}]",
        a.name,
        a.pin,
        a.landing,
        a.envelope.join(", ")
    )
}

/// A cover's edge as text: its member and its side.
fn edge_text(e: Option<&CoverEdge>) -> String {
    let Some(e) = e else {
        return "unset".to_string();
    };
    let side = match e.side.as_known() {
        Some(cover_edge::Side::LEFT) => "left",
        Some(cover_edge::Side::RIGHT) => "right",
        Some(cover_edge::Side::BOTTOM) => "bottom",
        Some(cover_edge::Side::TOP) => "top",
        _ => "unspecified",
    };
    format!("{}'s {side}", e.member)
}

/// A copper group as a line of text.
fn group_line(g: &CopperGroup) -> String {
    let mut line = format!(
        "{} of {:?} on {}: [{}]",
        g.name,
        g.net,
        g.layer,
        g.members.join(", ")
    );
    for c in &g.covers {
        let _ = write!(
            line,
            ", covered at {} from {} to {}, {} to {}",
            c.owner,
            edge_text(c.left.as_option()),
            edge_text(c.right.as_option()),
            edge_text(c.bottom.as_option()),
            edge_text(c.top.as_option())
        );
    }
    if !g.area_waived.is_empty() {
        let _ = write!(line, ", area of [{}] waived", g.area_waived.join(", "));
    }
    line
}

/// A site as lines of text: its family and slots, each alternative's tier,
/// items and bindings, and its images.
fn site_lines(out: &mut String, site: &Site) {
    let _ = writeln!(
        out,
        "  {} of {}, slots [{}]",
        site.name,
        site.family,
        site.slots.join(", ")
    );
    for a in &site.alternatives {
        let _ = writeln!(out, "    {}, tier {}", a.name, a.preference_tier);
        for n in &a.nodes {
            let _ = writeln!(out, "      {}", node_line(n));
        }
        for s in &a.segments {
            let _ = writeln!(out, "      {}", segment_line(s));
        }
        for x in &a.accesses {
            let _ = writeln!(out, "      access {}", access_line(x));
        }
        for g in &a.copper_groups {
            let _ = writeln!(out, "      group {}", group_line(g));
        }
        for b in &a.bindings {
            let _ = writeln!(out, "      binds {} to {}", b.slot, b.node);
        }
    }
    for image in &site.images {
        let _ = writeln!(
            out,
            "    image under {} onto {}:",
            image.correspondence, image.site
        );
        for a in &image.alternatives {
            let pairs: Vec<String> = a
                .nodes
                .iter()
                .map(|p| format!("{} ~ {}", p.first, p.second))
                .collect();
            let _ = writeln!(
                out,
                "      {} onto {} [{}]",
                a.alternative,
                a.image,
                pairs.join(", ")
            );
        }
    }
}

/// A statement as text: its kind and each of its fields.
pub fn statement_text(st: &Statement) -> String {
    let list = |items: &[String]| format!("[{}]", items.join(", "));
    match &st.kind {
        Some(statement::Kind::Alike(alike)) => {
            let gaps: Vec<String> = alike
                .gaps
                .iter()
                .map(|g| format!("{}-{}", g.upper, g.lower))
                .collect();
            format!("alike {}: {}", gaps.join(", "), alike.why)
        }
        Some(statement::Kind::Shielded(s)) => format!("shielded {} by {}", s.net, s.by),
        Some(statement::Kind::Cleared(c)) => format!("cleared {}", list(&c.rows)),
        Some(statement::Kind::Spaced(s)) => {
            format!(
                "spaced {} from {} times {}",
                list(&s.a),
                list(&s.b),
                s.times
            )
        }
        Some(statement::Kind::Widened(w)) => {
            let on = if w.layers.is_empty() {
                String::new()
            } else {
                format!(" on {}", list(&w.layers))
            };
            format!("widened {} {} nm{on}", list(&w.nets), w.nm)
        }
        Some(statement::Kind::SameMetal(m)) => {
            let coverage = match m.coverage.as_known() {
                Some(statements_rust_proto::ledare::same_metal::Coverage::NONE) => "none",
                Some(statements_rust_proto::ledare::same_metal::Coverage::EQUAL) => "equal",
                _ => "unspecified",
            };
            format!("same metal {} coverage {coverage}", list(&m.members))
        }
        Some(statement::Kind::SingleCuts(c)) => {
            let at = if c.at.is_empty() {
                String::new()
            } else {
                format!(" at {}", list(&c.at))
            };
            format!(
                "single cuts {}{at}: {}",
                list(&c.nets),
                c.why.as_deref().unwrap_or_default()
            )
        }
        Some(statement::Kind::NoMatchedEnclosures(n)) => format!(
            "no matched enclosures {}: {}",
            list(&n.devices),
            n.why.as_deref().unwrap_or_default()
        ),
        Some(statement::Kind::TwoCuts(t)) => {
            let along = match t.along.as_known() {
                Some(two_cuts::Axis::X) => "x",
                Some(two_cuts::Axis::Y) => "y",
                _ => "unspecified",
            };
            format!("two cuts along {along} at {}", list(&t.at))
        }
        Some(statement::Kind::CutChoices(c)) => {
            let mode = match c.mode.as_known() {
                Some(cut_choices::Mode::AUTO) => "auto",
                Some(cut_choices::Mode::HEURISTIC) => "heuristic",
                _ => "unspecified",
            };
            format!("cut choices {mode}")
        }
        Some(statement::Kind::LeastSpaces(r)) => {
            format!(
                "least spaces of {} on {}: {}",
                list(&r.nets),
                list(&r.layers),
                r.why
            )
        }
        Some(statement::Kind::NoEndPads(r)) => {
            let at = if r.at.is_empty() {
                String::new()
            } else {
                format!(" at {}", list(&r.at))
            };
            format!(
                "no end pads of {} on {}{at}: {}",
                list(&r.nets),
                list(&r.layers),
                r.why
            )
        }
        Some(statement::Kind::AllowUnrelatedConductors(a)) => {
            format!("allow unrelated conductors {}: {}", list(&a.members), a.why)
        }
        Some(statement::Kind::Ordered(o)) => {
            let on = if o.layers.is_empty() {
                String::new()
            } else {
                format!(" on {}", list(&o.layers))
            };
            format!(
                "ordered {} {} {}{on}",
                o.first,
                relation(o.relation.as_known()),
                o.second
            )
        }
        Some(statement::Kind::Sided(s)) => {
            let shape = s
                .shape
                .map_or(String::new(), |shape| format!(", its shape {shape}"));
            format!(
                "sided {} {} {} on {}{shape}",
                s.via,
                relation(s.relation.as_known()),
                s.other,
                s.layer
            )
        }
        other => format!("{other:?}"),
    }
}

/// An order's relation, as a statement's text writes it.
fn relation(relation: Option<ordered::Relation>) -> &'static str {
    match relation {
        Some(ordered::Relation::LEFT_OF) => "left of",
        Some(ordered::Relation::RIGHT_OF) => "right of",
        Some(ordered::Relation::BELOW) => "below",
        Some(ordered::Relation::ABOVE) => "above",
        _ => "unspecified",
    }
}

/// What `expanded` must never hold (stick_blocks.md, "The MRs", 2a): a
/// name that a segment, an access, a via's `at` or `on` or a
/// correspondence's pair names that no node has, but a site's slot where
/// the graph may name one, nor, of a site's alternative's item, a node of
/// its own either, an export of what is no
/// segment or pin, an order's item that is no node or segment and has no
/// provenance, as a rows' object that an order names has, an order of fewer
/// than two items, a within without a name, of what is no via or segment,
/// or by its points no via, junction or segment, as the lowering refuses
/// them, or of an object without provenance, a distance without a name, of
/// what is no via, junction or segment, of one item twice or under 0 nm, a
/// name that two nodes, segments, accesses, orders, correspondences,
/// spacings, widths, same metals, withins or distances share, a name of
/// the graph without its provenance, or with two, and a provenance of a
/// name that the graph doesn't hold, but a rows' object's, with its row
/// (`Origin.row`), which the provenance traces whatever names it, once, and
/// the offset of a frame that the index names (`$frame.<name>`).
pub fn problems(expanded: &Expanded) -> Vec<String> {
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    let nodes: Vec<&str> = graph.nodes.iter().map(name_of).collect();
    let mut found = Vec::new();
    let known: BTreeSet<&str> = nodes.iter().copied().collect();
    // The sites' slots, which the graph's orders, withins, distances and
    // correspondences' pairs may name in place of a node.
    let slots: BTreeSet<&str> = graph
        .sites
        .iter()
        .flat_map(|s| s.slots.iter().map(String::as_str))
        .collect();
    // Each site's alternatives' items name the graph's nodes or their own.
    for site in &graph.sites {
        for a in &site.alternatives {
            let own: BTreeSet<&str> = a.nodes.iter().map(name_of).collect();
            let mut check = |what: &str, name: &str| {
                if !known.contains(name) && !own.contains(name) {
                    found.push(format!(
                        "{what} of site {}'s {} names {name:?}, which no node is",
                        site.name, a.name
                    ));
                }
            };
            for s in &a.segments {
                check(&s.name, &s.start);
                check(&s.name, &s.end);
            }
            for x in &a.accesses {
                check(&x.name, &x.pin);
                check(&x.name, &x.landing);
            }
            for n in &a.nodes {
                if let Some(node::Kind::Via(v)) = &n.kind
                    && let Some(on) = v.on.as_option()
                {
                    check(&v.name, &on.first);
                    check(&v.name, &on.second);
                }
            }
        }
    }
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
            for name in [&pair.first, &pair.second] {
                if !slots.contains(name.as_str()) {
                    dangling(&c.name, name);
                }
            }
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
            if known.contains(item) || segments.contains(item) || slots.contains(item) {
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
    // A within holds a via or a segment within a rows' object, which its
    // provenance traces, or by its points a junction too, which has a point.
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    let junctions: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
            _ => None,
        })
        .collect();
    for w in &graph.withins {
        if w.name.is_empty() {
            found.push(format!("a within of {:?} has no name", w.item));
        }
        // In the lowering's words where they meet: a junction only by its
        // points, and by its points no other node than a via or a junction.
        let item = w.item.as_str();
        if junctions.contains(item) && !w.points {
            found.push(format!(
                "{}: {item} is a junction, which only a within by its points holds",
                w.name
            ));
        } else if w.points
            && !vias.contains(item)
            && !junctions.contains(item)
            && !segments.contains(item)
        {
            found.push(format!(
                "{}: {item} is no via, junction or segment of the graph, which a within by its \
                 points holds",
                w.name
            ));
        } else if !w.points && !vias.contains(item) && !segments.contains(item) {
            found.push(format!(
                "{}: {item} is no via or segment of the graph, which a within holds",
                w.name
            ));
        }
        if traced.contains(w.object.as_str()) {
            objects.insert(w.object.as_str());
        } else {
            found.push(format!(
                "{} names {:?}, which no object is",
                w.name, w.object
            ));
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
    // A distance holds two vias, junctions, pins or segments by their
    // points, as the lowering reads it, at least 0 nm apart, one item not
    // twice.
    for d in &graph.distances {
        if d.name.is_empty() {
            found.push(format!(
                "a distance of {:?} and {:?} has no name",
                d.first, d.second
            ));
        }
        for item in [&d.first, &d.second] {
            let item = item.as_str();
            if !vias.contains(item)
                && !junctions.contains(item)
                && !segments.contains(item)
                && !pins.contains(item)
                && !slots.contains(item)
            {
                found.push(format!(
                    "{}: {item} is no via, junction, pin or segment of the graph, which a \
                     distance holds",
                    d.name
                ));
            }
        }
        if d.first == d.second {
            found.push(format!("{} holds {:?} against itself", d.name, d.first));
        }
        if d.most < 0 {
            found.push(format!("{} is {} nm, under 0", d.name, d.most));
        }
    }
    for e in &graph.exports {
        for at in std::iter::once(&e.segment).chain(&e.parts) {
            if !segments.contains(at.as_str()) && !pins.contains(at.as_str()) {
                found.push(format!(
                    "an export names {at:?}, which no segment or pin is"
                ));
            }
        }
    }
    let names: Vec<&str> = nodes
        .iter()
        .copied()
        .chain(graph.segments.iter().map(|s| s.name.as_str()))
        .chain(graph.accesses.iter().map(|a| a.name.as_str()))
        .chain(graph.orders.iter().map(|o| o.name.as_str()))
        .chain(graph.correspondences.iter().map(|c| c.name.as_str()))
        .chain(graph.spacings.iter().map(|s| s.name.as_str()))
        .chain(graph.widths.iter().map(|w| w.name.as_str()))
        .chain(graph.same_metals.iter().map(|m| m.name.as_str()))
        .chain(graph.withins.iter().map(|w| w.name.as_str()))
        .chain(graph.distances.iter().map(|d| d.name.as_str()))
        .chain(graph.copper_groups.iter().map(|g| g.name.as_str()))
        .chain(graph.sites.iter().flat_map(|site| {
            std::iter::once(site.name.as_str())
                .chain(site.slots.iter().map(String::as_str))
                .chain(site.alternatives.iter().flat_map(|a| {
                    a.nodes
                        .iter()
                        .map(name_of)
                        .chain(a.segments.iter().map(|s| s.name.as_str()))
                        .chain(a.accesses.iter().map(|x| x.name.as_str()))
                        .chain(a.copper_groups.iter().map(|g| g.name.as_str()))
                }))
        }))
        .chain(objects.iter().copied())
        .collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for name in &names {
        if !seen.insert(name) {
            found.push(format!("{name:?} names two things"));
        }
    }
    let mut origins: BTreeMap<&str, usize> = BTreeMap::new();
    // The rows' objects, which the provenance traces whatever names them,
    // each with its row: the graph need not name one.
    let mut rows_objects: BTreeSet<&str> = BTreeSet::new();
    for o in &expanded.provenance {
        *origins.entry(o.name.as_str()).or_default() += 1;
        if !o.row.is_empty() {
            rows_objects.insert(o.name.as_str());
        }
    }
    for name in &seen {
        match origins.get(name) {
            Some(1) => {}
            Some(_) => found.push(format!("{name:?} has two provenances")),
            None => found.push(format!("{name:?} has no provenance")),
        }
    }
    // The offsets of the frames that the index names, `$frame.<name>`, which
    // a procedural layout's provenance places at its `frame`'s call, with its
    // callers, where a diagram's index places a frame alone.
    let frames: BTreeSet<String> = (expanded.frames.iter())
        .filter(|f| !f.name.is_empty())
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    for (name, &count) in &origins {
        if seen.contains(name) {
            continue;
        }
        if !rows_objects.contains(name) && !frames.contains(*name) {
            found.push(format!(
                "the provenance names {name:?}, which the graph doesn't"
            ));
        } else if count > 1 {
            found.push(format!("{name:?} has two provenances"));
        }
    }
    found
}

/// A node's name, "" of a node of no kind.
fn name_of(n: &Node) -> &str {
    match &n.kind {
        Some(node::Kind::Pin(p)) => p.name.as_str(),
        Some(node::Kind::Junction(j)) => j.name.as_str(),
        Some(node::Kind::Via(v)) => v.name.as_str(),
        Some(node::Kind::Boundary(b)) => b.name.as_str(),
        None => "",
    }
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
#[path = "expanded_text_tests.rs"]
mod tests;
