// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Pure-Rust deck compiler: a simulation's deck, its session's request and
//! what its plan records of it, with `ledare/pdk/section_files.py`'s
//! sections and `ledare/sim/kernel.py`'s constants and `digest` (the deck
//! emission that `ledare/sim/simulator.py` did until step 8 deleted it).
//!
//! Operates directly on `compile.proto`, `circuit.proto`, `pdk.proto`,
//! `cell_devices.proto`, and `session.proto` with no dependency on
//! `//ledare/spec`.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use buffa::Message;
use cell_devices_rust_proto::ledare::CellDevices;
use circuit::canonical;
use circuit_rust_proto::ledare::{Device, Module, Package, SourceValue, device, module, port};
use ledare_literals::quoted;
use pdk_rust_proto::ledare::ResistorClass;
use simulation_rust_proto::ledare::{Corner, PassiveCorner};

use crate::process::Process;
use session_buffa_proto::ledare::sim::{Output, SessionRequest};
use sha2::{Digest as _, Sha256};

use crate::adapt::{
    Analysis, Condition, ExtractedFixture, MatrixSolver, Simulation, SimulatorConfig,
    TYPICAL_PASSIVE_CORNER, device_kind_label, driven,
};
use crate::body::Body;
use crate::gradient::Place;
use crate::mismatch::{Dealer, SIGN};
use crate::netlister::{self, CircuitContext};
use crate::readback::{self, join_posix};
use crate::spice_writer::{self, SpiceCache};
use crate::stored::{startup_line, stored};
use crate::stress::{Mosfets, Stressed};
use crate::tolerances::{
    DEFAULT_RELTOL, DEFAULT_RELTOL_OPTION, DEFAULT_VNTOL_OPTION, GRADIENT_STATIC_OPTIONS,
    GRADIENT_STATIC_RELTOL, STATIC_RELTOL, STATIC_RELTOL_OPTION,
};

/// Solver-kernel placeholder for the PDK models directory (`kernel.py`'s
/// `MODELS`), the kernel's own (`deck_words`).
pub const MODELS_PLACEHOLDER: &str = deck_words::MODELS;

/// Solver-kernel placeholder for the session output directory (`kernel.py`'s
/// `OUTPUT`), the kernel's own (`deck_words`).
pub const OUTPUT_PLACEHOLDER: &str = deck_words::OUTPUT;

/// Noise vectors saved whenever a deck runs a `Noise` analysis.
pub const NOISE_VECTORS: [&str; 4] = deck_words::NOISE_VECTORS;

/// Device quantities listed by every operating-point capture.
pub const LISTED: &str = "m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , \
    d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i";

/// Maximum number of vector names per `save` line of the
/// capture, and of an analysis's list longer than [`SAVE_ARGUMENTS`].
pub const SAVED_PER_LINE: usize = 40;

/// Most arguments that ngspice's `save` takes (`LOTS` in its `cpdefs.h`): it
/// refuses a longer line whole, with "save: too many args.", and saves none of
/// its names.
pub const SAVE_ARGUMENTS: usize = 1000;

/// Maximum Unicode character length of a saved vector name.
pub const SAVED_LONGEST: usize = 500;

/// Log file for the capture's operating point.
pub const CAPTURE_LOG: &str = "ledare_capture.log";

/// Plot prefix of a noise analysis's integrated totals plot.
pub const NOISE_TOTALS: &str = "integrated noise";

/// Terminal lines of every deck.
pub const DECK_END: &str = ".endc\n.end\n";

/// The option that selects SPARSE, before an analysis that doesn't solve on
/// the deck's solver, KLU: a `Noise` analysis, a transient that names SPARSE
/// (`Tran.solver`) and the operating point kept after either.
pub const SPARSE_OPTION: &str = "option sparse";

/// The option that restores the deck's solver, KLU, after such an analysis,
/// as ngspice keeps its solver across analyses and a session's requests.
pub const KLU_OPTION: &str = "option klu";

/// The option by which a deck saves every BSIM4 device's currents, the
/// line before its control section where a simulation asks for them
/// (`Simulation.device_currents`; `channels.py`'s `_OPTION`).
pub const DEVICE_CURRENTS_OPTION: &str = ".options savecurrents_bsim4";

/// Control-section command that disables ngspice's transient operating-point
/// fallback while keeping the direct Newton solve, gmin stepping, and source
/// stepping (`com_optran` with step size 0).
pub const OPTRAN_OFF: &str = "optran 1 1 1 0 0 0";

/// The file that holds `section` of `library` in Ledare's model copies
/// (`ledare/pdk/section_files.py`'s `section_file`).
pub fn section_file(library: &str, section: &str) -> String {
    format!("{library}.{}.section", section.to_lowercase())
}

/// Decodes a compiled `ledare.CellDevices` binary protobuf into a map from
/// lower-cased cell name to flattened ngspice device
/// names.
pub fn load_cell_devices(bytes: &[u8]) -> Result<HashMap<String, Vec<String>>, String> {
    let message = build_decode::decode::<CellDevices>(bytes)
        .map_err(|e| format!("decode cell_devices: {e}"))?;
    Ok(cell_devices_map(&message))
}

/// Extracts the lower-cased cell-name map from a decoded `ledare.CellDevices`
/// message.
pub fn cell_devices_map(message: &CellDevices) -> HashMap<String, Vec<String>> {
    message
        .cells
        .iter()
        .map(|c| (c.cell.to_lowercase(), c.devices.clone()))
        .collect()
}

