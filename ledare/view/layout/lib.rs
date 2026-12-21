// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The interactive routing / stick viewer (`docs/proposals/done/routing_view.md`):
//! reads a block's expansion (`Expanded`), placed rows (`Rows`, initial and
//! optionally lowered), optional lowering result (`Drawn`), declarations,
//! statements, schematic circuit, finished cells, source text, PDK descriptor
//! and `.lyp`, and writes one self-contained HTML page or fragment.

pub mod html;
pub mod json;
pub mod layers;
pub mod logical;
pub mod scene;
pub mod summary;
pub mod svg;
pub mod union;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use gds_view::PdkLayers;
use gds_view::lyp;
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::{DrawingBindings, InterfaceReport, PhysicalInterface};
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use statements_rust_proto::ledare::Statements;

/// Default height of the view in CSS pixels.
pub const DEFAULT_HEIGHT: u32 = 640;

/// CLI arguments for `layout_view`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    pub expanded: Option<PathBuf>,
    pub rows: Option<PathBuf>,
    pub lowered_rows: Option<PathBuf>,
    pub drawn: Option<PathBuf>,
    pub declarations: Option<PathBuf>,
    pub rows_statements: Option<PathBuf>,
    pub circuit: Option<PathBuf>,
    pub cells: Option<PathBuf>,
    pub gds: Option<PathBuf>,
    pub source: Option<PathBuf>,
    pub pdk_descriptor: Option<PathBuf>,
    pub layer_properties: Option<PathBuf>,
    pub physical_interface: Option<PathBuf>,
    pub drawing_bindings: Option<PathBuf>,
    pub interface_report: Option<PathBuf>,
    pub child_interfaces: Vec<(String, PathBuf)>,
    pub private_subcell: Option<String>,
    pub enclosing_wiring_check: Option<String>,
    pub title: Option<String>,
    pub pdk_name: Option<String>,
    pub probe_group: Option<String>,
    pub output: Option<PathBuf>,
    pub summary: Option<PathBuf>,
    pub svg: Option<PathBuf>,
    pub svg_proportional: bool,
    pub mask_only: bool,
    pub fragment: bool,
    pub options: html::Options,
}

/// Usage string shown on CLI errors.
pub const USAGE: &str = "usage: layout_view [--expanded=<expanded.binpb> --rows=<rows.binpb>] \
    [--mask-only] [--output=<page.html>] [--summary=<summary.txt>] [--svg=<diagram.svg>] \
    [--svg-mode=logical|prop] [--lowered-rows=<rows.binpb>] [--drawn=<drawn.binpb>] \
    [--declarations=<declarations.binpb>] [--rows-statements=<statements.binpb>] \
    [--circuit=<circuit.binpb>] [--cells=<cells.binpb>] [--gds=<filled.gds>] \
    [--physical-interface=<interface.binpb>] [--drawing-bindings=<bindings.binpb>] \
    [--interface-report=<report.binpb>] [--child-interface=<name>|<interface.binpb>] \
    [--private-subcell=<call>] [--enclosing-wiring-check=<ref>] \
    [--source=<diagram.stk>] [--pdk-descriptor=<pdk.binpb>] \
    [--layer-properties=<file.lyp>] [--title=<name>] [--pdk=<name>] \
    [--probe-group=<group>] [--fragment] [--id=<id>] [--height=<px>]";

