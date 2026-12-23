// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Splices children's `BlockUnderTest` circuits into a schematic's, each
//! extracted from its layout or a schematic that another splice changed, as
//! a target's `pex_overrides` state (decisions/specs.md, "A pool with
//! `pex_overrides` splices extractions into its schematic, ...").
//!
//! Reads the parent schematic's `BlockUnderTest` (`--parent`), the parent's
//! `Declarations` (`--declarations`, which records each top-module instance's
//! child field), and each stated child's `--child=<field>|<form>|<target>|<path>`,
//! and writes the spliced `BlockUnderTest` deterministically (`--out`).
//!
//! Only top-module instances whose field matches a stated child are swapped.
//! An extracted child's module takes a name of its target's own
//! (`own_module`), so that two targets of one circuit can have different
//! wiring.
//! The spliced top clears its `intents`, is re-hashed and renamed as
//! `netlist.rs` names a module (`<base>_<12-hex-digest>`), drops unreachable
//! modules and annotations, enforces one-name-one-module (both `Module` and
//! `Annotated`), checks same-scale stress across MOSFET-bearing placed
//! children, and writes `SpecReport.child_forms`, `SpecReport.resting`, and
//! `SpecReport.stressed` (keeping `SpecReport.netlist == SCHEMATIC`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use circuit::{canonical, names};
use circuit_rust_proto::ledare::{Instance, Module, Package, cards, device, module};
use compile_rust_proto::ledare::sim as compile;
use declarations_rust_proto::ledare::procedural::{Declarations, part};
use dut_rust_proto::ledare::dut::{BlockUnderTest, StressCoefficients};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};
use pdk_rust_proto::ledare::Pdk;
use python_format::format_g;
use sha2::{Digest, Sha256};
use spec_report_rust_proto::ledare::{ChildForm, ChosenStress, child_form, spec_report};

#[cfg(test)]
#[path = "splice_tests.rs"]
mod tests;

/// Stated simulation form of one `--child` input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormKind {
    Extracted,
    Schematic,
}

impl FormKind {
    fn to_proto(self) -> child_form::Form {
        match self {
            Self::Extracted => child_form::Form::EXTRACTED,
            Self::Schematic => child_form::Form::SCHEMATIC,
        }
    }
}

/// One `--child=<field>|<form>|<target>|<path>` specification.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChildArg {
    field: String,
    form: FormKind,
    target: String,
    path: PathBuf,
}

/// Parsed command-line arguments of `splice`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Args {
    parent: PathBuf,
    declarations: PathBuf,
    children: Vec<ChildArg>,
    out: PathBuf,
}

/// Error produced by `splice`, printed to stderr on exit 1.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Error(String);

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<ledare_params::ParamError> for Error {
    fn from(error: ledare_params::ParamError) -> Self {
        Self(error.0)
    }
}

/// The sub-module instances of `module`, empty for a `Cards` module.
fn module_instances(module: &Module) -> &[Instance] {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => &netlist.instances,
        Some(module::Body::Cards(_)) | None => &[],
    }
}

/// Parses one `--child=<field>|<form>|<target>|<path>` argument.
fn parse_child_arg(raw: &str) -> Result<ChildArg, Error> {
    let mut parts = raw.splitn(4, '|');
    let (Some(field), Some(form), Some(target), Some(path)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Error::new(format!(
            "--child={raw:?} must be <field>|<form>|<target>|<path>"
        )));
    };
    if field.is_empty() || form.is_empty() || target.is_empty() || path.is_empty() {
        return Err(Error::new(format!(
            "--child={raw:?} must have non-empty field, form, target, and path"
        )));
    }
    let form = match form {
        "extracted" => FormKind::Extracted,
        "schematic" => FormKind::Schematic,
        _ => {
            return Err(Error::new(format!(
                "field {field} ({target}): unsupported child form {form:?}; expected \
                 \"extracted\" or \"schematic\""
            )));
        }
    };
    Ok(ChildArg {
        field: field.to_owned(),
        form,
        target: target.to_owned(),
        path: PathBuf::from(path),
    })
}

/// Parses command-line arguments (excluding `argv[0]`).
fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Args, Error> {
    let mut parent: Option<PathBuf> = None;
    let mut declarations: Option<PathBuf> = None;
    let mut children: Vec<ChildArg> = Vec::new();
    let mut out: Option<PathBuf> = None;

    let mut iter = args.into_iter().peekable();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (arg.as_str(), None),
        };
        let value = |iter: &mut std::iter::Peekable<I::IntoIter>| -> Result<String, Error> {
            if inline.is_none() && iter.peek().is_some_and(|next| next.starts_with("--")) {
                return Err(Error::new(format!("{flag} requires a value")));
            }
            next_flag_value(flag, inline, iter).map_err(Error::from)
        };
        match flag {
            "--parent" => parent = Some(PathBuf::from(value(&mut iter)?)),
            "--declarations" => declarations = Some(PathBuf::from(value(&mut iter)?)),
            "--child" => children.push(parse_child_arg(&value(&mut iter)?)?),
            "--out" => out = Some(PathBuf::from(value(&mut iter)?)),
            other => return Err(Error::new(format!("unknown argument: {other}"))),
        }
    }

    let require = |slot: Option<PathBuf>, flag: &str| -> Result<PathBuf, Error> {
        slot.ok_or_else(|| Error::new(format!("{flag} is required")))
    };
    let parent = require(parent, "--parent")?;
    let declarations = require(declarations, "--declarations")?;
    let out = require(out, "--out")?;
    if children.is_empty() {
        return Err(Error::new("at least one --child is required"));
    }
    children.sort_by(|a, b| a.field.cmp(&b.field));
    for pair in children.windows(2) {
        if pair[0].field == pair[1].field {
            return Err(Error::new(format!(
                "child field {:?} stated more than once",
                pair[0].field
            )));
        }
    }
    Ok(Args {
        parent,
        declarations,
        children,
        out,
    })
}