/// Canonical SHA-256 hex digest of `request`'s deterministic protobuf bytes
/// (`ledare/sim/kernel.py`'s `digest`).
pub fn request_digest(request: &SessionRequest) -> String {
    let bytes = request.encode_to_vec();
    let hash = Sha256::digest(&bytes);
    let mut out = String::with_capacity(64);
    for byte in hash {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

impl Analysis {
    /// ngspice control command(s) for this analysis, in a session whose
    /// startup file holds no line.
    pub fn command(&self) -> String {
        self.command_under(&[])
    }

    /// ngspice control command(s) for this analysis, in a session whose
    /// startup file holds `spiceinit`, which decides what of a transient
    /// read from a later time ngspice stores (`stored`).
    pub fn command_under(&self, spiceinit: &[String]) -> String {
        match self {
            Self::Op => format!("{STATIC_RELTOL_OPTION}\nop"),
            Self::Dc {
                source,
                start,
                stop,
                step,
            } => format!(
                "{STATIC_RELTOL_OPTION}\ndc V{source} {} {} {}",
                ledare_literals::float(*start),
                ledare_literals::float(*stop),
                ledare_literals::float(*step),
            ),
            Self::Ac {
                start_hz,
                stop_hz,
                points_per_decade,
            } => format!(
                "{DEFAULT_RELTOL_OPTION}\nac dec {points_per_decade} {} {}",
                ledare_literals::float(*start_hz),
                ledare_literals::float(*stop_hz),
            ),
            Self::Tran {
                step_s,
                stop_s,
                max_step_s,
                read_from_s,
                method,
                solver,
            } => {
                let mut cmd = format!(
                    "tran {} {}",
                    ledare_literals::float(*step_s),
                    ledare_literals::float(*stop_s)
                );
                // tstart, from which ngspice stores the points, then tmax; a
                // transient stored whole writes the line that it wrote before
                // `read_from_s`, to the byte.
                let kept = stored(*step_s, *stop_s, *max_step_s, *read_from_s, spiceinit);
                if let Some(max_step) = kept.max_step_s {
                    let from = kept
                        .from_s
                        .map_or_else(|| "0".to_string(), ledare_literals::float);
                    let _ = write!(&mut cmd, " {from} {}", ledare_literals::float(max_step));
                }
                let options = format!(
                    "{DEFAULT_RELTOL_OPTION}\noption method={}",
                    method.ngspice_option(),
                );
                match solver {
                    MatrixSolver::Klu => format!("{options}\n{cmd}"),
                    MatrixSolver::Sparse => {
                        format!("{options}\n{SPARSE_OPTION}\n{cmd}\n{KLU_OPTION}")
                    }
                }
            }
            Self::Noise {
                output,
                source,
                start_hz,
                stop_hz,
                points_per_decade,
            } => format!(
                "{DEFAULT_RELTOL_OPTION}\nunset sqrnoise\n{SPARSE_OPTION}\n\
                 noise v({output}) V{source} dec {points_per_decade} {} {} 1\n\
                 {KLU_OPTION}\nsetplot previous",
                ledare_literals::float(*start_hz),
                ledare_literals::float(*stop_hz),
            ),
        }
    }

    /// The matrix solver that this analysis solves on, which the operating
    /// point kept after a request's last analysis solves on too
    /// (`captured`): the deck's, KLU, but of a `Noise` analysis, which
    /// ngspice 47 refuses on KLU, and of a transient that names SPARSE.
    pub fn solver(&self) -> MatrixSolver {
        match self {
            Self::Noise { .. } => MatrixSolver::Sparse,
            Self::Tran { solver, .. } => *solver,
            Self::Op | Self::Dc { .. } | Self::Ac { .. } => MatrixSolver::Klu,
        }
    }

    /// Expected lowercase ngspice raw plot prefix.
    pub fn plot_prefix(&self) -> &'static str {
        match self {
            Self::Op => "operating point",
            Self::Dc { .. } => "dc transfer characteristic",
            Self::Ac { .. } => "ac analysis",
            Self::Tran { .. } => "transient analysis",
            Self::Noise { .. } => "noise spectral density curves",
        }
    }
}

/// Tightens a static (`Op`/`Dc`) command's tolerances under a die gradient and
/// restores the default `vntol` after it.
pub fn converged(command: &str) -> Result<String, String> {
    let prefix = format!("{STATIC_RELTOL_OPTION}\n");
    let Some(rest) = command.strip_prefix(&prefix) else {
        return Err(format!(
            "a static analysis's command starts with {}: {}",
            quoted(STATIC_RELTOL_OPTION),
            quoted(command),
        ));
    };
    Ok(format!(
        "{GRADIENT_STATIC_OPTIONS}\n{rest}\n{DEFAULT_VNTOL_OPTION}"
    ))
}

/// Whether a deck of `analyses` may share a solver
/// session: operating points and AC analyses alone.
pub fn shares(analyses: &[Analysis]) -> bool {
    analyses
        .iter()
        .all(|a| matches!(a, Analysis::Op | Analysis::Ac { .. }))
}

/// Looks up `corner` and `passive_corner` in `pdk`'s
/// descriptor.
pub fn corner_sections<'a>(
    pdk: &'a Process,
    corner: &str,
    passive_corner: &str,
) -> Result<(&'a Corner, &'a PassiveCorner), String> {
    let simulation = &pdk.simulation;
    let Some(mosfets) = simulation.corners.iter().find(|c| c.name == corner) else {
        let known: Vec<&str> = simulation.corners.iter().map(|c| c.name.as_str()).collect();
        return Err(format!(
            "{} has no corner {}; it has {}",
            pdk.name,
            quoted(corner),
            known.join(", "),
        ));
    };
    let Some(passives) = mosfets
        .passive_corners
        .iter()
        .find(|c| c.name == passive_corner)
    else {
        let known: Vec<&str> = mosfets
            .passive_corners
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        return Err(format!(
            "{} has no passive corner {} with its corner {corner}; it has {}",
            pdk.name,
            quoted(passive_corner),
            known.join(", "),
        ));
    };
    Ok((mosfets, passives))
}