/// Parses CLI arguments (excluding argv[0]).
///
/// # Errors
///
/// Returns a descriptive error string when required flags are missing or a
/// flag value is invalid.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut expanded = None;
    let mut rows = None;
    let mut lowered_rows = None;
    let mut drawn = None;
    let mut declarations = None;
    let mut rows_statements = None;
    let mut circuit = None;
    let mut cells = None;
    let mut gds = None;
    let mut source = None;
    let mut pdk_descriptor = None;
    let mut layer_properties = None;
    let mut physical_interface = None;
    let mut drawing_bindings = None;
    let mut interface_report = None;
    let mut child_interfaces: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_children = std::collections::BTreeSet::new();
    let mut private_subcell = None;
    let mut enclosing_wiring_check = None;
    let mut title = None;
    let mut pdk_name = None;
    let mut probe_group = None;
    let mut output = None;
    let mut summary = None;
    let mut svg = None;
    let mut svg_proportional = false;
    let mut mask_only = false;
    let mut fragment = false;
    let mut id = None;
    let mut height = None;

    for arg in arguments {
        if let Some(v) = arg.strip_prefix("--expanded=") {
            expanded = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--rows=") {
            rows = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--lowered-rows=") {
            lowered_rows = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--drawn=") {
            drawn = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--declarations=") {
            declarations = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--rows-statements=") {
            rows_statements = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--circuit=") {
            circuit = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--cells=") {
            cells = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--gds=") {
            gds = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--source=") {
            source = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--pdk-descriptor=") {
            pdk_descriptor = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--layer-properties=") {
            layer_properties = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--physical-interface=") {
            physical_interface = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--drawing-bindings=") {
            drawing_bindings = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--interface-report=") {
            interface_report = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--child-interface=") {
            let Some((name, path)) = v.split_once('|') else {
                return Err(format!("--child-interface={v}: expected <name>|<path>"));
            };
            if name.is_empty() || path.is_empty() {
                return Err(format!(
                    "--child-interface={v}: both child name and path must be non-empty"
                ));
            }
            if !seen_children.insert(name.to_owned()) {
                return Err(format!("--child-interface={v}: duplicate child `{name}`"));
            }
            child_interfaces.push((name.to_owned(), PathBuf::from(path)));
        } else if let Some(v) = arg.strip_prefix("--private-subcell=") {
            if v.is_empty() {
                return Err("--private-subcell=: call path must be non-empty".to_owned());
            }
            private_subcell = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--enclosing-wiring-check=") {
            if v.is_empty() {
                return Err("--enclosing-wiring-check=: reference must be non-empty".to_owned());
            }
            enclosing_wiring_check = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--title=") {
            title = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--pdk=") {
            pdk_name = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--probe-group=") {
            probe_group = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--output=") {
            output = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--summary=") {
            summary = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--svg=") {
            svg = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--svg-mode=") {
            match v {
                "logical" => svg_proportional = false,
                "prop" | "proportional" => svg_proportional = true,
                _ => return Err(format!("--svg-mode={v}: expected logical or prop")),
            }
        } else if arg == "--mask-only" {
            mask_only = true;
        } else if arg == "--fragment" {
            fragment = true;
        } else if let Some(v) = arg.strip_prefix("--id=") {
            if !html::valid_id(v) {
                return Err(format!(
                    "--id={v}: an id is a letter, then letters, digits, - and _"
                ));
            }
            id = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--height=") {
            let pixels = v
                .parse()
                .ok()
                .filter(|&h| h > 0)
                .ok_or_else(|| format!("--height={v}: height must be a positive integer"))?;
            height = Some(pixels);
        } else {
            return Err(format!("{arg}: unknown argument"));
        }
    }

    if output.is_none() && summary.is_none() && svg.is_none() {
        return Err("missing --output, --summary, or --svg".to_owned());
    }
    if mask_only {
        if gds.is_none() {
            return Err("--mask-only requires --gds".to_owned());
        }
    } else if expanded.is_some() != rows.is_some() {
        return Err("--expanded and --rows must be given together".to_owned());
    } else if expanded.is_none()
        && gds.is_none()
        && physical_interface.is_none()
        && interface_report.is_none()
    {
        return Err(
            "missing --expanded/--rows, --gds, --physical-interface, or --interface-report"
                .to_owned(),
        );
    }

    Ok(Arguments {
        expanded,
        rows,
        lowered_rows,
        drawn,
        declarations,
        rows_statements,
        circuit,
        cells,
        gds,
        source,
        pdk_descriptor,
        layer_properties,
        physical_interface,
        drawing_bindings,
        interface_report,
        child_interfaces,
        private_subcell,
        enclosing_wiring_check,
        title,
        pdk_name,
        probe_group,
        output,
        summary,
        svg,
        svg_proportional,
        mask_only,
        fragment,
        options: html::Options { id, height },
    })
}

