//! An assembly as text (graph_footprints' `Assembled` and what it set in
//! its reading), line for line as assembled_cases.py writes the Python's of
//! the same request, for the assembly's tests: the constraints, the
//! footprints, the pads, the options' rows, the matched vias, the orders'
//! extents, the stated orders that it holds, the accesses' choices and
//! lanes, the native joints, and the reading's reasons and native areas.

#![allow(
    dead_code,
    reason = "each crate's tests use the helpers that they need"
)]

use super::Assembled;
use constraints::{Constraints, Edge};
use graph_rust_proto::ledare::routing::SpatialOrder;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use metric::{Row, Solver};
use placing::{Expr, Footprint, Region, Wide};
use python_format::repr;
use reading::Read;
use shapes::Shape;
use via_rows::{OptionRows, Pick};

fn expr(e: &Expr) -> String {
    format!("{}{:+}", e.variable, e.offset)
}

/// A footprint as assembled_cases.py's `_fp` writes it.
pub fn fp(f: &Footprint) -> String {
    let joins: Vec<&str> = f.joins.iter().map(String::as_str).collect();
    format!(
        "{} {} {} {} {} {} {} joins=[{}] of=[{}]",
        f.owner,
        f.layer,
        f.net,
        expr(&f.x0),
        expr(&f.y0),
        expr(&f.x1),
        expr(&f.y1),
        joins.join(", "),
        f.of.join(", ")
    )
}

/// A shape as assembled_cases.py's `_shape` writes it.
pub fn shape(s: &Shape) -> String {
    let r = s.rect;
    format!(
        "{} {} ({}, {}, {}, {})",
        s.layer, s.net, r.x0, r.y0, r.x1, r.y1
    )
}

fn region(r: &Option<Region>) -> String {
    match r {
        None => "None".into(),
        Some(r) => format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1),
    }
}

fn wide(d: &Wide) -> String {
    format!(
        "{} -> {} {} {} [{}]",
        d.before,
        d.after,
        d.distance,
        repr(&d.reason),
        d.names.join(", ")
    )
}

fn row(r: &Row) -> String {
    let terms: Vec<String> = r.terms.iter().map(|(n, k)| format!("{n}*{k}")).collect();
    let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
    format!(
        "{} [{}, {upper}] {} [{}] {} {}",
        terms.join(" "),
        r.lower,
        repr(&r.reason),
        r.names.join(", "),
        repr(&r.unit),
        repr(&r.source)
    )
}

fn edge(e: &Edge) -> String {
    format!(
        "{} -> {} {} {} [{}] {}",
        e.before,
        e.after,
        e.distance,
        repr(&e.reason),
        e.names.join(", "),
        repr(&e.source)
    )
}

fn pick(p: &Pick) -> String {
    let each: Vec<String> = p.iter().map(|(n, k)| format!("{n}:{k}")).collect();
    format!("{{{}}}", each.join(", "))
}

fn terms<'t>(t: impl Iterator<Item = (&'t String, &'t i64)>) -> String {
    let each: Vec<String> = t.map(|(n, k)| format!("{n}={k}")).collect();
    each.join(", ")
}

/// An order as assembled_cases.py's `_order_text` writes it.
pub fn order_text(o: &SpatialOrder) -> String {
    let direction = match o.direction.as_known() {
        Some(Direction::LEFT_TO_RIGHT) => "left_to_right",
        Some(Direction::BOTTOM_TO_TOP) => "bottom_to_top",
        Some(Direction::TOP_TO_BOTTOM) => "top_to_bottom",
        _ => "",
    };
    let own = if o.own { "True" } else { "False" };
    format!(
        "{direction} {} [{}] {} {own} [{}]",
        o.items.join(","),
        o.name,
        o.layers.join(","),
        o.label
    )
}

fn option_rows_text(o: &OptionRows) -> Vec<String> {
    let mut out = Vec::new();
    for (name, options) in o.by.iter() {
        for (k, ds) in options.iter().enumerate() {
            out.push(format!("by {name}.{k}:"));
            out.extend(ds.iter().map(|d| format!("  {}", wide(d))));
        }
    }
    for (p, ds) in &o.joint {
        out.push(format!("joint {}:", pick(p)));
        out.extend(ds.iter().map(|d| format!("  {}", wide(d))));
    }
    for (name, ks) in o.dropped.iter() {
        for (k, why) in ks.iter() {
            out.push(format!("dropped {name}.{k}: {why}"));
        }
    }
    for (p, why) in &o.barred {
        out.push(format!("barred {}: {why}", pick(p)));
    }
    out
}

fn constraints_text<S: Solver + Clone>(
    cs: &Constraints<S>,
    pinned: &[(String, i64)],
) -> Vec<String> {
    let mut out = vec![
        format!("grid {}", cs.grid),
        format!("pinned {}", terms(pinned.iter().map(|(n, k)| (n, k)))),
    ];
    out.extend(cs.edges.iter().map(|e| format!("edge {}", edge(e))));
    out.extend(cs.sums().iter().map(|r| format!("sum {}", row(r))));
    out.push(format!("objective {}", terms(cs.objective.iter())));
    out.push(format!("extent {}", terms(cs.extent.iter())));
    out.push(format!("ties {}", cs.ties.join(", ")));
    let variables: Vec<&str> = cs.variables.iter().map(String::as_str).collect();
    out.push(format!("variables {}", variables.join(", ")));
    out
}

