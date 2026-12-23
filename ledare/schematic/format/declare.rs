// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A variant's declarations (proposals/done/schematic_format.md, "The front end";
//! proposals/done/schematic_geometry.md): the file read and typed, evaluated in the
//! variant, its connectivity (and optionally its full scene and block symbol)
//! resolved through `schematic_geometry`, its intents checked, and the
//! declarations written, the `Declarations` that a script's host writes, so
//! that the same finish makes the circuit ("The same circuit"):
//!
//! - the module's name, the file's without `.schi`;
//! - the ports and the intents that exist in the file's order;
//! - the parts that exist sorted by name, as Python sorts strings, each
//!   connection on its resolved net;
//! - each size the integers that the Python gives the PDK's class, each
//!   preset that a `preset_match`'s level chose, and each ratio as given;
//! - each port, part and intent with the place of its entry, so that the
//!   finish's errors, as a size off the PDK's grid, stand there.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage};
use circuit_rust_proto::ledare::{Package, Port as CircuitPort};
use declarations_rust_proto::ledare::procedural as proto;
use formulas::{Diagnostic, Span};
use schematic_geometry::scene_proto::Scene;
use schematic_geometry::symbol_proto::Symbol;
use schematic_words::{Name, Net};

use crate::document::*;
use crate::geometry;
use crate::module::{Connections, line_and_column};
use crate::read::read;
use crate::schema::Schema;
use crate::variant::{self, Chosen, Present, Variant};

/// What a file is declared with: its name and text, the variant's
/// parameters and its schema, the ports and top module name of the child of
/// each field that the block's BUILD names, and optional child symbols for
/// scene resolution.
pub struct Inputs {
    name: String,
    module: String,
    text: String,
    schema: Schema,
    parameters: DynamicMessage,
    children: BTreeMap<String, Arc<Vec<CircuitPort>>>,
    child_modules: BTreeMap<String, String>,
    child_symbols: BTreeMap<String, Symbol>,
}

/// A variant's declarations together with its resolved schematic picture
/// ([`Scene`]) and the block's own [`Symbol`].
#[derive(Debug)]
pub struct DeclaredScene {
    /// The variant's circuit declarations (`ledare.procedural.Declarations`).
    pub declarations: proto::Declarations,
    /// The resolved schematic picture (`ledare.schematic.Scene`).
    pub scene: Scene,
    /// The block's own symbol (`ledare.schematic.Symbol`), built from its
    /// `symbol = ...` declaration or `schematic_geometry::default_box`.
    pub symbol: Symbol,
}

/// Whether `name` is a module's name: a letter, then letters, digits and
/// `_` (decisions/schematics.md, "Module names start with a letter").
fn is_module_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Inputs {
    /// The inputs of the file `text`, which `name` names, the path that its
    /// places and errors give (`blocks/ota/ota.schi`), whose file's name
    /// without `.schi` names the module; `parameters`, the variant's
    /// parameters, decoded by the descriptor set of the block's protos, which
    /// types the file; and `children`, each child's circuit from its
    /// schematic by its field. Fails where `name`'s stem is no module's
    /// name, or a child's package lacks its top module, as the scripts'
    /// host does.
    pub fn new(
        name: &str,
        text: String,
        parameters: DynamicMessage,
        children: &BTreeMap<String, Package>,
    ) -> Result<Inputs, String> {
        let file = name.rsplit('/').next().unwrap_or(name);
        let Some(module) = file.strip_suffix(".schi") else {
            return Err(format!("{name}: a drawn schematic's name ends in `.schi`"));
        };
        if !is_module_name(module) {
            return Err(format!(
                "{name}: `{module}` is no module's name: a letter, then letters, digits and `_`"
            ));
        }
        let message = parameters.message_descriptor().full_name().to_string();
        let schema = Schema::new(parameters.pool().clone(), &message).map_err(|diagnostics| {
            let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
            messages.join("; ")
        })?;
        let mut child_ports = BTreeMap::new();
        let mut child_modules = BTreeMap::new();
        for (field, package) in children {
            let top = package
                .modules
                .iter()
                .find(|module| module.name == package.top)
                .ok_or_else(|| {
                    format!(
                        "the child `{field}`'s package has no module {:?}, its top",
                        package.top
                    )
                })?;
            child_ports.insert(field.clone(), Arc::new(top.ports.clone()));
            child_modules.insert(field.clone(), package.top.clone());
        }
        Ok(Inputs {
            name: name.to_string(),
            module: module.to_string(),
            text,
            schema,
            parameters,
            children: child_ports,
            child_modules,
            child_symbols: BTreeMap::new(),
        })
    }

    /// Attaches decoded child symbols (keyed by child field name) for full
    /// scene resolution and `schi_places`. Any child omitted here falls back
    /// to `schematic_geometry::default_box` from its ports.
    pub fn with_child_symbols(mut self, child_symbols: BTreeMap<String, Symbol>) -> Self {
        self.child_symbols = child_symbols;
        self
    }

    /// The path that the file's places and errors give.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The module's name (the file's stem without `.schi`).
    pub fn module(&self) -> &str {
        &self.module
    }

    /// The file's text.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn schema(&self) -> &Schema {
        &self.schema
    }

    pub(crate) fn parameters(&self) -> &DynamicMessage {
        &self.parameters
    }

    pub(crate) fn children(&self) -> &BTreeMap<String, Arc<Vec<CircuitPort>>> {
        &self.children
    }

    pub(crate) fn child_modules(&self) -> &BTreeMap<String, String> {
        &self.child_modules
    }

    pub(crate) fn child_symbols(&self) -> &BTreeMap<String, Symbol> {
        &self.child_symbols
    }
}

