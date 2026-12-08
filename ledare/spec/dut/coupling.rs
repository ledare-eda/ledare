// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Extracted wiring capacitance coupled into each sensitive net of the source
//! schematic, by aggressor (`ledare/spec/dut/dut.py`'s `coupling` and
//! `wiring_coupling`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use buffa::{DefaultInstance, Message};
use capacitances::{of_typed_cards, pair_key};
use circuit::intents::{Classification, classified_nets};
use circuit::modules::Modules;
use circuit::symmetry;
use circuit_rust_proto::ledare::{Cards, Package, module};
use dut_rust_proto::ledare::dut::Coupling;
use quantity_rust_proto::ledare::Quantity;

/// Why wiring coupling could not be computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The source schematic has no netlist body, or the queried net is not a
    /// sensitive net of the source schematic.
    Coupling(String),
    /// A package lacks its top module.
    MissingTop(String),
    /// Computing the source schematic's partial symmetry failed.
    Symmetry(symmetry::Failure),
    /// Reading flat schematic nets or parasitic capacitors failed.
    NetNames(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Coupling(words) | Error::MissingTop(words) | Error::NetNames(words) => {
                f.write_str(words)
            }
            Error::Symmetry(failure) => write!(f, "{failure}"),
        }
    }
}

impl std::error::Error for Error {}

/// The capacitance that `dut`'s extracted wiring couples into `net`, a
/// sensitive net of its source schematic, in farads by aggressor (`dut.py`'s
/// `coupling`).
///
/// `schematic` is the source schematic of an extracted block (`None` when
/// `dut` is itself the schematic). A mirrored victim measures
/// `C(aggressor, net) - C(aggressor, image)` when `difference` is `true`, and
/// `C(aggressor, net)` alone when `difference` is `false`. Before layout
/// (`dut` has a `Netlist` body), every aggressor's contribution is `0.0`.
///
/// # Errors
///
/// Returns [`Error::Coupling`] if the source has no netlist body or `net` is
/// not a sensitive net; [`Error::MissingTop`]; [`Error::Symmetry`]; or
/// [`Error::NetNames`].
pub fn coupling(
    dut: &Package,
    schematic: Option<&Package>,
    net: &str,
    difference: bool,
) -> Result<BTreeMap<String, f64>, Error> {
    let source = schematic.unwrap_or(dut);
    let source_module = crate::top_module(source).map_err(Error::MissingTop)?;
    if !matches!(source_module.body, Some(module::Body::Netlist(_))) {
        return Err(Error::Coupling(
            "coupling needs the extracted block's source schematic".to_string(),
        ));
    }
    let sensitive = classified_nets(source_module, Classification::Sensitive);
    if !sensitive.contains(net) {
        return Err(Error::Coupling(format!(
            "{}: {} is not a sensitive net",
            source.top,
            ledare_literals::quoted(net)
        )));
    }
    let modules = Modules::of(source);
    let partial = symmetry::partial(&modules, &source.top).map_err(Error::Symmetry)?;
    let image = partial.get(net).map_or(net, String::as_str);
    let aggressors: Vec<&str> = classified_nets(source_module, Classification::Aggressor)
        .into_iter()
        .filter(|&a| a != net && a != image)
        .collect();
    let dut_module = crate::top_module(dut).map_err(Error::MissingTop)?;
    if matches!(dut_module.body, Some(module::Body::Netlist(_))) {
        return Ok(aggressors
            .into_iter()
            .map(|a| (a.to_string(), 0.0))
            .collect());
    }
    let cards = match &dut_module.body {
        Some(module::Body::Cards(cards)) => cards.as_ref(),
        _ => Cards::default_instance(),
    };
    let flat = net_names::flat_nets(source).map_err(|e| Error::NetNames(e.words))?;
    let caps: HashMap<(String, String), f64> = of_typed_cards(cards, &flat)
        .map_err(|e| Error::NetNames(e.words))?
        .into_iter()
        .collect();
    let mut found = BTreeMap::new();
    for aggressor in aggressors {
        let direct = caps.get(&pair_key(aggressor, net)).copied().unwrap_or(0.0);
        let mirrored = if image != net && difference {
            caps.get(&pair_key(aggressor, image))
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        };
        found.insert(aggressor.to_string(), direct - mirrored);
    }
    Ok(found)
}

