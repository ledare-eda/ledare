// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A few cells whose networks are pinned to their bits, and each error's
//! words (network_goldens.rs, which record_network_goldens.rs records): the
//! cells of network_golden_test.py, which pinned network.py's before the
//! crate. They hold what a change of the build's arithmetic or order would
//! move: pieces of a layer whose cross-sections interleave, blocks divided
//! unevenly beside each other, vias alone and in a compact array, contacts
//! on two regions, a MIM capacitor's plates, poly meshed with entries, one
//! of an int area, a pin whose middle and ends are on its metal's edge, and
//! a narrow corner.
//!
//! A cell's networks are described whole (`described`): every field of
//! each, each float by its bits, each share's kind; the golden is the
//! description's SHA-256, or the error's kind and words.

use std::fmt::Write;

use em_network::entering::Face;
use em_network::{Amount, Axis, MESH_ASPECT, MESH_SIZE, MeshSize, Network, Raised, Span};
use sha2::{Digest, Sha256};
use tech::Tech;

use crate::network_cells::{Sketch, rect};

type Made = Result<Vec<Network>, Raised>;

/// Each golden cell by its name, and its networks as the check builds them.
/// How a golden cell's networks are made.
pub type Making = fn(&Tech) -> Made;

pub const FIXTURES: &[(&str, Making)] = &[
    ("straps", straps),
    ("contacts", contacts),
    ("plates", |tech| plates(tech, 0)),
    ("plates, a nanometre off", |tech| plates(tech, 1)),
    ("poly", poly),
    ("pin end", pin_end),
    ("corner", corner),
    ("corner, rising", corner_rising),
];

/// Two pieces of m1 whose cross-sections interleave, the first an L of
/// blocks divided unevenly, m2 over it, a compact 2-by-2 array of vias and
/// one alone, and a pin along the strap; meshed finely.
fn straps(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("m1", rect(0, 0, 10007, 521), "n");
    sketch.add("m1", rect(0, 521, 77, 9001), "n");
    sketch.add("m1", rect(2003, 3001, 9007, 3402), "n");
    sketch.add("m1", rect(5003, 3402, 5404, 7007), "n");
    sketch.add("m2", rect(0, 0, 10007, 521), "n");
    for (x, y) in [(101, 0), (101, 260), (361, 0), (361, 260), (4001, 0)] {
        sketch.add("via1", rect(x, y, x + 260, y + 260), "n");
    }
    sketch.pin("n", "m1", rect(0, 0, 10007, 521));
    sketch.built(tech, MeshSize::inv_pow2(2), 1.0, false, &[])
}

/// Contacts on two regions of diffusion, with their implant.
fn contacts(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("diff", rect(0, 0, 1000, 600), "s");
    sketch.add("diff", rect(1000, 0, 2000, 600), "s");
    sketch.add("diff", rect(3000, 0, 4000, 600), "s");
    sketch.add("m1", rect(0, 0, 4000, 600), "s");
    sketch.add("contact", rect(100, 100, 320, 320), "s");
    sketch.add("contact", rect(1600, 100, 1820, 320), "s");
    sketch.add("contact", rect(3100, 100, 3320, 320), "s");
    sketch.add("nplus", rect(-100, -100, 4100, 700), "");
    sketch.pin("s", "m1", rect(0, 0, 4000, 600));
    sketch.built(tech, MESH_SIZE, MESH_ASPECT, false, &[])
}

/// A MIM capacitor's plates, the top's edges `dx` off the lines that the
/// bottom's mesh would have, whose shares are their areas under the cells.
fn plates(tech: &Tech, dx: i64) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("m4", rect(0, 0, 14000, 14000), "b");
    sketch.add("capm", rect(2100 + dx, 2100, 11900, 11900 - dx), "a");
    sketch.built(tech, MeshSize::dyadic(3, 3), MESH_ASPECT, false, &[])
}

/// Poly meshed, contacted, with entries partly over its cells and one
/// within a cell, so that its area there is an int.
fn poly(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("poly", rect(0, 0, 3001, 181), "g");
    sketch.add("contact", rect(10, -20, 230, 200), "g");
    sketch.add("m1", rect(0, -50, 400, 250), "g");
    sketch.pin("g", "m1", rect(0, -50, 400, 250));
    let face = |key, at| Face {
        key,
        plate: 0,
        layer: "poly".to_string(),
        rect: at,
    };
    let entries = [
        face(0, rect(333, 1, 1777, 179)),
        face(0, rect(1, 0, 3001, 181)),
        face(1, rect(2401, 41, 2411, 61)),
    ];
    sketch.built(tech, MESH_SIZE, MESH_ASPECT, true, &entries)
}

