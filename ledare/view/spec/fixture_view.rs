//! A fixture's view as the page holds it: the schematic view of its
//! checked scene alone (`schematic_view::render_scene`), without a panel,
//! to point at, select in, pan and zoom, on which the page's script puts a
//! measurement's roles as annotations; and which of its nets are the block
//! under test's ports', by whose names the view tells and follows the
//! page's selection.

use schematic_geometry::scene_proto::Scene;
use schematic_view::html::{Height, SceneOptions};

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

/// The view of the block's own scene, `scene`, under [`BLOCK_ID`], in the
/// block's views' probe group, without its script, on which the page's
/// script puts a call's operating point as annotations.
pub fn block_view(scene: &Scene, probe_group: &str) -> Result<String, String> {
    schematic_view::render_scene(
        scene,
        BLOCK_ID,
        &SceneOptions {
            height: Height::Drawing {
                least: BLOCK_LEAST_HEIGHT,
                most: BLOCK_MOST_HEIGHT,
            },
            zoom_buttons: true,
            annotations: Vec::new(),
            outside: Vec::new(),
            probe_group: probe_group.to_owned(),
            script: false,
        },
    )
}

/// The least and the most height of a fixture's view, in CSS pixels; between
/// them, its drawing's proportion at the page's width.
const LEAST_HEIGHT: u32 = 140;
const MOST_HEIGHT: u32 = 240;

/// The view of `scene`, whose nets that `dut_nets` names are the block's
/// ports', under [`ID`], in the block's views' probe group `probe_group`,
/// without its script, which the page holds once
/// (`schematic_view::html::shared`).
pub fn view(
    scene: &Scene,
    dut_nets: &[proto::PortNet],
    probe_group: &str,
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