/// Decodes a binary protobuf message of type `M` from `path`.
fn read_proto<M: Message + Default>(path: &Path, label: &str) -> Result<M, Error> {
    let bytes = read_bytes(path, label)?;
    build_decode::decode(&bytes)
        .map_err(|error| Error::new(format!("{}: invalid {label}: {error}", path.display())))
}

/// Loaded input for one stated child.
#[derive(Clone)]
struct ChildInput {
    field: String,
    form: FormKind,
    target: String,
    block: BlockUnderTest,
}

/// Gives the extracted module of `block` a name of `target`'s own, its name
/// with a digest of `target`'s. An extraction is named after its schematic's
/// circuit, so two targets with the same circuit, such as a block and a variant
/// that changes only its requirements or its layout, name theirs alike, though
/// their layouts can differ and `reduce` can give each its own level.
fn own_module(block: &mut BlockUnderTest, target: &str) {
    let Some(fixture) = block.dut.as_option_mut() else {
        return;
    };
    let Some(package) = fixture.testbench.as_option_mut() else {
        return;
    };
    let digest: String = Sha256::digest(target.as_bytes())
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let old = package.top.clone();
    let new = format!("{old}_{digest}");
    for module in &mut package.modules {
        if module.name == old {
            module.name.clone_from(&new);
        }
    }
    for annotated in &mut fixture.annotated {
        if annotated.module == old {
            annotated.module.clone_from(&new);
        }
    }
    package.top = new;
}

/// One merged non-top module and its optional `Annotated` metadata, tagged with
/// the source that first supplied it (for collision diagnostics).
struct MergedModule {
    module: Module,
    annotated: Option<compile::Annotated>,
    source: String,
}

/// Indexes `fixture.annotated` by module name, refusing duplicate entries for
/// the same module within a single fixture.
fn index_annotated<'a>(
    annotated: &'a [compile::Annotated],
    owner: &str,
) -> Result<BTreeMap<&'a str, &'a compile::Annotated>, Error> {
    let mut by_module = BTreeMap::new();
    for entry in annotated {
        if by_module.insert(entry.module.as_str(), entry).is_some() {
            return Err(Error::new(format!(
                "{owner}: module {:?} has duplicate Annotated entries",
                entry.module
            )));
        }
    }
    Ok(by_module)
}

/// Indexes `package.modules` by module name, refusing duplicate definitions
/// within a single package.
fn index_modules<'a>(
    package: &'a Package,
    owner: &str,
) -> Result<BTreeMap<&'a str, &'a Module>, Error> {
    let mut by_name = BTreeMap::new();
    for module in &package.modules {
        if by_name.insert(module.name.as_str(), module).is_some() {
            return Err(Error::new(format!(
                "{owner}: module {:?} is defined more than once",
                module.name
            )));
        }
    }
    Ok(by_name)
}

/// Returns all module names reachable in `modules_by_name` starting from `roots`.
fn reachable_from<'a>(
    roots: impl IntoIterator<Item = &'a str>,
    modules_by_name: &BTreeMap<&'a str, &'a Module>,
    owner: &str,
) -> Result<BTreeSet<&'a str>, Error> {
    let mut visited = BTreeSet::new();
    let mut stack: Vec<&'a str> = roots.into_iter().collect();
    while let Some(name) = stack.pop() {
        if !visited.insert(name) {
            continue;
        }
        let module = modules_by_name
            .get(name)
            .ok_or_else(|| Error::new(format!("{owner}: referenced module {name:?} is missing")))?;
        for inst in module_instances(module) {
            stack.push(inst.module.as_str());
        }
    }
    Ok(visited)
}

/// Inserts `(module, annotated)` from `source` into `merged`, enforcing
/// "one name, one module": two modules sharing a name must be equal in both
/// `Module` and `Annotated`.
fn merge_module(
    merged: &mut BTreeMap<String, MergedModule>,
    module: &Module,
    annotated: Option<&compile::Annotated>,
    source: &str,
) -> Result<(), Error> {
    if !names::is_module_name(&module.name) {
        return Err(Error::new(format!(
            "{source}: invalid module name {:?} (names start with a letter)",
            module.name
        )));
    }
    match merged.get(&module.name) {
        Some(existing) => {
            if existing.module != *module || existing.annotated.as_ref() != annotated {
                return Err(Error::new(format!(
                    "two different modules are named {:?} (from {} and {}): modules sharing a \
                     name must match in both circuit and annotations",
                    module.name, existing.source, source
                )));
            }
        }
        None => {
            merged.insert(
                module.name.clone(),
                MergedModule {
                    module: module.clone(),
                    annotated: annotated.cloned(),
                    source: source.to_owned(),
                },
            );
        }
    }
    Ok(())
}

