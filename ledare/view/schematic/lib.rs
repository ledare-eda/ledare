// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The interactive schematic view, the crate `schematic_view`: a block's
//! drawn schematic (and, optionally, its drawn child modules for hierarchical
//! inspection) as an HTML page or fragment to point at, select in, pan, zoom,
//! and descend through, beside its intents (docs/schematic_format.md, "The
//! interactive view"; decisions/schematics.md, "The schematic view is a
//! fragment that its host supplies Alpine to, ..." and "Hierarchical
//! inspection in the schematic view ...").
//!
//! It reads each variant's resolved scene, its declarations, which say which
//! of its intents exist and which parameter field each child instance places,
//! and its `.schi` file, which states each intent and why ([`model`]); the
//! renderer draws each distinct scene for a page
//! ([`schematic_svg::render_embedded`]), and [`html`] writes the view around
//! the drawings, embedding each distinct drawn child module once inside a lazy
//! `<template>`. It views; it doesn't edit.

#![deny(missing_docs)]

pub mod html;
pub mod model;

#[cfg(test)]
mod testing;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use declarations_rust_proto::ledare::procedural::Declarations;
use scene_rust_proto::ledare::schematic::Scene;

use crate::model::ChildLink;

/// A child module supplied on the command line for hierarchical inspection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleArg {
    /// Unambiguous key identifying this module (such as a Bazel label
    /// `//blocks/inverter:inverter`), referenced by `--child` or
    /// `--module-child`.
    pub key: String,
    /// Optional display title for breadcrumbs, badges and inspector tags.
    pub title: Option<String>,
    /// Either a drawn child schematic's files or the reason it cannot be opened.
    pub kind: ModuleArgKind,
}

/// What a [`ModuleArg`] carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleArgKind {
    /// A drawn child schematic (`.schi`), with its scene, declarations,
    /// `.schi` file, optional probe group, and edges to its own children.
    Drawn {
        /// The child's scene, a binary `ledare.schematic.Scene`.
        scene: PathBuf,
        /// Its declarations, a binary `ledare.procedural.Declarations`.
        declarations: PathBuf,
        /// Its `.schi` file.
        schematic: PathBuf,
        /// Optional explicit cross-probing group for this child level.
        probe_group: Option<String>,
        /// Edges `(field, child_key)` from this child's parameter fields to
        /// deeper modules.
        children: Vec<(String, String)>,
    },
    /// A child without a drawing (such as a `.schi.star` script), with the
    /// reason shown in its parent's inspector and optional declarations so
    /// its port groups appear on parent instances.
    Undrawn {
        /// Why this child cannot be descended into.
        reason: String,
        /// Optional declarations (`ledare.procedural.Declarations`) supplying
        /// the undrawn child's declared ports and port groups.
        declarations: Option<PathBuf>,
    },
}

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
    /// Edges `(field, child_key)` from the root module's parameter fields to
    /// child modules (`--child=<field>=<key>`).
    pub children: Vec<(String, String)>,
    /// Distinct child modules (`--module=<key>` followed by `--module-*`).
    pub modules: Vec<ModuleArg>,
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
    [--title=<name>] [--pdk=<name>] [--probe-group=<group>] [--fragment] [--id=<id>] [--height=<px>] \
    [--child=<field>=<key> ...] \
    [--module=<key> [--module-title=<name>] \
      (--module-scene=<scene.binpb> --module-declarations=<declarations.binpb> \
       --module-schematic=<block.schi> [--module-probe-group=<group>] \
       [--module-child=<field>=<key> ...] | \
       --module-reason=<why> [--module-declarations=<declarations.binpb>]) ...]";

struct ModuleBuilder {
    key: String,
    title: Option<String>,
    scene: Option<PathBuf>,
    declarations: Option<PathBuf>,
    schematic: Option<PathBuf>,
    probe_group: Option<String>,
    reason: Option<String>,
    children: Vec<(String, String)>,
    child_fields: BTreeSet<String>,
}

impl ModuleBuilder {
    fn new(key: String) -> Self {
        Self {
            key,
            title: None,
            scene: None,
            declarations: None,
            schematic: None,
            probe_group: None,
            reason: None,
            children: Vec::new(),
            child_fields: BTreeSet::new(),
        }
    }

    fn finish(self) -> Result<ModuleArg, String> {
        let key = self.key;
        if let Some(reason) = self.reason {
            if self.scene.is_some()
                || self.schematic.is_some()
                || self.probe_group.is_some()
                || !self.children.is_empty()
            {
                return Err(format!(
                    "--module={key}: --module-reason cannot be combined with drawn module flags"
                ));
            }
            return Ok(ModuleArg {
                key,
                title: self.title,
                kind: ModuleArgKind::Undrawn {
                    reason,
                    declarations: self.declarations,
                },
            });
        }
        let missing = |flag: &str| {
            format!("--module={key}: missing --module-{flag} (or pass --module-reason=<why>)")
        };
        let scene = self.scene.ok_or_else(|| missing("scene"))?;
        let declarations = self.declarations.ok_or_else(|| missing("declarations"))?;
        let schematic = self.schematic.ok_or_else(|| missing("schematic"))?;
        Ok(ModuleArg {
            key,
            title: self.title,
            kind: ModuleArgKind::Drawn {
                scene,
                declarations,
                schematic,
                probe_group: self.probe_group,
                children: self.children,
            },
        })
    }
}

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

/// Edges `(field, child_key)` from a module's parameter fields to its
/// children's modules.
pub type Edges = Vec<(String, String)>;

/// The flags of a hierarchy's children, `--child=<field>=<key>` and each
/// `--module=<key>` with the `--module-*` flags that follow it, read one
/// argument at a time ([`HierarchyFlags::take`]), so that every program that
/// views a block with its drawn children reads them alike: the schematic
/// view's ([`parse`]) and the spec view's.
#[derive(Default)]
pub struct HierarchyFlags {
    children: Vec<(String, String)>,
    root_fields: BTreeSet<String>,
    modules: Vec<ModuleArg>,
    seen_modules: BTreeSet<String>,
    current: Option<ModuleBuilder>,
}

