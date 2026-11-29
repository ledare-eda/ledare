// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Interactive HTML view of a block or variant's parameters and requirements
//! (`<name>_<pdk>_parameters_view`), rendered from binary
//! `ledare.view.parameters.ParametersViewData`.
//!
//! Treats Ledare's built-in parameter and requirement types (`ledare.MosfetSize`,
//! `ledare.Lifetime`, `ledare.EdgePin`, `ledare.SingleCuts`,
//! `ledare.NoMatchedEnclosures`, `ledare.Ratio`, `ledare.MatchGroup.Level`,
//! `ledare.Length`, `ledare.Quantity`, and recursive child blocks) with
//! domain-specific layouts, inline fold drawers matching `spec_view` and
//! `signoff_view`, base-vs-variant diffs, and syntax-highlighted canonical
//! `.txtpb` sources. Links no judging crate.

#![deny(missing_docs)]

pub mod enrich;
pub mod html;
pub mod model;

use std::collections::BTreeSet;
use std::path::PathBuf;

use parameters_view_rust_proto::ledare::view::parameters::ParametersViewData;

/// Command-line usage line for the `parameters_view` binary.
pub const USAGE: &str = "usage: parameters_view --data=<parameters_view_data.binpb> \
    --output=<page.html> [--pdk-descriptor=<pdk.binpb>] \
    [--circuit=<schematic_circuit.binpb>] [--schematic=<block.schi>] \
    [--child=<field>=<key> ...] \
    [--module=<key> [--module-circuit=<circuit.binpb>] \
     [--module-schematic=<block.schi>] [--module-child=<field>=<key> ...] ...] \
    [--fragment] [--id=<id>] [--height=<px>] [--probe-group=<group>]";

/// One distinct child module supplied on the command line for hierarchical
/// enrichment (`--module=<key>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleArg {
    /// Unambiguous key identifying this module (such as a canonical Bazel
    /// label), referenced by `--child` or `--module-child`.
    pub key: String,
    /// Optional binary `ledare.Package` circuit for this child module.
    pub circuit: Option<PathBuf>,
    /// Optional drawn `.schi` schematic file for this child module.
    pub schematic: Option<PathBuf>,
    /// Edges `(field, child_key)` from this child's parameter fields to
    /// deeper child modules.
    pub children: Vec<(String, String)>,
}

/// Parsed command-line arguments of the `parameters_view` binary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// Binary `ParametersViewData` input path.
    pub data: PathBuf,
    /// Output HTML file path.
    pub output: PathBuf,
    /// Optional binary `ledare.Pdk` descriptor path.
    pub pdk_descriptor: Option<PathBuf>,
    /// Optional binary `ledare.Package` circuit path for the root block.
    pub circuit: Option<PathBuf>,
    /// Optional drawn `.schi` schematic path for the root block.
    pub schematic: Option<PathBuf>,
    /// Edges `(field, module_key)` from the root block's parameter fields to
    /// child modules (`--child=<field>=<key>`).
    pub children: Vec<(String, String)>,
    /// Distinct child modules (`--module=<key>` followed by `--module-*`).
    pub modules: Vec<ModuleArg>,
    /// Whether to write only the composable Declarative Shadow DOM fragment.
    pub fragment: bool,
    /// Rendering options (`id`, `height`, `probe_group`).
    pub options: html::Options,
}

const VALUED_SINGLE: &[&str] = &[
    "--data",
    "--output",
    "--pdk-descriptor",
    "--circuit",
    "--schematic",
    "--id",
    "--height",
    "--probe-group",
];

fn parse_edge(flag: &str, value: &str) -> Result<(String, String), String> {
    let Some((field, target)) = value.split_once('=') else {
        return Err(format!("{flag}={value}: expected <field>=<module-key>"));
    };
    if field.is_empty() || target.is_empty() {
        return Err(format!(
            "{flag}={value}: both <field> and <module-key> must be non-empty"
        ));
    }
    Ok((field.to_owned(), target.to_owned()))
}

struct ModuleBuilder {
    key: String,
    circuit: Option<PathBuf>,
    schematic: Option<PathBuf>,
    children: Vec<(String, String)>,
    child_fields: BTreeSet<String>,
}

