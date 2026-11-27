//! The interactive schematic view, the crate `schematic_view`: a block's
//! drawn schematic as an HTML page or fragment to point at, select in, pan
//! and zoom, beside its intents (docs/schematic_format.md, "The interactive
//! view"; decisions/schematics.md, "The schematic view is a fragment that
//! its host supplies Alpine to, ...").
//!
//! It reads a variant's resolved scene, its declarations, which say which
//! of its intents exist, and its `.schi` file, which states each intent and
//! why ([`model`]); the renderer draws the scene for a page
//! ([`schematic_svg::render_embedded`]), and [`html`] writes the view
//! around the drawing. It views; it doesn't edit.

#![deny(missing_docs)]

pub mod html;
pub mod model;

#[cfg(test)]
mod testing;

use std::path::PathBuf;

use buffa::Message;
use declarations_rust_proto::ledare::procedural::Declarations;
use scene_rust_proto::ledare::schematic::Scene;

/// What the program is run with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// The variant's scene, a binary `ledare.schematic.Scene`.
    pub scene: PathBuf,
    /// Its declarations, a binary `ledare.procedural.Declarations`.
    pub declarations: PathBuf,
    /// Its `.schi` file.
    pub schematic: PathBuf,
    /// The block or variant, which the view's badge and the page's title
    /// name; the file's stem where none is given.
    pub title: Option<String>,
    /// The process, which the badge names.
    pub pdk: String,
    /// Optional explicit cross-probing group (`data-probe-group`), overriding
    /// the `<title>@<pdk>` fallback so Bazel targets with the same short name
    /// in different packages stay isolated.
    pub probe_group: Option<String>,
    /// Where the HTML goes.
    pub output: PathBuf,
    /// Whether to write the view alone, for a host page to hold.
    pub fragment: bool,
    /// The root's id and the view's height.
    pub options: html::Options,
}

/// How the program is run.
pub const USAGE: &str = "usage: schematic_view --scene=<scene.binpb> \
    --declarations=<declarations.binpb> --schematic=<block.schi> --output=<view.html> \
    [--title=<name>] [--pdk=<name>] [--probe-group=<group>] [--fragment] [--id=<id>] [--height=<px>]";

/// Reads the program's arguments, without its own name.
///
/// # Errors
///
/// Why they don't read: an unknown flag, a value of the wrong form, or a
/// required one missing.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut scene = None;
    let mut declarations = None;
    let mut schematic = None;
    let mut title = None;
    let mut pdk = String::new();
    let mut probe_group = None;
    let mut output = None;
    let mut fragment = false;
    let mut options = html::Options::default();
    for argument in arguments {
        if let Some(value) = argument.strip_prefix("--scene=") {
            scene = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--declarations=") {
            declarations = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--schematic=") {
            schematic = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--title=") {
            title = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--pdk=") {
            value.clone_into(&mut pdk);
        } else if let Some(value) = argument.strip_prefix("--probe-group=") {
            probe_group = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(PathBuf::from(value));
        } else if argument == "--fragment" {
            fragment = true;
        } else if let Some(value) = argument.strip_prefix("--id=") {
            if !html::valid_id(value) {
                return Err(format!(
                    "--id={value}: an id is a letter, then letters, digits, - and _"
                ));
            }
            options.id = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--height=") {
            options.height = value
                .parse()
                .ok()
                .filter(|&height| height > 0)
                .ok_or_else(|| format!("--height={value}: a height is a positive integer"))?;
        } else {
            return Err(format!("{argument}: unknown argument"));
        }
    }
    let missing = |flag: &str| format!("missing --{flag}");
    Ok(Arguments {
        scene: scene.ok_or_else(|| missing("scene"))?,
        declarations: declarations.ok_or_else(|| missing("declarations"))?,
        schematic: schematic.ok_or_else(|| missing("schematic"))?,
        title,
        pdk,
        probe_group,
        output: output.ok_or_else(|| missing("output"))?,
        fragment,
        options,
    })
}