/// Exhaustive check for PDK resistors/capacitors.
fn cornered_passive(device: &Device) -> bool {
    match &device.kind {
        Some(device::Kind::PdkResistor(_) | device::Kind::PdkCapacitor(_)) => true,
        Some(
            device::Kind::Mosfet(_)
            | device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => false,
    }
}

/// Whether `package` may hold the PDK's resistors or
/// capacitors: any module of cards or any
/// `pdk_resistor` / `pdk_capacitor` device across `package.modules`.
pub fn pdk_passives(package: &Package) -> bool {
    for module in &package.modules {
        match &module.body {
            Some(module::Body::Cards(_)) => return true,
            Some(module::Body::Netlist(netlist))
                if netlist.devices.iter().any(cornered_passive) =>
            {
                return true;
            }
            Some(module::Body::Netlist(_)) | None => {}
        }
    }
    false
}

/// Whether `package` holds one of `pdk`'s diodes:
/// any `pdk_diode` device or any `X`/`D` card in a module of cards
/// naming one of `pdk.diode_classes`'s exact cells.
pub fn pdk_diodes(
    package: &Package,
    pdk: &Process,
    cache: &mut SpiceCache,
) -> Result<bool, String> {
    let cells: HashSet<&str> = pdk.diode_classes.iter().map(|c| c.cell.as_str()).collect();
    for module in &package.modules {
        match &module.body {
            Some(module::Body::Cards(_)) => {
                let written = cache.body(module, Some(pdk))?;
                for card in written.cards() {
                    if matches!(card.kind(), Some('X' | 'D'))
                        && card.cell().is_some_and(|c| cells.contains(c))
                    {
                        return Ok(true);
                    }
                }
            }
            Some(module::Body::Netlist(netlist))
                if netlist
                    .devices
                    .iter()
                    .any(|d| matches!(d.kind, Some(device::Kind::PdkDiode(_)))) =>
            {
                return Ok(true);
            }
            Some(module::Body::Netlist(_)) | None => {}
        }
    }
    Ok(false)
}

/// Exhaustive check for independent voltage/current source
/// value.
fn independent_source(device: &Device) -> Option<&SourceValue> {
    match &device.kind {
        Some(device::Kind::VoltageSource(vs)) => Some(&vs.value),
        Some(device::Kind::CurrentSource(is)) => Some(&is.value),
        Some(
            device::Kind::Mosfet(_)
            | device::Kind::PdkResistor(_)
            | device::Kind::PdkCapacitor(_)
            | device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => None,
    }
}

/// Sorted `(name, dc)` pairs of `top_module`'s independent
/// sources.
pub fn sources(top_module: &Module) -> Vec<(String, f64)> {
    let mut found: HashMap<&str, f64> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top_module.body {
        for device in &netlist.devices {
            if let Some(value) = independent_source(device) {
                found.insert(device.name.as_str(), value.dc);
            }
        }
    }
    let mut ordered: Vec<(String, f64)> = found
        .into_iter()
        .map(|(name, dc)| (name.to_string(), dc))
        .collect();
    ordered.sort_by(|a, b| a.0.cmp(&b.0));
    ordered
}

/// `alter <spice_name> dc = <value>` commands for `source_values` on
/// `top_module`.
pub fn source_commands(
    top_module: &Module,
    source_values: &[(String, f64)],
) -> Result<Vec<String>, String> {
    if source_values.is_empty() {
        return Ok(Vec::new());
    }
    let mut devices: HashMap<&str, &Device> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top_module.body {
        for device in &netlist.devices {
            devices.insert(device.name.as_str(), device);
        }
    }
    let mut commands = Vec::with_capacity(source_values.len());
    for (name, value) in source_values {
        let Some(&device) = devices.get(name.as_str()) else {
            return Err(format!(
                "source {} is not a top-level device of {}; use the exact schematic source name",
                quoted(name),
                top_module.name,
            ));
        };
        if independent_source(device).is_none() {
            return Err(format!(
                "source {} of {} is {}, not an independent voltage or current source",
                quoted(name),
                top_module.name,
                device_kind_label(device.kind.as_ref()),
            ));
        }
        let sname = spice_writer::spice_name(device, None)?;
        commands.push(format!(
            "alter {sname} dc = {}",
            ledare_literals::float(*value)
        ));
    }
    Ok(commands)
}

/// Returns `package` with its top module's independent sources' DC values set
/// to `0.0` and its top module renamed `<base>_<module_hash[:12]>` without
/// canonicalizing.
pub fn structure(package: &Package) -> Result<Package, String> {
    let mut copy = package.clone();
    let old_top = copy.top.clone();
    let Some(top_idx) = copy.modules.iter().position(|m| m.name == old_top) else {
        return Err(format!("the testbench has no module {}", quoted(&old_top)));
    };
    if let Some(module::Body::Netlist(netlist)) = &mut copy.modules[top_idx].body {
        for device in &mut netlist.devices {
            match &mut device.kind {
                Some(device::Kind::VoltageSource(vs)) => {
                    vs.value.get_or_insert_default().dc = 0.0;
                }
                Some(device::Kind::CurrentSource(is)) => {
                    is.value.get_or_insert_default().dc = 0.0;
                }
                Some(
                    device::Kind::Mosfet(_)
                    | device::Kind::PdkResistor(_)
                    | device::Kind::PdkCapacitor(_)
                    | device::Kind::PdkDiode(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => {}
            }
        }
    }
    let base = old_top
        .rsplit_once('_')
        .map_or(old_top.as_str(), |(prefix, _)| prefix);
    let hash = canonical::module_hash(&copy, &old_top).map_err(|e| e.to_string())?;
    let new_top = format!("{base}_{}", &hash[..12]);
    copy.modules[top_idx].name = new_top.clone();
    copy.top = new_top;
    Ok(copy)
}

/// Validates a `Noise` analysis's output net and voltage source on
/// `top_module`.
pub fn check_noise(top_module: &Module, output: &str, source: &str) -> Result<(), String> {
    let grounds: HashSet<&str> = top_module
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    let (nets, devices_slice): (&[String], &[Device]) = match &top_module.body {
        Some(module::Body::Netlist(netlist)) => (&netlist.nets, &netlist.devices),
        _ => (&[], &[]),
    };
    if !nets.iter().any(|n| n == output) {
        return Err(format!(
            "noise output {} is not a net of {}",
            quoted(output),
            top_module.name,
        ));
    }
    if grounds.contains(output) {
        return Err(format!(
            "noise output {} is ground of {}",
            quoted(output),
            top_module.name,
        ));
    }
    let mut devices: HashMap<&str, &Device> = HashMap::new();
    for device in devices_slice {
        devices.insert(device.name.as_str(), device);
    }
    let Some(&device) = devices.get(source) else {
        return Err(format!(
            "noise source {} is not a top-level device of {}; use the exact schematic source name",
            quoted(source),
            top_module.name,
        ));
    };
    let Some(device::Kind::VoltageSource(vs)) = &device.kind else {
        return Err(format!(
            "noise source {} of {} is {}, not a voltage source",
            quoted(source),
            top_module.name,
            device_kind_label(device.kind.as_ref()),
        ));
    };
    let ac_magnitude = vs.value.ac_magnitude;
    if !ac_magnitude.is_finite() || ac_magnitude == 0.0 {
        return Err(format!(
            "noise source {} of {} needs a nonzero finite AC magnitude, got {}",
            quoted(source),
            top_module.name,
            ledare_literals::float(ac_magnitude),
        ));
    }
    Ok(())
}

/// Refuses a `Noise` analysis if any module reachable from `package.top` holds
/// a PDK resistor whose class does not model thermal
/// noise.
pub fn check_noise_resistors(
    package: &Package,
    pdk: &Process,
    cache: &mut SpiceCache,
) -> Result<(), String> {
    let mut by_cell: HashMap<String, &ResistorClass> = HashMap::new();
    for rc in &pdk.resistor_classes {
        by_cell.insert(rc.cell.to_lowercase(), rc);
    }
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut placed: Vec<&str> = vec![package.top.as_str()];
    let mut seen: HashSet<&str> = HashSet::new();
    while let Some(name) = placed.pop() {
        if !seen.insert(name) {
            continue;
        }
        let Some(&module) = modules.get(name) else {
            continue;
        };
        match &module.body {
            Some(module::Body::Cards(_)) => {
                let written = cache.body(module, Some(pdk))?;
                for card in written.cards() {
                    if card.kind() != Some('X') {
                        continue;
                    }
                    if let Some(cell) = card.cell()
                        && let Some(&rc) = by_cell.get(&cell.to_lowercase())
                        && !rc.noise.thermal.unwrap_or(false)
                    {
                        let card_name = card.name().unwrap_or("");
                        return Err(format!(
                            "noise analysis refused: {}.{} is a resistor of {}'s class {} \
                             ({}), whose models do not give its thermal noise",
                            module.name,
                            card_name,
                            pdk.name,
                            quoted(&rc.name),
                            rc.cell,
                        ));
                    }
                }
            }
            Some(module::Body::Netlist(netlist)) => {
                for instance in &netlist.instances {
                    placed.push(instance.module.as_str());
                }
                for device in &netlist.devices {
                    let Some(device::Kind::PdkResistor(resistor)) = &device.kind else {
                        continue;
                    };
                    match by_cell.get(&resistor.cell.to_lowercase()) {
                        None => {
                            let label = if resistor.device_class.is_empty() {
                                resistor.cell.as_str()
                            } else {
                                resistor.device_class.as_str()
                            };
                            return Err(format!(
                                "noise analysis refused: {}.{} is a PDK resistor of unknown \
                                 class {} ({}) on {}, whose thermal noise is not verified",
                                module.name,
                                device.name,
                                quoted(label),
                                resistor.cell,
                                pdk.name,
                            ));
                        }
                        Some(&rc) if !rc.noise.thermal.unwrap_or(false) => {
                            return Err(format!(
                                "noise analysis refused: {}.{} is a resistor of {}'s class {} \
                                 ({}), whose models do not give its thermal noise",
                                module.name,
                                device.name,
                                pdk.name,
                                quoted(&rc.name),
                                rc.cell,
                            ));
                        }
                        Some(_) => {}
                    }
                }
            }
            None => {}
        }
    }
    Ok(())
}

/// The nodes of a module of cards as the netlister writes it: its pins and
/// its cards' nets.
fn nodes_from(written: &Body) -> HashSet<String> {
    let mut nodes: HashSet<String> = written.pins.iter().cloned().collect();
    for card in written.cards() {
        for node in card.nodes() {
            nodes.insert(node.to_string());
        }
    }
    nodes
}

/// Vectors saved for every analysis: top-level non-ground nets, top-level
/// voltage source currents, and resolved probe vectors.
pub fn saved(
    package: &Package,
    probes: &[String],
    pdk: Option<&Process>,
    cache: &mut SpiceCache,
) -> Result<Vec<String>, String> {
    let Some(top) = package.modules.iter().find(|m| m.name == package.top) else {
        return Err(format!(
            "the testbench has no module {}",
            quoted(&package.top)
        ));
    };
    let grounds: HashSet<&str> = top
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    let mut vectors = Vec::new();
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for net in &netlist.nets {
            if !grounds.contains(net.as_str()) {
                vectors.push(format!("v({net})"));
            }
        }
        for device in &netlist.devices {
            if matches!(device.kind, Some(device::Kind::VoltageSource(_))) {
                let sname = spice_writer::spice_name(device, None)?;
                vectors.push(format!("i({sname})"));
            }
        }
    }
    for probe in probes {
        let found = sim_compile_probed::probed_with(package, probe, |module| {
            Ok(nodes_from(&*cache.body(module, pdk)?))
        })?;
        vectors.push(found.vector);
    }
    Ok(vectors)
}

/// `save` lines of `names`, at most [`SAVED_PER_LINE`] names per line, dropping
/// names longer than [`SAVED_LONGEST`] Unicode scalar
/// values.
pub fn saves(names: &[String]) -> Vec<String> {
    let kept: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| name.chars().count() <= SAVED_LONGEST)
        .collect();
    kept.chunks(SAVED_PER_LINE)
        .map(|chunk| format!("save {}", chunk.join(" ")))
        .collect()
}

/// `save` lines of an analysis's `names`: one line while ngspice takes them on
/// one (at most [`SAVE_ARGUMENTS`]), which keeps the bytes of every deck that it
/// accepted, and otherwise lines of at most [`SAVED_PER_LINE`] names. No name is
/// dropped.
pub fn analysis_saves(names: &[String]) -> Vec<String> {
    if names.len() <= SAVE_ARGUMENTS {
        // An empty list too, as the line that it always was.
        return vec![format!("save {}", names.join(" "))];
    }
    names
        .chunks(SAVED_PER_LINE)
        .map(|chunk| format!("save {}", chunk.join(" ")))
        .collect()
}

/// Per-device noise total vectors for `devices` (`deck_words::noise_totals`).
pub fn noise_totals(devices: &[String]) -> Vec<String> {
    devices
        .iter()
        .flat_map(|device| deck_words::noise_totals(device))
        .collect()
}

/// That each of `vectors` is one that a deck saves as the kernel runs it
/// (`deck_words::is_vector`): a node's voltage of a net's name or a path to
/// one, a source's current, one of a noise analysis's own or a device's
/// noise total, each of the circuit's names; or why the deck is none, naming
/// the vector.
fn check_vectors<'a>(vectors: impl IntoIterator<Item = &'a String>) -> Result<(), String> {
    match vectors
        .into_iter()
        .find(|vector| !deck_words::is_vector(vector))
    {
        Some(vector) => Err(format!(
            "a deck would save {}, which isn't a vector that a deck saves: a node's voltage of a \
             net's name, a source's current or a device's noise total, of the circuit's names",
            quoted(vector)
        )),
        None => Ok(()),
    }
}

/// The card by which a deck includes `pdk`'s model file `path`, under
/// `root`; or why a deck includes no such file, naming it: one that isn't
/// under the model root on one line (`deck_words::is_model_path`), which the
/// kernel wouldn't run.
fn model_include(pdk: &Process, root: &str, path: &str) -> Result<String, String> {
    if !deck_words::is_model_path(path) {
        return Err(format!(
            "{}'s model file {} isn't a path under its root that a deck includes: relative, of \
             no `..`, and of no `\"` nor a control character",
            pdk.name,
            quoted(path)
        ));
    }
    Ok(deck_words::include(&join_posix(root, path)))
}

fn nets_within(
    modules: &HashMap<&str, &Module>,
    module: &Module,
    prefix: &str,
) -> Result<Vec<String>, String> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Ok(Vec::new());
    };
    let ports: HashSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
    let mut found: Vec<String> = netlist
        .nets
        .iter()
        .filter(|net| !ports.contains(net.as_str()))
        .map(|net| format!("{prefix}{net}"))
        .collect();
    for instance in &netlist.instances {
        let Some(&child) = modules.get(instance.module.as_str()) else {
            return Err(format!("KeyError: {}", quoted(&instance.module)));
        };
        let next_prefix = format!("{prefix}X{}.", instance.name);
        found.extend(nets_within(modules, child, &next_prefix)?);
    }
    Ok(found)
}