impl ModuleBuilder {
    fn new(key: String) -> Self {
        Self {
            key,
            circuit: None,
            schematic: None,
            children: Vec::new(),
            child_fields: BTreeSet::new(),
        }
    }

    fn finish(self) -> ModuleArg {
        ModuleArg {
            key: self.key,
            circuit: self.circuit,
            schematic: self.schematic,
            children: self.children,
        }
    }
}

/// Parses command-line arguments for the `parameters_view` binary.
///
/// # Errors
///
/// Returns an error naming the invalid, duplicate, or missing flag.
pub fn parse<I, S>(arguments: I) -> Result<Arguments, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut single: Vec<(String, String)> = Vec::new();
    let mut children: Vec<(String, String)> = Vec::new();
    let mut root_fields: BTreeSet<String> = BTreeSet::new();
    let mut modules: Vec<ModuleArg> = Vec::new();
    let mut seen_modules: BTreeSet<String> = BTreeSet::new();
    let mut current: Option<ModuleBuilder> = None;
    let mut fragment = false;

    for raw in arguments {
        let argument = raw.as_ref();
        if argument == "--fragment" {
            fragment = true;
            continue;
        }
        if let Some(value) = argument.strip_prefix("--child=") {
            let (field, target) = parse_edge("--child", value)?;
            if !root_fields.insert(field.clone()) {
                return Err(format!("--child={value}: duplicate child field `{field}`"));
            }
            children.push((field, target));
            continue;
        }
        if let Some(value) = argument.strip_prefix("--module=") {
            if let Some(prev) = current.take() {
                modules.push(prev.finish());
            }
            if value.is_empty() {
                return Err("--module=: module key must be non-empty".to_owned());
            }
            if !seen_modules.insert(value.to_owned()) {
                return Err(format!("--module={value}: duplicate module"));
            }
            current = Some(ModuleBuilder::new(value.to_owned()));
            continue;
        }
        if let Some(rest) = argument.strip_prefix("--module-") {
            let builder = current
                .as_mut()
                .ok_or_else(|| format!("{argument}: must follow --module=<key>"))?;
            let key = builder.key.clone();
            if let Some(value) = rest.strip_prefix("circuit=") {
                if value.is_empty() {
                    return Err(format!("--module={key}: --module-circuit path is empty"));
                }
                if builder.circuit.is_some() {
                    return Err(format!("--module={key}: duplicate --module-circuit"));
                }
                builder.circuit = Some(PathBuf::from(value));
            } else if let Some(value) = rest.strip_prefix("schematic=") {
                if value.is_empty() {
                    return Err(format!("--module={key}: --module-schematic path is empty"));
                }
                if builder.schematic.is_some() {
                    return Err(format!("--module={key}: duplicate --module-schematic"));
                }
                builder.schematic = Some(PathBuf::from(value));
            } else if let Some(value) = rest.strip_prefix("child=") {
                let (field, target) = parse_edge("--module-child", value)?;
                if !builder.child_fields.insert(field.clone()) {
                    return Err(format!(
                        "--module={key}: duplicate --module-child field `{field}`"
                    ));
                }
                builder.children.push((field, target));
            } else {
                return Err(format!("{argument}: unknown argument"));
            }
            continue;
        }
        match argument.split_once('=') {
            Some((flag, value)) if VALUED_SINGLE.contains(&flag) => {
                single.push((flag.to_owned(), value.to_owned()));
            }
            _ => return Err(format!("{argument}: unknown argument")),
        }
    }
    if let Some(prev) = current.take() {
        modules.push(prev.finish());
    }

    for (field, target) in &children {
        if !seen_modules.contains(target) {
            return Err(format!(
                "--child={field}={target}: unknown module `{target}`"
            ));
        }
    }
    for m in &modules {
        for (field, target) in &m.children {
            if !seen_modules.contains(target) {
                return Err(format!(
                    "--module={}: --module-child={field}={target}: unknown module `{target}`",
                    m.key
                ));
            }
        }
    }

    let optional = |flag: &str| -> Result<Option<&str>, String> {
        let matched: Vec<&str> = single
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect();
        match matched.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{flag} is given twice")),
        }
    };
    let one = |flag: &str| -> Result<&str, String> {
        optional(flag)?.ok_or_else(|| format!("{flag} is required"))
    };

    let data = PathBuf::from(one("--data")?);
    let output = PathBuf::from(one("--output")?);
    let pdk_descriptor = optional("--pdk-descriptor")?.map(PathBuf::from);
    let circuit = optional("--circuit")?.map(PathBuf::from);
    let schematic = optional("--schematic")?.map(PathBuf::from);

    let mut options = html::Options::default();
    if let Some(id) = optional("--id")? {
        options.id = Some(id.to_owned());
    }
    if let Some(height) = optional("--height")? {
        options.height = Some(
            height
                .parse()
                .ok()
                .filter(|&h: &u32| h > 0)
                .ok_or_else(|| format!("--height={height}: a height is a positive integer"))?,
        );
    }
    if let Some(group) = optional("--probe-group")? {
        options.probe_group = Some(group.to_owned());
    }

    Ok(Arguments {
        data,
        output,
        pdk_descriptor,
        circuit,
        schematic,
        children,
        modules,
        fragment,
        options,
    })
}