impl HierarchyFlags {
    /// Reads `argument` where it is a hierarchy's flag; whether it was one.
    ///
    /// # Errors
    ///
    /// Why it doesn't read: a value of the wrong form, a duplicate, or a
    /// module's flag that follows no `--module`.
    pub fn take(&mut self, argument: &str) -> Result<bool, String> {
        if let Some(value) = argument.strip_prefix("--child=") {
            let (field, target) = parse_edge("--child", value)?;
            if !self.root_fields.insert(field.clone()) {
                return Err(format!("--child={value}: duplicate child field `{field}`"));
            }
            self.children.push((field, target));
        } else if let Some(value) = argument.strip_prefix("--module=") {
            if let Some(prev) = self.current.take() {
                self.modules.push(prev.finish()?);
            }
            if value.is_empty() {
                return Err("--module=: module key must be non-empty".to_owned());
            }
            if !self.seen_modules.insert(value.to_owned()) {
                return Err(format!("--module={value}: duplicate module"));
            }
            self.current = Some(ModuleBuilder::new(value.to_owned()));
        } else if let Some(rest) = argument.strip_prefix("--module-") {
            let builder = self
                .current
                .as_mut()
                .ok_or_else(|| format!("{argument}: must follow --module=<key>"))?;
            let key = builder.key.clone();
            let duplicate = |flag: &str| format!("--module={key}: duplicate --module-{flag}");
            let once = |slot: &mut Option<String>, flag: &str, value: &str| {
                if slot.is_some() {
                    return Err(duplicate(flag));
                }
                *slot = Some(value.to_owned());
                Ok(())
            };
            let once_path = |slot: &mut Option<PathBuf>, flag: &str, value: &str| {
                if slot.is_some() {
                    return Err(duplicate(flag));
                }
                *slot = Some(PathBuf::from(value));
                Ok(())
            };
            if let Some(value) = rest.strip_prefix("title=") {
                once(&mut builder.title, "title", value)?;
            } else if let Some(value) = rest.strip_prefix("scene=") {
                once_path(&mut builder.scene, "scene", value)?;
            } else if let Some(value) = rest.strip_prefix("declarations=") {
                once_path(&mut builder.declarations, "declarations", value)?;
            } else if let Some(value) = rest.strip_prefix("schematic=") {
                once_path(&mut builder.schematic, "schematic", value)?;
            } else if let Some(value) = rest.strip_prefix("probe-group=") {
                once(&mut builder.probe_group, "probe-group", value)?;
            } else if let Some(value) = rest.strip_prefix("reason=") {
                if value.is_empty() {
                    return Err(format!("--module={key}: --module-reason must be non-empty"));
                }
                once(&mut builder.reason, "reason", value)?;
            } else if let Some(value) = rest.strip_prefix("child=") {
                let (field, target) = parse_edge("--module-child", value)?;
                if !builder.child_fields.insert(field.clone()) {
                    return Err(format!(
                        "--module={key}: duplicate --module-child field `{field}`"
                    ));
                }
                builder.children.push((field, target));
            } else {
                return Ok(false);
            }
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// The root's edges `(field, child_key)` and the modules, once every
    /// argument is read.
    ///
    /// # Errors
    ///
    /// Why the last module doesn't read: a flag of a drawn module missing,
    /// or a reason with a drawn module's flags.
    pub fn finish(mut self) -> Result<(Edges, Vec<ModuleArg>), String> {
        if let Some(last) = self.current.take() {
            self.modules.push(last.finish()?);
        }
        Ok((self.children, self.modules))
    }
}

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
    let mut hierarchy = HierarchyFlags::default();
    let mut output = None;
    let mut fragment = false;
    let mut options = html::Options::default();

    for argument in arguments {
        if hierarchy.take(&argument)? {
            continue;
        }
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
            let height = value
                .parse()
                .ok()
                .filter(|&height| height > 0)
                .ok_or_else(|| format!("--height={value}: a height is a positive integer"))?;
            options.height = Some(height);
        } else {
            return Err(format!("{argument}: unknown argument"));
        }
    }
    let (children, modules) = hierarchy.finish()?;
    let missing = |flag: &str| format!("missing --{flag}");
    Ok(Arguments {
        scene: scene.ok_or_else(|| missing("scene"))?,
        declarations: declarations.ok_or_else(|| missing("declarations"))?,
        schematic: schematic.ok_or_else(|| missing("schematic"))?,
        title,
        pdk,
        probe_group,
        children,
        modules,
        output: output.ok_or_else(|| missing("output"))?,
        fragment,
        options,
    })
}

/// A `.schi` file's name and its stem, which a view is titled by where no
/// title is given.
#[must_use]
pub fn file_name_and_stem(path: &std::path::Path) -> (String, String) {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = file_name
        .strip_suffix(".schi")
        .unwrap_or(&file_name)
        .to_owned();
    (file_name, stem)
}

/// A child module's files, read ([`load_modules`]), which [`ChildModule`]
/// borrows.
pub struct LoadedModule {
    key: String,
    title: String,
    kind: LoadedKind,
}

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
        declarations: Option<Vec<u8>>,
    },
}

impl LoadedModule {
    /// The module as [`Inputs`] takes it.
    #[must_use]
    pub fn child(&self) -> ChildModule<'_> {
        ChildModule {
            key: &self.key,
            title: &self.title,
            kind: match &self.kind {
                LoadedKind::Drawn {
                    scene,
                    declarations,
                    text,
                    file_name,
                    probe_group,
                    children,
                } => ChildModuleKind::Drawn {
                    scene,
                    declarations,
                    text,
                    file_name,
                    probe_group: probe_group.as_deref(),
                    children,
                },
                LoadedKind::Undrawn {
                    reason,
                    declarations,
                } => ChildModuleKind::Undrawn {
                    reason,
                    declarations: declarations.as_deref(),
                },
            },
        }
    }
}

/// Reads each drawn module's scene, declarations and `.schi` file; a module
/// without a title is titled by its file's stem.
///
/// # Errors
///
/// A file that doesn't read, naming it.
pub fn load_modules(modules: &[ModuleArg]) -> Result<Vec<LoadedModule>, String> {
    let read = |path: &std::path::Path| {
        std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let read_str = |path: &std::path::Path| {
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut loaded = Vec::with_capacity(modules.len());
    for module in modules {
        let (title, kind) = match &module.kind {
            ModuleArgKind::Drawn {
                scene,
                declarations,
                schematic,
                probe_group,
                children,
            } => {
                let (file_name, default_title) = file_name_and_stem(schematic);
                (
                    module.title.clone().unwrap_or(default_title),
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
            ModuleArgKind::Undrawn {
                reason,
                declarations,
            } => (
                module.title.clone().unwrap_or_default(),
                LoadedKind::Undrawn {
                    reason: reason.clone(),
                    declarations: declarations.as_deref().map(read).transpose()?,
                },
            ),
        };
        loaded.push(LoadedModule {
            key: module.key.clone(),
            title,
            kind,
        });
    }
    Ok(loaded)
}

/// A child module's inputs, keyed by its unambiguous module key.
pub struct ChildModule<'a> {
    /// Unambiguous key identifying this module (such as a Bazel label).
    pub key: &'a str,
    /// Display title for breadcrumbs, badges and inspector tags.
    pub title: &'a str,
    /// Either a drawn schematic's raw bytes and text, or a reason why it has
    /// no drawing.
    pub kind: ChildModuleKind<'a>,
}

/// What a [`ChildModule`] holds.
pub enum ChildModuleKind<'a> {
    /// A drawn child schematic.
    Drawn {
        /// The child's scene bytes.
        scene: &'a [u8],
        /// The child's declarations bytes.
        declarations: &'a [u8],
        /// The child's `.schi` file text.
        text: &'a str,
        /// The child's `.schi` file name, which each place names.
        file_name: &'a str,
        /// Optional explicit cross-probing group (`<child block>@<pdk>`).
        probe_group: Option<&'a str>,
        /// Edges `(field, child_key)` from this child's parameter fields to
        /// deeper modules.
        children: &'a [(String, String)],
    },
    /// A child without a drawing (such as a `.schi.star` script).
    Undrawn {
        /// Why this child cannot be inspected.
        reason: &'a str,
        /// Optional declarations bytes (`ledare.procedural.Declarations`)
        /// supplying the child's declared ports and port groups.
        declarations: Option<&'a [u8]>,
    },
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
    /// Optional edges `(field, child_key)` from the root module's parameter
    /// fields to child modules.
    pub children: &'a [(String, String)],
    /// Optional distinct child modules referenced by `children` or nested
    /// module edges.
    pub modules: &'a [ChildModule<'a>],
}

/// Validates the module graph (keys, edge targets, duplicate fields, cycles
/// and reachability from root) and returns the lookup map by module key.
fn validate_graph<'a>(
    children: &'a [(String, String)],
    modules: &'a [ChildModule<'a>],
) -> Result<BTreeMap<&'a str, &'a ChildModule<'a>>, String> {
    let mut by_key: BTreeMap<&'a str, &'a ChildModule<'a>> = BTreeMap::new();
    for module in modules {
        if module.key.is_empty() {
            return Err("child module key must be non-empty".to_owned());
        }
        if by_key.insert(module.key, module).is_some() {
            return Err(format!("duplicate module `{}`", module.key));
        }
    }
    let mut root_fields = BTreeSet::new();
    for (field, target) in children {
        if !root_fields.insert(field.as_str()) {
            return Err(format!("root: duplicate child field `{field}`"));
        }
        if !by_key.contains_key(target.as_str()) {
            return Err(format!(
                "root child `{field}` names unknown module `{target}`"
            ));
        }
    }
    for module in modules {
        if let ChildModuleKind::Drawn {
            children: mod_children,
            ..
        } = &module.kind
        {
            let mut fields = BTreeSet::new();
            for (field, target) in *mod_children {
                if !fields.insert(field.as_str()) {
                    return Err(format!(
                        "module `{}`: duplicate child field `{field}`",
                        module.key
                    ));
                }
                if !by_key.contains_key(target.as_str()) {
                    return Err(format!(
                        "module `{}` child `{field}` names unknown module `{target}`",
                        module.key
                    ));
                }
            }
        }
    }
    // Check reachability from root and reject cycles (0 = unvisited, 1 = active, 2 = done).
    let mut state: BTreeMap<&'a str, u8> = BTreeMap::new();
    fn visit<'a>(
        key: &'a str,
        by_key: &BTreeMap<&'a str, &'a ChildModule<'a>>,
        state: &mut BTreeMap<&'a str, u8>,
    ) -> Result<(), String> {
        match state.get(key).copied().unwrap_or(0) {
            1 => return Err(format!("cycle in module hierarchy involving `{key}`")),
            2 => return Ok(()),
            _ => {}
        }
        state.insert(key, 1);
        if let Some(module) = by_key.get(key)
            && let ChildModuleKind::Drawn { children, .. } = &module.kind
        {
            for (_, target) in *children {
                visit(target.as_str(), by_key, state)?;
            }
        }
        state.insert(key, 2);
        Ok(())
    }
    for (_, target) in children {
        visit(target.as_str(), &by_key, &mut state)?;
    }
    for key in by_key.keys() {
        if !state.contains_key(key) {
            return Err(format!(
                "module `{key}` is not referenced by any child edge"
            ));
        }
    }
    Ok(by_key)
}