/// Checks `package` for instantiation cycles, refusing any cycle found.
fn check_no_cycles(package: &Package) -> Result<(), Error> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Visiting,
        Done,
    }
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut state: HashMap<&str, State> = HashMap::new();
    for module in &package.modules {
        let root = module.name.as_str();
        if state.get(root) == Some(&State::Done) {
            continue;
        }
        state.insert(root, State::Visiting);
        let mut stack: Vec<(&str, usize)> = vec![(root, 0)];
        while let Some(frame) = stack.last_mut() {
            let (name, next) = *frame;
            let instances = modules.get(name).map_or(&[][..], |m| module_instances(m));
            let Some(inst) = instances.get(next) else {
                state.insert(name, State::Done);
                stack.pop();
                continue;
            };
            frame.1 += 1;
            let Some(child) = modules.get(inst.module.as_str()) else {
                continue;
            };
            let child = child.name.as_str();
            match state.get(child) {
                Some(State::Done) => {}
                Some(State::Visiting) => {
                    let mut path: Vec<&str> = stack.iter().map(|(n, _)| *n).collect();
                    path.push(child);
                    return Err(Error::new(format!(
                        "instantiation cycle in spliced circuit: {}",
                        path.join(" -> ")
                    )));
                }
                None => {
                    state.insert(child, State::Visiting);
                    stack.push((child, 0));
                }
            }
        }
    }
    Ok(())
}

/// Checks that no two module names in `package` differ only in ASCII case.
fn check_no_case_clashes(package: &Package) -> Result<(), Error> {
    let mut seen: HashMap<String, &str> = HashMap::with_capacity(package.modules.len());
    for module in &package.modules {
        let lower = module.name.to_ascii_lowercase();
        if let Some(earlier) = seen.insert(lower, module.name.as_str())
            && earlier != module.name
        {
            return Err(Error::new(format!(
                "spliced circuit has modules whose names clash in SPICE case: {earlier:?} and \
                 {:?}",
                module.name
            )));
        }
    }
    Ok(())
}

/// "a", "a and b", "a, b and c".
fn listed(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The cells of `pdk`'s MOSFET device classes, in ASCII lowercase, matching
/// `ledare/toolbox/ngspice/compile/writer/stress.rs`'s `class_cells`.
fn pdk_mosfet_cells(pdk: &Pdk) -> HashSet<String> {
    let mut cells = HashSet::new();
    for device_class in &pdk.device_classes {
        if let Some(nmos) = device_class.nmos.as_option()
            && !nmos.cell.is_empty()
        {
            cells.insert(nmos.cell.to_ascii_lowercase());
        }
        if let Some(pmos) = device_class.pmos.as_option()
            && !pmos.cell.is_empty()
        {
            cells.insert(pmos.cell.to_ascii_lowercase());
        }
    }
    cells
}

/// Whether `module` is a `Cards` module containing at least one `X` device card
/// instantiating a cell of `mosfet_cells` (the exact cards onto which
/// `writer/stress.rs::apply_stress` writes `ledare_stress=<scale>`).
fn has_mosfet_cards(module: &Module, mosfet_cells: &HashSet<String>) -> bool {
    let Some(module::Body::Cards(cards)) = &module.body else {
        return false;
    };
    cards.cards.iter().any(|card| {
        let Some(cards::card::Element::Device(device)) = &card.element else {
            return false;
        };
        card.name.starts_with('X') && mosfet_cells.contains(&device.cell.to_ascii_lowercase())
    })
}

/// True when a `Netlist` module directly contains at least one schematic MOSFET
/// device.
fn module_has_schematic_mosfets(module: &Module) -> bool {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return false;
    };
    netlist
        .devices
        .iter()
        .any(|dev| matches!(dev.kind, Some(device::Kind::Mosfet(_))))
}

/// Normalizes `-0.0` to `+0.0` for canonical numeric scale comparisons.
fn normalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

/// Canonical effective numeric scale key for comparing two MOSFET-bearing
/// children's stress choices on one estimate (`default 1` and explicit `1`
/// share the same key because both write `ledare_stress=1`).
fn stress_choice_key(chosen: &ChosenStress) -> u64 {
    normalize_zero(dut_records::block::stress_scale(chosen)).to_bits()
}

/// Formats an emitted `Annotated.stress_scale` for refusal messages.
fn emitted_scale_words(scale: Option<f64>) -> String {
    match scale {
        Some(value) => format!("ledare_stress={}", format_g(normalize_zero(value))),
        None => "no stress scale".to_owned(),
    }
}

/// Human-readable description of a stress choice for refusal messages.
fn stress_choice_words(chosen: &ChosenStress) -> String {
    if chosen.declined {
        "declined (scale 0)".to_owned()
    } else if chosen.own_scale != 0.0 {
        format!("scale {}", format_g(chosen.own_scale))
    } else {
        "default (scale 1)".to_owned()
    }
}