/// Builds and validates the block's own [`Symbol`] from `text` against
/// `schema`, defaulting to `schematic_geometry::default_box` when `symbol` is
/// omitted.
pub fn symbol_of(text: &str, schema: &Schema) -> Result<Symbol, Vec<Diagnostic>> {
    let document = read(text, schema)?;
    geometry::build_symbol(
        document.schematic.symbol.as_ref(),
        &document.schematic.ports,
        document.schematic.ports_range,
    )
}

/// The declarations of the file of `inputs` in its variant, or its errors,
/// each at its place, in the order of the text: those of reading and
/// typing, which every variant has; else every `require` that fails, with
/// the errors of the formulas that they read; else those of the variant's
/// switches, formulas and paths, with those of its geometry connectivity
/// (without requiring child symbols) and its module's checks where its
/// switches say which entries exist; else those of a declaration that the
/// vocabulary refuses.
pub fn declare(inputs: &Inputs) -> Result<proto::Declarations, Vec<Diagnostic>> {
    let document = read(&inputs.text, &inputs.schema)?;
    let schematic = &document.schematic;
    let evaluated = variant::evaluate(&document, &inputs.schema, &inputs.parameters);
    let drawn = evaluated
        .present
        .as_ref()
        .map(|present| geometry::resolve_geometry_connectivity(inputs, schematic, present));
    let (present, variant, connections) = match (evaluated.present, evaluated.variant, drawn) {
        (Some(present), Ok(variant), Some(Ok(connections))) => (present, variant, connections),
        (_, variant, drawn) => {
            let mut failures: Vec<Diagnostic> = variant
                .err()
                .into_iter()
                .chain(drawn.and_then(Result::err))
                .flatten()
                .collect();
            assert!(
                !failures.is_empty(),
                "a variant whose switches leave an entry unknown has a switch that failed"
            );
            failures.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
            return Err(failures);
        }
    };
    Writer {
        text: &inputs.text,
        failures: Vec::new(),
    }
    .declarations(inputs, schematic, &present, &variant, &connections)
}