/// Renders `data` (with optional `enrichment` from a PDK descriptor,
/// elaborated circuits, and drawn `.schi` schematics) into a standalone HTML5
/// page, or when `fragment` is true, a composable Declarative Shadow DOM
/// fragment alone.
///
/// # Errors
///
/// Returns an error if `options.id` is not a valid HTML/CSS identifier.
pub fn render(
    data: &ParametersViewData,
    enrichment: &enrich::Enrichment,
    options: &html::Options,
    fragment: bool,
) -> Result<String, String> {
    if let Some(id) = &options.id
        && !html::valid_id(id)
    {
        return Err(format!(
            "--id={id}: an id is a letter, then letters, digits, - and _"
        ));
    }
    let mut enriched = data.clone();
    enrich::apply(&mut enriched, enrichment);
    let page_model = model::build(&enriched, options.probe_group.as_deref());
    let id = match &options.id {
        Some(id) => id.clone(),
        None => {
            let bytes = buffa::Message::encode_to_vec(&enriched);
            html::default_id(
                &page_model.name,
                &page_model.pdk,
                &html::digest(&[
                    &bytes,
                    &options.height.unwrap_or(0).to_le_bytes(),
                    options.probe_group.as_deref().unwrap_or("").as_bytes(),
                ]),
            )
        }
    };
    let frag = html::fragment(&page_model, &id, options);
    if fragment {
        Ok(frag)
    } else {
        Ok(html::page(
            &format!("{} on {}: parameters", page_model.name, page_model.pdk),
            &frag,
        ))
    }
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    #[test]
    fn parses_hierarchy_module_flags() {
        let args = parse([
            "--data=data.binpb",
            "--output=out.html",
            "--circuit=root.binpb",
            "--schematic=root.schi",
            "--child=first=//pkg:inv",
            "--child=second=//pkg:inv_x3",
            "--module=//pkg:inv",
            "--module-circuit=inv.binpb",
            "--module-schematic=inv.schi",
            "--module=//pkg:inv_x3",
            "--module-circuit=inv_x3.binpb",
            "--module-child=sub=//pkg:inv",
            "--fragment",
        ])
        .expect("valid hierarchy args");
        assert!(args.fragment);
        assert_eq!(args.children.len(), 2);
        assert_eq!(args.modules.len(), 2);
        assert_eq!(args.modules[0].key, "//pkg:inv");
        assert_eq!(
            args.modules[0].circuit.as_deref(),
            Some(std::path::Path::new("inv.binpb"))
        );
        assert_eq!(
            args.modules[0].schematic.as_deref(),
            Some(std::path::Path::new("inv.schi"))
        );
        assert_eq!(
            args.modules[1].children,
            vec![("sub".to_owned(), "//pkg:inv".to_owned())]
        );
    }

    #[test]
    fn rejects_dangling_or_misplaced_module_flags() {
        assert!(
            parse([
                "--data=d.binpb",
                "--output=o.html",
                "--module-circuit=c.binpb",
            ])
            .is_err()
        );
        assert!(
            parse([
                "--data=d.binpb",
                "--output=o.html",
                "--child=a=//pkg:missing",
            ])
            .is_err()
        );
        assert!(
            parse([
                "--data=d.binpb",
                "--output=o.html",
                "--module=//pkg:a",
                "--module=//pkg:a",
            ])
            .is_err()
        );
    }
}
