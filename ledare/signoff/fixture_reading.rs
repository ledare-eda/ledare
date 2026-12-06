// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A check's fixtures as its Rust tests read them: the files that its
//! package's test-only generator wrote (fixture_files.py), in the test's
//! runfiles under `<package>/fixtures/`, each decoded as the sign-off
//! program, or a pool check's own program, decodes it
//! (proposals/done/layout_in_rust.md, steps 15j and 16j). A file that isn't
//! there, or doesn't decode, fails the test that asked for it, naming it.

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Library};
use cell_tree::{Nets, Tree};
use circuit_rust_proto::ledare::Package;
use geometry::Rect;
use model_bins_rust_proto::ledare::ModelBins;
use pdk_rust_proto::ledare::Pdk;
use readings_rust_proto::ledare::PoolReadings;
use report_rust_proto::ledare::SignoffReport;
use signoff_cells::Cells;
use signoff_rust_proto::ledare::HazardAnswers;

/// The bytes of the fixture file `file` of the package `package`, its path
/// in the workspace, "ledare/signoff/butted_taps".
pub fn bytes(package: &str, file: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = ledare_runfiles::own_path(&format!("{package}/fixtures/{file}"));
    let path = runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} is not in the runfiles"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{rlocation} can't be read: {e}"))
}

fn decoded<M: Message>(package: &str, file: &str) -> M {
    build_decode::decode(&bytes(package, file))
        .unwrap_or_else(|e| panic!("{package}/fixtures/{file} doesn't decode: {e}"))
}

/// The cells of the fixture `fixture`, "<case>_<pdk>", with its circuit, on
/// its descriptor's rules, as the sign-off program reads them.
pub fn cells(package: &str, fixture: &str) -> Cells {
    Cells::read(
        bytes(package, &format!("{fixture}.cells.binpb")),
        bytes(package, &format!("{fixture}.circuit.binpb")),
        &bytes(package, &format!("{fixture}.descriptor.binpb")),
    )
    .unwrap_or_else(|e| panic!("{fixture}'s cells can't be read: {e:?}"))
}

/// The cells of the fixture `fixture` as a message.
pub fn library(package: &str, fixture: &str) -> Library {
    decoded(package, &format!("{fixture}.cells.binpb"))
}

/// The cells of the fixture `fixture` as a tree, as a pool check's program
/// reads the layout action's library.
pub fn tree(package: &str, fixture: &str) -> Tree {
    Tree::read(bytes(package, &format!("{fixture}.cells.binpb")))
        .unwrap_or_else(|e| panic!("{fixture}'s cells can't be read: {e:?}"))
}

/// A drawn fixture as a pool check's Rust tests measure it: its cells as a
/// tree, its circuit and the descriptor that it is read on.
pub struct Drawn {
    pub tree: Tree,
    pub package: Package,
    pub pdk: Pdk,
}

/// The drawn fixture `fixture`, "<case>_<pdk>", of the package `package`.
pub fn drawn(package: &str, fixture: &str) -> Drawn {
    Drawn {
        tree: tree(package, fixture),
        package: circuit(package, fixture),
        pdk: descriptor(package, fixture),
    }
}

/// A shape of a fixture's cell: its layer, its rectangle and its net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

/// The shapes of the fixture `fixture`'s top cell flat, its own and those
/// of the cells that it places where they are placed, as `Cell.flat` gives
/// them.
pub fn flat(package: &str, fixture: &str) -> Vec<Shape> {
    let tree = tree(package, fixture);
    tree.flat(0)
        .map(|found| {
            let found = found.unwrap_or_else(|e| panic!("{fixture}'s shapes: {e:?}"));
            let message = found.message(&tree);
            Shape {
                layer: message.layer.clone(),
                rect: found.rect,
                net: message.net.clone(),
            }
        })
        .collect()
}