/// A pin whose middle and ends are all on its metal's right edge, the
/// nearest that a nanometre would move off it.
fn pin_end(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("m1", rect(0, 0, 4000, 400), "n");
    sketch.pin("n", "m1", rect(3800, 0, 4200, 400));
    sketch.built(tech, MESH_SIZE, MESH_ASPECT, false, &[])
}

/// Two shapes that overlap only at a corner, narrowly (falling diagonal).
fn corner(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("m2", rect(0, 0, 1500, 10000), "n");
    sketch.add("m2", rect(1200, 9700, 11200, 11200), "n");
    sketch.built(tech, MESH_SIZE, MESH_ASPECT, false, &[])
}

/// Two shapes that overlap only at a corner, narrowly (rising diagonal,
/// exercising signed face cuts).
fn corner_rising(tech: &Tech) -> Made {
    let mut sketch = Sketch::default();
    sketch.add("m2", rect(0, 9700, 10000, 11200), "n");
    sketch.add("m2", rect(9700, 0, 11200, 10000), "n");
    sketch.built(tech, MESH_SIZE, MESH_ASPECT, false, &[])
}

/// A float by its bits.
fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn floats(values: &[f64]) -> String {
    values
        .iter()
        .map(|&v| bits(v))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every field of `network`, a line each, each float by its bits.
fn network_lines(n: &Network) -> Vec<String> {
    let mut lines = vec![
        format!("net {} nodes {}", n.net, n.nodes),
        format!("a {:?}", n.a),
        format!("b {:?}", n.b),
        format!("layers {:?}", n.layers),
        format!("face_layer {:?}", n.face_layer),
        format!("face_factor {}", floats(&n.face_factor)),
    ];
    for c in &n.cuts {
        lines.push(format!(
            "cut {} {} {:?} {} {} {:?}",
            c.layer,
            c.below,
            c.implant,
            bits(c.x_nm),
            bits(c.y_nm),
            c.shapes
        ));
    }
    for s in &n.sections {
        match s.span() {
            Span::Axis {
                axis,
                at,
                low,
                high,
            } => {
                let axis = match axis {
                    Axis::X => "x",
                    Axis::Y => "y",
                };
                lines.push(format!(
                    "section {} {axis} {} {} {}",
                    s.layer,
                    bits(at),
                    bits(low as f64),
                    bits(high as f64)
                ));
            }
            Span::Diagonal { x0, y0, x1, y1 } => {
                lines.push(format!("section {} d {x0} {y0} {x1} {y1}", s.layer));
            }
        }
    }
    lines.push(format!("rows {:?}", n.rows));
    lines.push(format!("columns {:?}", n.columns));
    if n.signs.iter().any(|&s| s != 1) {
        lines.push(format!("signs {:?}", n.signs));
    }
    for e in &n.section_ends {
        let mut line = format!("ends {}", e.section);
        for &(node, w) in &e.low {
            let _ = write!(line, " l:{node}:{}", bits(w));
        }
        for &(node, w) in &e.high {
            let _ = write!(line, " h:{node}:{}", bits(w));
        }
        lines.push(line);
    }
    for (layer, ks) in &n.shapes {
        lines.push(format!("shapes {layer} {ks:?}"));
    }
    for exits in &n.pins {
        let mut line = "pin".to_string();
        for e in exits {
            let _ = write!(line, " {:?} {:?}", e.nodes, e.name);
        }
        lines.push(line);
    }
    for (region, shares) in &n.contacts {
        let mut line = format!("contacts {region}");
        for (node, amount) in shares {
            let _ = match amount {
                Amount::Int(v) => write!(line, " {node}:int:{v}"),
                Amount::Float(v) => write!(line, " {node}:float:{}", bits(*v)),
            };
        }
        lines.push(line);
    }
    lines
}

/// A cell's networks, every field, or the error that their build raised,
/// its kind and words.
pub fn described(found: &Made) -> String {
    match found {
        Err(raised) => format!("{raised:?}"),
        Ok(networks) => (networks.iter())
            .flat_map(network_lines)
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The golden of a cell's networks: an error's description whole, else
/// the description's SHA-256.
pub fn golden(found: &Made) -> String {
    let text = described(found);
    if found.is_err() {
        return text;
    }
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
