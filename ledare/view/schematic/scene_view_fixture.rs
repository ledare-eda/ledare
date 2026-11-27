//! Writes the views of a scene alone that the script's tests read
//! (schematic_view_test.mjs): `--output=` a fragment under `#scene-a` that
//! holds its script, and `--shared=` the views `#scene-b` and `#scene-c`
//! without their script, which a `.schematic-views` holds once
//! ([`schematic_view::html::shared`]); each in the probe group
//! `latch@sky130A`.
//!
//! ```text
//! scene_view_fixture --scene=<scene.binpb> --output=<fragment.html>
//!     --shared=<shared.html>
//! ```

use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_view::html::{Height, SceneOptions, shared};
use schematic_view::render_scene;

fn run() -> Result<(), String> {
    let mut scene = None;
    let mut output = None;
    let mut shared_output = None;
    for argument in std::env::args().skip(1) {
        if let Some(value) = argument.strip_prefix("--scene=") {
            scene = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--shared=") {
            shared_output = Some(value.to_owned());
        } else {
            return Err(format!("{argument}: unknown argument"));
        }
    }
    let (Some(scene), Some(output), Some(shared_output)) = (scene, output, shared_output) else {
        return Err("--scene, --output and --shared are required".to_owned());
    };
    let bytes = std::fs::read(&scene).map_err(|error| format!("{scene}: {error}"))?;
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
    std::fs::write(&shared_output, views).map_err(|error| format!("{shared_output}: {error}"))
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
