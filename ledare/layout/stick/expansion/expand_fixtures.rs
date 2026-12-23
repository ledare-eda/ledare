// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the expansion's tests share: a small diagram of the fixtures' block
//! (fixtures/circuit.txtpb) read, evaluated and resolved on gf180mcuD against
//! expansion_test.proto's parameters, unset, its rows placed by the rows'
//! crate from step 1's declarations, a row of cells' cells the fixtures'
//! child's (fixtures/library.txtpb), and expanded ([`expanded`]); the text of
//! common layouts ([`layout`], [`stages`]); and what a test reads of the graph.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::Rows;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

pub(super) const MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

pub(super) fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// The diagram `text` expanded, or the messages of its diagnostics, of
/// reading, checking, the declarations or the expansion.
pub(super) fn expanded(text: &str) -> Result<Expanded, Vec<String>> {
    expanded_with(text, |_| {})
}

/// The diagram `text` expanded as [`expanded`] expands it, its `Variant`
/// edited by `edit` first.
pub(super) fn expanded_with(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
) -> Result<Expanded, Vec<String>> {
    expanded_freeing(text, edit, &crate::Free::Nothing)
}

/// The diagram `text` expanded as [`expanded_with`] expands it, the tracks
/// that `free` names freed.
pub(super) fn expanded_freeing(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
    free: &crate::Free,
) -> Result<Expanded, Vec<String>> {
    expanded_on_rows(text, edit, free).map(|(expanded, _)| expanded)
}

/// The diagram `text` expanded as [`expanded_freeing`] expands it, with the
/// rows that it was expanded on.
pub(super) fn expanded_on_rows(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
    free: &crate::Free,
) -> Result<(Expanded, Rows), Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
    edit(&mut variant);
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    let expanded = crate::expand_freeing(&variant, &rows, &facts, free).map_err(messages)?;
    Ok((expanded, rows))
}

/// A layout of one frame of `rows`, the lines of its `rows` list, whose
/// bands are `bands`.
pub(super) fn layout(bands: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end({bands}),
                right_end({bands}),
            ],
            rows = [
{rows}            ],
        ),
    ],
)
"
    )
}

/// Every name that the graph's segments and accesses name is one of its
/// nodes, each name is one thing's, and each has its provenance.
pub(super) fn closed(expanded: &Expanded) {
    assert_eq!(expanded_text::problems(expanded), Vec::<String>::new());
}

/// The labels of the graph's orders, each once, sorted.
pub(super) fn order_labels(expanded: &Expanded) -> Vec<String> {
    let mut labels: Vec<String> = expanded
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .map(|o| o.label.clone())
        .collect();
    labels.sort();
    labels.dedup();
    labels
}

