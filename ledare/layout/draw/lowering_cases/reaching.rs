// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps of "g" on one wire that Stick's expansion joins on
//! one via by a reach, its graph a joint's (graph.proto's `Junction.joint`;
//! proposals/done/shared_via_any_offset.md, step 3): diagrams of NMOS rows of
//! `block`'s devices, each row a spacer beside a gate's device, whose
//! lengths place two rows' straps apart across, placed by the production
//! placement, expanded by `stick_expand` and lowered through production
//! `draw_lowering::lowered`, and what each draws held by the joint's checks
//! of joints.rs (`drawn`, `faults`, `wire_spans`): one stack of vias over
//! the keeping strap, metal 1 from it to both straps, the region where the
//! drawn escape and pad put it, no gap or notch of metal 1 under its space
//! among the joint's members, and the wire's run on metal 2 from the kept
//! via to its columns.

use std::collections::BTreeMap;
use std::path::PathBuf;

use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{DeclaredIntent, Net, declared_intent};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;
use pdk_classes::{MosfetSize, Pdk};
use placement_rust_proto::ledare::rows::Placed;
use procedural_finish::netlist::Netlist;
use rows_cases::declared::{ground, input, output};
use rows_cases::descriptor;

use crate::joints::{self, Joint};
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

/// A block of NMOS of 1 um and one finger, `devices`, each its name, its
/// drain's net and its length in nm, every gate on "bias" and every source
/// on "vss"; each of `groups` a matched group of the same well; each of
/// `critical` a net stated resistance-critical; each of `pairs` declared
/// symmetric, as a row that mirrors them asks. Every drain's net is an
/// output of the block.
pub fn drains_block(
    pdk: &str,
    devices: &[(&str, &str, i64)],
    groups: &[&[&str]],
    critical: &[&str],
    pairs: &[(&str, &str)],
) -> Package {
    use declarations_rust_proto::ledare::procedural::Group;
    let classes = Pdk::new(descriptor(pdk)).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let mut nets: Vec<&str> = Vec::new();
    for &(name, drain, length) in devices {
        let size = MosfetSize {
            width_nm: 1000.into(),
            length_nm: length,
            fingers: 1,
            multiplier: 1,
        };
        netlist
            .place_device(
                name,
                core.nmos(size).expect("an nmos"),
                &mos_pins(drain, "bias", "vss", "vss"),
            )
            .expect(name);
        if !nets.contains(&drain) {
            nets.push(drain);
        }
    }
    let intents = groups
        .iter()
        .map(|members| {
            declared_intent::Intent::Group(Box::new(Group {
                kind: "same_well".into(),
                members: members.iter().map(|m| (*m).to_string()).collect(),
                ..Default::default()
            }))
        })
        .chain(critical.iter().map(|&net| {
            declared_intent::Intent::ResistanceCritical(Box::new(Net {
                net: net.into(),
                ..Default::default()
            }))
        }));
    for intent in intents {
        let declared = DeclaredIntent {
            intent: Some(intent),
            ..Default::default()
        };
        let expanded = procedural_finish::intents::expand(&declared).expect("an intent");
        netlist.add_intents(&expanded);
    }
    for &(a, b) in pairs {
        let expanded =
            procedural_finish::intents::expand(&crate::symmetric_intent(a, b)).expect("a pair");
        netlist.add_intents(&expanded);
    }
    let mut ports: Vec<_> = nets.iter().map(|&net| output(net)).collect();
    ports.extend([crate::bias("bias"), ground("vss")]);
    netlist.build("stick_drains", &ports).expect("the block")
}

