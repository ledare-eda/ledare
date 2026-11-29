// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The interactive schematic view's program: writes a variant's drawn
//! schematic (and any supplied child modules for hierarchical inspection) as
//! an HTML page, or with `--fragment` the view alone (schematic_view's
//! `USAGE`).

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
    let (file_name, default_title) = schematic_view::file_name_and_stem(&arguments.schematic);
    let title = arguments.title.clone().unwrap_or(default_title);
    // Every child module's files read before `Inputs` borrows them.
    let loaded = schematic_view::load_modules(&arguments.modules)?;
    let child_modules: Vec<schematic_view::ChildModule<'_>> = loaded
        .iter()
        .map(schematic_view::LoadedModule::child)
        .collect();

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
            children: &arguments.children,
            modules: &child_modules,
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
