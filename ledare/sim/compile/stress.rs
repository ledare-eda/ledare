// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ledare's estimate of each MOSFET finger's diffusion stress (port of
//! `ledare/sim/stress.py` and `ledare/sim/spice_writer.py`'s `_stress` and
//! `_counted`).

use std::collections::HashSet;

use external_spice::Spice;
use pdk_rust_proto::ledare::Pdk;
use python_format::{float_repr, repr};

/// The instance parameter of each MOSFET subcircuit carrying Ledare's stress
/// estimate (`ledare/sim/stress.py`'s `PARAMETER`).
pub const PARAMETER: &str = "ledare_stress";

/// The subcircuit `.param` holding the Vth0 shift in volts (`THRESHOLD`).
pub const THRESHOLD: &str = "ledare_stress_dvth0";

/// The subcircuit `.param` holding the mobility multiplier (`MOBILITY`).
pub const MOBILITY: &str = "ledare_stress_mulu0";

/// BSIM4's stress coefficients of one class and polarity, and the reference
/// diffusion length against which they shift a finger (`stress.Coefficients`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub kvth0: f64,
    pub ku0: f64,
    pub wkvth0: f64,
    pub wku0: f64,
    pub reference: f64,
}

/// The rise of the Vth0 of a finger `w` wide and `l` long whose active area
/// runs `sa` and `sb` from its gate's edge (all in metres), in volts, and the
/// factor of its mobility, with the coefficients times `scale`
/// (`ledare/sim/stress.py`'s `shift`).
pub fn shift(c: &Coefficients, w: f64, l: f64, sa: f64, sb: f64, scale: f64) -> (f64, f64) {
    let od = 1.0 / (sa + l / 2.0) + 1.0 / (sb + l / 2.0);
    let reference = 2.0 / (c.reference + l / 2.0);
    let vth = scale * c.kvth0 / (1.0 + c.wkvth0 / w) * (od - reference);
    let ku0 = scale * c.ku0 / (1.0 + c.wku0 / w);
    (vth, (1.0 + ku0 * od) / (1.0 + ku0 * reference))
}

/// A finite number as parenthesized SPICE text matching Python's
/// `f"({float(value)!r})"` (`ledare/sim/stress.py`'s `_written`).
pub fn written(value: f64) -> Result<String, String> {
    if !value.is_finite() {
        return Err(format!("not a finite number: {}", float_repr(value)));
    }
    Ok(format!("({})", float_repr(value)))
}

/// [`shift`] as `.param` lines of a subcircuit whose parameters `w`, `l`,
/// `sa`, `sb` and `nf` are in `length_unit_m` metres and [`PARAMETER`] is the
/// scale (`ledare/sim/stress.py`'s `lines`).
pub fn lines(c: &Coefficients, length_unit_m: f64) -> Result<Vec<String>, String> {
    let on = format!("{PARAMETER}_on");
    let od = format!("{PARAMETER}_od");
    let reference = format!("{PARAMETER}_odref");
    let ku0 = format!("{PARAMETER}_ku0");
    let ref_val = written(c.reference / length_unit_m)?;
    let kvth0_val = written(c.kvth0 / length_unit_m)?;
    let wkvth0_val = written(c.wkvth0 / length_unit_m)?;
    let ku0_val = written(c.ku0 / length_unit_m)?;
    let wku0_val = written(c.wku0 / length_unit_m)?;
    Ok(vec![
        format!(".param {on}='((sa>0)&&(sb>0)&&(nf==1))?{PARAMETER}:0'"),
        format!(".param {od}='1/(sa+l/2)+1/(sb+l/2)'"),
        format!(".param {reference}='2/({ref_val}+l/2)'"),
        format!(".param {THRESHOLD}='{on}*{kvth0_val}/(1+{wkvth0_val}/w)*({od}-{reference})'"),
        format!(".param {ku0}='{on}*{ku0_val}/(1+{wku0_val}/w)'"),
        format!(".param {MOBILITY}='(1+{ku0}*{od})/(1+{ku0}*{reference})'"),
    ])
}

/// How many fingers of `spice` an estimate of `cells` shifts (or would, where
/// a block declines it): each `X` card of one of `cells` whose `sa` and `sb`
/// are above 0 (`ledare/sim/stress.py`'s `fingers`). Refuses any matching
/// device missing `sa` or `sb`.
pub fn fingers(spice: &Spice, cells: &HashSet<String>) -> Result<usize, String> {
    let mut found = 0;
    for card in spice.cards() {
        let Some(kind) = card.kind() else {
            continue;
        };
        let Some(cell) = card.cell() else {
            continue;
        };
        if kind != 'X' || !cells.contains(cell) {
            continue;
        }
        let name = card.name().unwrap_or("");
        let params = card.parameters();
        let read_param = |key: &str| -> Result<f64, String> {
            let Some((_, value)) = params.iter().find(|(k, _)| *k == key) else {
                return Err(format!(
                    "{}: line {}: {name} has no {}",
                    spice.subckt,
                    card.line,
                    repr(key),
                ));
            };
            external_spice::number(value, 0).map_err(|error| error.to_string())
        };
        let sa = read_param("sa")?;
        let sb = read_param("sb")?;
        if sa > 0.0 && sb > 0.0 {
            found += 1;
        }
    }
    Ok(found)
}