/// Raw byte inputs for [`render_all`] / [`render`], allowing unit tests to
/// invoke the full pipeline without filesystem I/O.
#[derive(Default)]
pub struct RawInputs<'a> {
    pub title: &'a str,
    pub pdk_name: &'a str,
    /// Optional explicit cross-probing group (`data-probe-group`), overriding
    /// the `<title>@<pdk>` fallback so same-named Bazel targets in different
    /// packages stay isolated.
    pub probe_group: Option<&'a str>,
    pub expanded: Option<&'a [u8]>,
    pub rows_initial: Option<&'a [u8]>,
    pub rows_lowered: Option<&'a [u8]>,
    pub drawn: Option<&'a [u8]>,
    pub declarations: Option<&'a [u8]>,
    pub rows_statements: Option<&'a [u8]>,
    pub circuit: Option<&'a [u8]>,
    pub cells: Option<&'a [u8]>,
    pub gds: Option<&'a [u8]>,
    /// GDS rendering style (`"klayout"` when empty).
    pub gds_style: &'a str,
    pub mask_only: bool,
    pub source_name: &'a str,
    pub source_text: Option<&'a str>,
    pub pdk_descriptor: Option<&'a [u8]>,
    pub layer_properties: Option<&'a str>,
    pub physical_interface: Option<&'a [u8]>,
    pub drawing_bindings: Option<&'a [u8]>,
    pub interface_report: Option<&'a [u8]>,
    pub child_interfaces: &'a [(&'a str, &'a [u8])],
    pub private_subcell: Option<&'a str>,
    pub enclosing_wiring_check: Option<&'a str>,
}

/// All rendered artifacts produced from one [`RawInputs`] invocation.
pub struct Rendered {
    pub scene: scene::Scene,
    pub html: String,
    pub summary: String,
}