/// Builds the lead `resting` line describing the spliced children's forms and
/// the undrawn parent wiring (`SpecReport.resting`).
fn child_forms_resting_lead(base: &str, forms: &[ChildForm]) -> String {
    let extracted: Vec<&str> = forms
        .iter()
        .filter(|f| !f.unplaced && f.form == EnumValue::from(child_form::Form::EXTRACTED))
        .map(|f| f.field.as_str())
        .collect();
    let schematic: Vec<&str> = forms
        .iter()
        .filter(|f| !f.unplaced && f.form == EnumValue::from(child_form::Form::SCHEMATIC))
        .map(|f| f.field.as_str())
        .collect();
    let unplaced_extracted: Vec<&str> = forms
        .iter()
        .filter(|f| f.unplaced && f.form == EnumValue::from(child_form::Form::EXTRACTED))
        .map(|f| f.field.as_str())
        .collect();
    let unplaced_schematic: Vec<&str> = forms
        .iter()
        .filter(|f| f.unplaced && f.form == EnumValue::from(child_form::Form::SCHEMATIC))
        .map(|f| f.field.as_str())
        .collect();

    let mut placed_parts = Vec::new();
    if !extracted.is_empty() {
        let layout = if extracted.len() == 1 {
            "its layout"
        } else {
            "their layouts"
        };
        placed_parts.push(format!("{} as extracted from {layout}", listed(&extracted)));
    }
    if !schematic.is_empty() {
        let clause = if schematic.len() == 1 {
            "its schematic with blocks below it extracted"
        } else {
            "their schematics with blocks below them extracted"
        };
        placed_parts.push(format!("{} as {clause}", listed(&schematic)));
    }

    let mut unplaced_parts = Vec::new();
    if !unplaced_extracted.is_empty() {
        unplaced_parts.push(format!(
            "{} stated as extracted",
            listed(&unplaced_extracted)
        ));
    }
    if !unplaced_schematic.is_empty() {
        unplaced_parts.push(format!(
            "{} stated as schematic",
            listed(&unplaced_schematic)
        ));
    }

    let summary = if !placed_parts.is_empty() {
        let joined = placed_parts.join(", and ");
        if unplaced_parts.is_empty() {
            format!("with {joined}")
        } else {
            format!(
                "with {joined} ({}, not placed)",
                unplaced_parts.join(" and ")
            )
        }
    } else if !unplaced_parts.is_empty() {
        format!("with {}, not placed", unplaced_parts.join(" and "))
    } else {
        String::new()
    };
    if summary.is_empty() {
        format!("the wiring between {base}'s children isn't drawn")
    } else {
        format!("{summary}; the wiring between {base}'s children isn't drawn")
    }
}

/// Merges `StressCoefficients` from `parent_cells` and placed children's
/// `cells`, verifying that any cell defined in more than one source carries
/// equal coefficients.
fn merge_stress_cells<'a>(
    parent_cells: &[StressCoefficients],
    child_cells: impl IntoIterator<Item = (&'a str, &'a [StressCoefficients])>,
) -> Result<Vec<StressCoefficients>, Error> {
    let mut by_cell: BTreeMap<String, (StressCoefficients, String)> = BTreeMap::new();
    for coeff in parent_cells {
        by_cell.insert(coeff.cell.clone(), (coeff.clone(), "parent".to_owned()));
    }
    for (field, cells) in child_cells {
        for coeff in cells {
            match by_cell.get(&coeff.cell) {
                Some((existing, source)) if existing != coeff => {
                    return Err(Error::new(format!(
                        "stress coefficients for cell {:?} disagree between {source} and field \
                         {field}",
                        coeff.cell
                    )));
                }
                Some(_) => {}
                None => {
                    by_cell.insert(
                        coeff.cell.clone(),
                        (coeff.clone(), format!("field {field}")),
                    );
                }
            }
        }
    }
    Ok(by_cell.into_values().map(|(c, _)| c).collect())
}