/// Internal net vectors saved by the operating-point
/// capture.
pub fn inner_nets(
    fixture: &ExtractedFixture,
    pdk: Option<&Process>,
    cache: &mut SpiceCache,
) -> Result<Vec<String>, String> {
    let modules: HashMap<&str, &Module> = fixture
        .testbench
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let Some(&top) = modules.get(fixture.testbench.top.as_str()) else {
        return Err(format!(
            "the testbench has no module {}",
            quoted(&fixture.testbench.top),
        ));
    };
    let mut vectors = Vec::new();
    let mut path: Vec<String> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn walk(
        module: &Module,
        path: &mut Vec<String>,
        modules: &HashMap<&str, &Module>,
        schematics: &HashMap<String, Package>,
        pdk: Option<&Process>,
        cache: &mut SpiceCache,
        vectors: &mut Vec<String>,
    ) -> Result<(), String> {
        match &module.body {
            Some(module::Body::Cards(_)) => {
                if let Some(schem_pkg) = schematics.get(&module.name) {
                    let nodes = nodes_from(&*cache.body(module, pdk)?);
                    let own: HashMap<&str, &Module> = schem_pkg
                        .modules
                        .iter()
                        .map(|m| (m.name.as_str(), m))
                        .collect();
                    let Some(&schem_top) = own.get(schem_pkg.top.as_str()) else {
                        return Err(format!(
                            "annotated schematic for module {} has no top module {}",
                            quoted(&module.name),
                            quoted(&schem_pkg.top),
                        ));
                    };
                    for net in nets_within(&own, schem_top, "")? {
                        if nodes.contains(&net) {
                            if path.is_empty() {
                                vectors.push(format!("v({net})"));
                            } else {
                                vectors.push(format!("v({}.{net})", path.join(".")));
                            }
                        }
                    }
                }
                Ok(())
            }
            Some(module::Body::Netlist(netlist)) => {
                if !path.is_empty() {
                    let ports: HashSet<&str> =
                        module.ports.iter().map(|p| p.name.as_str()).collect();
                    let prefix = path.join(".");
                    for net in &netlist.nets {
                        if !ports.contains(net.as_str()) {
                            vectors.push(format!("v({prefix}.{net})"));
                        }
                    }
                }
                for instance in &netlist.instances {
                    let Some(&child) = modules.get(instance.module.as_str()) else {
                        return Err(format!(
                            "the testbench has no module {}",
                            quoted(&instance.module),
                        ));
                    };
                    path.push(format!("x{}", instance.name));
                    walk(child, path, modules, schematics, pdk, cache, vectors)?;
                    path.pop();
                }
                Ok(())
            }
            None => Ok(()),
        }
    }

    walk(
        top,
        &mut path,
        &modules,
        &fixture.schematics,
        pdk,
        cache,
        &mut vectors,
    )?;
    Ok(vectors)
}