/// Like [`declare`], and also resolves the block's full schematic picture
/// ([`Scene`], including picture checks and style notes) and its own
/// [`Symbol`].
pub fn declare_with_scene(inputs: &Inputs) -> Result<DeclaredScene, Vec<Diagnostic>> {
    let document = read(&inputs.text, &inputs.schema)?;
    let schematic = &document.schematic;
    let symbol = geometry::build_symbol(
        schematic.symbol.as_ref(),
        &schematic.ports,
        schematic.ports_range,
    )?;
    let evaluated = variant::evaluate(&document, &inputs.schema, &inputs.parameters);
    let sizes_opt = evaluated.variant.as_ref().ok().map(|v| v.sizes.as_slice());
    let drawn = evaluated
        .present
        .as_ref()
        .map(|present| geometry::resolve_geometry_scene(inputs, schematic, present, sizes_opt));
    let (present, variant, (connections, scene)) =
        match (evaluated.present, evaluated.variant, drawn) {
            (Some(present), Ok(variant), Some(Ok(pair))) => (present, variant, pair),
            (_, variant, drawn) => {
                let mut failures: Vec<Diagnostic> = variant
                    .err()
                    .into_iter()
                    .chain(drawn.and_then(Result::err))
                    .flatten()
                    .collect();
                assert!(
                    !failures.is_empty(),
                    "a variant whose switches leave an entry unknown has a switch that failed"
                );
                failures.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
                return Err(failures);
            }
        };
    let declarations = Writer {
        text: &inputs.text,
        failures: Vec::new(),
    }
    .declarations(inputs, schematic, &present, &variant, &connections)?;
    Ok(DeclaredScene {
        declarations,
        scene,
        symbol,
    })
}

/// The declarations' writer: the file's text, which places are in, and the
/// failures of what the vocabulary refuses.
struct Writer<'t> {
    text: &'t str,
    failures: Vec<Diagnostic>,
}

