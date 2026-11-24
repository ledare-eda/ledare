//! The GDS view (docs/proposals/layout_in_rust.md, "The GDS view"): a GDS
//! file, read through ledare/layout/gds and nothing of Ledare's cells, written
//! as one HTML page that shows it, or as a fragment of one view for another
//! page to embed. The page holds its style, its data and its script inline
//! and loads nothing, so that it opens from `bazel-bin` in a browser and
//! shows inline in a T3 Code reply.
//!
//! [`lyp`] reads KLayout's layer properties, the PDK's look, [`data`]
//! decides what the page shows, [`json`] writes it as the script
//! reads it, and [`html`] writes the fragment and the page; the script,
//! gds_view.js, draws what the data says.

pub mod data;
pub mod html;
pub mod json;
pub mod lyp;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use buffa::Message;
use pdk_rust_proto::ledare::{GdsLayer, Pdk};

/// What `gds_view` is asked: the GDS file to read, the file to write, and
/// how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    pub input: PathBuf,
    pub output: PathBuf,
    /// The `.lyp` file that gives the layers' look, where one is named.
    pub layer_properties: Option<PathBuf>,
    /// The PDK's descriptor, in binary, whose fill's marks start hidden and
    /// pin layers shown, as the render shows them, where one is named.
    pub pdk_descriptor: Option<PathBuf>,
    /// The PDK's root, under which the descriptor names its `.lyp`
    /// (`klayout_layer_properties`), which the view then shows its layers
    /// by, as the render does, where no `--layer-properties` is given.
    pub pdk_root: Option<PathBuf>,
    /// Whether to write the view alone, without a page around it.
    pub fragment: bool,
    pub options: html::Options,
}

/// The usage that `gds_view` prints where its arguments don't read.
pub const USAGE: &str = "usage: gds_view <file.gds> --output=<page.html> \
     [--layer-properties=<file.lyp>] [--pdk-descriptor=<pdk.binpb> [--pdk-root=<dir>]] [--fragment] [--id=<id>] [--height=<px>] \
     [--style=klayout]";

/// The height of a view in CSS pixels where `--height` doesn't give one.
pub const DEFAULT_HEIGHT: u32 = 600;

/// Reads `gds_view`'s arguments, the program's name left out.
///
/// # Errors
///
/// Where an argument doesn't read: an unknown option, a second input, no
/// input or output, an id that a CSS selector can't name, a height that
/// isn't a positive whole number, or a style that the script hasn't.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut input = None;
    let mut output = None;
    let mut layer_properties = None;
    let mut pdk_descriptor = None;
    let mut pdk_root = None;
    let mut fragment = false;
    let mut id = None;
    let mut height = DEFAULT_HEIGHT;
    let mut style = html::STYLES[0].to_owned();
    for argument in arguments {
        if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--layer-properties=") {
            layer_properties = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--pdk-descriptor=") {
            pdk_descriptor = Some(PathBuf::from(value));
        } else if let Some(value) = argument.strip_prefix("--pdk-root=") {
            pdk_root = Some(PathBuf::from(value));
        } else if argument == "--fragment" {
            fragment = true;
        } else if let Some(value) = argument.strip_prefix("--id=") {
            if !html::valid_id(value) {
                return Err(format!(
                    "--id={value}: an id is a letter, then letters, digits, - and _"
                ));
            }
            id = Some(value.to_owned());
        } else if let Some(value) = argument.strip_prefix("--height=") {
            height = value
                .parse()
                .ok()
                .filter(|&height| height > 0)
                .ok_or_else(|| {
                    format!("--height={value}: a height is a positive whole number of pixels")
                })?;
        } else if let Some(value) = argument.strip_prefix("--style=") {
            if !html::STYLES.contains(&value) {
                return Err(format!(
                    "--style={value}: the styles are {}",
                    html::STYLES.join(", ")
                ));
            }
            value.clone_into(&mut style);
        } else if argument.starts_with("--") || input.is_some() {
            return Err(format!("{argument}: not an argument of gds_view"));
        } else {
            input = Some(PathBuf::from(argument));
        }
    }
    let input = input.ok_or("no GDS file named")?;
    let output = output.ok_or("no --output")?;
    Ok(Arguments {
        input,
        output,
        layer_properties,
        pdk_descriptor,
        pdk_root,
        fragment,
        options: html::Options { id, height, style },
    })
}

/// The PDK's look beyond its `.lyp`, as the render shows a block's layout:
/// the layers of its pins, shown, and of its fill's marks, which cover a
/// block's whole box, hidden.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdkLayers {
    pub pins: BTreeSet<(i32, i32)>,
    pub fill_marks: BTreeSet<(i32, i32)>,
    /// The PDK's `.lyp`, under its root, as the descriptor names it.
    pub layer_properties: String,
}

impl PdkLayers {
    /// The layers that a PDK's descriptor, in binary, names.
    ///
    /// # Errors
    ///
    /// Where the bytes aren't a descriptor.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pdk =
            Pdk::decode_from_slice(bytes).map_err(|error| format!("PDK descriptor: {error:?}"))?;
        let key = |gds: &GdsLayer| (gds.layer, gds.datatype);
        Ok(Self {
            pins: pdk
                .layout
                .layers
                .iter()
                .filter_map(|layer| layer.pin.as_option().map(key))
                .collect(),
            fill_marks: pdk
                .verification
                .fill
                .marks
                .iter()
                .filter_map(|mark| mark.gds.as_option().map(key))
                .collect(),
            layer_properties: pdk.klayout_layer_properties.clone(),
        })
    }
}

/// The view of the GDS file that `bytes` hold, named `path`, its layers as
/// the `.lyp` text `layer_properties` shows them where it is given, and as
/// the render shows a PDK's where `pdk` is given: a page, or with
/// `fragment` the view alone.
///
/// # Errors
///
/// Where the bytes aren't a GDS file, the text isn't KLayout's layer
/// properties, or the hierarchy can't be drawn through ([`data::data`]).
pub fn view(
    bytes: &[u8],
    path: &Path,
    layer_properties: Option<&str>,
    pdk: Option<&PdkLayers>,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    let library = gds::read(bytes).map_err(|error| error.to_string())?;
    let properties = layer_properties
        .map(lyp::read)
        .transpose()
        .map_err(|error| format!("layer properties: {error}"))?;
    let mut data = data::data(&library, properties.as_ref()).map_err(|error| error.to_string())?;
    if let Some(pdk) = pdk {
        data::show(&mut data, &pdk.pins, &pdk.fill_marks);
    }
    let id = options.id.clone().unwrap_or_else(|| {
        let height = options.height.to_le_bytes();
        // The look too: one file shown by two .lyp files is two views.
        let look = format!("{pdk:?}");
        html::default_id(
            path,
            &html::digest(&[
                bytes,
                &height,
                options.style.as_bytes(),
                layer_properties.unwrap_or("").as_bytes(),
                look.as_bytes(),
            ]),
        )
    });
    let view = html::fragment(&json::json(&data, &options.style), &id, options);
    if fragment {
        return Ok(view);
    }
    let title = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(html::page(&title, &view))
}