/// The tightest relative tolerance to which a deck of `analyses` solves an
/// operating point, of a die gradient's where `gradient`: each analysis's
/// own ([`Analysis::command_under`], [`converged`]), as the operating point
/// kept after the last of them is solved to its ([`captured`]).
pub fn least_reltol(analyses: &[Analysis], gradient: bool) -> f64 {
    analyses
        .iter()
        .map(|analysis| match analysis {
            Analysis::Op | Analysis::Dc { .. } if gradient => GRADIENT_STATIC_RELTOL,
            Analysis::Op | Analysis::Dc { .. } => STATIC_RELTOL,
            Analysis::Ac { .. } | Analysis::Tran { .. } | Analysis::Noise { .. } => DEFAULT_RELTOL,
        })
        .fold(f64::INFINITY, f64::min)
}

/// `write`, a control line that writes a plot with `all`, alone, or between
/// `set plainwrite` and `unset plainwrite` where `plain`, of a deck that holds
/// a switch (spice_writer.rs, `has_switch`): ngspice's `write <file> all`
/// writes a plot of one vector, as a deck whose every pin is its ground saves
/// of the switch's control's node alone, with a copy of it named `all` beside
/// it, which no net is, where a net named `all` may be; `plainwrite` writes a
/// plot's vectors as they are, and a plot of more than one vector to the same
/// bytes. It is unset after the write, as ngspice keeps it for the requests
/// after it in a session, and a deck of no switch writes as it did
/// (ledare/toolbox/ngspice/docs/decisions.md, "A switch is a behavioural
/// current source of its law, ...").
pub fn plotted(write: String, plain: bool) -> Vec<String> {
    if plain {
        vec![
            "set plainwrite".to_string(),
            write,
            "unset plainwrite".to_string(),
        ]
    } else {
        vec![write]
    }
}

/// Control lines for a seed's operating-point capture, its plot written
/// plainly where `plain` ([`plotted`]).
pub fn captured(
    last: &Analysis,
    gradient: bool,
    inner: &[String],
    save_lines: &[String],
    point: &str,
    listed: &str,
    plain: bool,
) -> Vec<String> {
    let (mut options, mut restore): (Vec<&str>, Vec<&str>) = match last {
        Analysis::Op | Analysis::Dc { .. } => (
            vec![if gradient {
                GRADIENT_STATIC_OPTIONS
            } else {
                STATIC_RELTOL_OPTION
            }],
            if gradient {
                vec![DEFAULT_VNTOL_OPTION]
            } else {
                Vec::new()
            },
        ),
        Analysis::Ac { .. } | Analysis::Tran { .. } | Analysis::Noise { .. } => {
            (vec![DEFAULT_RELTOL_OPTION], Vec::new())
        }
    };
    if last.solver() == MatrixSolver::Sparse {
        options.insert(0, SPARSE_OPTION);
        restore.push(KLU_OPTION);
    }
    let mut lines = Vec::new();
    lines.push("destroy all".to_string());
    lines.extend(saves(inner));
    lines.push("set ledare_status = $sim_status".to_string());
    lines.push(format!("set ledare_point = {point}"));
    lines.push(format!("set ledare_listed = {listed}"));
    lines.extend(options.into_iter().map(str::to_string));
    lines.push(format!("op >& {CAPTURE_LOG}"));
    lines.extend(restore.into_iter().map(str::to_string));
    lines.push("if $sim_status = 0".to_string());
    lines.extend(plotted("write $ledare_point all".to_string(), plain));
    lines.push("set show_exact".to_string());
    lines.push(format!("show {LISTED} > $ledare_listed"));
    lines.push("unset show_exact".to_string());
    lines.push("else".to_string());
    lines.push("let no_operating_point = 1".to_string());
    lines.push("setscale no_operating_point".to_string());
    lines.push("write $ledare_point no_operating_point".to_string());
    lines.push("echo no operating point > $ledare_listed".to_string());
    lines.push("end".to_string());
    lines.push("set sim_status = $ledare_status".to_string());
    lines.push("unset ledare_status ledare_point ledare_listed".to_string());
    if !inner.is_empty() {
        lines.push("delete all".to_string());
        lines.extend(save_lines.iter().cloned());
    }
    lines
}

