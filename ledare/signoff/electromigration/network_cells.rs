// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Cells drawn shape by shape, as testing.py's helpers drew them for
//! network_test.py, and their networks as the check's program builds them
//! on gf180mcuD: its rules of the cell's shapes (check.rs's `rules`), the
//! faces of its capacitors' plates (entering.rs's `plates`), and the
//! crate's `networks`. Shared by the network's tests and by the recorder of
//! their goldens (record_network_goldens.rs).

use em_network::entering::{self, plates};
use em_network::{
    Cell, Face, MESH_ASPECT, MESH_SIZE, MeshSize, Network, Pin, Raised, Shape, networks,
};
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use tech::Tech;

pub const MA: f64 = 1e-3;

/// gf180mcuD's descriptor, of the test's runfiles.
pub fn gf180() -> Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

pub fn tech() -> Tech {
    Tech::new(gf180()).expect("gf180mcuD's rules")
}

pub fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

pub fn centered(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect::centered(x, y, width, height).expect("centred")
}

/// A flat cell drawn shape by shape: each shape's index its place among
/// the cell's, as a Python `Cell`'s.
#[derive(Clone, Default)]
pub struct Sketch {
    pub shapes: Vec<Shape>,
    pub pins: Vec<Pin>,
}

impl Sketch {
    /// A shape of `net` on `layer` over `at`, by its index.
    pub fn add(&mut self, layer: &str, at: Rect, net: &str) -> usize {
        self.shapes.push(Shape {
            layer: layer.into(),
            rect: at,
            net: net.into(),
        });
        self.shapes.len() - 1
    }

    pub fn pin(&mut self, net: &str, layer: &str, at: Rect) {
        self.pins.push(Pin {
            net: net.into(),
            layer: layer.into(),
            rect: at,
        });
    }

    /// testing.py's `contacted`: diffusion of `net` over `at`, in nplus, with
    /// one contact at its middle.
    pub fn contacted(&mut self, net: &str, at: Rect) {
        self.add("diff", at, net);
        self.add("nplus", at.grown(200, 200).expect("grown"), "");
        self.add("contact", centered(at.cx(), at.cy(), 220, 220), net);
    }

    /// testing.py's `wired`: m1 of net "a" over `rects`, its pins over
    /// `pins`, and a contact on diffusion under the first rectangle's middle.
    pub fn wired(rects: &[Rect], pins: &[Rect]) -> Sketch {
        let mut found = Sketch::default();
        let first = rects[0];
        let under = centered(first.cx(), first.cy(), 220, 220)
            .grown(70, 70)
            .expect("grown");
        found.contacted("a", under);
        for at in rects {
            found.add("m1", *at, "a");
        }
        for at in pins {
            found.pin("a", "m1", *at);
        }
        found
    }

    /// The cell as the check's program reads it (check.rs's `cell_of`, of a
    /// `Flat` that these cells have no tree for): its shapes and pins, the
    /// faces of its capacitors' plates, then `entries`.
    pub fn cell(&self, tech: &Tech, entries: &[entering::Face]) -> Result<Cell, Raised> {
        let faces = (plates(&self.shapes, &tech.pdk().layout)?.into_iter())
            .flat_map(|(top, bottom)| [top, bottom])
            .chain(entries.iter().cloned())
            .map(|f| Face {
                key: f.key,
                plate: f.plate,
                layer: f.layer.as_str().into(),
                rect: f.rect,
            })
            .collect();
        Ok(Cell {
            shapes: self.shapes.clone(),
            pins: self.pins.clone(),
            faces,
        })
    }

    /// Each net's network, its metal meshed within `size` and `aspect`, poly
    /// as metal where `poly`, of the rules that the check's program reads
    /// of the cell's shapes; or what the build raised.
    pub fn built(
        &self,
        tech: &Tech,
        size: MeshSize,
        aspect: f64,
        poly: bool,
        entries: &[entering::Face],
    ) -> Result<Vec<Network>, Raised> {
        let cell = self.cell(tech, entries)?;
        let rules = signoff_electromigration::rules(tech, &self.shapes, poly).expect("the rules");
        networks(&cell, &rules, size, aspect, None)
    }

    /// Each net's network, of the mesh's bounds (`MESH_SIZE`,
    /// `MESH_ASPECT`), or what the build raised.
    pub fn networks(&self, tech: &Tech) -> Result<Vec<Network>, Raised> {
        self.built(tech, MESH_SIZE, MESH_ASPECT, false, &[])
    }

    /// `net`'s network.
    pub fn network(&self, tech: &Tech, net: &str) -> Network {
        (self.networks(tech).expect("the networks").into_iter())
            .find(|n| n.net == net)
            .unwrap_or_else(|| panic!("no network of {net}"))
    }
}

/// The words of what the build raised, an ElectromigrationError's.
pub fn refused(found: Result<Vec<Network>, Raised>) -> String {
    match found {
        Err(Raised::Electromigration(words)) => words,
        other => panic!("not an ElectromigrationError: {other:?}"),
    }
}