/// The capacitance that `dut`'s extracted wiring couples into each sensitive
/// net of its source schematic, by aggressor, as `Quantity` in `"F"`
/// (`dut.py`'s `wiring_coupling`).
///
/// Of a mirrored net, less what couples into its mirror image (`difference =
/// true`); before layout, `0.0` F of each aggressor.
///
/// # Errors
///
/// Returns any error that [`coupling`] returns for a sensitive net.
pub fn wiring_coupling(
    dut: &Package,
    schematic: Option<&Package>,
) -> Result<BTreeMap<String, Coupling>, Error> {
    let source = schematic.unwrap_or(dut);
    let source_module = crate::top_module(source).map_err(Error::MissingTop)?;
    let sensitive = classified_nets(source_module, Classification::Sensitive);
    if sensitive.is_empty() {
        return Ok(BTreeMap::new());
    }
    if !matches!(source_module.body, Some(module::Body::Netlist(_))) {
        return Err(Error::Coupling(
            "coupling needs the extracted block's source schematic".to_string(),
        ));
    }
    let modules = Modules::of(source);
    let partial = symmetry::partial(&modules, &source.top).map_err(Error::Symmetry)?;
    let all_aggressors = classified_nets(source_module, Classification::Aggressor);
    let dut_module = crate::top_module(dut).map_err(Error::MissingTop)?;
    let caps = if matches!(dut_module.body, Some(module::Body::Netlist(_))) {
        None
    } else {
        let cards = match &dut_module.body {
            Some(module::Body::Cards(cards)) => cards.as_ref(),
            _ => Cards::default_instance(),
        };
        let flat = net_names::flat_nets(source).map_err(|e| Error::NetNames(e.words))?;
        let map: HashMap<(String, String), f64> = of_typed_cards(cards, &flat)
            .map_err(|e| Error::NetNames(e.words))?
            .into_iter()
            .collect();
        Some(map)
    };
    let mut found = BTreeMap::new();
    for net in sensitive {
        let image = partial.get(net).map_or(net, String::as_str);
        let mut aggressors = BTreeMap::new();
        for &aggressor in &all_aggressors {
            if aggressor == net || aggressor == image {
                continue;
            }
            let farads = match &caps {
                None => 0.0,
                Some(caps) => {
                    let direct = caps.get(&pair_key(aggressor, net)).copied().unwrap_or(0.0);
                    let mirrored = if image != net {
                        caps.get(&pair_key(aggressor, image))
                            .copied()
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    direct - mirrored
                }
            };
            aggressors.insert(
                aggressor.to_string(),
                Quantity {
                    value: Some(farads),
                    unit: Some("F".to_string()),
                    ..Default::default()
                },
            );
        }
        found.insert(
            net.to_string(),
            Coupling {
                aggressors,
                ..Default::default()
            },
        );
    }
    Ok(found)
}

/// Field number of `BlockUnderTest.coupling` in `ledare/spec/dut/dut.proto`.
pub const COUPLING_FIELD: u32 = 15;

/// Encodes `coupling` (`BlockUnderTest.coupling`, field 15) as Python's
/// protobuf (upb) writes it deterministically: both `BlockUnderTest.coupling`
/// and each `Coupling.aggressors` map in upb's key order (longer key before
/// any proper prefix, e.g. `"clk_b"` before `"clk"`), where buffa's ordered
/// maps write the shorter prefix first.
///
/// The returned bytes are the exact wire encoding of field 15 (empty when
/// `coupling` is empty), so the assembling program can write them in field
/// 15's place, after field 14 and before field 17, without re-encoding
/// `coupling` through buffa. It takes `Coupling` values built fresh, as
/// [`wiring_coupling`] builds them: a `Coupling` decoded from bytes loses its
/// unknown fields here, which upb would keep.
#[must_use]
pub fn coupling_field_bytes(coupling: &BTreeMap<String, Coupling>) -> Vec<u8> {
    let mut out = Vec::new();
    upb_maps::map(
        COUPLING_FIELD,
        coupling,
        |into, entry| {
            let mut value = Vec::new();
            upb_maps::map(
                1,
                &into.aggressors,
                |quantity, aggr_entry| {
                    upb_maps::delimited(2, &quantity.encode_to_vec(), aggr_entry);
                },
                &mut value,
            );
            upb_maps::delimited(2, &value, entry);
        },
        &mut out,
    );
    out
}