fn readback_for(
    pdk: Option<&Process>,
    read_back: Option<readback::Source>,
) -> Result<Option<readback::Source>, String> {
    let Some(pdk) = pdk else {
        return Ok(None);
    };
    if !pdk.simulation.stress_subcircuits.is_set() {
        return Ok(None);
    }
    match read_back {
        Some(source) => Ok(Some(source)),
        None => Err(format!(
            "{}'s subcircuits take the scale of Ledare's estimate of each finger's stress, \
             but no source reads back what ngspice simulated of it (readback.SOURCE)",
            pdk.name,
        )),
    }
}

/// Output of deck emission.
#[derive(Clone, Debug, PartialEq)]
pub struct EmittedDeck {
    pub text: String,
    /// Character offset (`chars().count()`) where shared prefix ends, or `0`.
    pub shared: usize,
    /// Character offsets (`chars().count()`) of Monte Carlo seed seams.
    pub seams: Vec<usize>,
    pub dealer: Option<Dealer>,
    pub read: Vec<Output>,
    pub mosfets: Mosfets,
    pub captured: Vec<Output>,
}

/// Emits an ngspice deck and its metadata for `fixture` under `sim`, targeting
/// `directory` for output files and `root` for model
/// includes. With `device_currents`, the deck saves every BSIM4
/// device's currents too, its option the line before the control section, as
/// `channels.py`'s `channel_deck` edited it; [`lowered`] refuses such a deck
/// whose analyses share a session.
#[allow(clippy::too_many_arguments)]
pub fn emit_deck(
    fixture: &ExtractedFixture,
    sim: &SimulatorConfig,
    analyses: &[Analysis],
    probes: &[String],
    device_currents: bool,
    directory: &str,
    root: &str,
    pdk: Option<&Process>,
    read_back: Option<readback::Source>,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    stressed: &mut Vec<Stressed>,
    cache: &mut SpiceCache,
) -> Result<EmittedDeck, String> {
    if analyses.is_empty() {
        return Err("a simulation needs at least one analysis".to_string());
    }
    let Some(orig_top) = fixture
        .testbench
        .modules
        .iter()
        .find(|m| m.name == fixture.testbench.top)
    else {
        return Err(format!(
            "the testbench has no module {}",
            quoted(&fixture.testbench.top),
        ));
    };
    // Each switch's band holds its current within the tightest tolerance of
    // the deck's operating points.
    spice_writer::switch_bands(
        &fixture.testbench,
        least_reltol(analyses, sim.gradient.is_some()),
    )?;
    let plain = spice_writer::has_switch(&fixture.testbench);

    let is_shared = shares(analyses);
    let reading = readback_for(pdk, read_back)?;
    let package = if is_shared {
        structure(&fixture.testbench)?
    } else {
        fixture.testbench.clone()
    };

    let mut lines: Vec<String> = vec![
        format!("* ledare testbench {}", package.top),
        ".options klu klu_refine=apply klu_refine_kcl=on".to_string(),
    ];

    if let Some(pdk) = pdk {
        let simulation = &pdk.simulation;
        for include in &simulation.includes {
            lines.push(model_include(pdk, root, include)?);
        }
        let (mut corner, mut passives) = corner_sections(pdk, &sim.corner, &sim.passive_corner)?;
        if !pdk_passives(&fixture.testbench) {
            (corner, passives) = corner_sections(pdk, &sim.corner, TYPICAL_PASSIVE_CORNER)?;
        }
        let include_diodes = pdk_diodes(&fixture.testbench, pdk, cache)?;
        let diode_libs = if include_diodes {
            simulation.diodes.as_slice()
        } else {
            &[]
        };
        for section in simulation
            .always
            .iter()
            .chain(diode_libs.iter())
            .chain(corner.libs.iter())
            .chain(passives.libs.iter())
        {
            let own = section_file(&section.file, &section.section);
            lines.push(model_include(pdk, root, &own)?);
        }
    }

    for (name, value) in &sim.params {
        lines.push(format!(".param {name}={value}"));
    }
    lines.push(format!(
        ".temp {}",
        ledare_literals::float(sim.temperature_c)
    ));

    let places_vec: Option<Vec<(String, Vec<Place>)>> = if sim.gradient.is_some() {
        let mut found = fixture.places_for_gradient()?.to_vec();
        if fixture.testbench.top != package.top
            && let Some(pos) = found
                .iter()
                .position(|(name, _)| *name == fixture.testbench.top)
        {
            let (_, entry_places) = found.remove(pos);
            found.push((package.top.clone(), entry_places));
        }
        Some(found)
    } else {
        None
    };

    let mismatch_models = sim.mismatch && sim.seed > 0 && pdk.is_some();
    let mut dealer: Option<Dealer> = if mismatch_models {
        Some(Dealer::default())
    } else {
        None
    };
    if reading.is_some()
        && dealer.is_none()
        && let Some(pdk) = pdk
    {
        let param_set: HashSet<(&str, &str)> = sim
            .params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let has_mismatch_param = pdk
            .simulation
            .mismatch_params
            .iter()
            .any(|p| param_set.contains(&(p.name.as_str(), p.value.as_str())));
        if has_mismatch_param {
            return Err(format!(
                "on {}, whose subcircuits take the scale of Ledare's estimate of each \
                 finger's stress, a sample's mismatch is dealt (mismatch=True), as the \
                 read-back of what ngspice simulated separates it from the stress so: its \
                 models' own draws it can't",
                pdk.name,
            ));
        }
    }

    let has_noise = analyses.iter().any(|a| matches!(a, Analysis::Noise { .. }));
    if has_noise && pdk.is_some() && cell_devices.is_none() {
        let name = pdk.map_or("", |p| p.name.as_str());
        return Err(format!(
            "{name} has no file of the devices of its subcircuit cells; \
             supply cell_devices for Noise analyses"
        ));
    }

    let mut counted: Vec<Mosfets> = Vec::new();
    let mut devices: Vec<String> = Vec::new();
    let has_dealer = dealer.is_some();
    let circuit = {
        let mut ctx = CircuitContext {
            gradient: sim.gradient.as_ref(),
            places: places_vec.as_deref(),
            dealer: dealer.as_mut(),
            units: if has_dealer {
                Some(&fixture.units)
            } else {
                None
            },
            estimated: &sim.estimated,
            stress_scales: Some(&fixture.stress_scales),
            stressed: Some(stressed),
            counted: Some(&mut counted),
            devices: if has_noise { Some(&mut devices) } else { None },
            cell_devices: if has_noise && pdk.is_some() {
                cell_devices
            } else {
                None
            },
            cache: Some(cache),
        };
        netlister::circuit(&package, pdk, &mut ctx)?
    };

    if let Some(ref d) = dealer {
        lines.push(format!(".param {SIGN}=1"));
        for draw in &d.draws {
            lines.push(format!(".param {}=0", draw.parameter));
        }
    }
    lines.push(String::new());
    lines.push(circuit);
    if device_currents {
        lines.push(DEVICE_CURRENTS_OPTION.to_string());
    }
    lines.push(".control".to_string());
    lines.push("set filetype=binary".to_string());
    lines.push(OPTRAN_OFF.to_string());

    for analysis in analyses {
        if let Analysis::Noise { output, source, .. } = analysis {
            check_noise(orig_top, output, source)?;
        }
    }
    if has_noise && let Some(pdk) = pdk {
        check_noise_resistors(&fixture.testbench, pdk, cache)?;
    }

    let mut saved_vectors = saved(&fixture.testbench, probes, pdk, cache)?;
    if has_noise {
        saved_vectors.extend(NOISE_VECTORS.iter().map(|s| (*s).to_string()));
    }
    let totals = if has_noise {
        noise_totals(&devices)
    } else {
        Vec::new()
    };
    let inner = inner_nets(fixture, pdk, cache)?;
    check_vectors(saved_vectors.iter().chain(&totals).chain(&inner))?;
    let mut save_lines = analysis_saves(&saved_vectors);
    save_lines.extend(saves(&totals));

    let seeds = sim.seeds()?;
    let mut parts: Vec<String> = Vec::new();
    let cut = |parts: &mut Vec<String>, lines: &mut Vec<String>| {
        let mut chunk = String::new();
        for line in lines.drain(..) {
            chunk.push_str(&line);
            chunk.push('\n');
        }
        parts.push(chunk);
    };

    let startup_lines = match pdk {
        Some(p) => startup(p)?,
        None => Vec::new(),
    };
    let mut read_outputs: Vec<Output> = Vec::new();
    let mut captured_outputs: Vec<Output> = Vec::new();
    let base_source_cmds = if is_shared {
        Some(source_commands(orig_top, &sources(orig_top))?)
    } else {
        None
    };

    for &seed in &seeds {
        if seed != 0 {
            lines.push(format!("setseed {seed}"));
            if let Some(ref d) = dealer {
                lines.push(format!("alterparam {SIGN}=1"));
                for draw in &d.draws {
                    lines.push(format!(
                        "alterparam {}={}",
                        draw.parameter,
                        ledare_literals::float(draw.value(seed)),
                    ));
                }
            }
            lines.push("mc_source".to_string());
        }
        lines.extend(save_lines.iter().cloned());
        if is_shared {
            cut(&mut parts, &mut lines);
            if let Some(ref cmds) = base_source_cmds {
                lines.extend(cmds.iter().cloned());
            }
        }
        for (index, analysis) in analyses.iter().enumerate() {
            lines.push("destroy all".to_string());
            let mut command = analysis.command_under(&startup_lines);
            if sim.gradient.is_some() && matches!(analysis, Analysis::Op | Analysis::Dc { .. }) {
                command = converged(&command)?;
            }
            lines.push(command);
            lines.extend(plotted(
                format!(
                    "write {} all",
                    join_posix(directory, &deck_words::plot(seed, index)),
                ),
                plain,
            ));
            if matches!(analysis, Analysis::Noise { .. }) {
                let totals = deck_words::noise_plot(seed, index);
                lines.push("setplot next".to_string());
                lines.extend(plotted(
                    format!("write {} all", join_posix(directory, &totals)),
                    plain,
                ));
                captured_outputs.push(Output {
                    name: totals,
                    plot_prefix: NOISE_TOTALS.to_string(),
                    text: false,
                    ..Default::default()
                });
            }
        }
        let point = deck_words::point(seed);
        let listed = deck_words::listing(seed);
        let last = analyses.last().expect("analyses checked non-empty");
        lines.extend(captured(
            last,
            sim.gradient.is_some(),
            &inner,
            &save_lines,
            &join_posix(directory, &point),
            &join_posix(directory, &listed),
            plain,
        ));
        captured_outputs.push(Output {
            name: point,
            plot_prefix: Analysis::Op.plot_prefix().to_string(),
            text: false,
            ..Default::default()
        });
        captured_outputs.push(Output {
            name: listed,
            plot_prefix: String::new(),
            text: true,
            ..Default::default()
        });
        if is_shared && seed != 0 {
            cut(&mut parts, &mut lines);
        }
        if let Some(rb) = reading {
            let seed_str = seed.to_string();
            for tag in readback::tags(seed, dealer.is_some()) {
                if tag != seed_str {
                    lines.push(format!("alterparam {SIGN}=-1"));
                    lines.push("mc_source".to_string());
                }
                let written = rb.written(&tag, directory);
                lines.push("destroy all".to_string());
                lines.extend(written.commands);
                read_outputs.extend(written.outputs);
            }
        }
    }
    cut(&mut parts, &mut lines);

    let mut ends: Vec<usize> = Vec::with_capacity(parts.len());
    let mut acc: usize = 0;
    for part in &parts {
        acc += part.chars().count();
        ends.push(acc);
    }
    let mut text: String = parts.concat();
    text.push_str(DECK_END);
    let shared_len = if is_shared { ends[0] } else { 0 };
    let seams = if is_shared && seeds.as_slice() != [0] {
        ends[1..ends.len() - 1].to_vec()
    } else {
        Vec::new()
    };

    let mosfets = counted.into_iter().next().unwrap_or_default();
    Ok(EmittedDeck {
        text,
        shared: shared_len,
        seams,
        dealer,
        read: read_outputs,
        mosfets,
        captured: captured_outputs,
    })
}

