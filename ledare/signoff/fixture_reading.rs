//! A check's fixtures as its Rust tests read them: the files that its
//! package's test-only generator wrote (fixture_files.py), in the test's
//! runfiles under `<package>/fixtures/`, each decoded as the sign-off
//! program decodes it (proposals/layout_in_rust.md, step 15j). A file that
//! isn't there, or doesn't decode, fails the test that asked for it, naming
//! it.

use buffa::Message;
use cell_rust_proto::ledare::Library;
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use geometry::Rect;
use model_bins_rust_proto::ledare::ModelBins;
use pdk_rust_proto::ledare::Pdk;
use report_rust_proto::ledare::SignoffReport;
use signoff_cells::Cells;
use signoff_rust_proto::ledare::Signoff;

/// The bytes of the fixture file `file` of the package `package`, its path
/// in the workspace, "ledare/signoff/butted_taps".
pub fn bytes(package: &str, file: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = format!("_main/{package}/fixtures/{file}");
    let path = runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} is not in the runfiles"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{rlocation} can't be read: {e}"))
}

fn decoded<M: Message>(package: &str, file: &str) -> M {
    M::decode_from_slice(&bytes(package, file))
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
    let tree = Tree::read(bytes(package, &format!("{fixture}.cells.binpb")))
        .unwrap_or_else(|e| panic!("{fixture}'s cells can't be read: {e:?}"));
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

/// The top cell's own shapes of the fixture `fixture`, as `Cell.shapes`
/// gives them.
pub fn own(package: &str, fixture: &str) -> Vec<Shape> {
    let tree = Tree::read(bytes(package, &format!("{fixture}.cells.binpb")))
        .unwrap_or_else(|e| panic!("{fixture}'s cells can't be read: {e:?}"));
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
pub fn signoff(package: &str, pdk: &str) -> Signoff {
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
pub fn answers(package: &str, pdk: &str) -> Signoff {
    decoded(package, &format!("{pdk}.answers.binpb"))
}