struct DecodedChild<'a> {
    title: &'a str,
    probe_group: String,
    scene: Scene,
    model: model::Model,
    /// The ports that it declares, drawn or not: a port that nothing in the
    /// module connects (`no_connect`) is on no net of its drawing.
    ports: BTreeSet<String>,
    /// Ordered `(group_name, member_port_names)` declared on this child.
    port_groups: Vec<(String, Vec<String>)>,
    edges: BTreeMap<&'a str, &'a str>,
}

struct DecodedUndrawn<'a> {
    title: &'a str,
    reason: &'a str,
    ports: Option<BTreeSet<String>>,
    port_groups: Vec<(String, Vec<String>)>,
}

/// Ordered port groups extracted from a child module's declarations.
fn child_port_groups(declarations: &Declarations) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for declared in &declarations.ports {
        let Some(port) = declared.port.as_option() else {
            continue;
        };
        if port.group.is_empty() {
            continue;
        }
        if let Some((name, members)) = groups.last_mut()
            && name == &port.group
        {
            members.push(port.name.clone());
        } else {
            groups.push((port.group.clone(), vec![port.name.clone()]));
        }
    }
    groups
}

/// Checks that every pin of `part` is declared in `ports`.
fn check_instance_pins(
    owner: &str,
    part: &model::Part,
    target_key: &str,
    ports: &BTreeSet<String>,
) -> Result<(), String> {
    let missing: Vec<&str> = part
        .pins
        .iter()
        .map(|(pin, _)| pin.as_str())
        .filter(|pin| !ports.contains(*pin))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "`{owner}`: the instance `{}` places the child `{}`, but the module \
             `{target_key}` given for it has no port `{}` (its ports are {}): it is \
             not the block that the instance places",
            part.name,
            part.child_field,
            missing.join("`, `"),
            if ports.is_empty() {
                "none".to_owned()
            } else {
                format!(
                    "`{}`",
                    ports
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("`, `")
                )
            },
        ));
    }
    Ok(())
}

/// Resolves a child's ordered port groups against `part`'s wired pins in the
/// parent, keeping duplicate parent nets distinct and leaving open ports empty.
fn instance_port_groups(
    part: &model::Part,
    child_groups: &[(String, Vec<String>)],
) -> Vec<model::PartPortGroup> {
    let pin_map: BTreeMap<&str, &str> = part
        .pins
        .iter()
        .map(|(pin, net)| (pin.as_str(), net.as_str()))
        .collect();
    child_groups
        .iter()
        .map(|(group_name, members)| model::PartPortGroup {
            name: group_name.clone(),
            members: members
                .iter()
                .map(|member| {
                    let net = pin_map
                        .get(member.as_str())
                        .copied()
                        .unwrap_or_default()
                        .to_owned();
                    (member.clone(), net)
                })
                .collect(),
        })
        .collect()
}

/// The drawn children that an instance is linked to, in the order of their
/// first link, which is each one's index among the page's levels, from 1.
#[derive(Default)]
struct Linked<'a> {
    index: BTreeMap<&'a str, usize>,
    keys: Vec<&'a str>,
    /// Those whose own instances are still to link.
    queue: VecDeque<&'a str>,
}

impl<'a> Linked<'a> {
    /// The index of the child `key`, which its first link gives it.
    fn index_of(&mut self, key: &'a str) -> usize {
        if let Some(&index) = self.index.get(key) {
            return index;
        }
        let index = self.keys.len() + 1;
        self.index.insert(key, index);
        self.keys.push(key);
        self.queue.push_back(key);
        index
    }
}

/// Links each instance of `model`, the module `owner`'s, to the child that
/// `edges` gives its field: a drawn one by its index, which the first link
/// to it assigns, or one without a drawing by its reason.
///
/// # Errors
///
/// An instance whose pins the drawn child given for it declares no ports
/// of: it is another block than the one that the instance places, whose
/// levels would show under the instance's name with no net of the parent's.
fn link_parts<'a>(
    owner: &str,
    model: &mut model::Model,
    edges: &BTreeMap<&'a str, &'a str>,
    decoded: &BTreeMap<&'a str, DecodedChild<'a>>,
    undrawn: &BTreeMap<&'a str, DecodedUndrawn<'a>>,
    linked: &mut Linked<'a>,
) -> Result<(), String> {
    for part in &mut model.parts {
        if part.kind != "instance" || part.child_field.is_empty() {
            continue;
        }
        let Some(&target_key) = edges.get(part.child_field.as_str()) else {
            continue;
        };
        if let Some(child) = decoded.get(target_key) {
            check_instance_pins(owner, part, target_key, &child.ports)?;
            let module_index = linked.index_of(target_key);
            part.child = Some(ChildLink::Drawn {
                module_index,
                title: child.title.to_owned(),
            });
            part.port_groups = instance_port_groups(part, &child.port_groups);
        } else if let Some(child) = undrawn.get(target_key) {
            if let Some(ports) = &child.ports {
                check_instance_pins(owner, part, target_key, ports)?;
            }
            part.child = Some(ChildLink::Undrawn {
                title: child.title.to_owned(),
                reason: child.reason.to_owned(),
            });
            part.port_groups = instance_port_groups(part, &child.port_groups);
        }
    }
    Ok(())
}

/// One module of a [`Hierarchy`]: its title, its probe group, its view
/// model, whose instances are linked to the hierarchy's children by their
/// index from 1 ([`model::ChildLink`]), and its drawing for a page.
pub struct HierarchyLevel {
    /// Display title for breadcrumbs, badges and inspector tags.
    pub title: String,
    /// Cross-probing group (`<block>@<pdk>` or `<title>@<pdk>`).
    pub probe_group: String,
    /// The module's view model.
    pub model: model::Model,
    /// Its drawing (`schematic_svg::render_embedded`).
    pub drawing: schematic_svg::EmbeddedSvg,
}

/// A drawn block and each distinct drawn module below it once: the root,
/// and its children in the order of their first link, the `i`th child the
/// module of index `i + 1`, which the instances that place it name.
pub struct Hierarchy {
    /// The block itself.
    pub root: HierarchyLevel,
    /// Each distinct drawn module below it, once.
    pub children: Vec<HierarchyLevel>,
}