/// Output of lowering a simulation into a solver
/// `SessionRequest`.
#[derive(Clone, Debug, PartialEq)]
pub struct Lowered {
    pub request: SessionRequest,
    pub shared: usize,
    pub seams: Vec<usize>,
    pub estimates: Vec<String>,
    pub added: Vec<String>,
    pub stressed: Vec<Stressed>,
    pub read_back: String,
    pub mosfets: usize,
    pub fingers: usize,
}

/// `pdk`'s startup lines as a request of its holds them, each canonical
/// (`stored::startup_line`); or why it has none of them: one that sets
/// `soacheck`, which a deck that includes its library sections' files
/// doesn't honour, or one but the startup line that Ledare supports.
pub fn startup(pdk: &Process) -> Result<Vec<String>, String> {
    let lines = &pdk.simulation.spiceinit;
    if lines.iter().any(|line| contains_soacheck_ignorecase(line)) {
        return Err(format!(
            "{}'s spiceinit sets soacheck, which a deck that includes its library sections' \
             files doesn't honour",
            pdk.name,
        ));
    }
    lines
        .iter()
        .map(|line| {
            startup_line(line).map_err(|error| format!("{}'s spiceinit: {error}", pdk.name))
        })
        .collect()
}

/// Matches Python's `re.search(r"soacheck", line, re.IGNORECASE)` across all
/// Unicode scalar values.
///
/// Under Python's Unicode simple case folding (`re.IGNORECASE`), the only
/// non-ASCII code points matching any letter of `"soacheck"` are U+017F
/// (`'ſ'`, LATIN SMALL LETTER LONG S -> `'s'`) and U+212A (`'K'`, KELVIN SIGN
/// -> `'k'`).
fn contains_soacheck_ignorecase(line: &str) -> bool {
    const NEEDLE: [char; 8] = ['s', 'o', 'a', 'c', 'h', 'e', 'c', 'k'];
    let folded: Vec<char> = line
        .chars()
        .map(|c| match c {
            '\u{017f}' => 's',
            '\u{212a}' => 'k',
            other => other.to_ascii_lowercase(),
        })
        .collect();
    folded.windows(NEEDLE.len()).any(|w| w == NEEDLE)
}