/// A frame of the tail's row twice, mirrored top to bottom, between two
/// rails, each row's tail wire on its own track and joined by a column, as
/// fixtures/mirror_y.stk, its symmetry statements `symmetry`, the lines of
/// its frame's `symmetry` list.
pub(super) fn mirrored_frame(symmetry: &str) -> String {
    format!(
        "        frame(
            columns = [
                left_end(top, upper, lower, bottom),
                tail_col := column(net(\"tail\")),
                right_end(top, upper, lower, bottom),
            ],
            rows = [
                top := rail(net(\"vss\")),
                t_upper := track(wire(net(\"tail\"), among(contacts(upper), tail_col))),
                upper := row(\"M0\", sd = \"up\"),
                lower := row(\"M0\", sd = \"down\"),
                t_lower := track(wire(net(\"tail\"), among(contacts(lower), tail_col))),
                bottom := rail(net(\"vss\")),
            ],
            symmetry = [
{symmetry}            ],
        ),
"
    )
}

/// A layout of the frames `frames`, written whole, their bottom rows
/// level.
pub(super) fn frames(frames: &str) -> String {
    format!("layout(\n    frames = [\n{frames}    ],\n    align = \"bottom\",\n)\n")
}

/// The pins, vias and segments of a graph, by name: each pin with its
/// source, each via with its bottom, its top and its pin, each segment with
/// its layer, its ends, its direction and whether it continues a rail.
pub(super) struct Made {
    pub(super) pins: Vec<(String, String)>,
    pub(super) vias: Vec<(String, String, String, Option<String>)>,
    pub(super) segments: Vec<(String, String, String, String, String, bool)>,
}

pub(super) fn made(expanded: &Expanded) -> Made {
    use graph_rust_proto::ledare::routing::segment::Direction;
    let graph = expanded.graph.as_option().unwrap();
    let mut found = Made {
        pins: Vec::new(),
        vias: Vec::new(),
        segments: Vec::new(),
    };
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Pin(p)) => found.pins.push((p.name.clone(), p.source.clone())),
            Some(node::Kind::Via(v)) => found.vias.push((
                v.name.clone(),
                v.bottom.clone(),
                v.top.clone(),
                v.at.clone(),
            )),
            _ => {}
        }
    }
    for s in &graph.segments {
        let direction = match s.direction.as_known() {
            Some(Direction::LEFT) => "left",
            Some(Direction::RIGHT) => "right",
            Some(Direction::UP) => "up",
            Some(Direction::DOWN) => "down",
            _ => "?",
        };
        found.segments.push((
            s.name.clone(),
            s.layer.clone(),
            s.start.clone(),
            s.end.clone(),
            direction.to_string(),
            s.continues,
        ));
    }
    found
}

/// A layout of one frame whose one row is the row of cells `stages`, of
/// the fixtures' block's instances X1 and X2 (fixtures/library.txtpb's
/// stage, its vss and vdd rails on m1 along its bottom and its top, its a
/// pin and its y port's two pins on m3), with `options` after its
/// pattern.
pub(super) fn stages(options: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
{options}                ),
            ],
        ),
    ],
)
"
    )
}

/// The diagram `text` expanded as [`expanded_on_rows`] expands it, on its
/// rows as placed and then edited by `edit`, and on the block's facts edited
/// by `edit_facts` after that, with those rows.
pub(super) fn expanded_on_edited_facts(
    text: &str,
    edit: impl FnOnce(&mut Rows),
    edit_facts: impl FnOnce(&mut Facts),
) -> Result<(Expanded, Rows), Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    edit(&mut rows);
    let mut facts = facts;
    edit_facts(&mut facts);
    let expanded =
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)?;
    Ok((expanded, rows))
}

/// The window of the contact named `name` among `rows`'.
pub(super) fn window_named(rows: &Rows, name: &str) -> cell_rust_proto::ledare::Rect {
    rows.rows
        .iter()
        .flat_map(|r| &r.contacts)
        .find(|c| c.name == name)
        .and_then(|c| c.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .cloned()
        .unwrap_or_else(|| panic!("no contact {name}"))
}

/// The graph's sites of `expanded`.
pub(super) fn graph_sites(expanded: &Expanded) -> &[graph_rust_proto::ledare::routing::Site] {
    &expanded.graph.as_option().expect("a graph").sites
}

/// Expands `text` against `FIXTURE_CIRCUIT` after applying `edit_circuit` to
/// the top module (for varying transistor widths), returning diagnostics with
/// their spans so callers can check both wording and source location.
pub(super) fn expanded_with_circuit(
    text: &str,
    edit_circuit: impl FnOnce(&mut Package),
) -> Result<(Expanded, Rows), Vec<stick_frontend::Diagnostic>> {
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    edit_circuit(&mut package);
    let circuit_bytes = package.encode_to_vec();
    let facts = Facts::decode(&circuit_bytes, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk))?;
    let document = read(text, &schema)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone())?;
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts)?;
    let declarations = crate::declarations(&variant, "test.stk", text)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &package,
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap_or_else(|problems| panic!("rows failed to place: {problems}"));
    let expanded = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)?;
    Ok((expanded, rows))
}

/// The transistor `device_name` of `package`'s top module.
fn mosfet_mut<'a>(
    package: &'a mut Package,
    device_name: &str,
) -> &'a mut circuit_rust_proto::ledare::Mosfet {
    let module = package
        .modules
        .iter_mut()
        .find(|m| m.name == package.top)
        .expect("top module");
    let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = module.body.as_mut()
    else {
        panic!("expected netlist module");
    };
    let dev = netlist
        .devices
        .iter_mut()
        .find(|d| d.name == device_name)
        .unwrap_or_else(|| panic!("missing device {device_name}"));
    let Some(circuit_rust_proto::ledare::device::Kind::Mosfet(mos)) = dev.kind.as_mut() else {
        panic!("{device_name} is not a MOSFET");
    };
    mos
}

pub(super) fn set_mos_finger_width(package: &mut Package, device_name: &str, width_nm: i64) {
    mosfet_mut(package, device_name).finger_width_nm = width_nm;
}

pub(super) fn set_mos_fingers(package: &mut Package, device_name: &str, fingers: i32) {
    mosfet_mut(package, device_name).fingers = fingers;
}
