// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps of "g" on one wire that Stick's expansion joins as
//! the construction catalogue offers (opposing_joins_tests.rs;
//! proposals/done/lowering_construction_choices.md, step 4): diagrams of NMOS
//! rows of `block`'s devices, each row a spacer beside a gate's device,
//! whose lengths place two rows' straps apart across, placed by the
//! production placement, expanded by `stick_expand` and lowered through
//! production `draw_lowering::lowered`.

use std::path::PathBuf;

use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{DeclaredIntent, Net, declared_intent};
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_classes::{MosfetSize, Pdk};
use placement_rust_proto::ledare::rows::Placed;
use procedural_finish::netlist::Netlist;
use rows_cases::declared::{ground, inout, input, output};
use rows_cases::descriptor;

use crate::{LoweredFixture, LoweringFailed, PlacedFixture, mos_pins};

/// A block of NMOS of 1 um and one finger, `devices`, each its name, its
/// gate's net and its length in nm, every drain on "tail" but those of
/// `critical`, diode-connected on their gates' nets, which are stated
/// resistance-critical, so that the rows enclose their cuts as a matched
/// device's (`Contact.matched`), as `gates_block_marked` marks them; each
/// of `pairs` declared symmetric, as a row that mirrors them asks. Every
/// gate's net is an input of the block but "bias", a bias.
pub fn block(
    pdk: &str,
    devices: &[(&str, &str, i64)],
    critical: &[&str],
    pairs: &[(&str, &str)],
) -> Package {
    block_with_mirrored(pdk, devices, critical, pairs, &[])
}

