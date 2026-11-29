// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A fixture's view as the page holds it: the schematic view of its
//! checked scene alone (`schematic_view::render_scene`), without a panel,
//! to point at, select in, pan and zoom, on which the page's script puts a
//! measurement's roles as annotations; and which of its nets are the block
//! under test's ports', by whose names the view tells and follows the
//! page's selection. Where the page holds the block's levels
//! (`schematic_view::html::shared_levels`), the fixture's block under test
//! opens the block's own drawing, the first of them, and the block's view
//! is that level itself.

use schematic_geometry::scene_proto::Scene;
use schematic_view::html::{Height, SceneChild, SceneOptions};

use crate::proto;

/// The id that a fixture's view is written under, which the page replaces
/// with its root's id and the fixture's index (`html`), so that its rules
/// style nothing else of the page.
pub const ID: &str = "BENCH-VIEW-FIXTURE";

/// The id that the block's own schematic is written under, which the page
/// replaces as a fixture's.
pub const BLOCK_ID: &str = "BENCH-VIEW-BLOCK";

/// The least and the most height of the block's schematic's view.
const BLOCK_LEAST_HEIGHT: u32 = 140;
const BLOCK_MOST_HEIGHT: u32 = 250;

/// The level of the block's own drawing among the levels that the page
/// holds: the first.
pub const BLOCK_LEVEL: usize = 1;

/// The options of the block's view, in the block's views' probe group, its
/// box of the tallest of `level_boxes` and its own drawing's proportion.
fn block_options(probe_group: &str, title: &str, level_boxes: &[[f64; 4]]) -> SceneOptions {
    SceneOptions {
        level_boxes: level_boxes.to_vec(),
        height: Height::Drawing {
            least: BLOCK_LEAST_HEIGHT,
            most: BLOCK_MOST_HEIGHT,
        },
        probe_group: probe_group.to_owned(),
        script: false,
        title: title.to_owned(),
        ..SceneOptions::default()
    }
}

/// The view of the block's own scene, `scene`, under [`BLOCK_ID`], in the
/// block's views' probe group, without its script, on which the page's
/// script puts a call's operating point as annotations: where the page holds
/// the block's levels, `levels` (each's view box, the block's first), the
/// block's level itself, whose instances open its children's levels; else
/// the scene alone.
pub fn block_view(
    scene: &Scene,
    probe_group: &str,
    levels: Option<(&str, &[[f64; 4]])>,
) -> Result<String, String> {
    match levels {
        Some((title, boxes)) if !boxes.is_empty() => Ok(schematic_view::html::level_fragment(
            BLOCK_LEVEL,
            boxes[0],
            BLOCK_ID,
            &block_options(probe_group, title, boxes),
        )),
        _ => schematic_view::render_scene(scene, BLOCK_ID, &block_options(probe_group, "", &[])),
    }
}

/// The least and the most height of a fixture's view, in CSS pixels; between
/// them, its drawing's proportion at the page's width.
const LEAST_HEIGHT: u32 = 140;
const MOST_HEIGHT: u32 = 240;

/// The view of `scene`, the fixture `name`, whose nets that `dut_nets` names
/// are the block's ports', under [`ID`], in the block's views' probe group
/// `probe_group`, without its script, which the page holds once
/// (`schematic_view::html::shared`); where `opens` names the block and its
/// levels' view boxes, the block's first, its block under test, the part
/// `dut`, opens the block's level, and its box is of the tallest of them and
/// its own drawing.
pub fn view(
    scene: &Scene,
    name: &str,
    dut: &str,
    dut_nets: &[proto::PortNet],
    probe_group: &str,
    opens: Option<(&str, &[[f64; 4]])>,
) -> Result<String, String> {
    let mut outside: Vec<(String, Vec<String>)> = Vec::new();
    for port in dut_nets {
        let key = format!("net:{}", port.net);
        let name = format!("net:{}", port.port);
        match outside.iter_mut().find(|(net, _)| *net == key) {
            Some((_, names)) => names.push(name),
            None => outside.push((key, vec![name])),
        }
    }
    schematic_view::render_scene(
        scene,
        ID,
        &SceneOptions {
            height: Height::Drawing {
                least: LEAST_HEIGHT,
                most: MOST_HEIGHT,
            },
            zoom_buttons: true,
            annotations: Vec::new(),
            outside,
            probe_group: probe_group.to_owned(),
            script: false,
            title: if opens.is_some() {
                name.to_owned()
            } else {
                String::new()
            },
            children: opens
                .filter(|_| !dut.is_empty())
                .map(|(block, _)| SceneChild {
                    part: dut.to_owned(),
                    level: BLOCK_LEVEL,
                    title: block.to_owned(),
                })
                .into_iter()
                .collect(),
            level_boxes: opens
                .filter(|_| !dut.is_empty())
                .map(|(_, boxes)| boxes.to_vec())
                .unwrap_or_default(),
        },
    )
}

/// The ports of the block under test, the part `dut`, each with the
/// fixture's net that it is on, by which another view's net is the
/// fixture's (`ledare:select`).
pub fn dut_nets(scene: &Scene, dut: &str) -> Vec<proto::PortNet> {
    scene
        .parts
        .iter()
        .filter(|part| part.name == dut)
        .flat_map(|part| part.pins.iter())
        .filter(|pin| !pin.net.is_empty())
        .map(|pin| proto::PortNet {
            port: pin.name.clone(),
            net: pin.net.clone(),
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
#[path = "fixture_view_tests.rs"]
mod tests;
