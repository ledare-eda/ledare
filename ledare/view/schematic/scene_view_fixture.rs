// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the views of a scene alone that the script's tests read
//! (schematic_view_test.mjs): `--output=` a fragment under `#scene-a` that
//! holds its script, and `--shared=` the views `#scene-b` and `#scene-c`
//! without their script, which a `.schematic-views` holds once
//! ([`schematic_view::html::shared`]); each in the probe group
//! `latch@sky130A`.
//!
//! With `--levels=`, a block (`--top-scene`, `--top-declarations`,
//! `--top-schematic`, `--top-title`) and its children's flags as the
//! schematic view takes them (`--child`, `--module`, ...), it writes there a
//! `.schematic-views` that holds the block's levels once
//! ([`schematic_view::html::shared_levels`]) and two views that open them:
//! `#scene-h`, the block's scene alone, its instances opening its children's
//! levels, and `#scene-l`, whose drawing is the block's level itself
//! ([`schematic_view::html::level_fragment`]); each in the probe group
//! `<top title>@sky130A`, the levels' own the modules' groups.
//!
//! ```text
//! scene_view_fixture --scene=<scene.binpb> --output=<fragment.html>
//!     --shared=<shared.html> [--levels=<levels.html> --top-scene=<scene.binpb>
//!     --top-declarations=<binpb> --top-schematic=<block.schi>
//!     --top-title=<name> [--child=<field>=<key> ...] [--module=<key> ...]]
//! ```

use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_view::html::{
    Heading, Height, SceneChild, SceneOptions, level_fragment, scene_fragment, shared,
    shared_levels, shared_with_levels,
};
use schematic_view::model::ChildLink;
use schematic_view::{HierarchyFlags, Inputs, hierarchy, load_modules, render_scene};

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn run() -> Result<(), String> {
    let mut scene = None;
    let mut output = None;
    let mut shared_output = None;
    let mut levels_output = None;
    let mut top_scene = None;
    let mut top_declarations = None;
    let mut top_schematic = None;
    let mut top_title = String::new();
    let mut flags = HierarchyFlags::default();
    for argument in std::env::args().skip(1) {
        if flags.take(&argument)? {
            continue;
        }
        if let Some(value) = argument.strip_prefix("--scene=") {
            scene = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--shared=") {
            shared_output = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--levels=") {
            levels_output = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--top-scene=") {
            top_scene = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--top-declarations=") {
            top_declarations = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--top-schematic=") {
            top_schematic = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--top-title=") {
            value.clone_into(&mut top_title);
        } else {
            return Err(format!("{argument}: unknown argument"));
        }
    }
    let (Some(scene), Some(output), Some(shared_output)) = (scene, output, shared_output) else {
        return Err("--scene, --output and --shared are required".to_owned());
    };
    let bytes = read(&scene)?;
    let scene = Scene::decode_from_slice(&bytes).map_err(|error| format!("{scene}: {error:?}"))?;
    let options = SceneOptions {
        height: Height::Drawing {
            least: 160,
            most: 420,
        },
        probe_group: "latch@sky130A".to_owned(),
        ..SceneOptions::default()
    };
    let alone = render_scene(&scene, "scene-a", &options)?;
    let without = SceneOptions {
        script: false,
        ..options
    };
    let views = shared(&[
        render_scene(&scene, "scene-b", &without)?,
        render_scene(&scene, "scene-c", &without)?,
    ]);
    std::fs::write(&output, alone).map_err(|error| format!("{output}: {error}"))?;
    std::fs::write(&shared_output, views).map_err(|error| format!("{shared_output}: {error}"))?;

    let Some(levels_output) = levels_output else {
        return Ok(());
    };
    let (Some(top_scene), Some(top_declarations), Some(top_schematic)) =
        (top_scene, top_declarations, top_schematic)
    else {
        return Err("--levels needs --top-scene, --top-declarations and --top-schematic".into());
    };
    let (children, modules) = flags.finish()?;
    let loaded = load_modules(&modules)?;
    let child_modules: Vec<_> = loaded
        .iter()
        .map(schematic_view::LoadedModule::child)
        .collect();
    let scene_bytes = read(&top_scene)?;
    let declarations = read(&top_declarations)?;
    let text = String::from_utf8(read(&top_schematic)?).map_err(|e| e.to_string())?;
    let (file_name, _) = schematic_view::file_name_and_stem(std::path::Path::new(&top_schematic));
    let group = format!("{top_title}@sky130A");
    let mut found = hierarchy(&Inputs {
        scene: &scene_bytes,
        declarations: &declarations,
        text: &text,
        file_name: &file_name,
        heading: Heading {
            title: top_title.clone(),
            pdk: "sky130A".to_owned(),
        },
        probe_group: Some(&group),
        children: &children,
        modules: &child_modules,
    })?;
    found.drop_intents();
    let options = SceneOptions {
        height: Height::Drawing {
            least: 160,
            most: 420,
        },
        probe_group: group.clone(),
        script: false,
        title: top_title.clone(),
        // Every level's, whose tallest the box keeps at every level.
        level_boxes: found.levels().iter().map(|level| level.view_box).collect(),
        ..SceneOptions::default()
    };
    // The block's scene alone, its instances opening the levels after the
    // block's own, the first.
    let opened: Vec<SceneChild> = found
        .root
        .model
        .parts
        .iter()
        .filter_map(|part| match &part.child {
            Some(ChildLink::Drawn {
                module_index,
                title,
            }) => Some(SceneChild {
                part: part.name.clone(),
                level: module_index + 1,
                title: title.clone(),
            }),
            _ => None,
        })
        .collect();
    let scene_view = scene_fragment(
        &found.root.model,
        &found.root.drawing.svg,
        found.root.drawing.view_box,
        "scene-h",
        &SceneOptions {
            children: opened,
            ..options.clone()
        },
    );
    let level_view = level_fragment(1, found.root.drawing.view_box, "scene-l", &options);
    let held = shared_with_levels(&[scene_view, level_view], &shared_levels(&found.levels()));
    std::fs::write(&levels_output, held).map_err(|error| format!("{levels_output}: {error}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("scene_view_fixture: {why}");
            ExitCode::FAILURE
        }
    }
}