/// Splices `children` into `parent` using `declarations` to map top-module
/// instances to child fields.
fn splice(
    parent: BlockUnderTest,
    declarations: &Declarations,
    children: &[ChildInput],
) -> Result<BlockUnderTest, Error> {
    if children.is_empty() {
        return Err(Error::new("at least one child form is required"));
    }
    let base = declarations.module.as_str();
    if base.is_empty() {
        return Err(Error::new("parent declarations have no module base name"));
    }
    let parent_pdk = parent
        .pdk
        .as_option()
        .ok_or_else(|| Error::new("parent block under test has no PDK"))?;
    let parent_report = parent
        .report
        .as_option()
        .ok_or_else(|| Error::new("parent block under test has no report"))?;
    if parent_report.netlist != EnumValue::from(spec_report::Netlist::SCHEMATIC) {
        return Err(Error::new(format!(
            "parent block under test for {} must be a schematic netlist",
            parent_report.block
        )));
    }
    let parent_dut = parent
        .dut
        .as_option()
        .ok_or_else(|| Error::new("parent block under test has no dut fixture"))?;
    let parent_pkg = parent_dut
        .testbench
        .as_option()
        .ok_or_else(|| Error::new("parent block under test has no dut testbench package"))?;
    if !parent.schematic.is_set() {
        return Err(Error::new(
            "parent block under test has no source schematic",
        ));
    }

    let parent_modules = index_modules(parent_pkg, "parent")?;
    let parent_annotated = index_annotated(&parent_dut.annotated, "parent")?;
    let parent_top = dut_records::top_module(parent_pkg).map_err(Error::new)?;
    let Some(module::Body::Netlist(parent_top_netlist)) = &parent_top.body else {
        return Err(Error::new(format!(
            "parent top module {:?} must be a netlist",
            parent_top.name
        )));
    };

    // Map top-module instance names to their declared child field names.
    let parent_instance_names: HashSet<&str> = parent_top_netlist
        .instances
        .iter()
        .map(|inst| inst.name.as_str())
        .collect();
    let mut instance_field: HashMap<&str, &str> = HashMap::new();
    for declared in &declarations.parts {
        let Some(part::Part::Instance(inst)) = &declared.part else {
            continue;
        };
        if !parent_instance_names.contains(declared.name.as_str()) {
            return Err(Error::new(format!(
                "declarations place instance {:?} (field {:?}), which is missing from parent top \
                 module {:?}",
                declared.name, inst.child, parent_top.name
            )));
        }
        if !inst.child.is_empty()
            && instance_field
                .insert(declared.name.as_str(), inst.child.as_str())
                .is_some()
        {
            return Err(Error::new(format!(
                "declarations list instance {:?} more than once",
                declared.name
            )));
        }
    }

    // Validate each stated child and index by field name.
    let mut children_by_field: BTreeMap<&str, &ChildInput> = BTreeMap::new();
    for child in children {
        if children_by_field
            .insert(child.field.as_str(), child)
            .is_some()
        {
            return Err(Error::new(format!(
                "child field {:?} stated more than once",
                child.field
            )));
        }
        let child_pdk = child.block.pdk.as_option().ok_or_else(|| {
            Error::new(format!(
                "field {} ({}): child block under test has no PDK",
                child.field, child.target
            ))
        })?;
        if child_pdk.name != parent_pdk.name {
            return Err(Error::new(format!(
                "field {} ({}): child block under test is on {}, not {}",
                child.field, child.target, child_pdk.name, parent_pdk.name
            )));
        }
        let child_report = child.block.report.as_option().ok_or_else(|| {
            Error::new(format!(
                "field {} ({}): child block under test has no report",
                child.field, child.target
            ))
        })?;
        match child.form {
            FormKind::Extracted => {
                if child_report.netlist != EnumValue::from(spec_report::Netlist::EXTRACTED) {
                    return Err(Error::new(format!(
                        "field {} ({}): extracted child block under test must have an EXTRACTED \
                         netlist",
                        child.field, child.target
                    )));
                }
                let child_lvs = child_report.lvs.as_option().ok_or_else(|| {
                    Error::new(format!(
                        "field {} ({}): extracted child block under test has no LVS report",
                        child.field, child.target
                    ))
                })?;
                if !child_lvs.netlists_match
                    || !child_lvs.properties_match
                    || !child_lvs.unlike_sizes.is_empty()
                {
                    return Err(Error::new(format!(
                        "field {} ({}): extracted child LVS did not pass",
                        child.field, child.target
                    )));
                }
            }
            FormKind::Schematic => {
                if child_report.netlist != EnumValue::from(spec_report::Netlist::SCHEMATIC) {
                    return Err(Error::new(format!(
                        "field {} ({}): schematic child block under test must have a SCHEMATIC \
                         netlist",
                        child.field, child.target
                    )));
                }
                if child_report.child_forms.is_empty() {
                    return Err(Error::new(format!(
                        "field {} ({}): schematic child block under test has nothing extracted below it",
                        child.field, child.target
                    )));
                }
            }
        }
        let child_schematic = child.block.schematic.as_option().ok_or_else(|| {
            Error::new(format!(
                "field {} ({}): child block under test has no source schematic",
                child.field, child.target
            ))
        })?;
        if child_schematic.top.is_empty() {
            return Err(Error::new(format!(
                "field {} ({}): child source schematic has no top module name",
                child.field, child.target
            )));
        }
        let child_dut = child.block.dut.as_option().ok_or_else(|| {
            Error::new(format!(
                "field {} ({}): child block under test has no dut fixture",
                child.field, child.target
            ))
        })?;
        let child_pkg = child_dut.testbench.as_option().ok_or_else(|| {
            Error::new(format!(
                "field {} ({}): child block under test has no dut testbench package",
                child.field, child.target
            ))
        })?;
        let child_top = dut_records::top_module(child_pkg)
            .map_err(|e| Error::new(format!("field {} ({}): {e}", child.field, child.target)))?;
        if child_top.kind != EnumValue::from(module::Kind::MANUFACTURABLE) {
            return Err(Error::new(format!(
                "field {} ({}): child top module {:?} is not manufacturable",
                child.field, child.target, child_top.name
            )));
        }
    }

    // 1. Swap top-module instances matching each stated field, verifying source
    //    schematic top module name and exact port match.
    let mut spliced_top = parent_top.clone();
    let mut placed_counts: BTreeMap<&str, usize> =
        children_by_field.keys().map(|f| (*f, 0usize)).collect();
    let mut unswapped_roots: Vec<&str> = Vec::new();
    {
        let Some(module::Body::Netlist(top_netlist)) = &mut spliced_top.body else {
            unreachable!("parent_top body verified as Netlist");
        };
        // Step 1 decision: clearing spliced top's intents is required.
        top_netlist.intents.clear();
        for inst in &mut top_netlist.instances {
            let Some(&field) = instance_field.get(inst.name.as_str()) else {
                unswapped_roots.push(inst.module.as_str());
                continue;
            };
            let Some(&child) = children_by_field.get(field) else {
                unswapped_roots.push(inst.module.as_str());
                continue;
            };
            let expected_schematic_top = child.block.schematic.top.as_str();
            if inst.module != expected_schematic_top {
                return Err(Error::new(format!(
                    "field {field} ({}): instance {:?} places module {:?}, but the child's \
                     block under test stands for schematic module {:?}",
                    child.target, inst.name, inst.module, expected_schematic_top
                )));
            }
            let child_pkg = child.block.dut.testbench.as_option().unwrap();
            let child_top = dut_records::top_module(child_pkg).map_err(Error::new)?;
            let expected_ports: BTreeSet<&str> =
                child_top.ports.iter().map(|p| p.name.as_str()).collect();
            if expected_ports.len() != child_top.ports.len() {
                return Err(Error::new(format!(
                    "field {field} ({}): child top module {:?} declares duplicate ports",
                    child.target, child_top.name
                )));
            }
            let actual_ports: BTreeSet<&str> =
                inst.connections.iter().map(|c| c.port.as_str()).collect();
            if actual_ports.len() != inst.connections.len() {
                return Err(Error::new(format!(
                    "field {field} ({}): instance {:?} connects a port more than once",
                    child.target, inst.name
                )));
            }
            if actual_ports != expected_ports {
                let missing: Vec<&str> =
                    expected_ports.difference(&actual_ports).copied().collect();
                let extra: Vec<&str> = actual_ports.difference(&expected_ports).copied().collect();
                let mut detail = Vec::new();
                if !missing.is_empty() {
                    detail.push(format!("missing {}", missing.join(", ")));
                }
                if !extra.is_empty() {
                    detail.push(format!("unexpected {}", extra.join(", ")));
                }
                return Err(Error::new(format!(
                    "field {field} ({}): instance {:?} ports do not match child module {:?} ({})",
                    child.target,
                    inst.name,
                    child_top.name,
                    detail.join("; ")
                )));
            }
            inst.module = child_pkg.top.clone();
            *placed_counts.get_mut(field).unwrap() += 1;
        }
    }

    // 2. Collect reachable non-top modules and their Annotated entries,
    //    enforcing one-name-one-module across parent retained modules and all
    //    placed children.
    let mut merged: BTreeMap<String, MergedModule> = BTreeMap::new();
    let retained_parent = reachable_from(unswapped_roots, &parent_modules, "parent")?;
    // Track whether the parent's own top module or any of its unswapped plain
    // sub-modules still contain schematic MOSFETs (schematic MOSFETs inside a
    // `"schematic"` child are already reported under that child's own resting
    // lines, so they should not be duplicated as unprefixed parent lines).
    let mut parent_own_has_mosfets = module_has_schematic_mosfets(parent_top);
    for name in retained_parent {
        if name == parent_top.name {
            return Err(Error::new(format!(
                "instantiation cycle in parent circuit through top module {:?}",
                parent_top.name
            )));
        }
        let module = parent_modules[name];
        parent_own_has_mosfets |= module_has_schematic_mosfets(module);
        merge_module(
            &mut merged,
            module,
            parent_annotated.get(name).copied(),
            "parent",
        )?;
    }

    let mosfet_cells = pdk_mosfet_cells(parent_pdk);
    // For each placed child that contains at least one reachable MOSFET `X`
    // card of `parent_pdk`'s device classes, the `Annotated.stress_scale` that
    // `writer/stress.rs::apply_stress` emits onto those cards (passive-only
    // children are omitted here and ignored by the stress checks).
    let mut child_emitted_scale: BTreeMap<&str, Option<f64>> = BTreeMap::new();
    for (&field, &child) in &children_by_field {
        if placed_counts[field] == 0 {
            continue;
        }
        let source = format!("field {field} ({})", child.target);
        let child_dut = child.block.dut.as_option().unwrap();
        let child_pkg = child_dut.testbench.as_option().unwrap();
        let child_modules = index_modules(child_pkg, &source)?;
        let child_annotated = index_annotated(&child_dut.annotated, &source)?;
        let child_reachable = reachable_from([child_pkg.top.as_str()], &child_modules, &source)?;
        let mut child_scale: Option<(Option<u64>, Option<f64>, &str)> = None;
        for name in child_reachable {
            let module = child_modules[name];
            let ann = child_annotated.get(name).copied();
            if has_mosfet_cards(module, &mosfet_cells) {
                let scale = ann.and_then(|a| a.stress_scale);
                if let Some(value) = scale
                    && !value.is_finite()
                {
                    return Err(Error::new(format!(
                        "{source}: module {name:?} carries non-finite stress scale {value}"
                    )));
                }
                let key = scale.map(|v| normalize_zero(v).to_bits());
                match child_scale {
                    Some((first_key, first_scale, first_mod)) if first_key != key => {
                        return Err(Error::new(format!(
                            "{source}: MOSFET modules {first_mod:?} ({}) and {name:?} ({}) \
                             disagree on stress scale; one session can simulate only one stress \
                             scale",
                            emitted_scale_words(first_scale),
                            emitted_scale_words(scale),
                        )));
                    }
                    None => child_scale = Some((key, scale, name)),
                    Some(_) => {}
                }
            }
            merge_module(&mut merged, module, ann, &source)?;
        }
        if let Some((_, scale, _)) = child_scale {
            child_emitted_scale.insert(field, scale);
        }
    }

    // 3. Re-hash and rename only the spliced top module as netlist.rs does,
    //    check for cycles and case clashes, and canonicalize.
    spliced_top.name.clear();
    let mut pkg_modules: Vec<Module> = merged.values().map(|m| m.module.clone()).collect();
    pkg_modules.push(spliced_top);
    let mut temp_pkg = Package {
        top: String::new(),
        modules: pkg_modules,
        ..Default::default()
    };
    check_no_cycles(&temp_pkg)?;
    let digest = canonical::module_hash(&temp_pkg, "").map_err(|failure| {
        Error::new(format!(
            "the spliced module of {base} can't be hashed: {failure}"
        ))
    })?;
    let new_top_name = format!("{base}_{}", digest.get(..12).unwrap_or(&digest));
    if !names::is_module_name(&new_top_name) {
        return Err(Error::new(format!(
            "invalid spliced top module name {new_top_name:?}"
        )));
    }
    if merged.contains_key(&new_top_name) {
        return Err(Error::new(format!(
            "spliced top module name {new_top_name:?} collides with a sub-module"
        )));
    }
    for candidate in &mut temp_pkg.modules {
        if candidate.name.is_empty() {
            candidate.name.clone_from(&new_top_name);
        }
    }
    temp_pkg.top = new_top_name.clone();
    check_no_case_clashes(&temp_pkg)?;
    let spliced_pkg = canonical::canonicalize(&temp_pkg).map_err(|unsupported| {
        Error::new(format!(
            "the spliced package of {base} can't be canonical: {unsupported}"
        ))
    })?;
    let spliced_annotated: Vec<compile::Annotated> =
        merged.into_values().filter_map(|m| m.annotated).collect();

    // 4. Check stress consistency across MOSFET-bearing placed children
    //    (ignoring passive-only children with no MOSFET X cards and no
    //    shifted fingers) and aggregate SpecReport.stressed.
    struct StressAccum {
        template: ChosenStress,
        choice: u64,
        first_field: String,
        first_target: String,
        fingers: i64,
        targets: BTreeSet<String>,
    }
    let mut stress_by_estimate: BTreeMap<String, StressAccum> = BTreeMap::new();
    for (&field, &child) in &children_by_field {
        let count = placed_counts[field];
        if count == 0 {
            continue;
        }
        let has_mosfets = child_emitted_scale.contains_key(field);
        let child_report = child.block.report.as_option().unwrap();
        for chosen in &child_report.stressed {
            if !has_mosfets && chosen.fingers <= 0 {
                continue;
            }
            let effective = dut_records::block::stress_scale(chosen);
            if !effective.is_finite() {
                return Err(Error::new(format!(
                    "field {field} ({}): stress estimate {} has non-finite scale {effective}",
                    child.target, chosen.estimate
                )));
            }
            let choice = stress_choice_key(chosen);
            if let Some(&Some(emitted)) = child_emitted_scale.get(field)
                && normalize_zero(emitted).to_bits() != choice
            {
                return Err(Error::new(format!(
                    "field {field} ({}): stress estimate {} chooses {}, but its extracted MOSFET \
                     cards carry {}",
                    child.target,
                    chosen.estimate,
                    stress_choice_words(chosen),
                    emitted_scale_words(Some(emitted)),
                )));
            }
            let added_fingers = i64::from(chosen.fingers)
                .checked_mul(i64::try_from(count).unwrap_or(i64::MAX))
                .ok_or_else(|| Error::new("extracted finger count overflow"))?;
            // Preserve leaf extracted children's targets when propagating from
            // a spliced schematic child rather than collapsing to the
            // intermediate schematic parent.
            let contributing_targets: Vec<String> =
                if child.form == FormKind::Extracted || chosen.children.is_empty() {
                    vec![child.target.clone()]
                } else {
                    chosen.children.clone()
                };
            match stress_by_estimate.get_mut(&chosen.estimate) {
                Some(accum) => {
                    if accum.choice != choice {
                        return Err(Error::new(format!(
                            "children disagree on stress estimate {}: field {} ({}) chooses {}, \
                             but field {field} ({}) chooses {}; one session can simulate only one \
                             stress scale",
                            chosen.estimate,
                            accum.first_field,
                            accum.first_target,
                            stress_choice_words(&accum.template),
                            child.target,
                            stress_choice_words(chosen),
                        )));
                    }
                    // When merging default 1 (`own_scale == 0.0`) with explicit
                    // 1 (`own_scale == 1.0`), normalize to default 1 so report
                    // wording does not attribute an override to a default child
                    // and does not depend on child field order.
                    if !chosen.declined && chosen.own_scale == 0.0 {
                        accum.template.own_scale = 0.0;
                    }
                    accum.fingers = accum
                        .fingers
                        .checked_add(added_fingers)
                        .ok_or_else(|| Error::new("extracted finger count overflow"))?;
                    accum.targets.extend(contributing_targets);
                }
                None => {
                    let mut template = chosen.clone();
                    template.sessions = 0;
                    template.instances = 0;
                    template.scaled = 0;
                    template.scales.clear();
                    template.read_back_sessions = 0;
                    template.read_back_instances = 0;
                    template.read_back_fingers = 0;
                    template.read_back_scales.clear();
                    template.read_back_problems.clear();
                    let targets: BTreeSet<String> = contributing_targets.into_iter().collect();
                    stress_by_estimate.insert(
                        chosen.estimate.clone(),
                        StressAccum {
                            template,
                            choice,
                            first_field: field.to_owned(),
                            first_target: child.target.clone(),
                            fingers: added_fingers,
                            targets,
                        },
                    );
                }
            }
        }
    }
    // Check emitted MOSFET scales across every placed MOSFET-bearing child,
    // including children with `sa == 0` / `sb == 0` (`fingers == 0`) whose
    // `SpecReport.stressed` is empty while `writer/stress.rs` still writes
    // `ledare_stress=<scale>` onto every PDK MOSFET `X` card.
    let mut first_emitted: Option<(Option<u64>, Option<f64>, &str, &str)> = None;
    for (&field, &scale) in &child_emitted_scale {
        let key = scale.map(|v| normalize_zero(v).to_bits());
        let child = children_by_field[field];
        match first_emitted {
            Some((first_key, first_scale, first_field, first_target)) if first_key != key => {
                return Err(Error::new(format!(
                    "children disagree on MOSFET stress scale: field {first_field} \
                     ({first_target}) writes {}, but field {field} ({}) writes {}; one session \
                     can simulate only one stress scale",
                    emitted_scale_words(first_scale),
                    child.target,
                    emitted_scale_words(scale),
                )));
            }
            None => first_emitted = Some((key, scale, field, child.target.as_str())),
            Some(_) => {}
        }
    }
    let mut aggregated_stressed = Vec::with_capacity(stress_by_estimate.len());
    for accum in stress_by_estimate.into_values() {
        let mut entry = accum.template;
        entry.fingers = i32::try_from(accum.fingers)
            .map_err(|_| Error::new("extracted finger count exceeds i32"))?;
        entry.children = accum.targets.into_iter().collect();
        aggregated_stressed.push(entry);
    }

    // 5. Build SpecReport.child_forms and SpecReport.resting.
    let mut recorded_forms = Vec::with_capacity(children_by_field.len());
    for (&field, &child) in &children_by_field {
        let placed = placed_counts[field] > 0;
        if placed {
            let child_pkg = child.block.dut.testbench.as_option().unwrap();
            let child_report = child.block.report.as_option().unwrap();
            let (lvs_cell, lvs_gds_sha256) = match child.form {
                FormKind::Extracted => {
                    let child_lvs = child_report.lvs.as_option().unwrap();
                    (child_lvs.cell.clone(), child_lvs.gds_sha256.clone())
                }
                FormKind::Schematic => (String::new(), String::new()),
            };
            recorded_forms.push(ChildForm {
                field: field.to_owned(),
                target: child.target.clone(),
                form: child.form.to_proto().into(),
                module: child_pkg.top.clone(),
                lvs_cell,
                lvs_gds_sha256,
                resting: child_report.resting.clone(),
                children: child_report.child_forms.clone(),
                unplaced: false,
                ..Default::default()
            });
        } else {
            recorded_forms.push(ChildForm {
                field: field.to_owned(),
                target: child.target.clone(),
                form: child.form.to_proto().into(),
                unplaced: true,
                ..Default::default()
            });
        }
    }

    let mut resting = Vec::new();
    resting.push(child_forms_resting_lead(base, &recorded_forms));
    if parent_own_has_mosfets {
        resting.extend(parent_report.resting.iter().cloned());
    }
    for form in &recorded_forms {
        if form.unplaced {
            continue;
        }
        for line in &form.resting {
            resting.push(format!("{}: {line}", form.field));
        }
    }

    // Merge stress coefficient tables from parent and placed children.
    let cells = merge_stress_cells(
        &parent.cells,
        children_by_field
            .iter()
            .filter(|(field, _)| placed_counts[**field] > 0)
            .map(|(field, child)| (*field, child.block.cells.as_slice())),
    )?;

    // 6. Assemble spliced BlockUnderTest, keeping parent schematic,
    //    parameters, requirements, mismatches, coupling, facts, taken.
    let mut out = parent;
    out.dut = MessageField::some(compile::Fixture {
        testbench: MessageField::some(spliced_pkg),
        annotated: spliced_annotated,
        ..Default::default()
    });
    out.cells = cells;
    out.area = MessageField::none();
    out.width = MessageField::none();
    out.cases.clear();
    let report = out.report.get_or_insert_default();
    report.module = new_top_name;
    report.netlist = spec_report::Netlist::SCHEMATIC.into();
    report.lvs = MessageField::none();
    report.child_forms = recorded_forms;
    report.resting = resting;
    report.stressed = aggregated_stressed;
    Ok(out)
}

fn run<I: IntoIterator<Item = String>>(argv: I) -> Result<(), Error> {
    let args = parse_args(argv)?;
    let parent: BlockUnderTest = read_proto(&args.parent, "parent BlockUnderTest")?;
    let declarations: Declarations = read_proto(&args.declarations, "Declarations")?;
    let mut children = Vec::with_capacity(args.children.len());
    for child in &args.children {
        let mut block: BlockUnderTest = read_proto(
            &child.path,
            &format!("child {} BlockUnderTest", child.field),
        )?;
        if child.form == FormKind::Extracted {
            own_module(&mut block, &child.target);
        }
        children.push(ChildInput {
            field: child.field.clone(),
            form: child.form,
            target: child.target.clone(),
            block,
        });
    }
    let spliced = splice(parent, &declarations, &children)?;
    let bytes = dut_records::encode_block_under_test(spliced);
    write_atomic(&args.out, &bytes)?;
    Ok(())
}

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