/// A block of NMOS of 1 um and one finger, `devices`, each its name, its
/// drain's net, its source's net and its length in nm, every gate on
/// "bias"; each of `critical` a net stated resistance-critical, which marks
/// the metal of every device with a source or drain on it as a matched
/// device's (`Contact.matched`) and excepts only the contacts on it. Every
/// drain's net is an output of the block, and every source's an input but
/// "vss", its ground.
pub fn sourced_block(pdk: &str, devices: &[(&str, &str, &str, i64)], critical: &[&str]) -> Package {
    let classes = Pdk::new(descriptor(pdk)).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let (mut drains, mut sources): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for &(name, drain, source, length) in devices {
        let size = MosfetSize {
            width_nm: 1000.into(),
            length_nm: length,
            fingers: 1,
            multiplier: 1,
        };
        netlist
            .place_device(
                name,
                core.nmos(size).expect("an nmos"),
                &mos_pins(drain, "bias", source, "vss"),
            )
            .expect(name);
        if !drains.contains(&drain) {
            drains.push(drain);
        }
        if source != "vss" && !sources.contains(&source) {
            sources.push(source);
        }
    }
    for &net in critical {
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
    let mut ports: Vec<_> = drains.iter().map(|&net| output(net)).collect();
    ports.extend(sources.iter().map(|&net| input(net)));
    ports.extend([crate::bias("bias"), ground("vss")]);
    netlist.build("stick_sourced", &ports).expect("the block")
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

/// What the expansion made of `placed` before the rule's second pass
/// (proposals/done/shared_via_any_offset.md, step 5), where that pass takes a
/// pair of the margin: the same diagram expanded on a copy of its rows in
/// which the contact or gate strap `contact` stands `away` nm further
/// across, past the hand-off, the wire's stops in the same order, so that
/// the pair takes a via each, as before. Its graph names no place, and is
/// to be lowered on the rows as placed; only the pair's record says the
/// moved figure in its words. Or what the expansion said where it refused.
pub fn expanded_before(
    placed: &PlacedFixture,
    contact: &str,
    away: i64,
) -> Result<Expanded, String> {
    use buffa::Message;
    let bytes = std::fs::read(&placed.rows_path).expect("rows.binpb");
    let mut rows = placed_rust_proto::ledare::rows::Rows::decode_from_slice(&bytes).expect("Rows");
    let mut moved = 0;
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        if c.name == contact {
            let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
            rect.x0 += away;
            rect.x1 += away;
            moved += 1;
        }
    }
    assert_eq!(moved, 1, "one contact named {contact}");
    let path = placed.work.0.join("rows_before.binpb");
    std::fs::write(&path, rows.encode_to_vec()).expect("rows_before.binpb");
    let out = placed.work.0.join("expanded_before.binpb");
    let ran = crate::run_stick_expand_raw(
        &placed.diagram_path,
        &placed.variant_flag,
        &path,
        &out,
        None,
    );
    if !ran.status.success() {
        return Err(format!(
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        ));
    }
    let bytes = std::fs::read(&out).expect("expanded_before.binpb");
    Ok(Message::decode_from_slice(&bytes).expect("an Expanded"))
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
    found.sort_by_key(|(_, s)| joints::rect_of(s).0);
    found
}

/// The contacts of `net` of `rows`' row `row`, each its name and its metal,
/// left to right.
pub fn contacts(rows: &Placed, row: &str, net: &str) -> Vec<(String, Shape)> {
    let placed = rows.rows.as_option().expect("the rows");
    let mut found: Vec<(String, Shape)> = placed
        .rows
        .iter()
        .filter(|r| r.name == row)
        .flat_map(|r| &r.contacts)
        .filter(|c| {
            c.kind.as_known() == Some(placed_rust_proto::ledare::rows::contact::Kind::SD)
                && c.shape.as_option().is_some_and(|s| s.net == net)
        })
        .map(|c| {
            (
                c.name.clone(),
                c.shape.as_option().cloned().expect("a contact's metal"),
            )
        })
        .collect();
    found.sort_by_key(|(_, s)| joints::rect_of(s).0);
    found
}

/// The joint that the wire `wire` of "g" makes of the straps `keeping` and
/// `reaching`, by their names in the placed rows, by the expansion's names:
/// the reaching strap's pin, escape, turn and piece, after the wire's name,
/// the keeping strap's via and escape.
pub fn joint(wire: &str, keeping: &str, reaching: &str) -> Joint {
    joint_of(wire, "g", keeping, reaching)
}

/// [`joint`], of the wire `wire` of `net`, its joins gate straps or
/// contacts.
pub fn joint_of(wire: &str, net: &str, keeping: &str, reaching: &str) -> Joint {
    Joint {
        net: net.to_string(),
        pin: reaching.to_string(),
        escape: format!("{wire}/{reaching}.escape"),
        turn: format!("{wire}/{reaching}.turn"),
        piece: format!("{wire}/{reaching}.piece"),
        via: format!("{wire}/{keeping}.via"),
        kept: keeping.to_string(),
        keeping: format!("{wire}/{keeping}.escape"),
    }
}

/// The turns of joints in `expanded`'s graph.
pub fn turns(expanded: &Expanded) -> Vec<String> {
    expanded
        .graph
        .as_option()
        .map(|g| {
            g.nodes
                .iter()
                .filter_map(|n| match &n.kind {
                    Some(node::Kind::Junction(j)) if j.joint => Some(j.name.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a drawn joint holds, in `lowered`, of its two straps, the keeping
/// one's metal and the reaching one's, its cuts named `label` in messages:
/// the kept via's stack over the keeping strap, of one cut or two; metal 1
/// from its cuts to both straps; the joint sound as drawn
/// (`joints::faults`); where `column`, the wire's run on metal 2 unbroken
/// from the kept via to its columns (`joints::wire_spans`); and where
/// `marked`, each cut of the stack enclosed on metal 1 and metal 2 by the
/// descriptor's matched enclosure where it gives one. The drawn stacks of
/// "g" from metal 1, by owner.
pub fn assert_joint(
    label: &str,
    lowered: &LoweredFixture,
    joint: &Joint,
    keeping: &Shape,
    reaching: &Shape,
    column: bool,
    marked: bool,
) -> BTreeMap<String, Vec<joints::R>> {
    let found = joints::drawn_at(lowered, keeping, reaching, &joint.via);
    let cuts = found
        .stacks
        .get(&joint.via)
        .unwrap_or_else(|| panic!("{label}: no stack of {}: {found:?}", joint.via));
    assert!(
        (1..=2).contains(&cuts.len()),
        "{label}: {} cuts",
        cuts.len()
    );
    let (x, _) = lowered.points()[joint.via.as_str()];
    let strap = joints::rect_of(keeping);
    assert!(
        strap.0 <= x && x <= strap.2,
        "{label}: the via at x {x}, off the keeping strap {strap:?}"
    );
    assert_eq!(
        found.joined,
        (true, true),
        "{label}: metal 1 from the cuts to the keeping strap and to the reaching one"
    );
    if column && let Err(why) = wire_spans(lowered, joint) {
        panic!("{label}: the wire's run on m2 from the kept via to its column: {why}");
    }
    let space = lowered.inputs.tech.space("m1", None).expect("m1's space");
    let faults = joints::faults(lowered, joint, space);
    assert!(
        faults.is_empty(),
        "{label}: the joint as drawn: {} fault(s), the first {:?}",
        faults.len(),
        &faults[..faults.len().min(5)]
    );
    if marked {
        for (metal, at) in [("m1", 1), ("m2", 2)] {
            let least = lowered
                .inputs
                .tech
                .matched_enclosure(metal, joints::FIRST_CUT)
                .expect("the matched enclosure");
            if least == 0 {
                continue;
            }
            for (cut, m1, m2) in &found.enclosures {
                let sides = if at == 1 { m1 } else { m2 };
                assert!(
                    sides.iter().all(|&e| e >= least),
                    "{label}: the cut {cut:?} enclosed by {sides:?} on {metal}, under {least}"
                );
            }
        }
    }
    found.stacks
}

/// Whether the drawn metal 2 of the joint's net runs unbroken from `joint`'s kept via to
/// the wire's columns on its track: one piece of touching rectangles meets
/// every cut of the kept via from metal 1 and every cut from metal 2 up of
/// the net whose span across y that piece holds, a column's on that track, of
/// which there is one at least, as `joints::wire_spans` holds of a wire of
/// one column; or why.
pub fn wire_spans(lowered: &LoweredFixture, joint: &Joint) -> Result<(), String> {
    let cuts_of = |layer: &str, owner: Option<&str>| -> Vec<joints::R> {
        lowered
            .drawn
            .shapes
            .iter()
            .filter(|o| owner.is_none_or(|w| o.owner == w))
            .filter_map(|o| o.shape.as_option())
            .filter(|s| s.layer == layer && s.net == joint.net)
            .map(joints::rect_of)
            .collect()
    };
    let kept = cuts_of(joints::FIRST_CUT, Some(&joint.via));
    let m2: Vec<joints::R> = lowered
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m2" && s.net == joint.net)
        .map(joints::rect_of)
        .collect();
    let roots = joints::pieces(&m2);
    let Some(piece) = kept.first().and_then(|cut| {
        (0..m2.len())
            .find(|&i| joints::touch(m2[i], *cut))
            .map(|i| roots[i])
    }) else {
        return Err(format!("no m2 of g meets the kept via's cuts {kept:?}"));
    };
    let held: Vec<joints::R> = (0..m2.len())
        .filter(|&i| roots[i] == piece)
        .map(|i| m2[i])
        .collect();
    let (low, high) = held
        .iter()
        .fold((i64::MAX, i64::MIN), |(l, h), r| (l.min(r.1), h.max(r.3)));
    let on = |cut: &joints::R| held.iter().any(|r| joints::touch(*r, *cut));
    let columns: Vec<joints::R> = cuts_of(joints::COLUMN_CUT, None)
        .into_iter()
        .filter(|c| low <= c.1 && c.3 <= high)
        .collect();
    if columns.is_empty() {
        return Err(format!("no column's cut on the kept via's m2, {held:?}"));
    }
    match kept.iter().chain(&columns).find(|c| !on(c)) {
        None => Ok(()),
        Some(cut) => Err(format!(
            "the cut {cut:?} off the m2 piece {held:?} of the kept via's cuts {kept:?} and the \
             columns' {columns:?}"
        )),
    }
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
    )
}

/// [`diagram`], the upper row's sources and drains down and the lower
/// one's up, so that their contacts face the tracks between them.
pub fn drains_diagram(
    upper: &str,
    lower: &str,
    columns: &str,
    tracks: &str,
    symmetry: &str,
    statements: &str,
) -> String {
    diagram_facing(
        ("down", "up"),
        upper,
        lower,
        columns,
        tracks,
        symmetry,
        statements,
    )
}

/// [`diagram`], the upper row's sources and drains on `sd.0`'s side and
/// the lower one's on `sd.1`'s.
fn diagram_facing(
    sd: (&str, &str),
    upper: &str,
    lower: &str,
    columns: &str,
    tracks: &str,
    symmetry: &str,
    statements: &str,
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
                ground := rail("vss"),
            ],
{symmetry}        ),
    ],
{statements})
"#
    )
}