/// The shapes of the fixture `fixture`'s top cell flat, as `flat` gives
/// them, each with the path of the placement that it stands in, "" of the
/// top's own, and its net as the top cell names it (`Nets`): a placed
/// block's port by the net that its instance joins it to, its other nets by
/// their path, as the cell's `Nets` named them; a shape of no net of none.
pub fn named(package: &str, fixture: &str) -> Vec<(String, Shape)> {
    let tree = tree(package, fixture);
    let nets = Nets::new(&tree, 0, &circuit(package, fixture));
    tree.flat(0)
        .map(|found| {
            let found = found.unwrap_or_else(|e| panic!("{fixture}'s shapes: {e:?}"));
            let message = found.message(&tree);
            let net = if message.net.is_empty() {
                String::new()
            } else {
                nets.net(&found.path, &message.net)
            };
            let shape = Shape {
                layer: message.layer.clone(),
                rect: found.rect,
                net,
            };
            (found.path.to_string(), shape)
        })
        .collect()
}

/// What the fixture `fixture`'s top cell records of itself, as the sign-off
/// program reads it: its rings, its tap rows and its flattened subcells
/// among its shapes.
pub fn geometry(package: &str, fixture: &str) -> Geometry {
    let tree = tree(package, fixture);
    tree.geometry(0).clone()
}

/// The top cell's own shapes of the fixture `fixture`, as `Cell.shapes`
/// gives them.
pub fn own(package: &str, fixture: &str) -> Vec<Shape> {
    let tree = tree(package, fixture);
    tree.geometry(0)
        .shapes
        .iter()
        .map(|s| {
            let r = s.rect.as_option().cloned().unwrap_or_default();
            Shape {
                layer: s.layer.clone(),
                rect: Rect {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                },
                net: s.net.clone(),
            }
        })
        .collect()
}

/// The descriptor that the fixture `fixture` is read on.
pub fn descriptor(package: &str, fixture: &str) -> Pdk {
    decoded(package, &format!("{fixture}.descriptor.binpb"))
}

/// The report that the sign-off program wrote of the fixture `fixture`.
pub fn report(package: &str, fixture: &str) -> SignoffReport {
    decoded(package, &format!("{fixture}.report.binpb"))
}

/// The catalogue of sign-off answers of the PDK `pdk`, as its file gives it.
pub fn signoff(package: &str, pdk: &str) -> HazardAnswers {
    decoded(package, &format!("{pdk}.signoff.binpb"))
}

/// The circuit of the fixture `fixture`, of its cells or alone.
pub fn circuit(package: &str, fixture: &str) -> Package {
    decoded(package, &format!("{fixture}.circuit.binpb"))
}

/// The report that the sign-off program wrote of the circuit alone of the
/// fixture `fixture`.
pub fn circuit_report(package: &str, fixture: &str) -> SignoffReport {
    decoded(package, &format!("{fixture}.circuit_report.binpb"))
}

/// The bins of the models of the PDK `pdk`.
pub fn bins(package: &str, pdk: &str) -> ModelBins {
    decoded(package, &format!("{pdk}.bins.binpb"))
}

/// The descriptor of the PDK `pdk`.
pub fn pdk(package: &str, pdk: &str) -> Pdk {
    decoded(package, &format!("{pdk}.pdk.binpb"))
}

/// The catalogue of sign-off answers of the PDK `pdk`, filled from Ledare's
/// estimates of what it leaves out, as the action's answers file holds it.
pub fn answers(package: &str, pdk: &str) -> HazardAnswers {
    decoded(package, &format!("{pdk}.answers.binpb"))
}

/// The readings of the pool check's fixture `fixture`, as its programs
/// read them (proposals/done/layout_in_rust.md, step 16j).
pub fn readings(package: &str, fixture: &str) -> PoolReadings {
    decoded(package, &format!("{fixture}.readings.binpb"))
}

/// The PDK's sign-off file that the pool check's fixture `fixture` is
/// measured by, as its programs that read one are given it.
pub fn signoff_file(package: &str, fixture: &str) -> HazardAnswers {
    decoded(package, &format!("{fixture}.signoff_file.binpb"))
}

/// The report that the program of the check of `hazard`, its field of
/// `HazardAnswers`, wrote of the pool check's fixture `fixture`, decoded as `M`,
/// the type of that program's report.
pub fn pool_report<M: Message>(package: &str, fixture: &str, hazard: &str) -> M {
    decoded(package, &format!("{fixture}.{hazard}_report.binpb"))
}

#[cfg(test)]
#[path = "fixture_reading_tests.rs"]
mod tests;