/// `found`, of `read`, as assembled_cases.py's `_assembled_text` writes
/// it.
pub fn assembled_text<S: Solver + Clone>(read: &Read, found: &Assembled<S>) -> Vec<String> {
    let pads = &found.pad_sets;
    let mut out = vec!["constraints:".to_string()];
    out.extend(
        constraints_text(&found.constraints, &found.pinned)
            .into_iter()
            .map(|l| format!("  {l}")),
    );
    out.push("footprints:".into());
    out.extend(found.footprints.iter().map(|f| format!("  {}", fp(f))));
    out.push("local:".into());
    out.extend(
        found
            .local_segments
            .iter()
            .map(|(_, f)| format!("  {}", fp(f))),
    );
    out.push("caps:".into());
    for (node, shapes) in pads.caps.iter() {
        let marked: Vec<String> = shapes
            .iter()
            .enumerate()
            .map(|(i, s)| shape(s) + if pads.of_choice(node, i) { "*" } else { "" })
            .collect();
        out.push(format!("  {node}: {}", marked.join("; ")));
    }
    out.push("chosen_of:".into());
    for (v, (c, cuts)) in pads.chosen_of.iter() {
        let cuts: Vec<&str> = cuts.iter().map(String::as_str).collect();
        out.push(format!("  {v}: {} cuts=[{}]", c.name, cuts.join(", ")));
    }
    out.push("option_pads:".into());
    for (v, options) in pads.option_pads.iter() {
        for (k, shapes) in options.iter().enumerate() {
            let each: Vec<String> = shapes.iter().map(shape).collect();
            out.push(format!("  {v}.{k}: {}", each.join("; ")));
        }
    }
    out.push("kind_pads:".into());
    for (v, ways) in pads.kind_pads.iter() {
        for (way, shapes) in ways.iter() {
            let each: Vec<String> = shapes.iter().map(shape).collect();
            out.push(format!("  {v}.{}: {}", way.repr(), each.join("; ")));
        }
    }
    out.push("option_within:".into());
    for (v, within) in pads.option_within.iter() {
        let each: Vec<String> = within.iter().map(region).collect();
        out.push(format!("  {v}: {}", each.join(", ")));
    }
    out.push("choice_fps:".into());
    for (v, fps) in pads.choice_fps.iter() {
        out.extend(fps.iter().map(|f| format!("  {v}: {}", fp(f))));
    }
    out.push("edge_vars:".into());
    for (v, variables) in pads.edge_vars.iter() {
        out.push(format!("  {v}: {}", variables.join(", ")));
    }
    out.push("choice_at:".into());
    for (node, vias) in pads.choice_at.iter() {
        out.push(format!("  {node}: {}", vias.join(", ")));
    }
    out.push("option_rows:".into());
    out.extend(
        option_rows_text(&found.option_rows)
            .into_iter()
            .map(|l| format!("  {l}")),
    );
    out.push("around:".into());
    for (v, by_cut) in found.around.iter() {
        for (cut, figures) in by_cut {
            out.push(format!(
                "  {v}: {cut}: {}",
                terms(figures.iter().map(|(n, k)| (n, k)))
            ));
        }
    }
    let spaces = &found.order_spaces;
    out.push("extents:".into());
    for (name, fps) in spaces.extents.iter() {
        out.extend(fps.iter().map(|f| format!("  {name}: {}", fp(f))));
    }
    out.push("own:".into());
    for (name, fps) in spaces.own.iter() {
        out.extend(fps.iter().map(|f| format!("  {name}: {}", fp(f))));
    }
    out.push(format!("default_space {}", spaces.default_space));
    let tight: Vec<String> = spaces
        .clustered
        .tight
        .iter()
        .map(|(v, layer)| format!("{v}/{layer}"))
        .collect();
    out.push(format!("tight {}", tight.join(", ")));
    out.push("stated_held:".into());
    out.extend(
        found
            .stated_held
            .iter()
            .map(|o| format!("  {}", order_text(o))),
    );
    out.push("access_choice:".into());
    for (access, choices) in found.access_choice.iter() {
        let names: Vec<&str> = choices.iter().map(|c| c.name.as_str()).collect();
        out.push(format!("  {access}: {}", names.join(", ")));
    }
    let lanes = &found.lanes;
    let drawn: Vec<String> = lanes
        .drawn_by_layer
        .iter()
        .map(|(layer, shapes)| format!("{layer}:{}", shapes.len()))
        .collect();
    let terminals: Vec<&str> = lanes
        .placed_terminals
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    out.push(format!(
        "lanes caps={} drawn=[{}] terminals=[{}] space={}",
        lanes.caps.len(),
        drawn.join(", "),
        terminals.join(", "),
        lanes.default_space
    ));
    out.push("joints:".into());
    for (i, j) in found.joints.iter().enumerate() {
        let each: Vec<&str> = j.iter().map(String::as_str).collect();
        out.push(format!("  {i}: [{}]", each.join(", ")));
    }
    out.push("widened_by:".into());
    out.extend(
        read.widened_by
            .iter()
            .map(|(n, why)| format!("  {n}: {why}")),
    );
    let native: Vec<String> = read
        .native_area
        .iter()
        .map(|(p, layer)| format!("{p}/{layer}"))
        .collect();
    out.push(format!("native_area {}", native.join(", ")));
    out
}
