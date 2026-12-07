// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each diagram of two rows of capacitor units, `upper` and `lower`,
//! that a flag names to what its expansion makes of their feet of `C1`, which
//! one wire takes from both rows across their channel, on its block's
//! circuit, its nets' images and its parameters, on its PDK
//! (proposals/frame_fill.md, step 3; stick_format.md, "Passive rows"). Two
//! facing feet share one via (`shared`) where nothing written stands between
//! them: both in the same brackets, or neither in brackets and no column
//! written between them. A column in brackets with one and not the other
//! parts them, as one written between them does: each takes a via of its own
//! (`apart`) where the rows place the later right of the earlier, and else
//! the later one's join is refused, naming the column (`refused:<column>`).
//! The cases are of sky130A's layers, as the column lands on the feet's wire
//! from above, on m5, and gf180mcuD's m5 is its top metal, next to the
//! plates' m4.
//!
//! A test of Ledare's in this package, which may see Stick's expansion.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use graph_rust_proto::ledare::routing::Graph;
use net_images_rust_proto::ledare::NetImages;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::place_result;
use stick_frontend::{Facts, PdkLayers, Schema};

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The facts that Stick's front end reads of `package` with `images` on
/// `pdk`: its devices, ports and pairs, the nets' images, and the PDK's
/// layers, as procedural_comparisons_test reads them.
fn facts_of(package: &Package, images: &NetImages, pdk: &Pdk) -> Facts {
    let layers = PdkLayers {
        layers: (pdk.layout.layers.iter().map(|l| l.name.clone()))
            .chain(pdk.layout.cuts.iter().map(|c| c.name.clone()))
            .collect(),
        metals: pdk.layout.metals.clone(),
        min_widths: (pdk.layout.layers.iter())
            .filter(|l| l.min_width_nm > 0)
            .map(|l| (l.name.clone(), l.min_width_nm))
            .collect(),
        min_spaces: (pdk.layout.layers.iter())
            .filter(|l| l.min_space_nm > 0)
            .map(|l| (l.name.clone(), l.min_space_nm))
            .collect(),
        grid: pdk.grid_nm,
        pads: Default::default(),
        cuts: Default::default(),
        matched: Default::default(),
        diode_bodies: Default::default(),
    };
    Facts::new(package, images, layers).expect("the facts")
}

/// The vias that `graph`'s stubs from the feet of `cap`'s units
/// (`<row>.<cap>.b.<k>`) end at, by the row.
fn feet_vias(graph: &Graph, cap: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut vias: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for segment in (graph.segments.iter()).filter(|s| s.name.ends_with(".stub")) {
        if let [row, unit, "b", _] = segment.start.split('.').collect::<Vec<_>>().as_slice()
            && *unit == cap
        {
            vias.entry(row.to_string())
                .or_default()
                .insert(segment.end.clone());
        }
    }
    vias
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases: Vec<&str> = args
        .iter()
        .filter_map(|arg| arg.strip_prefix("--case="))
        .collect();
    assert!(!cases.is_empty(), "no case");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a file");
    for case in cases {
        let parts: Vec<&str> = case.split(':').collect();
        let [
            diagram_path,
            message,
            descriptors,
            name,
            descriptor,
            circuit,
            images,
            parameters,
            expect @ ..,
        ] = parts.as_slice()
        else {
            panic!(
                "--case={case}: not --case=<diagram>:<message>:<descriptors>:<pdk>:<descriptor>:\
                 <circuit>:<images>:<parameters>:<shared|apart|refused:<column>>"
            );
        };
        let diagram_name = Path::new(diagram_path)
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a file's name");
        let label = format!("{diagram_name} on {name}");
        let pool = Arc::new(DescriptorPool::decode(&read(descriptors)).expect("a descriptor set"));
        let mut values =
            DynamicMessage::new_by_name(pool.clone(), message).expect("the parameters' message");
        values
            .merge(&read(parameters))
            .expect("the block's parameters");
        let pdk = Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor");
        let package = Package::decode_from_slice(&read(circuit)).expect("a circuit");
        let net_images = NetImages::decode_from_slice(&read(images)).expect("the nets' images");
        let module = (package.modules.iter())
            .find(|m| m.name == package.top)
            .expect("the top module");
        let facts = facts_of(&package, &net_images, &pdk);
        let stick_pdk = stick_frontend::Pdk::new(*name);
        let schema =
            Schema::new(&pool, message, std::slice::from_ref(&stick_pdk)).expect("the schema");
        let text = String::from_utf8(read(diagram_path)).expect("UTF-8");
        let document =
            stick_frontend::read(&text, &schema).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let evaluated = stick_frontend::evaluate(&document, &values, stick_pdk.clone())
            .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let switches = stick_frontend::switches(&document, &values, stick_pdk);
        let variant = stick_frontend::resolve(&document, &switches, &evaluated, &facts)
            .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let declared = stick_expansion::declarations(&variant, diagram_name, &text)
            .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let mut request = rows_inputs::request(&pdk, &declared, module, &[]);
        request.modules = rows_inputs::modules(&package, module);
        let Some(place_result::Result::Placed(placed)) = rows::messages::place(&request).result
        else {
            panic!("{label}: the rows don't place");
        };
        let rows = placed.rows.as_option().cloned().unwrap_or_default();
        let expanded = stick_expansion::expand(&variant, &rows, &facts);
        match (expect, expanded) {
            (["refused", column], Err(refused)) => {
                let messages: Vec<String> = refused.iter().map(|d| d.message.clone()).collect();
                assert!(
                    messages.iter().any(|m| {
                        m.contains("in brackets with one of them and not the other")
                            && m.contains(&format!("`{column}`"))
                    }),
                    "{label}: refused, but not for the column in brackets with one foot: \
                     {messages:?}"
                );
            }
            ([kind @ ("shared" | "apart")], Ok(expanded)) => {
                let graph = expanded.graph.as_option().cloned().unwrap_or_default();
                let vias = feet_vias(&graph, "C1");
                let [upper, lower] = ["upper", "lower"].map(|row| {
                    vias.get(row)
                        .unwrap_or_else(|| panic!("{label}: no stub from {row}'s feet of C1"))
                });
                if *kind == "shared" {
                    assert_eq!(
                        upper, lower,
                        "{label}: the two rows' facing feet of C1 take vias of their own"
                    );
                } else {
                    assert!(
                        upper.is_disjoint(lower),
                        "{label}: the two rows' feet of C1, which a column parts, share a via: \
                         {upper:?} and {lower:?}"
                    );
                }
            }
            (expect, Ok(_)) => panic!("{label}: expanded, where {expect:?} was expected"),
            (expect, Err(refused)) => panic!(
                "{label}: refused, where {expect:?} was expected: {:?}",
                refused.iter().map(|d| &d.message).collect::<Vec<_>>()
            ),
        }
    }
}