/// Decodes all binary protobufs (and optional filled GDS) in `raw`, builds the
/// [`scene::Scene`], and renders the HTML fragment/page and plain-text summary.
///
/// # Errors
///
/// Returns an error if any protobuf, GDS, or `.lyp` fails to decode.
pub fn render_all(
    raw: &RawInputs<'_>,
    path_hint: &Path,
    fragment: bool,
    options: &html::Options,
) -> Result<Rendered, String> {
    let circuit = raw
        .circuit
        .map(|b| build_decode::decode::<Package>(b).map_err(|e| format!("circuit proto: {e:?}")))
        .transpose()?;
    let cells = raw
        .cells
        .map(|b| build_decode::decode::<Library>(b).map_err(|e| format!("cells proto: {e:?}")))
        .transpose()?;
    let pdk_layers = raw.pdk_descriptor.map(PdkLayers::read).transpose()?;
    let properties = raw
        .layer_properties
        .map(lyp::read)
        .transpose()
        .map_err(|e| format!("layer properties: {e}"))?;
    let physical_interface = raw
        .physical_interface
        .map(|b| {
            build_decode::decode::<PhysicalInterface>(b)
                .map_err(|e| format!("physical interface proto: {e:?}"))
        })
        .transpose()?;
    let drawing_bindings = raw
        .drawing_bindings
        .map(|b| {
            build_decode::decode::<DrawingBindings>(b)
                .map_err(|e| format!("drawing bindings proto: {e:?}"))
        })
        .transpose()?;
    let interface_report = raw
        .interface_report
        .map(|b| {
            build_decode::decode::<InterfaceReport>(b)
                .map_err(|e| format!("interface report proto: {e:?}"))
        })
        .transpose()?;
    let mut child_interfaces: BTreeMap<String, PhysicalInterface> = BTreeMap::new();
    for &(name, bytes) in raw.child_interfaces {
        if name.is_empty() {
            return Err("child interface name must be non-empty".to_owned());
        }
        if child_interfaces.contains_key(name) {
            return Err(format!("duplicate child interface `{name}`"));
        }
        let decoded = build_decode::decode::<PhysicalInterface>(bytes)
            .map_err(|e| format!("child interface `{name}` proto: {e:?}"))?;
        child_interfaces.insert(name.to_owned(), decoded);
    }

    // Optional filled GDS for Mask mode (or required for Mask-only mode),
    // reusing `gds_view`'s exact data and JSON representation.
    let (mask_extent_nm, mask_json, mask_key_layers, gds_top_cell) = match raw.gds {
        Some(bytes) => {
            let library = gds::read(bytes).map_err(|e| format!("gds: {e}"))?;
            let mut mask = gds_view::data::data(&library, properties.as_ref())
                .map_err(|e| format!("gds view data: {e}"))?;
            if let Some(pdk) = &pdk_layers {
                gds_view::data::show_layers(&mut mask.layers, &pdk.pins, &pdk.fill_marks);
            }
            let mut key_layers: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
            for (ml_idx, ml) in mask.layers.iter().enumerate() {
                for &src_idx in &ml.sources {
                    if let Some(&key) = mask.sources.get(src_idx) {
                        key_layers.entry(key).or_default().push(ml_idx);
                    }
                }
            }
            let top_name = mask
                .tops
                .first()
                .and_then(|&i| mask.structures.get(i))
                .map(|s| s.name.clone());
            let nm_per_dbu = mask.unit * 1e3;
            let ext = mask.extent.map_or([0.0, 0.0, 1000.0, 1000.0], |b| {
                [
                    b.x0 * nm_per_dbu,
                    b.y0 * nm_per_dbu,
                    b.x1 * nm_per_dbu,
                    b.y1 * nm_per_dbu,
                ]
            });
            let style = if raw.gds_style.is_empty() {
                "klayout"
            } else {
                raw.gds_style
            };
            (
                Some(ext),
                Some(gds_view::json::json(&mask, style)),
                Some(key_layers),
                top_name,
            )
        }
        None => (None, None, None, None),
    };

    let mut built = if !raw.mask_only
        && let (Some(exp_bytes), Some(rows_bytes)) = (raw.expanded, raw.rows_initial)
    {
        let expanded = build_decode::decode::<Expanded>(exp_bytes)
            .map_err(|e| format!("expanded proto: {e:?}"))?;
        let rows_initial =
            build_decode::decode::<Rows>(rows_bytes).map_err(|e| format!("rows proto: {e:?}"))?;
        let rows_lowered = raw
            .rows_lowered
            .map(|b| {
                build_decode::decode::<Rows>(b).map_err(|e| format!("lowered rows proto: {e:?}"))
            })
            .transpose()?;
        let drawn = raw
            .drawn
            .map(|b| build_decode::decode::<Drawn>(b).map_err(|e| format!("drawn proto: {e:?}")))
            .transpose()?;
        let declarations = raw
            .declarations
            .map(|b| {
                build_decode::decode::<Declarations>(b)
                    .map_err(|e| format!("declarations proto: {e:?}"))
            })
            .transpose()?;
        let rows_statements = raw
            .rows_statements
            .map(|b| {
                build_decode::decode::<Statements>(b)
                    .map_err(|e| format!("rows statements proto: {e:?}"))
            })
            .transpose()?;
        scene::build(&scene::Inputs {
            title: raw.title,
            pdk_name: raw.pdk_name,
            expanded: &expanded,
            rows_initial: &rows_initial,
            rows_lowered: rows_lowered.as_ref(),
            drawn: drawn.as_ref(),
            declarations: declarations.as_ref(),
            rows_statements: rows_statements.as_ref(),
            circuit: circuit.as_ref(),
            cells: cells.as_ref(),
            source_name: raw.source_name,
            source_text: raw.source_text,
            pdk_layers: pdk_layers.as_ref(),
            layer_properties: properties.as_ref(),
            physical_interface: physical_interface.as_ref(),
            drawing_bindings: drawing_bindings.as_ref(),
            interface_report: interface_report.as_ref(),
            child_interfaces: (!child_interfaces.is_empty()).then_some(&child_interfaces),
            private_subcell: raw.private_subcell,
            enclosing_wiring_check: raw.enclosing_wiring_check,
        })?
    } else if !raw.mask_only
        && mask_extent_nm.is_none()
        && (physical_interface.is_some() || interface_report.is_some())
    {
        scene::build_interface_only_scene(&scene::InterfaceOnlyInputs {
            title: raw.title,
            pdk_name: raw.pdk_name,
            physical_interface: physical_interface.as_ref(),
            drawing_bindings: drawing_bindings.as_ref(),
            interface_report: interface_report.as_ref(),
            private_subcell: raw.private_subcell,
            enclosing_wiring_check: raw.enclosing_wiring_check,
            pdk_layers: pdk_layers.as_ref(),
            layer_properties: properties.as_ref(),
        })?
    } else {
        let gds_extent_nm =
            mask_extent_nm.ok_or_else(|| "missing --gds for mask-only view".to_owned())?;
        let mut mask_scene = scene::build_mask_scene(&scene::MaskInputs {
            title: raw.title,
            pdk_name: raw.pdk_name,
            gds_extent_nm,
            circuit: circuit.as_ref(),
            cells: cells.as_ref(),
            pdk_layers: pdk_layers.as_ref(),
            layer_properties: properties.as_ref(),
        })?;
        if !raw.mask_only && (physical_interface.is_some() || interface_report.is_some()) {
            mask_scene.interface = Some(scene::build_interface_scene(
                &scene::InterfaceBuildOptions {
                    interface: physical_interface.as_ref(),
                    drawing_bindings: drawing_bindings.as_ref(),
                    authored_interface: None,
                    report: interface_report.as_ref(),
                    occurrence_path: raw.private_subcell.unwrap_or(""),
                    is_private_subcell: raw.private_subcell.is_some(),
                    enclosing_wiring_check: raw.enclosing_wiring_check,
                    title_fallback: raw.title,
                    pdk_fallback: raw.pdk_name,
                },
            ));
            mask_scene.has_interface = true;
        }
        mask_scene
    };

    if built.top_cell.is_empty()
        && let Some(top_name) = gds_top_cell
    {
        built.top_cell = top_name;
    }

    let data_json = json::json(&built, mask_json.as_deref(), mask_key_layers.as_ref());
    let height = options.height.unwrap_or(DEFAULT_HEIGHT);
    let id = options.id.clone().unwrap_or_else(|| {
        let height_bytes = height.to_le_bytes();
        let mut parts: Vec<&[u8]> = vec![data_json.as_bytes(), &height_bytes];
        if let Some(group) = raw.probe_group {
            parts.push(group.as_bytes());
        }
        let digest = gds_view::html::digest(&parts);
        if built.has_logical || (built.has_interface && mask_json.is_none()) {
            html::default_id(path_hint, &digest)
        } else {
            gds_view::html::default_id(path_hint, &digest)
        }
    });
    let probe_group = if let Some(explicit) = raw.probe_group {
        explicit.to_owned()
    } else if built.has_logical
        || built.has_interface
        || !built.devices.is_empty()
        || !built.nets.is_empty()
    {
        view_common::html::probe_group(&built.title, &built.pdk)
    } else {
        String::new()
    };
    let frag = html::fragment(
        &data_json,
        &id,
        &probe_group,
        height,
        options.height.is_some(),
    );
    let html_out = if fragment {
        frag
    } else {
        let page_title = if raw.title.is_empty() {
            if built.has_logical || built.has_interface {
                "Layout view"
            } else {
                "GDS view"
            }
        } else {
            raw.title
        };
        html::page(page_title, &frag, options.height.is_none())
    };
    let summary_text = summary::render(&built, mask_json.is_some());
    Ok(Rendered {
        scene: built,
        html: html_out,
        summary: summary_text,
    })
}