impl Hierarchy {
    /// Each level as a page writes it ([`html::shared_levels`]): the root
    /// first, then each child, so that the `i`th child is the level `i + 1`.
    #[must_use]
    pub fn levels(&self) -> Vec<html::Level<'_>> {
        std::iter::once(&self.root)
            .chain(&self.children)
            .map(|level| html::Level {
                model: &level.model,
                title: &level.title,
                probe_group: level.probe_group.clone(),
                svg: &level.drawing.svg,
                view_box: level.drawing.view_box,
            })
            .collect()
    }

    /// The hierarchy without its modules' intents, for a view that shows
    /// none, as one of a scene alone without a panel.
    pub fn drop_intents(&mut self) {
        for level in std::iter::once(&mut self.root).chain(&mut self.children) {
            level.model.intents.clear();
            level.model.groups.clear();
        }
    }
}

/// The hierarchy of `inputs`: each module decoded, read and drawn once, and
/// each instance linked to its child by its parameter field.
///
/// # Errors
///
/// Why a proto doesn't decode, a file doesn't read or isn't the one that its
/// declarations are of, a supplied hierarchy edge or module is invalid, or a
/// scene doesn't draw.
pub fn hierarchy(inputs: &Inputs<'_>) -> Result<Hierarchy, String> {
    let by_key = validate_graph(inputs.children, inputs.modules)?;
    let scene =
        build_decode::decode::<Scene>(inputs.scene).map_err(|error| format!("scene: {error:?}"))?;
    let declarations = build_decode::decode::<Declarations>(inputs.declarations)
        .map_err(|error| format!("declarations: {error:?}"))?;
    let mut root_model = model::model(&scene, &declarations, inputs.text, inputs.file_name)?;
    let root_label = if inputs.heading.title.is_empty() {
        inputs.file_name.to_owned()
    } else {
        inputs.heading.title.clone()
    };
    model::validate_child_fields(&root_model, &root_label, inputs.children)?;

    // Decode and validate every supplied drawn child module once.
    let mut decoded_drawn: BTreeMap<&str, DecodedChild<'_>> = BTreeMap::new();
    let mut undrawn: BTreeMap<&str, DecodedUndrawn<'_>> = BTreeMap::new();
    for (&key, &module) in &by_key {
        match &module.kind {
            ChildModuleKind::Drawn {
                scene: scene_bytes,
                declarations: decl_bytes,
                text,
                file_name,
                probe_group,
                children,
            } => {
                let child_scene = build_decode::decode::<Scene>(scene_bytes)
                    .map_err(|error| format!("module `{key}` scene: {error:?}"))?;
                let child_decl = build_decode::decode::<Declarations>(decl_bytes)
                    .map_err(|error| format!("module `{key}` declarations: {error:?}"))?;
                let child_model = model::model(&child_scene, &child_decl, text, file_name)
                    .map_err(|error| format!("module `{key}`: {error}"))?;
                model::validate_child_fields(&child_model, key, children)?;
                let ports = child_decl
                    .ports
                    .iter()
                    .filter_map(|port| port.port.as_option().map(|port| port.name.clone()))
                    .collect();
                let port_groups = child_port_groups(&child_decl);
                let group = probe_group.map(str::to_owned).unwrap_or_else(|| {
                    view_common::html::probe_group(module.title, &inputs.heading.pdk)
                });
                let edges = children
                    .iter()
                    .map(|(f, t)| (f.as_str(), t.as_str()))
                    .collect();
                decoded_drawn.insert(
                    key,
                    DecodedChild {
                        title: module.title,
                        probe_group: group,
                        scene: child_scene,
                        model: child_model,
                        ports,
                        port_groups,
                        edges,
                    },
                );
            }
            ChildModuleKind::Undrawn {
                reason,
                declarations,
            } => {
                let (ports, port_groups) = match declarations {
                    Some(decl_bytes) => {
                        let child_decl = build_decode::decode::<Declarations>(decl_bytes)
                            .map_err(|error| format!("module `{key}` declarations: {error:?}"))?;
                        let ports = child_decl
                            .ports
                            .iter()
                            .filter_map(|port| port.port.as_option().map(|port| port.name.clone()))
                            .collect();
                        let port_groups = child_port_groups(&child_decl);
                        (Some(ports), port_groups)
                    }
                    None => (None, Vec::new()),
                };
                undrawn.insert(
                    key,
                    DecodedUndrawn {
                        title: module.title,
                        reason,
                        ports,
                        port_groups,
                    },
                );
            }
        }
    }

    // Assign deterministic indices `1..=N` to actively reachable drawn child
    // modules in breadth-first order of placed instances, and link each
    // instance part to its drawn module index or undrawn reason.
    let root_edges: BTreeMap<&str, &str> = inputs
        .children
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let mut linked = Linked::default();

    link_parts(
        &root_label,
        &mut root_model,
        &root_edges,
        &decoded_drawn,
        &undrawn,
        &mut linked,
    )?;

    // Temporarily take each queued child's model out of `decoded_drawn` (via a
    // separate map of linked models) so we can borrow `decoded_drawn` for
    // titles while mutating each child's parts.
    let mut linked_models: BTreeMap<&str, model::Model> = BTreeMap::new();
    while let Some(key) = linked.queue.pop_front() {
        let mut child_model = decoded_drawn[key].model.clone();
        let child_edges = &decoded_drawn[key].edges;
        link_parts(
            key,
            &mut child_model,
            child_edges,
            &decoded_drawn,
            &undrawn,
            &mut linked,
        )?;
        linked_models.insert(key, child_model);
    }

    // The drawing lives inside the view's Shadow Root; scoping its rules to
    // `svg.schematic` keeps its class names from styling the panel's HTML
    // without needing a per-instance `#id`.
    let root_drawing = schematic_svg::render_embedded(&scene, "svg.schematic")
        .map_err(|error| format!("drawing: {error}"))?;
    let root_group = inputs.probe_group.map(str::to_owned).unwrap_or_else(|| {
        view_common::html::probe_group(&inputs.heading.title, &inputs.heading.pdk)
    });

    let mut rendered_children = Vec::with_capacity(linked.keys.len());
    for key in linked.keys {
        let child = &decoded_drawn[key];
        let drawing = schematic_svg::render_embedded(&child.scene, "svg.schematic")
            .map_err(|error| format!("module `{key}` drawing: {error}"))?;
        let model = linked_models
            .remove(key)
            .expect("queued child model was linked");
        rendered_children.push(HierarchyLevel {
            title: child.title.to_owned(),
            probe_group: child.probe_group.clone(),
            model,
            drawing,
        });
    }

    Ok(Hierarchy {
        root: HierarchyLevel {
            title: inputs.heading.title.clone(),
            probe_group: root_group,
            model: root_model,
            drawing: root_drawing,
        },
        children: rendered_children,
    })
}