/// What a view is made of, read.
pub struct Inputs<'a> {
    /// The scene's bytes.
    pub scene: &'a [u8],
    /// The declarations' bytes.
    pub declarations: &'a [u8],
    /// The `.schi` file's text.
    pub text: &'a str,
    /// The file's name, which each place names.
    pub file_name: &'a str,
    /// The block or variant and the process.
    pub heading: html::Heading,
    /// Optional explicit cross-probing group (`data-probe-group`), overriding
    /// the `<title>@<pdk>` fallback.
    pub probe_group: Option<&'a str>,
}

/// The view's HTML: a whole page, or the fragment alone.
///
/// # Errors
///
/// Why a proto doesn't decode, the file doesn't read or isn't the one that
/// the declarations are of, or the scene doesn't draw.
pub fn render(
    inputs: &Inputs<'_>,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    let scene =
        Scene::decode_from_slice(inputs.scene).map_err(|error| format!("scene: {error:?}"))?;
    let declarations = Declarations::decode_from_slice(inputs.declarations)
        .map_err(|error| format!("declarations: {error:?}"))?;
    let model = model::model(&scene, &declarations, inputs.text, inputs.file_name)?;
    let id = options.id.clone().unwrap_or_else(|| {
        let height_bytes = options.height.to_le_bytes();
        let mut parts: Vec<&[u8]> = vec![
            inputs.scene,
            inputs.declarations,
            inputs.text.as_bytes(),
            inputs.heading.title.as_bytes(),
            inputs.heading.pdk.as_bytes(),
            &height_bytes,
        ];
        if let Some(group) = inputs.probe_group {
            parts.push(group.as_bytes());
        }
        let digest = html::digest(&parts);
        html::default_id(&inputs.heading.title, &digest)
    });
    // The drawing lives inside the view's Shadow Root; scoping its rules to
    // `svg.schematic` keeps its class names from styling the panel's HTML
    // without needing a per-instance `#id`.
    let drawing = schematic_svg::render_embedded(&scene, "svg.schematic")
        .map_err(|error| format!("drawing: {error}"))?;
    let view = html::fragment(
        &model,
        &inputs.heading,
        inputs.probe_group,
        &drawing.svg,
        drawing.view_box,
        &id,
        options.height,
    );
    if fragment {
        return Ok(view);
    }
    let title = if inputs.heading.pdk.is_empty() {
        format!("{} schematic", inputs.heading.title)
    } else {
        format!(
            "{} schematic on {}",
            inputs.heading.title, inputs.heading.pdk
        )
    };
    Ok(html::page(&title, &view))
}

/// The fragment of a view of `scene` alone, under `#id`, as a bench's
/// fixture is viewed: its drawing to point at, select in, pan and zoom, and
/// its host's annotations, without a panel ([`html::scene_fragment`]).
///
/// # Errors
///
/// Why the scene doesn't draw.
pub fn render_scene(
    scene: &Scene,
    id: &str,
    options: &html::SceneOptions,
) -> Result<String, String> {
    let drawing = schematic_svg::render_embedded(scene, "svg.schematic")
        .map_err(|error| format!("drawing: {error}"))?;
    Ok(html::scene_fragment(
        &model::scene_model(scene),
        &drawing.svg,
        drawing.view_box,
        id,
        options,
    ))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn arguments_parse_and_reject_invalid_flags() {
        let parsed = parse(
            [
                "--scene=s.binpb",
                "--declarations=d.binpb",
                "--schematic=b.schi",
                "--output=o.html",
                "--fragment",
                "--id=v",
                "--height=300",
                "--pdk=sky130A",
                "--probe-group=//a:ota@sky130A",
            ]
            .map(String::from),
        )
        .unwrap();
        assert!(parsed.fragment);
        assert_eq!(parsed.options.id.as_deref(), Some("v"));
        assert_eq!(parsed.options.height, 300);
        assert_eq!(parsed.pdk, "sky130A");
        assert_eq!(parsed.probe_group.as_deref(), Some("//a:ota@sky130A"));
        for bad in [
            vec!["--scene=s"],
            vec![
                "--scene=s",
                "--declarations=d",
                "--schematic=b",
                "--output=o",
                "--height=0",
            ],
            vec![
                "--scene=s",
                "--declarations=d",
                "--schematic=b",
                "--output=o",
                "--id=1",
            ],
            vec!["--nope"],
        ] {
            assert!(parse(bad.into_iter().map(String::from)).is_err());
        }
    }
}