/// Lowers `fixture` and `analyses` under `sim` into a canonical
/// [`SessionRequest`] and its metadata,
/// saving every BSIM4 device's currents too with `device_currents`, which
/// refuses analyses that share a session (as `channels.py`'s
/// `ChannelSimulation.lowered` did).
#[allow(clippy::too_many_arguments)]
pub fn lowered(
    fixture: &ExtractedFixture,
    sim: &SimulatorConfig,
    analyses: &[Analysis],
    probes: &[String],
    device_currents: bool,
    pdk: Option<&Process>,
    read_back: Option<readback::Source>,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    cache: &mut SpiceCache,
) -> Result<Lowered, String> {
    let Some(top) = fixture
        .testbench
        .modules
        .iter()
        .find(|m| m.name == fixture.testbench.top)
    else {
        return Err(format!(
            "the testbench has no module {}",
            quoted(&fixture.testbench.top),
        ));
    };
    if top.kind.as_known() != Some(module::Kind::TESTBENCH) {
        return Err(format!("{} is not a testbench", top.name));
    }
    if analyses.is_empty() {
        return Err("a simulation needs at least one analysis".to_string());
    }

    let mut stressed: Vec<Stressed> = Vec::new();
    let deck = emit_deck(
        fixture,
        sim,
        analyses,
        probes,
        device_currents,
        OUTPUT_PLACEHOLDER,
        MODELS_PLACEHOLDER,
        pdk,
        read_back,
        cell_devices,
        &mut stressed,
        cache,
    )?;

    let spiceinit = match pdk {
        Some(p) => startup(p)?,
        None => Vec::new(),
    };

    let seeds = sim.seeds()?;
    let mut outputs =
        Vec::with_capacity(seeds.len() * analyses.len() + deck.captured.len() + deck.read.len());
    for &seed in &seeds {
        for (index, analysis) in analyses.iter().enumerate() {
            outputs.push(Output {
                name: deck_words::plot(seed, index),
                plot_prefix: analysis.plot_prefix().to_string(),
                text: false,
                ..Default::default()
            });
        }
    }
    outputs.extend(deck.captured);
    outputs.extend(deck.read);

    let request = SessionRequest {
        deck: deck.text,
        spiceinit,
        outputs,
        ..Default::default()
    };

    let reading = readback_for(pdk, read_back)?;
    let (estimates, added) = match deck.dealer {
        Some(d) => (
            d.estimates.into_iter().collect(),
            d.added.into_iter().collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    // After every other refusal of the lowering, as channels.py's
    // `ChannelSimulation` refused what its `super().lowered()` lowered.
    if device_currents && deck.shared > 0 {
        return Err("a channels' simulation shares no session".to_string());
    }

    Ok(Lowered {
        request,
        shared: deck.shared,
        seams: deck.seams,
        estimates,
        added,
        stressed,
        read_back: reading.map(|r| r.name().to_string()).unwrap_or_default(),
        mosfets: deck.mosfets.instances,
        fingers: deck.mosfets.fingers,
    })
}

/// Complete compiled simulation ready to be packed into `PlannedSimulation`
/// (`framework/protocol.py`'s `planned`, without any `//ledare/spec` dependency).
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    pub request: SessionRequest,
    pub digest: String,
    pub seed: u32,
    pub commands: Vec<String>,
    pub plot_prefixes: Vec<String>,
    pub mismatch_models: bool,
    pub shared: usize,
    pub seams: Vec<usize>,
    pub estimates: Vec<String>,
    pub added: Vec<String>,
    pub read_back: String,
    pub mosfets: usize,
    pub fingers: usize,
    pub stressed: Vec<Stressed>,
    pub probes: Vec<String>,
}

/// Compiles one planned `simulation` of `fixture` at `condition` on `pdk`
/// (`framework/protocol.py`'s `planned`).
pub fn compile_simulation(
    fixture: &ExtractedFixture,
    condition: &Condition,
    simulation: &Simulation,
    pdk: &Process,
    read_back: Option<readback::Source>,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    cache: &mut SpiceCache,
) -> Result<Compiled, String> {
    if simulation.analyses.is_empty() {
        return Err("a simulation needs at least one analysis".to_string());
    }
    let sim_cfg = condition.simulator_config(pdk)?;
    let driven_fixture = driven(fixture, &simulation.drives)?;
    let lowered = lowered(
        &driven_fixture,
        &sim_cfg,
        &simulation.analyses,
        &simulation.probes,
        simulation.device_currents,
        Some(pdk),
        read_back,
        cell_devices,
        cache,
    )?;
    let digest = request_digest(&lowered.request);
    let mut stressed = lowered.stressed;
    stressed.sort_by(|a, b| a.module.cmp(&b.module));
    for found in &mut stressed {
        found.scales.sort_by(f64::total_cmp);
    }
    let commands = simulation.analyses.iter().map(Analysis::command).collect();
    let plot_prefixes = simulation
        .analyses
        .iter()
        .map(|a| a.plot_prefix().to_string())
        .collect();

    Ok(Compiled {
        request: lowered.request,
        digest,
        seed: condition.sample,
        commands,
        plot_prefixes,
        mismatch_models: sim_cfg.mismatch_models,
        shared: lowered.shared,
        seams: lowered.seams,
        estimates: lowered.estimates,
        added: lowered.added,
        read_back: lowered.read_back,
        mosfets: lowered.mosfets,
        fingers: lowered.fingers,
        stressed,
        probes: simulation.probes.clone(),
    })
}
