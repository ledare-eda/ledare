//! The interactive schematic view's program: writes a variant's drawn
//! schematic as an HTML page, or with `--fragment` the view alone
//! (schematic_view's `USAGE`).

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("schematic_view: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let arguments = schematic_view::parse(env::args().skip(1))
        .map_err(|error| format!("{error}\n{}", schematic_view::USAGE))?;
    let read = |path: &Path| fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let scene = read(&arguments.scene)?;
    let declarations = read(&arguments.declarations)?;
    let text = fs::read_to_string(&arguments.schematic)
        .map_err(|error| format!("{}: {error}", arguments.schematic.display()))?;
    let file_name = arguments
        .schematic
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = arguments.title.clone().unwrap_or_else(|| {
        file_name
            .strip_suffix(".schi")
            .unwrap_or(&file_name)
            .to_owned()
    });
    let html = schematic_view::render(
        &schematic_view::Inputs {
            scene: &scene,
            declarations: &declarations,
            text: &text,
            file_name: &file_name,
            heading: schematic_view::html::Heading {
                title,
                pdk: arguments.pdk.clone(),
            },
            probe_group: arguments.probe_group.as_deref(),
        },
        arguments.fragment,
        &arguments.options,
    )?;
    if let Some(parent) = arguments.output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(&arguments.output, html)
        .map_err(|error| format!("{}: {error}", arguments.output.display()))
}