/// Like [`block`], with additional `mirrored` (`Mirrored(a, b)`) pairs for
/// rows whose mirrored positions hold devices that are not a circuit symmetry.
pub fn block_with_mirrored(
    pdk: &str,
    devices: &[(&str, &str, i64)],
    critical: &[&str],
    pairs: &[(&str, &str)],
    mirrored: &[(&str, &str)],
) -> Package {
    let classes = Pdk::new(descriptor(pdk)).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let mut nets: Vec<&str> = Vec::new();
    for &(name, gate, length) in devices {
        let size = MosfetSize {
            width_nm: 1000.into(),
            length_nm: length,
            fingers: 1,
            multiplier: 1,
        };
        let drain = if critical.contains(&name) {
            gate
        } else {
            "tail"
        };
        netlist
            .place_device(
                name,
                core.nmos(size).expect("an nmos"),
                &mos_pins(drain, gate, "vss", "vss"),
            )
            .expect(name);
        if !nets.contains(&gate) {
            nets.push(gate);
        }
    }
    for &net in &nets {
        let marked = devices
            .iter()
            .any(|(name, gate, _)| *gate == net && critical.contains(name));
        if marked {
            let intent = DeclaredIntent {
                intent: Some(declared_intent::Intent::ResistanceCritical(Box::new(Net {
                    net: net.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let expanded = procedural_finish::intents::expand(&intent).expect(net);
            netlist.add_intents(&expanded);
        }
    }
    for &(a, b) in pairs {
        let expanded =
            procedural_finish::intents::expand(&crate::symmetric_intent(a, b)).expect("a pair");
        netlist.add_intents(&expanded);
    }
    for &(a, b) in mirrored {
        let expanded =
            procedural_finish::intents::expand(&crate::mirrored_intent(a, b)).expect("a pair");
        netlist.add_intents(&expanded);
    }
    let mut ports: Vec<_> = nets
        .iter()
        .map(|&net| {
            if net == "bias" {
                crate::bias(net)
            } else {
                input(net)
            }
        })
        .collect();
    ports.extend([output("tail"), ground("vss")]);
    netlist.build("stick_reaching", &ports).expect("the block")
}

/// A capacitor of [`units_block`]: its name, its units' width across and
/// length along, in nm, its multiplier and its bottom plate's net.
pub type Unit = (&'static str, i64, i64, i64, &'static str);

/// A block of `pdk`'s MIM capacitors `units`, each its top plate on "top"
/// and its bottom plate on its own net, a port each, beside "vss", a ground
/// that nothing connects, for a diagram's rows of capacitor units and its
/// substrate tie's rail; each of `pairs` declared symmetric, as a mirrored
/// row asks, and `matched` stated moderately matched where it names any.
pub fn units_block(pdk: &str, units: &[Unit], pairs: &[(&str, &str)], matched: &[&str]) -> Package {
    let groups: Vec<&[&str]> = if matched.is_empty() {
        Vec::new()
    } else {
        vec![matched]
    };
    units_block_with(pdk, units, pairs, &groups)
}

/// [`units_block`] of `groups` each stated moderately matched, and no pair.
pub fn units_block_matched(pdk: &str, units: &[Unit], groups: &[&[&str]]) -> Package {
    units_block_with(pdk, units, &[], groups)
}

fn units_block_with(
    pdk: &str,
    units: &[Unit],
    pairs: &[(&str, &str)],
    groups: &[&[&str]],
) -> Package {
    let classes = Pdk::new(descriptor(pdk)).expect("pdk classes");
    let mim = classes.capacitor_class("mim").expect("its MIM class");
    let mut netlist = Netlist::default();
    let mut nets: Vec<&str> = vec!["top"];
    for &(name, width, length, multiplier, net) in units {
        let kind = mim
            .capacitor(
                width,
                length,
                multiplier.try_into().expect("a multiplier within 32 bits"),
            )
            .expect("a MIM capacitor");
        let pins = [("a", "top"), ("b", net)]
            .into_iter()
            .map(|(pin, net)| {
                (
                    pin.to_string(),
                    procedural_finish::netlist::Connected::Net(net.to_string()),
                )
            })
            .collect();
        netlist.place_device(name, kind, &pins).expect(name);
        if !nets.contains(&net) {
            nets.push(net);
        }
    }
    for &(a, b) in pairs {
        let expanded =
            procedural_finish::intents::expand(&crate::symmetric_intent(a, b)).expect("a pair");
        netlist.add_intents(&expanded);
    }
    for group in groups {
        let expanded =
            procedural_finish::intents::expand(&rows_cases::declared::moderate_match(group))
                .expect("a match");
        netlist.add_intents(&expanded);
    }
    let mut ports: Vec<_> = nets.iter().map(|&net| inout(net)).collect();
    let mut vss = ground("vss");
    vss.no_connect = true;
    ports.push(vss);
    netlist
        .build("stick_facing_feet", &ports)
        .expect("the block")
}

/// The working directory's file `name`.
fn tmp(name: &str) -> PathBuf {
    std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
}

/// The diagram `text`, named `tag`, placed on `pdk` for `package`.
pub fn placed(tag: &str, pdk: &str, text: &str, package: &Package) -> PlacedFixture {
    let path = tmp(&format!("{tag}.stk"));
    std::fs::write(&path, text).expect("the diagram");
    PlacedFixture::place_with(tag, pdk, &descriptor(pdk), package, Vec::new(), path)
}

/// `placed` expanded by `stick_expand`, or what it said where it refused.
pub fn expanded(placed: &PlacedFixture) -> Result<Expanded, String> {
    let ran = placed.expand_raw();
    if !ran.status.success() {
        return Err(format!(
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        ));
    }
    let bytes = std::fs::read(placed.work.0.join("expanded.binpb")).expect("expanded.binpb");
    Ok(buffa::Message::decode_from_slice(&bytes).expect("an Expanded"))
}

/// `placed` lowered on `expanded` and applied, or the lowering's refusal.
pub fn lowered(
    placed: PlacedFixture,
    expanded: Expanded,
) -> Result<LoweredFixture, Box<LoweringFailed>> {
    let name = format!("{}.stk", placed.work.0.display());
    LoweredFixture::lower_expanded(placed, &name, expanded, true)
}

/// The gate straps of "g" of `rows`' row `row`, each its name and its metal,
/// left to right.
pub fn straps(rows: &Placed, row: &str) -> Vec<(String, Shape)> {
    straps_of(rows, row, "g")
}

/// [`straps`], of `net`.
pub fn straps_of(rows: &Placed, row: &str, net: &str) -> Vec<(String, Shape)> {
    let placed = rows.rows.as_option().expect("the rows");
    let mut found: Vec<(String, Shape)> = placed
        .rows
        .iter()
        .filter(|r| r.name == row)
        .flat_map(|r| &r.contacts)
        .filter(|c| {
            c.kind.as_known() == Some(placed_rust_proto::ledare::rows::contact::Kind::GATE)
                && c.shape.as_option().is_some_and(|s| s.net == net)
        })
        .map(|c| {
            (
                c.name.clone(),
                c.shape.as_option().cloned().expect("a strap's metal"),
            )
        })
        .collect();
    found.sort_by_key(|(_, s)| s.rect.as_option().map_or(0, |r| r.x0));
    found
}

/// A diagram of one frame: `upper` over `lower`, each a row's pattern, the
/// upper one's sources and drains up and the lower one's down so that their
/// gate straps face the tracks `tracks` between them, a tap rail of "vss"
/// below, its columns `columns` between the rows' ends, or the right end
/// among them where they write it, its symmetry statements `symmetry` and
/// the layout's statements `statements`, each a line.
pub fn diagram(
    upper: &str,
    lower: &str,
    columns: &str,
    tracks: &str,
    symmetry: &str,
    statements: &str,
) -> String {
    diagram_facing(
        ("up", "down"),
        upper,
        lower,
        columns,
        tracks,
        symmetry,
        statements,
        "",
    )
}

/// [`diagram`], with an explicit `interface(...)` port list when non-empty.
pub fn diagram_with_interface(
    upper: &str,
    lower: &str,
    columns: &str,
    tracks: &str,
    symmetry: &str,
    statements: &str,
    ports: &str,
) -> String {
    diagram_facing(
        ("up", "down"),
        upper,
        lower,
        columns,
        tracks,
        symmetry,
        statements,
        ports,
    )
}

/// [`diagram`], the upper row's sources and drains on `sd.0`'s side and
/// the lower one's on `sd.1`'s.
#[allow(clippy::too_many_arguments)]
fn diagram_facing(
    sd: (&str, &str),
    upper: &str,
    lower: &str,
    columns: &str,
    tracks: &str,
    symmetry: &str,
    statements: &str,
    ports: &str,
) -> String {
    let (upper_sd, lower_sd) = sd;
    // The bands' right end, where the columns don't write it before a column
    // right of the rows.
    let right_end = if columns.contains("right_end(") {
        ""
    } else {
        "                right_end(upper, lower, ground),\n"
    };
    let statements = if statements.is_empty() {
        String::new()
    } else {
        format!("    statements = [\n{statements}    ],\n")
    };
    let interface = if ports.is_empty() {
        String::new()
    } else {
        format!("    interface = interface(\n        exports = [\n{ports}        ],\n    ),\n")
    };
    let symmetry = if symmetry.is_empty() {
        String::new()
    } else {
        format!("            symmetry = [\n{symmetry}            ],\n")
    };
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""
    Two rows' gate straps, or contacts, on one wire that the expansion joins on one via by a reach.
"""

layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
{columns}{right_end}            ],
            rows = [
                upper := row("{upper}", sd = "{upper_sd}"),
{tracks}                lower := row("{lower}", sd = "{lower_sd}"),
                ground := rail(net("vss")),
            ],
{symmetry}        ),
    ],
{statements}{interface})
"#
    )
}