impl Writer<'_> {
    /// `range` as the declarations hold a place: its lines and columns,
    /// from 1, columns in characters, the end past its last character; no
    /// callers, as a file calls no function of its own.
    fn place(&self, range: Span) -> proto::Place {
        let at = |offset: u32| line_and_column(self.text, offset as usize);
        let ((line, column), (end_line, end_column)) = (at(range.start), at(range.end));
        proto::Place {
            call: buffa::MessageField::some(proto::Span {
                line,
                column,
                end_line,
                end_column,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn fail(&mut self, range: Span, message: impl Into<String>) {
        self.failures.push(Diagnostic::new(range, message));
    }

    /// The declarations of `schematic`, whose entries that exist in the variant
    /// are `present`, which `variant` gives what each takes of it, and whose
    /// parts' connections are on the nets of `connections`.
    fn declarations(
        mut self,
        inputs: &Inputs,
        schematic: &Schematic,
        present: &Present,
        variant: &Variant,
        connections: &Connections,
    ) -> Result<proto::Declarations, Vec<Diagnostic>> {
        let mut ports = Vec::new();
        let mut port_groups = Vec::new();
        for entry in &schematic.ports {
            match entry {
                PortEntry::Port(port) => ports.push(self.port(port, None)),
                PortEntry::Group(group) => {
                    port_groups.push(proto::DeclaredPortGroup {
                        name: group.name.value.clone(),
                        place: buffa::MessageField::some(self.place(group.range)),
                        ..Default::default()
                    });
                    for port in &group.ports {
                        ports.push(self.port(port, Some(&group.name.value)));
                    }
                }
            }
        }
        let mut order: Vec<usize> = (0..present.parts.len()).collect();
        order.sort_by(|a, b| {
            present.parts[*a]
                .name
                .value
                .cmp(&present.parts[*b].name.value)
        });
        let parts = order
            .into_iter()
            .filter_map(|index| {
                self.part(
                    present.parts[index],
                    variant.sizes[index],
                    &connections[index],
                )
            })
            .collect();
        let intents = present
            .intents
            .iter()
            .zip(&variant.intents)
            .map(|(intent, chosen)| self.intent(intent, *chosen))
            .collect();
        if !self.failures.is_empty() {
            self.failures
                .sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
            return Err(self.failures);
        }
        Ok(proto::Declarations {
            module: inputs.module.clone(),
            script: inputs.name.clone(),
            ports,
            ports_place: buffa::MessageField::some(self.place(schematic.ports_range)),
            parts,
            intents,
            port_groups,
            ..Default::default()
        })
    }

    fn port(&self, port: &Port, group: Option<&str>) -> proto::DeclaredPort {
        const READ: &str = "reading holds a port's names to their form";
        let name = Name::port(&port.name.value).expect(READ);
        let complement = port
            .complement
            .as_ref()
            .map(|complement| Name::port(&complement.value).expect(READ));
        let mut built = port.word.port(name, complement);
        if let Some(group) = group {
            built.group = group.to_string();
        }
        proto::DeclaredPort {
            port: buffa::MessageField::some(built),
            no_connect: port.no_connect,
            place: buffa::MessageField::some(self.place(port.range)),
            ..Default::default()
        }
    }

    /// Each connection of `connections` on its net.
    fn connections(
        &mut self,
        part: &Part,
        connections: &[(String, String)],
    ) -> Option<Vec<proto::Connection>> {
        let mut made = Vec::new();
        for (connection, net) in connections {
            match Net::new(net) {
                Ok(net) => made.push(schematic_words::connection(connection, net)),
                Err(refused) => {
                    self.fail(part.range, refused.to_string());
                    return None;
                }
            }
        }
        Some(made)
    }

    fn part(
        &mut self,
        part: &Part,
        sizes: Option<schematic_words::Sizes>,
        connections: &[(String, String)],
    ) -> Option<proto::Part> {
        let connections = self.connections(part, connections)?;
        let made = match &part.kind {
            PartKind::Device(device) => {
                let sizes = sizes.expect("a device's sizes are the variant's");
                match device
                    .word
                    .device(device.class.value.clone(), connections, sizes)
                {
                    Ok(made) => proto::part::Part::Device(Box::new(made)),
                    Err(refused) => {
                        self.fail(part.range, refused.to_string());
                        return None;
                    }
                }
            }
            PartKind::Instance(instance) => proto::part::Part::Instance(Box::new(
                schematic_words::instance(&instance.child.value, connections),
            )),
        };
        Some(proto::Part {
            name: part.name.value.clone(),
            place: buffa::MessageField::some(self.place(part.range)),
            part: Some(made),
            ..Default::default()
        })
    }

    fn intent(&self, intent: &Intent, chosen: Chosen) -> proto::DeclaredIntent {
        let names = |names: &Names| -> Vec<String> {
            names.iter().map(|name| name.value.clone()).collect()
        };
        let value = |value: &Spanned<String>| value.value.clone();
        let made = match &intent.kind {
            IntentKind::Preset {
                word,
                members,
                electrical,
                without,
            } => word.intent(
                names(members),
                electrical.as_ref().map(names),
                Some(names(without)),
            ),
            IntentKind::PresetMatch {
                members,
                electrical,
                without,
                ..
            } => {
                let Chosen::Preset(word) = chosen else {
                    unreachable!("the variant chose a preset of each level");
                };
                word.intent(
                    names(members),
                    electrical.as_ref().map(names),
                    Some(names(without)),
                )
            }
            IntentKind::Pair { word, a, b } => word.intent(value(a), value(b)),
            IntentKind::ParasiticSymmetry {
                nets,
                capacitance,
                resistance,
                exclude_capacitances,
            } => schematic_words::parasitic_symmetry(
                Some(names(nets)),
                Some(*capacitance),
                Some(*resistance),
                Some(
                    exclude_capacitances
                        .iter()
                        .map(|(a, b)| (value(a), value(b)))
                        .collect(),
                ),
            ),
            IntentKind::AgingCritical { device } => schematic_words::aging_critical(value(device)),
            IntentKind::Net { word, net } => word.intent(value(net)),
            IntentKind::ForwardBiased { junction, why } => schematic_words::forward_biased(
                junction.part.clone(),
                junction.name.clone(),
                value(why),
            ),
            IntentKind::DummySwitch {
                dummy,
                switch,
                node,
                ..
            } => {
                let Chosen::Ratio(ratio) = chosen else {
                    unreachable!("the variant gave each dummy switch its ratio");
                };
                schematic_words::dummy_switch(value(dummy), value(switch), value(node), ratio)
            }
            IntentKind::Group { word, members } => word.intent(names(members)),
        };
        proto::DeclaredIntent {
            place: buffa::MessageField::some(self.place(intent.range)),
            intent: Some(made),
            ..Default::default()
        }
    }
}