/// The view's HTML: a whole page, or the fragment alone.
///
/// # Errors
///
/// Why a proto doesn't decode, the file doesn't read or isn't the one that
/// the declarations are of, a supplied hierarchy edge or module is invalid,
/// or a scene doesn't draw.
pub fn render(
    inputs: &Inputs<'_>,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    let found = hierarchy(inputs)?;
    let by_key = validate_graph(inputs.children, inputs.modules)?;
    let root_edges: BTreeMap<&str, &str> = inputs
        .children
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let height = options.height.unwrap_or(html::DEFAULT_HEIGHT);
    let id = options.id.clone().unwrap_or_else(|| {
        let height_bytes = height.to_le_bytes();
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
        if !inputs.children.is_empty() || !inputs.modules.is_empty() {
            for (field, target) in &root_edges {
                parts.push(b"edge");
                parts.push(field.as_bytes());
                parts.push(target.as_bytes());
            }
            for (&key, &module) in &by_key {
                parts.push(b"module");
                parts.push(key.as_bytes());
                parts.push(module.title.as_bytes());
                match &module.kind {
                    ChildModuleKind::Drawn {
                        scene: s,
                        declarations: d,
                        text: t,
                        file_name: name,
                        probe_group: pg,
                        ..
                    } => {
                        parts.push(b"drawn");
                        parts.push(s);
                        parts.push(d);
                        parts.push(t.as_bytes());
                        // The file's name, which the inspector's places
                        // say, so that two views that differ in it alone
                        // differ in their ids.
                        parts.push(name.as_bytes());
                        if let Some(group) = pg {
                            parts.push(group.as_bytes());
                        }
                        // Its edges by field, not as given: their order
                        // changes nothing of the view.
                        let edges: BTreeMap<&str, &str> = module_children(&module.kind)
                            .iter()
                            .map(|(f, t)| (f.as_str(), t.as_str()))
                            .collect();
                        for (f, target) in &edges {
                            parts.push(f.as_bytes());
                            parts.push(target.as_bytes());
                        }
                    }
                    ChildModuleKind::Undrawn {
                        reason,
                        declarations,
                    } => {
                        parts.push(b"undrawn");
                        parts.push(reason.as_bytes());
                        if let Some(d) = declarations {
                            parts.push(d);
                        }
                    }
                }
            }
        }
        let digest = html::digest(&parts);
        html::default_id(&inputs.heading.title, &digest)
    });

    let root_level = html::Level {
        model: &found.root.model,
        title: &inputs.heading.title,
        probe_group: found.root.probe_group.clone(),
        svg: &found.root.drawing.svg,
        view_box: found.root.drawing.view_box,
    };
    let child_levels: Vec<html::Level<'_>> = found
        .children
        .iter()
        .map(|child| html::Level {
            model: &child.model,
            title: &child.title,
            probe_group: child.probe_group.clone(),
            svg: &child.drawing.svg,
            view_box: child.drawing.view_box,
        })
        .collect();
    let view = html::fragment_with_levels(
        &root_level,
        &child_levels,
        &inputs.heading,
        &id,
        height,
        options.height.is_some(),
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
    Ok(html::page(&title, &view, options.height.is_none()))
}

/// The edges to deeper modules of a drawn module, none of an undrawn one.
fn module_children<'a>(kind: &ChildModuleKind<'a>) -> &'a [(String, String)] {
    match kind {
        ChildModuleKind::Drawn { children, .. } => children,
        ChildModuleKind::Undrawn { .. } => &[],
    }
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
    use std::path::PathBuf;

    use buffa::{Message, MessageField};
    use circuit_rust_proto::ledare::Port;
    use declarations_rust_proto::ledare::procedural::{
        self as procedural, Declarations, Part as DeclPart,
    };
    use scene_rust_proto::ledare::schematic::{
        NamedSymbol, PortDirection, ResolvedPin, Scene, SceneFlag, ScenePart,
    };
    use symbol_rust_proto::ledare::schematic::{GridBox, GridPoint, Symbol};

    use super::{ChildModule, ChildModuleKind, Inputs, ModuleArg, ModuleArgKind, parse, render};
    use crate::html::{Heading, Options};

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
        assert_eq!(parsed.options.height, Some(300));
        assert_eq!(parsed.pdk, "sky130A");
        assert_eq!(parsed.probe_group.as_deref(), Some("//a:ota@sky130A"));
        assert!(parsed.children.is_empty());
        assert!(parsed.modules.is_empty());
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

    #[test]
    fn hierarchy_arguments_parse_unambiguously_with_labels_containing_equals() {
        let parsed = parse(
            [
                "--scene=top.scene",
                "--declarations=top.decl",
                "--schematic=top.schi",
                "--output=out.html",
                "--child=first=//blocks/inv:inv=v1",
                "--child=second=//blocks/scr:scr",
                "--module=//blocks/inv:inv=v1",
                "--module-title=inv_v1",
                "--module-scene=inv.scene",
                "--module-declarations=inv.decl",
                "--module-schematic=inv.schi",
                "--module-probe-group=//blocks/inv:inv=v1@sky130A",
                "--module-child=sub=//blocks/leaf:leaf",
                "--module=//blocks/scr:scr",
                "--module-title=scr",
                "--module-reason=Cannot open: script (scr.schi.star), a=b.",
                "--module=//blocks/leaf:leaf",
                "--module-scene=leaf.scene",
                "--module-declarations=leaf.decl",
                "--module-schematic=leaf.schi",
            ]
            .map(String::from),
        )
        .unwrap();
        assert_eq!(
            parsed.children,
            vec![
                ("first".to_owned(), "//blocks/inv:inv=v1".to_owned()),
                ("second".to_owned(), "//blocks/scr:scr".to_owned()),
            ]
        );
        assert_eq!(
            parsed.modules,
            vec![
                ModuleArg {
                    key: "//blocks/inv:inv=v1".to_owned(),
                    title: Some("inv_v1".to_owned()),
                    kind: ModuleArgKind::Drawn {
                        scene: PathBuf::from("inv.scene"),
                        declarations: PathBuf::from("inv.decl"),
                        schematic: PathBuf::from("inv.schi"),
                        probe_group: Some("//blocks/inv:inv=v1@sky130A".to_owned()),
                        children: vec![("sub".to_owned(), "//blocks/leaf:leaf".to_owned())],
                    },
                },
                ModuleArg {
                    key: "//blocks/scr:scr".to_owned(),
                    title: Some("scr".to_owned()),
                    kind: ModuleArgKind::Undrawn {
                        reason: "Cannot open: script (scr.schi.star), a=b.".to_owned(),
                        declarations: None,
                    },
                },
                ModuleArg {
                    key: "//blocks/leaf:leaf".to_owned(),
                    title: None,
                    kind: ModuleArgKind::Drawn {
                        scene: PathBuf::from("leaf.scene"),
                        declarations: PathBuf::from("leaf.decl"),
                        schematic: PathBuf::from("leaf.schi"),
                        probe_group: None,
                        children: vec![],
                    },
                },
            ]
        );
    }

    #[test]
    fn hierarchy_flags_read_alone_what_another_program_gives() {
        let mut flags = super::HierarchyFlags::default();
        for argument in [
            "--child=first=//p:leaf",
            "--module=//p:leaf",
            "--module-scene=l.scene",
            "--module-declarations=l.decl",
            "--module-schematic=leaf.schi",
        ] {
            assert!(flags.take(argument).unwrap(), "{argument}");
        }
        // A flag of the program's own is no hierarchy's.
        assert!(!flags.take("--block-scene=b.scene").unwrap());
        assert!(!flags.take("--module-colour=red").unwrap());
        let (children, modules) = flags.finish().unwrap();
        assert_eq!(children, vec![("first".to_owned(), "//p:leaf".to_owned())]);
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].key, "//p:leaf");
        let mut lone = super::HierarchyFlags::default();
        assert!(lone.take("--module-scene=s").is_err());
    }

    #[test]
    fn hierarchy_arguments_reject_malformed_and_conflicting_flags() {
        let base = || {
            vec![
                "--scene=s.binpb",
                "--declarations=d.binpb",
                "--schematic=b.schi",
                "--output=o.html",
            ]
        };
        let cases: &[(&[&str], &str)] = &[
            (&["--child=no_equals"], "expected <field>=<module-key>"),
            (&["--child==//a:b"], "must be non-empty"),
            (&["--child=f="], "must be non-empty"),
            (
                &["--child=f=//a:b", "--child=f=//a:c"],
                "duplicate child field `f`",
            ),
            (&["--module="], "must be non-empty"),
            (&["--module-scene=x"], "must follow --module=<key>"),
            (&["--module-reason=why"], "must follow --module=<key>"),
            (&["--module-child=f=//a:b"], "must follow --module=<key>"),
            (
                &[
                    "--module=//a:b",
                    "--module-scene=s",
                    "--module-declarations=d",
                ],
                "missing --module-schematic",
            ),
            (
                &[
                    "--module=//a:b",
                    "--module-reason=script",
                    "--module-scene=s",
                ],
                "cannot be combined",
            ),
            (
                &[
                    "--module=//a:b",
                    "--module-reason=script",
                    "--module-child=f=//a:c",
                ],
                "cannot be combined",
            ),
            (
                &["--module=//a:b", "--module-reason="],
                "--module-reason must be non-empty",
            ),
            (
                &[
                    "--module=//a:b",
                    "--module-reason=one",
                    "--module=//a:b",
                    "--module-reason=two",
                ],
                "duplicate module",
            ),
            (
                &[
                    "--module=//a:b",
                    "--module-scene=s1",
                    "--module-scene=s2",
                    "--module-declarations=d",
                    "--module-schematic=x.schi",
                ],
                "duplicate --module-scene",
            ),
            (
                &[
                    "--module=//a:b",
                    "--module-scene=s",
                    "--module-declarations=d",
                    "--module-schematic=x.schi",
                    "--module-child=f=//a:c",
                    "--module-child=f=//a:d",
                ],
                "duplicate --module-child field `f`",
            ),
        ];
        for (extra, expected) in cases {
            let mut argv = base();
            argv.extend_from_slice(extra);
            let err = parse(argv.into_iter().map(String::from)).unwrap_err();
            assert!(
                err.contains(expected),
                "args {extra:?}: expected `{expected}` in `{err}`"
            );
        }
    }

    /// The declared ports `names`, as a module's declarations hold them.
    fn declared_ports(names: &[&str]) -> Vec<procedural::DeclaredPort> {
        names
            .iter()
            .map(|name| procedural::DeclaredPort {
                port: MessageField::some(Port {
                    name: (*name).into(),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect()
    }

    fn minimal_symbol(id: &str) -> NamedSymbol {
        NamedSymbol {
            id: id.into(),
            symbol: MessageField::some(Symbol {
                r#box: MessageField::some(GridBox {
                    min_x: -2,
                    min_y: -2,
                    max_x: 2,
                    max_y: 2,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn minimal_leaf(module: &str, dev: &str) -> (Vec<u8>, Vec<u8>, String) {
        let scene = Scene {
            module: module.into(),
            symbols: vec![minimal_symbol("dev"), minimal_symbol("flag")],
            parts: vec![ScenePart {
                name: dev.into(),
                kind: "nmos".into(),
                symbol_id: "dev".into(),
                device_class: "core".into(),
                at: MessageField::some(GridPoint {
                    x: 4,
                    y: 4,
                    ..Default::default()
                }),
                r#box: MessageField::some(GridBox {
                    min_x: 2,
                    min_y: 2,
                    max_x: 5,
                    max_y: 6,
                    ..Default::default()
                }),
                pins: vec![
                    ResolvedPin {
                        name: "g".into(),
                        net: "a".into(),
                        at: MessageField::some(GridPoint::default()),
                        ..Default::default()
                    },
                    ResolvedPin {
                        name: "d".into(),
                        net: "y".into(),
                        at: MessageField::some(GridPoint::default()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            flags: vec![
                SceneFlag {
                    port: "a".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::INPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
                SceneFlag {
                    port: "y".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::OUTPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let decl = Declarations {
            module: module.into(),
            ports: declared_ports(&["a", "y"]),
            ..Default::default()
        };
        let text = "schematic(ports = [inp(\"a\"), out(\"y\")], parts = {})\n".to_owned();
        (scene.encode_to_vec(), decl.encode_to_vec(), text)
    }

    type TestInstance<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)]);

    fn parent_with_instances(
        module: &str,
        instances: &[TestInstance<'_>],
    ) -> (Vec<u8>, Vec<u8>, String) {
        let scene = Scene {
            module: module.into(),
            symbols: vec![minimal_symbol("blk"), minimal_symbol("flag")],
            parts: instances
                .iter()
                .enumerate()
                .map(|(i, (name, child_mod, _, pins))| ScenePart {
                    name: (*name).into(),
                    kind: "instance".into(),
                    symbol_id: "blk".into(),
                    child_module: (*child_mod).into(),
                    at: MessageField::some(GridPoint {
                        x: (i as i32) * 10 + 3,
                        y: 2,
                        ..Default::default()
                    }),
                    r#box: MessageField::some(GridBox {
                        min_x: (i as i32) * 10,
                        min_y: 0,
                        max_x: (i as i32) * 10 + 6,
                        max_y: 4,
                        ..Default::default()
                    }),
                    pins: pins
                        .iter()
                        .map(|(pin, net)| ResolvedPin {
                            name: (*pin).into(),
                            net: (*net).into(),
                            at: MessageField::some(GridPoint::default()),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            flags: vec![
                SceneFlag {
                    port: "a".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::INPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
                SceneFlag {
                    port: "y".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::OUTPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let decl = Declarations {
            module: module.into(),
            ports: declared_ports(&["a", "y"]),
            parts: instances
                .iter()
                .map(|(name, _, field, _)| DeclPart {
                    name: (*name).into(),
                    part: Some(procedural::part::Part::Instance(Box::new(
                        procedural::Instance {
                            child: (*field).into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let text = "schematic(ports = [inp(\"a\"), out(\"y\")], parts = {})\n".to_owned();
        (scene.encode_to_vec(), decl.encode_to_vec(), text)
    }

    #[test]
    fn render_joins_instances_by_field_deduplicates_shared_modules_and_supports_partial_supply() {
        // Two instances with the same display module name ("inverter") joined
        // by distinct fields ("first" and "second") to distinct child targets,
        // plus a third instance whose child is intentionally unsupplied.
        let (buf_s, buf_d, buf_t) = parent_with_instances(
            "buffer",
            &[
                ("X1", "inverter", "first", &[("a", "a"), ("y", "mid")]),
                ("X2", "inverter", "second", &[("a", "mid"), ("y", "y")]),
                ("X3", "extra", "extra", &[("a", "y"), ("y", "y")]),
            ],
        );
        let (inv1_s, inv1_d, inv1_t) = minimal_leaf("inverter", "M1");
        let (inv2_s, inv2_d, inv2_t) = minimal_leaf("inverter", "M2");

        // No hierarchy arguments: works identically to a leaf, no crumbs or Open.
        let bare = render(
            &Inputs {
                scene: &buf_s,
                declarations: &buf_d,
                text: &buf_t,
                file_name: "buffer.schi",
                heading: Heading {
                    title: "buffer".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: Some("//blocks/buffer:buffer@sky130A"),
                children: &[],
                modules: &[],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert!(!bare.contains("class=\"crumbs\""));
        assert!(!bare.contains("class=\"open-btn\""));
        assert!(!bare.contains("class=\"level-tpl\""));

        // Supply first -> inv1, second -> inv2, leave extra unsupplied.
        let children = vec![
            ("first".to_owned(), "//blocks/inv:inv".to_owned()),
            ("second".to_owned(), "//blocks/buf:inv_x3".to_owned()),
        ];
        let modules = vec![
            ChildModule {
                key: "//blocks/inv:inv",
                title: "inv",
                kind: ChildModuleKind::Drawn {
                    scene: &inv1_s,
                    declarations: &inv1_d,
                    text: &inv1_t,
                    file_name: "inv.schi",
                    probe_group: Some("//blocks/inv:inv@sky130A"),
                    children: &[],
                },
            },
            ChildModule {
                key: "//blocks/buf:inv_x3",
                title: "inv_x3",
                kind: ChildModuleKind::Drawn {
                    scene: &inv2_s,
                    declarations: &inv2_d,
                    text: &inv2_t,
                    file_name: "inv.schi",
                    probe_group: Some("//blocks/buf:inv_x3@sky130A"),
                    children: &[],
                },
            },
        ];
        let hier = render(
            &Inputs {
                scene: &buf_s,
                declarations: &buf_d,
                text: &buf_t,
                file_name: "buffer.schi",
                heading: Heading {
                    title: "buffer".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: Some("//blocks/buffer:buffer@sky130A"),
                children: &children,
                modules: &modules,
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert!(hier.contains(r#"<nav class="crumbs" aria-label="Hierarchy" hidden>"#));
        assert!(hier.contains(r#"data-open="X1""#));
        assert!(hier.contains(r#"data-open="X2""#));
        assert!(
            !hier.contains(r#"data-open="X3""#),
            "unsupplied X3 has no Open"
        );
        assert!(hier.contains(r#"<template class="level-tpl" data-module="1">"#));
        assert!(hier.contains(r#"<template class="level-tpl" data-module="2">"#));
        assert!(hier.contains(r#""probeGroup":"//blocks/inv:inv@sky130A""#));
        assert!(hier.contains(r#""probeGroup":"//blocks/buf:inv_x3@sky130A""#));
        assert!(hier.contains(r#"<span class="tag">inv_x3</span>"#));

        // Shared child module under two fields is embedded once.
        let shared_children = vec![
            ("first".to_owned(), "//blocks/inv:inv".to_owned()),
            ("second".to_owned(), "//blocks/inv:inv".to_owned()),
        ];
        let shared = render(
            &Inputs {
                scene: &buf_s,
                declarations: &buf_d,
                text: &buf_t,
                file_name: "buffer.schi",
                heading: Heading {
                    title: "buffer".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &shared_children,
                modules: &modules[..1],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert_eq!(shared.matches(r#"<template class="level-tpl""#).count(), 1);
        assert!(shared.contains(r#"data-open="X1""#));
        assert!(shared.contains(r#"data-open="X2""#));
    }

    #[test]
    fn default_id_ignores_the_order_of_edges_and_holds_each_file_name() {
        let (top_s, top_d, top_t) =
            parent_with_instances("top", &[("U1", "mid", "mid", &[("a", "a"), ("y", "y")])]);
        let (mid_s, mid_d, mid_t) = parent_with_instances(
            "mid",
            &[
                ("X1", "leaf", "first", &[("a", "a"), ("y", "n")]),
                ("X2", "leaf", "second", &[("a", "n"), ("y", "y")]),
            ],
        );
        let (leaf_s, leaf_d, leaf_t) = minimal_leaf("leaf", "M1");
        let children = vec![("mid".to_owned(), "//p:mid".to_owned())];
        let forward = vec![
            ("first".to_owned(), "//p:leaf".to_owned()),
            ("second".to_owned(), "//p:leaf".to_owned()),
        ];
        let backward: Vec<(String, String)> = forward.iter().rev().cloned().collect();
        let view = |edges: &[(String, String)], leaf_file: &str| {
            let modules = vec![
                ChildModule {
                    key: "//p:mid",
                    title: "mid",
                    kind: ChildModuleKind::Drawn {
                        scene: &mid_s,
                        declarations: &mid_d,
                        text: &mid_t,
                        file_name: "mid.schi",
                        probe_group: None,
                        children: edges,
                    },
                },
                ChildModule {
                    key: "//p:leaf",
                    title: "leaf",
                    kind: ChildModuleKind::Drawn {
                        scene: &leaf_s,
                        declarations: &leaf_d,
                        text: &leaf_t,
                        file_name: leaf_file,
                        probe_group: None,
                        children: &[],
                    },
                },
            ];
            render(
                &Inputs {
                    scene: &top_s,
                    declarations: &top_d,
                    text: &top_t,
                    file_name: "top.schi",
                    heading: Heading {
                        title: "top".into(),
                        pdk: "sky130A".into(),
                    },
                    probe_group: None,
                    children: &children,
                    modules: &modules,
                },
                true,
                &Options::default(),
            )
            .unwrap()
        };
        // The root's id is the first that the fragment writes.
        let id_of = |html: &str| {
            let start = html.find("id=\"schematic-view-top-").unwrap() + 4;
            html[start..start + html[start..].find('"').unwrap()].to_owned()
        };
        let given = view(&forward, "leaf.schi");
        // The view is the same, whole, whichever edge comes first.
        assert_eq!(given, view(&backward, "leaf.schi"));
        // A file of another name is named in the inspector's places, so the
        // view is another and so is its id.
        let renamed = view(&forward, "other.schi");
        assert!(renamed.contains("other.schi"));
        assert_ne!(id_of(&given), id_of(&renamed));
    }

    #[test]
    fn render_rejects_wrong_hierarchy_supplies_with_clear_errors() {
        let (buf_s, buf_d, buf_t) = parent_with_instances(
            "buffer",
            &[("X1", "inverter", "first", &[("a", "a"), ("y", "y")])],
        );
        let (inv_s, inv_d, inv_t) = minimal_leaf("inverter", "M1");
        let run = |children: &[(String, String)], modules: &[ChildModule<'_>]| {
            render(
                &Inputs {
                    scene: &buf_s,
                    declarations: &buf_d,
                    text: &buf_t,
                    file_name: "buffer.schi",
                    heading: Heading {
                        title: "buffer".into(),
                        pdk: "sky130A".into(),
                    },
                    probe_group: None,
                    children,
                    modules,
                },
                true,
                &Options::default(),
            )
        };

        // Edge naming a module that wasn't given.
        let err = run(&[("first".into(), "//missing:inv".into())], &[]).unwrap_err();
        assert!(err.contains("//missing:inv"), "{err}");

        // Edge naming a field that no instance of the parent places.
        let inv_mod = ChildModule {
            key: "//pkg:inv",
            title: "inv",
            kind: ChildModuleKind::Drawn {
                scene: &inv_s,
                declarations: &inv_d,
                text: &inv_t,
                file_name: "inv.schi",
                probe_group: None,
                children: &[],
            },
        };
        let err = run(&[("bogus".into(), "//pkg:inv".into())], &[inv_mod]).unwrap_err();
        assert!(err.contains("bogus") && err.contains("buffer"), "{err}");

        // Unreferenced supplied module.
        let stray = ChildModule {
            key: "//pkg:stray",
            title: "stray",
            kind: ChildModuleKind::Undrawn {
                reason: "script",
                declarations: None,
            },
        };
        let err = run(&[], &[stray]).unwrap_err();
        assert!(err.contains("//pkg:stray"), "{err}");

        // Cycle in child edges.
        let cyc_edges = vec![("first".to_owned(), "//pkg:cyc".to_owned())];
        let cyc = ChildModule {
            key: "//pkg:cyc",
            title: "cyc",
            kind: ChildModuleKind::Drawn {
                scene: &buf_s,
                declarations: &buf_d,
                text: &buf_t,
                file_name: "cyc.schi",
                probe_group: None,
                children: &cyc_edges,
            },
        };
        let err = run(&cyc_edges, &[cyc]).unwrap_err();
        assert!(err.contains("cycle") && err.contains("//pkg:cyc"), "{err}");

        // A module given for a field whose instance it is not the block of:
        // the instance's ports are `vin` and `vout`, the module's ports `a`
        // and `y`.
        let (other_s, other_d, other_t) = parent_with_instances(
            "other",
            &[("X1", "inverter", "first", &[("vin", "a"), ("vout", "y")])],
        );
        let wrong = ChildModule {
            key: "//pkg:inv",
            title: "inv",
            kind: ChildModuleKind::Drawn {
                scene: &inv_s,
                declarations: &inv_d,
                text: &inv_t,
                file_name: "inv.schi",
                probe_group: None,
                children: &[],
            },
        };
        let err = render(
            &Inputs {
                scene: &other_s,
                declarations: &other_d,
                text: &other_t,
                file_name: "other.schi",
                heading: Heading {
                    title: "other".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &[("first".into(), "//pkg:inv".into())],
                modules: &[wrong],
            },
            true,
            &Options::default(),
        )
        .unwrap_err();
        for word in [
            "other",
            "X1",
            "first",
            "//pkg:inv",
            "vin",
            "vout",
            "`a`, `y`",
        ] {
            assert!(err.contains(word), "{word}: {err}");
        }

        // The right block, one of whose ports nothing in it connects, so
        // that its drawing shows no net of it: the instance's port of that
        // port is a port that the block declares, and the view is written.
        let mut undrawn = Declarations::decode_from_slice(&inv_d).unwrap();
        undrawn.ports.extend(declared_ports(&["nc"]));
        let undrawn = undrawn.encode_to_vec();
        let (pad_s, pad_d, pad_t) = parent_with_instances(
            "pad",
            &[(
                "X1",
                "inverter",
                "first",
                &[("a", "a"), ("y", "y"), ("nc", "y")],
            )],
        );
        let quiet = ChildModule {
            key: "//pkg:inv",
            title: "inv",
            kind: ChildModuleKind::Drawn {
                scene: &inv_s,
                declarations: &undrawn,
                text: &inv_t,
                file_name: "inv.schi",
                probe_group: None,
                children: &[],
            },
        };
        let html = render(
            &Inputs {
                scene: &pad_s,
                declarations: &pad_d,
                text: &pad_t,
                file_name: "pad.schi",
                heading: Heading {
                    title: "pad".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &[("first".into(), "//pkg:inv".into())],
                modules: &[quiet],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert!(html.contains(r#"data-open="X1""#));
    }

    #[test]
    fn undrawn_module_accepts_declarations_and_populates_instance_port_groups() {
        let parsed = parse(
            [
                "--scene=top.scene",
                "--declarations=top.decl",
                "--schematic=top.schi",
                "--output=out.html",
                "--child=dac=//blocks/cdac:cdac",
                "--module=//blocks/cdac:cdac",
                "--module-title=cdac",
                "--module-reason=Cannot open: script.",
                "--module-declarations=cdac.decl",
            ]
            .map(String::from),
        )
        .unwrap();
        assert_eq!(
            parsed.modules[0].kind,
            ModuleArgKind::Undrawn {
                reason: "Cannot open: script.".to_owned(),
                declarations: Some(PathBuf::from("cdac.decl")),
            }
        );

        let (top_s, top_d, top_t) = parent_with_instances(
            "top",
            &[(
                "XP",
                "cdac",
                "dac",
                &[("b0", "bus"), ("b1", "bus"), ("bd", "")],
            )],
        );
        let child_decl = Declarations {
            module: "cdac".into(),
            ports: vec![
                procedural::DeclaredPort {
                    port: MessageField::some(Port {
                        name: "b0".into(),
                        group: "bottom_plates".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                procedural::DeclaredPort {
                    port: MessageField::some(Port {
                        name: "b1".into(),
                        group: "bottom_plates".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                procedural::DeclaredPort {
                    port: MessageField::some(Port {
                        name: "bd".into(),
                        group: "bottom_plates".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
        .encode_to_vec();
        let children = vec![("dac".to_owned(), "//blocks/cdac:cdac".to_owned())];
        let with_decl = render(
            &Inputs {
                scene: &top_s,
                declarations: &top_d,
                text: &top_t,
                file_name: "top.schi",
                heading: Heading {
                    title: "top".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &children,
                modules: &[ChildModule {
                    key: "//blocks/cdac:cdac",
                    title: "cdac",
                    kind: ChildModuleKind::Undrawn {
                        reason: "Cannot open: script.",
                        declarations: Some(&child_decl),
                    },
                }],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert!(with_decl.contains("bottom_plates (3)"));
        assert!(with_decl.contains(r#"<span class="pin-name">b0→</span><button class="jump" type="button" data-net="bus">bus</button>"#));
        assert!(with_decl.contains(r#"<span class="pin-name">b1→</span><button class="jump" type="button" data-net="bus">bus</button>"#));
        assert!(
            with_decl
                .contains(r#"<span class="pin-name">bd→</span><span class="pin-open">open</span>"#)
        );

        let without_decl = render(
            &Inputs {
                scene: &top_s,
                declarations: &top_d,
                text: &top_t,
                file_name: "top.schi",
                heading: Heading {
                    title: "top".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &children,
                modules: &[ChildModule {
                    key: "//blocks/cdac:cdac",
                    title: "cdac",
                    kind: ChildModuleKind::Undrawn {
                        reason: "Cannot open: script.",
                        declarations: None,
                    },
                }],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        assert!(!without_decl.contains("bottom_plates"));
        let id_of = |html: &str| {
            let start = html.find("id=\"schematic-view-top-").unwrap() + 4;
            html[start..start + html[start..].find('"').unwrap()].to_owned()
        };
        assert_ne!(id_of(&with_decl), id_of(&without_decl));

        // Mismatched undrawn declarations are rejected just like drawn ones.
        let wrong_decl = Declarations {
            module: "other".into(),
            ports: declared_ports(&["only_x"]),
            ..Default::default()
        }
        .encode_to_vec();
        let err = render(
            &Inputs {
                scene: &top_s,
                declarations: &top_d,
                text: &top_t,
                file_name: "top.schi",
                heading: Heading {
                    title: "top".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &children,
                modules: &[ChildModule {
                    key: "//blocks/cdac:cdac",
                    title: "cdac",
                    kind: ChildModuleKind::Undrawn {
                        reason: "Cannot open: script.",
                        declarations: Some(&wrong_decl),
                    },
                }],
            },
            true,
            &Options::default(),
        )
        .unwrap_err();
        assert!(err.contains("XP") && err.contains("only_x"), "{err}");
    }

    #[test]
    fn drawn_child_port_groups_appear_in_parent_part_inspector() {
        let (top_s, top_d, top_t) = parent_with_instances(
            "top",
            &[(
                "XP",
                "leaf_grp",
                "dac",
                &[("b0", "bus"), ("b1", "bus"), ("bd", "")],
            )],
        );
        let child_scene = Scene {
            module: "leaf_grp".into(),
            symbols: vec![minimal_symbol("flag")],
            flags: vec![
                SceneFlag {
                    port: "b0".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::INPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
                SceneFlag {
                    port: "b1".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::INPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
                SceneFlag {
                    port: "bd".into(),
                    symbol_id: "flag".into(),
                    direction: PortDirection::INPUT.into(),
                    at: MessageField::some(GridPoint::default()),
                    r#box: MessageField::some(GridBox::default()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
        .encode_to_vec();
        let child_decl = Declarations {
            module: "leaf_grp".into(),
            ports: ["b0", "b1", "bd"]
                .into_iter()
                .map(|name| procedural::DeclaredPort {
                    port: MessageField::some(Port {
                        name: name.into(),
                        group: "bottom_plates".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
            port_groups: vec![procedural::DeclaredPortGroup {
                name: "bottom_plates".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec();
        let child_text = "schematic(ports = [port_group(\"bottom_plates\", [inp(\"b0\"), inp(\"b1\"), inp(\"bd\")])], parts = {})\n";
        let children = vec![("dac".to_owned(), "//blocks/leaf_grp:leaf_grp".to_owned())];

        let html = render(
            &Inputs {
                scene: &top_s,
                declarations: &top_d,
                text: &top_t,
                file_name: "top.schi",
                heading: Heading {
                    title: "top".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: None,
                children: &children,
                modules: &[ChildModule {
                    key: "//blocks/leaf_grp:leaf_grp",
                    title: "leaf_grp",
                    kind: ChildModuleKind::Drawn {
                        scene: &child_scene,
                        declarations: &child_decl,
                        text: child_text,
                        file_name: "leaf_grp.schi",
                        probe_group: None,
                        children: &[],
                    },
                }],
            },
            true,
            &Options::default(),
        )
        .unwrap();
        // Parent part inspector lists the drawn child's port group with distinct tied pins and open port.
        assert!(html.contains("bottom_plates (3)"), "{html}");
        assert!(
            html.contains(
                r#"<span class="pin-name">b0→</span><button class="jump" type="button" data-net="bus">bus</button>"#
            ),
            "{html}"
        );
        assert!(
            html.contains(
                r#"<span class="pin-name">b1→</span><button class="jump" type="button" data-net="bus">bus</button>"#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="pin-name">bd→</span><span class="pin-open">open</span>"#),
            "{html}"
        );
        // The drawn child remains descendable (`Open` button present).
        assert!(html.contains("Open"), "{html}");
    }
}