/// What a netlist writes of Ledare's estimate of each finger's stress in a
/// module of SPICE text (`ledare/sim/spice_writer.py`'s `Stressed`).
#[derive(Clone, Debug, PartialEq)]
pub struct Stressed {
    pub module: String,
    pub instances: usize,
    pub scaled: usize,
    pub scales: Vec<f64>,
}

/// The MOSFET instances and stress-eligible fingers that a netlist writes for
/// a module (`ledare/sim/spice_writer.py`'s `Mosfets`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mosfets {
    pub instances: usize,
    pub fingers: usize,
}

/// The cells of `pdk`'s MOSFET classes, in lower case (`_class_cells`).
pub fn class_cells(pdk: &Pdk) -> HashSet<String> {
    let mut cells = HashSet::new();
    for device_class in &pdk.device_classes {
        cells.insert(device_class.nmos.cell.to_lowercase());
        cells.insert(device_class.pmos.cell.to_lowercase());
    }
    cells
}

/// Writes `scale` of Ledare's estimate of each finger's stress on each of
/// `cards` (the words of `spice`'s element cards) that instantiates a cell of
/// `pdk`'s MOSFET classes, and appends a [`Stressed`] record to `written` when
/// any instance was scaled (`ledare/sim/spice_writer.py`'s `_stress`).
pub fn apply_stress(
    module: &str,
    spice: &Spice,
    cards: &mut [Vec<String>],
    pdk: Option<&Pdk>,
    scale: Option<f64>,
    written: Option<&mut Vec<Stressed>>,
) -> Result<(), String> {
    let has_stress_subcircuits = pdk.is_some_and(|p| p.simulation.stress_subcircuits.is_set());
    if !has_stress_subcircuits {
        if scale.is_some() {
            return Err(format!(
                "{module} has a scale of Ledare's estimate of the stress, but the \
                 PDK's subcircuits take none (Simulation.stress_subcircuits)"
            ));
        }
        return Ok(());
    }
    let pdk = pdk.expect("has_stress_subcircuits requires a PDK");
    let cells = class_cells(pdk);
    if cells.contains(&spice.subckt.to_lowercase()) {
        return Err(format!(
            "{module}'s text defines {}, a MOSFET of the PDK's classes, in place \
             of the subcircuit that holds Ledare's estimate of the stress",
            spice.subckt
        ));
    }
    let spice_cards: Vec<&external_spice::Card> = spice.cards().collect();
    if spice_cards.len() != cards.len() {
        return Err(format!(
            "{module}: expected {} cards to apply stress, got {}",
            spice_cards.len(),
            cards.len()
        ));
    }
    let mut instances = 0usize;
    let mut scaled = 0usize;
    let mut scales: Vec<f64> = Vec::new();
    for (card, words) in spice_cards.into_iter().zip(cards.iter_mut()) {
        let name = card.name().unwrap_or("");
        let cell = card.cell().unwrap_or("");
        if !name.starts_with('X') || !cells.contains(&cell.to_lowercase()) {
            continue;
        }
        let Some(scale) = scale else {
            return Err(format!(
                "{module}: line {}: {name} is an instance of a MOSFET of the PDK's \
                 classes without a scale of Ledare's estimate of the stress, which \
                 the PDK's subcircuits would take as 0, its models without the \
                 estimate, whatever the block chose: give the extracted block the \
                 block's choice (Block.stress_scale; ledare/spec/dut/block.py, \
                 `with_stress`)",
                card.line
            ));
        };
        words.push(format!("{PARAMETER}={}", float_repr(scale)));
        instances += 1;
        scaled += 1;
        if !scales.contains(&scale) {
            scales.push(scale);
        }
    }
    if let Some(written) = written
        && instances > 0
    {
        written.push(Stressed {
            module: module.to_string(),
            instances,
            scaled,
            scales,
        });
    }
    Ok(())
}

/// What `spice`'s cards write of [`Mosfets`]: each `X` card of a cell of
/// `pdk`'s MOSFET classes, and those of them whose `sa` and `sb` are above 0
/// and whose `nf` (defaulting to 1 when omitted) is 1
/// (`ledare/sim/spice_writer.py`'s `_counted`).
pub fn count_mosfets(spice: &Spice, pdk: Option<&Pdk>) -> Result<Mosfets, String> {
    let cells = pdk.map(class_cells).unwrap_or_default();
    let mut instances = 0usize;
    let mut fingers = 0usize;
    for card in spice.cards() {
        let name = card.name().unwrap_or("");
        let cell = card.cell().unwrap_or("");
        if !name.starts_with('X') || !cells.contains(&cell.to_lowercase()) {
            continue;
        }
        instances += 1;
        let params = card.parameters();
        let find = |key: &str| -> Result<Option<f64>, String> {
            match params.iter().find(|(k, _)| *k == key) {
                Some((_, value)) => external_spice::number(value, 0)
                    .map(Some)
                    .map_err(|error| error.to_string()),
                None => Ok(None),
            }
        };
        let sa = find("sa")?.unwrap_or(0.0);
        let sb = find("sb")?.unwrap_or(0.0);
        let nf = find("nf")?.unwrap_or(1.0);
        if sa > 0.0 && sb > 0.0 && nf == 1.0 {
            fingers += 1;
        }
    }
    Ok(Mosfets { instances, fingers })
}
