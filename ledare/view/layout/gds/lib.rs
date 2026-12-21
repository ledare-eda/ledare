// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The GDS view foundation (`ledare/view/layout/gds`): reads any GDS file through
//! `ledare/layout/gds`, parses KLayout `.lyp` layer properties ([`lyp`]),
//! prepares hierarchy/bounds/look data ([`data`]), serializes compact JSON
//! ([`json`]), and provides the shared KLayout Canvas 2D renderer and HTML
//! page helpers ([`html`]) consumed by Ledare's unified layout viewer
//! (`ledare/view/layout`) and the standalone `gds_view` CLI.

pub mod data;
pub mod html;
pub mod json;
pub mod lyp;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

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
    /// Whether to write the view alone, without a page around it.
    pub fragment: bool,
    pub options: html::Options,
}

/// The usage that `gds_view` prints where its arguments don't read.
pub const USAGE: &str = "usage: gds_view <file.gds> --output=<page.html> \
     [--layer-properties=<file.lyp>] [--pdk-descriptor=<pdk.binpb>] [--fragment] [--id=<id>] [--height=<px>] \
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
        fragment,
        options: html::Options { id, height, style },
    })
}

/// The PDK's look beyond its `.lyp`, as the render shows a block's layout:
/// the layers of its pins, shown, and of its fill's marks, which cover a
/// block's whole box, hidden, plus each Ledare layer name's GDS number so
/// other views can style logical layers through the same `.lyp` engine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdkLayers {
    pub pins: BTreeSet<(i32, i32)>,
    pub fill_marks: BTreeSet<(i32, i32)>,
    /// Ledare logical layer name (e.g. `"m1"`, `"diff"`, `"poly"`) to its
    /// drawn GDS `(layer, datatype)`.
    pub named: BTreeMap<String, (i32, i32)>,
    /// Ledare logical layer name to its pin GDS `(layer, datatype)`, where
    /// the layer carries pins.
    pub pin_by_name: BTreeMap<String, (i32, i32)>,
    /// MIM capacitor cell name to its bottom-plate metal layer name (e.g.
    /// `"m3"` on sky130A, `"m4"` on gf180mcuD).
    pub cap_bottom_by_cell: BTreeMap<String, String>,
    /// MIM capacitor top-plate layer name (e.g. `"capm"`) to all bottom-plate
    /// metal layer names declared for it in the PDK descriptor.
    pub cap_bottom_by_plate: BTreeMap<String, BTreeSet<String>>,
    /// Cut layer name (e.g. `"via1"`) to the conductor layer names that the
    /// PDK descriptor says it joins: each of its `below` and its `above`.
    pub cut_conductors: BTreeMap<String, BTreeSet<String>>,
}

impl PdkLayers {
    /// The layers that a PDK's descriptor, in binary, names.
    ///
    /// # Errors
    ///
    /// Where the bytes aren't a descriptor.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pdk = build_decode::decode::<Pdk>(bytes)
            .map_err(|error| format!("PDK descriptor: {error:?}"))?;
        let key = |gds: &GdsLayer| (gds.layer, gds.datatype);
        let mut cap_bottom_by_cell = BTreeMap::new();
        let mut cap_bottom_by_plate: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for cap in &pdk.layout.capacitors {
            if !cap.bottom.is_empty() {
                if !cap.cell.is_empty() {
                    cap_bottom_by_cell.insert(cap.cell.clone(), cap.bottom.clone());
                }
                if !cap.plate.is_empty() {
                    cap_bottom_by_plate
                        .entry(cap.plate.clone())
                        .or_default()
                        .insert(cap.bottom.clone());
                }
            }
        }
        let cut_conductors = pdk
            .layout
            .cuts
            .iter()
            .map(|cut| {
                let joined = cut
                    .below
                    .iter()
                    .chain([&cut.above])
                    .filter(|layer| !layer.is_empty())
                    .cloned()
                    .collect();
                (cut.name.clone(), joined)
            })
            .collect();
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
            named: pdk
                .layout
                .layers
                .iter()
                .filter_map(|layer| {
                    layer
                        .gds
                        .as_option()
                        .map(|gds| (layer.name.clone(), key(gds)))
                })
                .collect(),
            pin_by_name: pdk
                .layout
                .layers
                .iter()
                .filter_map(|layer| {
                    layer
                        .pin
                        .as_option()
                        .map(|pin| (layer.name.clone(), key(pin)))
                })
                .collect(),
            cap_bottom_by_cell,
            cap_bottom_by_plate,
            cut_conductors,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Arguments, html::Options, parse};

    fn arguments(values: &[&str]) -> Result<Arguments, String> {
        parse(values.iter().map(|&value| value.to_owned()))
    }

    #[test]
    fn arguments_read_as_the_usage_says() {
        let read = arguments(&["in/ota.gds", "--output=out.html"]).unwrap();
        assert_eq!(read.input, Path::new("in/ota.gds"));
        assert_eq!(read.output, Path::new("out.html"));
        assert!(!read.fragment);
        assert_eq!(
            read.options,
            Options {
                id: None,
                height: 600,
                style: "klayout".to_owned(),
            }
        );
        let read = arguments(&[
            "--fragment",
            "--id=mine",
            "--height=400",
            "--style=klayout",
            "--output=o.html",
            "a.gds",
        ])
        .unwrap();
        assert!(read.fragment);
        assert_eq!(
            read.options,
            Options {
                id: Some("mine".to_owned()),
                height: 400,
                style: "klayout".to_owned(),
            }
        );
        for wrong in [
            &["a.gds"][..],
            &["--output=o.html"],
            &["a.gds", "b.gds", "--output=o.html"],
            &["a.gds", "--output=o.html", "--id=1"],
            &["a.gds", "--output=o.html", "--height=0"],
            &["a.gds", "--output=o.html", "--height=1.5"],
            &["a.gds", "--output=o.html", "--style=smooth"],
            &["a.gds", "--output=o.html", "--zoom"],
        ] {
            assert!(arguments(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn layer_properties_are_an_argument() {
        assert_eq!(
            arguments(&["a.gds", "--output=o.html"])
                .unwrap()
                .layer_properties,
            None
        );
        assert_eq!(
            arguments(&["a.gds", "--output=o.html", "--layer-properties=pdk/x.lyp"])
                .unwrap()
                .layer_properties
                .as_deref(),
            Some(Path::new("pdk/x.lyp"))
        );
    }
}