/// Decodes all binary protobufs in `raw`, builds the [`scene::Scene`], and
/// renders an HTML fragment or full page.
///
/// # Errors
///
/// Returns an error if any protobuf, GDS, or `.lyp` fails to decode.
pub fn render(
    raw: &RawInputs<'_>,
    path_hint: &Path,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    Ok(render_all(raw, path_hint, fragment, options)?.html)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::parse;

    #[test]
    fn parse_validates_required_and_optional_flags() {
        assert!(parse(std::iter::empty()).is_err());
        let parsed = parse([
            "--expanded=a.binpb".to_owned(),
            "--rows=b.binpb".to_owned(),
            "--output=out.html".to_owned(),
            "--summary=out.txt".to_owned(),
            "--svg=out.svg".to_owned(),
            "--svg-mode=prop".to_owned(),
            "--gds=filled.gds".to_owned(),
            "--fragment".to_owned(),
            "--id=view_1".to_owned(),
            "--height=480".to_owned(),
            "--probe-group=//a:ota@sky130A".to_owned(),
        ])
        .expect("valid args");
        assert!(parsed.fragment);
        assert!(parsed.svg_proportional);
        assert_eq!(parsed.options.height, Some(480));
        assert_eq!(parsed.options.id.as_deref(), Some("view_1"));
        assert_eq!(parsed.probe_group.as_deref(), Some("//a:ota@sky130A"));
        assert_eq!(parsed.gds.as_deref(), Some(Path::new("filled.gds")));
        assert_eq!(parsed.summary.as_deref(), Some(Path::new("out.txt")));
        assert_eq!(parsed.svg.as_deref(), Some(Path::new("out.svg")));
    }

    #[test]
    fn parse_supports_mask_only_and_bare_gds() {
        let bare = parse([
            "--gds=filled.gds".to_owned(),
            "--output=out.html".to_owned(),
        ])
        .expect("bare --gds parses");
        assert!(bare.expanded.is_none());
        assert!(bare.rows.is_none());
        assert!(!bare.mask_only);
        assert_eq!(bare.options.height, None);
        assert_eq!(bare.gds.as_deref(), Some(Path::new("filled.gds")));

        let forced = parse([
            "--mask-only".to_owned(),
            "--gds=filled.gds".to_owned(),
            "--output=out.html".to_owned(),
        ])
        .expect("--mask-only parses");
        assert!(forced.mask_only);

        // Invalid combinations are rejected clearly.
        assert!(parse(["--mask-only".to_owned(), "--output=out.html".to_owned()]).is_err());
        assert!(
            parse([
                "--expanded=a.binpb".to_owned(),
                "--output=out.html".to_owned()
            ])
            .is_err()
        );
    }

    #[test]
    fn parse_supports_physical_interface_child_interfaces_and_declaration_only() {
        let full = parse([
            "--expanded=a.binpb".to_owned(),
            "--rows=b.binpb".to_owned(),
            "--physical-interface=iface.binpb".to_owned(),
            "--drawing-bindings=bind.binpb".to_owned(),
            "--interface-report=rep.binpb".to_owned(),
            "--child-interface=X1|x1_iface.binpb".to_owned(),
            "--child-interface=X2|x2_iface.binpb".to_owned(),
            "--private-subcell=sub_call".to_owned(),
            "--enclosing-wiring-check=//top:check".to_owned(),
            "--output=out.html".to_owned(),
        ])
        .expect("interface flags parse");
        assert_eq!(
            full.physical_interface.as_deref(),
            Some(Path::new("iface.binpb"))
        );
        assert_eq!(
            full.drawing_bindings.as_deref(),
            Some(Path::new("bind.binpb"))
        );
        assert_eq!(
            full.interface_report.as_deref(),
            Some(Path::new("rep.binpb"))
        );
        assert_eq!(
            full.child_interfaces,
            vec![
                ("X1".to_owned(), Path::new("x1_iface.binpb").to_path_buf()),
                ("X2".to_owned(), Path::new("x2_iface.binpb").to_path_buf()),
            ]
        );
        assert_eq!(full.private_subcell.as_deref(), Some("sub_call"));
        assert_eq!(full.enclosing_wiring_check.as_deref(), Some("//top:check"));

        // Standalone Interface-only (no expanded/rows/gds).
        let iface_only = parse([
            "--physical-interface=iface.binpb".to_owned(),
            "--output=out.html".to_owned(),
        ])
        .expect("standalone interface-only parses");
        assert!(iface_only.expanded.is_none());
        assert!(iface_only.gds.is_none());

        // Failed-drawing declaration-only fallback (report alone).
        let report_only = parse([
            "--interface-report=rep.binpb".to_owned(),
            "--output=out.html".to_owned(),
        ])
        .expect("report-only declaration fallback parses");
        assert!(report_only.physical_interface.is_none());
        assert_eq!(
            report_only.interface_report.as_deref(),
            Some(Path::new("rep.binpb"))
        );

        // Reject malformed or duplicate `--child-interface`.
        assert!(
            parse([
                "--physical-interface=iface.binpb".to_owned(),
                "--child-interface=missing_pipe".to_owned(),
                "--output=out.html".to_owned(),
            ])
            .is_err()
        );
        assert!(
            parse([
                "--physical-interface=iface.binpb".to_owned(),
                "--child-interface=|empty_name.binpb".to_owned(),
                "--output=out.html".to_owned(),
            ])
            .is_err()
        );
        assert!(
            parse([
                "--physical-interface=iface.binpb".to_owned(),
                "--child-interface=X1|a.binpb".to_owned(),
                "--child-interface=X1|b.binpb".to_owned(),
                "--output=out.html".to_owned(),
            ])
            .is_err()
        );
    }
}
