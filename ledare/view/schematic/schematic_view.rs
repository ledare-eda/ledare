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
    let read_str = |path: &Path| {
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let stem_of = |path: &Path| -> (String, String) {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem = file_name
            .strip_suffix(".schi")
            .unwrap_or(&file_name)
            .to_owned();
        (file_name, stem)
    };
    let scene = read(&arguments.scene)?;
    let declarations = read(&arguments.declarations)?;
    let text = read_str(&arguments.schematic)?;
    let (file_name, default_title) = stem_of(&arguments.schematic);
    let title = arguments.title.clone().unwrap_or(default_title);

    // Read every child module's raw files before borrowing slices into `Inputs`.
    enum LoadedKind {
        Drawn {
            scene: Vec<u8>,
            declarations: Vec<u8>,
            text: String,
            file_name: String,
            probe_group: Option<String>,
            children: Vec<(String, String)>,
        },
        Undrawn {
            reason: String,
        },
    }
    struct LoadedModule {
        key: String,
        title: String,
        kind: LoadedKind,
    }
    let mut loaded_modules = Vec::with_capacity(arguments.modules.len());
    for module in &arguments.modules {
        let (title, kind) = match &module.kind {
            schematic_view::ModuleArgKind::Drawn {
                scene,
                declarations,
                schematic,
                probe_group,
                children,
            } => {
                let (file_name, default_title) = stem_of(schematic);
                let title = module.title.clone().unwrap_or(default_title);
                (
                    title,
                    LoadedKind::Drawn {
                        scene: read(scene)?,
                        declarations: read(declarations)?,
                        text: read_str(schematic)?,
                        file_name,
                        probe_group: probe_group.clone(),
                        children: children.clone(),
                    },
                )
            }
            schematic_view::ModuleArgKind::Undrawn { reason } => (
                module.title.clone().unwrap_or_default(),
                LoadedKind::Undrawn {
                    reason: reason.clone(),
                },
            ),
        };
        loaded_modules.push(LoadedModule {
            key: module.key.clone(),
            title,
            kind,
        });
    }
    let child_modules: Vec<schematic_view::ChildModule<'_>> = loaded_modules
        .iter()
        .map(|module| schematic_view::ChildModule {
            key: &module.key,
            title: &module.title,
            kind: match &module.kind {
                LoadedKind::Drawn {
                    scene,
                    declarations,
                    text,
                    file_name,
                    probe_group,
                    children,
                } => schematic_view::ChildModuleKind::Drawn {
                    scene,
                    declarations,
                    text,
                    file_name,
                    probe_group: probe_group.as_deref(),
                    children,
                },
                LoadedKind::Undrawn { reason } => {
                    schematic_view::ChildModuleKind::Undrawn { reason }
                }
            },
        })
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
