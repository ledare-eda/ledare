// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The operating point that every simulation keeps once a request and seed
//! (docs/simulations.md, "What every simulation keeps of its operating
//! point"), read for the tools that show it, as `raw_plot` reads the
//! analyses' plots: the operating point's plot, `<s>_op.raw`, the device
//! listing, `<s>_devices.show`, and a noise analysis's totals,
//! `<s>_<i>_noise.raw`. Where the capture's solve failed, its outputs hold
//! the marker "no operating point", which each reader gives as
//! [`Captured::NoOperatingPoint`].
//!
//! The spec runner reads ngspice's `show` too, for the stress read-back
//! (ledare/spec/runner/readback.rs), of fixed rows; this crate reads any
//! listing's, apart from it, so that the runner's actions, which read
//! that code, don't change with it.

use std::collections::BTreeMap;

/// What a capture's output holds: its values, or the marker that its solve
/// failed.
#[derive(Clone, Debug, PartialEq)]
pub enum Captured<T> {
    Values(T),
    NoOperatingPoint,
}

/// Why an output doesn't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpError(pub String);

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The vector of the plot of a failed solve.
pub const NO_OPERATING_POINT: &str = "no_operating_point";

/// The operating point's plot: each vector's value by its name, as ngspice
/// writes it in lower case, `v(out)`, `v(xdut.tail)`, `i(vvdd)`.
pub fn op_plot(raw: &[u8]) -> Result<Captured<BTreeMap<String, f64>>, OpError> {
    let plots = raw_plot::read(raw).map_err(|e| OpError(e.0))?;
    let [plot] = plots.as_slice() else {
        return Err(OpError(format!(
            "{} plots, where an operating point is one",
            plots.len()
        )));
    };
    if plot.points != 1 {
        return Err(OpError(format!(
            "{} points, where an operating point is one",
            plot.points
        )));
    }
    if plot.index(NO_OPERATING_POINT).is_some() {
        return Ok(Captured::NoOperatingPoint);
    }
    let mut values = BTreeMap::new();
    for variable in &plot.variables {
        let found = plot
            .real(&variable.name)
            .and_then(|v| v.first().copied())
            .ok_or_else(|| OpError(format!("{} has no value", variable.name)))?;
        values.insert(variable.name.clone(), found);
    }
    Ok(Captured::Values(values))
}

/// A device of the listing: its name, as ngspice gives it in lower case,
/// `m.xdut.xm1.msky130_fd_pr__nfet_01v8`, `vvdd`; its kind, of its block's
/// header, `BSIM4v5`, `Vsource`; its model where its kind has one; and its
/// quantities in the listing's order, each its value or none where its kind
/// lacks it (`?????????`).
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub model: Option<String>,
    pub values: Vec<(String, Option<f64>)>,
}

impl Device {
    /// The value of `quantity`, where the device has one.
    pub fn get(&self, quantity: &str) -> Option<f64> {
        self.values
            .iter()
            .find(|(name, _)| name == quantity)
            .and_then(|(_, value)| *value)
    }
}

/// What the listing marks of a failed solve.
const NO_LISTING: &str = "no operating point";

/// The device listing, ngspice's `show` after `set show_exact`: blocks of a
/// header line, " <kind>: <its description>", a row `device` of the
/// block's devices' names, a row `model` where its kind has models, a row
/// of each quantity, words between spaces, its name first, and an empty
/// line. An empty listing has no device.
pub fn devices(text: &str) -> Result<Captured<Vec<Device>>, OpError> {
    if text.trim() == NO_LISTING {
        return Ok(Captured::NoOperatingPoint);
    }
    let lines: Vec<&str> = text.lines().collect();
    let refused = |at: usize, why: &str| {
        OpError(format!(
            "line {}: {why}: {:?}",
            at + 1,
            lines.get(at).copied().unwrap_or("")
        ))
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].trim().is_empty() {
            at += 1;
            continue;
        }
        let header = lines[at];
        let kind = header
            .strip_prefix(' ')
            .and_then(|rest| rest.split_once(':'))
            .map(|(kind, _)| kind.trim())
            .filter(|kind| !kind.is_empty() && !kind.contains(' '))
            .ok_or_else(|| refused(at, "not a block's header"))?;
        at += 1;
        let mut names: Vec<String> = Vec::new();
        let mut models: Option<Vec<String>> = None;
        let mut rows: Vec<(String, Vec<Option<f64>>)> = Vec::new();
        while at < lines.len() && !lines[at].trim().is_empty() {
            let words: Vec<&str> = lines[at].split_whitespace().collect();
            let (name, given) = words
                .split_first()
                .ok_or_else(|| refused(at, "an empty row"))?;
            match *name {
                "device" => names = given.iter().map(|w| w.to_string()).collect(),
                "model" => models = Some(given.iter().map(|w| w.to_string()).collect()),
                quantity => {
                    let values = given
                        .iter()
                        .map(|w| {
                            if w.chars().all(|c| c == '?') {
                                Ok(None)
                            } else {
                                w.parse::<f64>()
                                    .map(Some)
                                    .map_err(|_| refused(at, &format!("{w} is no number")))
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    rows.push((quantity.to_string(), values));
                }
            }
            if given.len() != names.len() && *name != "device" {
                return Err(refused(at, "not a value of each of the block's devices"));
            }
            at += 1;
        }
        if names.is_empty() {
            return Err(refused(at.saturating_sub(1), "a block of no device"));
        }
        for (column, name) in names.iter().enumerate() {
            found.push(Device {
                name: name.clone(),
                kind: kind.to_string(),
                model: models.as_ref().map(|m| m[column].clone()),
                values: rows
                    .iter()
                    .map(|(quantity, values)| (quantity.clone(), values[column]))
                    .collect(),
            });
        }
    }
    Ok(Captured::Values(found))
}

/// A device's share of a noise analysis's output noise over its whole
/// band, each an rms voltage: its total, and of a MOSFET's channel its
/// thermal noise and its flicker noise.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceNoise {
    pub total: f64,
    pub thermal: Option<f64>,
    pub flicker: Option<f64>,
}

/// A noise analysis's totals over its whole band: its rms output and input
/// noise, and each device's rms output noise, by the listing's name.
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseTotals {
    pub output: f64,
    pub input: f64,
    pub devices: BTreeMap<String, DeviceNoise>,
}

impl NoiseTotals {
    /// The devices' output noise powers summed, the squares of their rms.
    pub fn device_power(&self) -> f64 {
        self.devices.values().map(|d| d.total * d.total).sum()
    }
}

/// A noise analysis's totals, `<s>_<i>_noise.raw`: `v(onoise_total)`,
/// `v(inoise_total)`, a MOSFET's `v(onoise_total.<device>)` with `.id`
/// and `.1overf`, and a resistor's or a diode's
/// `v(onoise_total_<device>)`.
pub fn noise_totals(raw: &[u8]) -> Result<NoiseTotals, OpError> {
    let plots = raw_plot::read(raw).map_err(|e| OpError(e.0))?;
    let [plot] = plots.as_slice() else {
        return Err(OpError(format!(
            "{} plots, where the totals are one",
            plots.len()
        )));
    };
    let value = |name: &str| plot.real(name).and_then(|v| v.first().copied());
    let output = value("v(onoise_total)").ok_or_else(|| OpError("no v(onoise_total)".into()))?;
    let input = value("v(inoise_total)").ok_or_else(|| OpError("no v(inoise_total)".into()))?;
    let mut devices: BTreeMap<String, DeviceNoise> = BTreeMap::new();
    for variable in &plot.variables {
        let Some(inner) = variable
            .name
            .strip_prefix("v(")
            .and_then(|n| n.strip_suffix(')'))
        else {
            continue;
        };
        let Some(v) = value(&variable.name) else {
            continue;
        };
        if let Some(rest) = inner.strip_prefix("onoise_total.") {
            let (device, part) = if let Some(d) = rest.strip_suffix(".id") {
                (d, "id")
            } else if let Some(d) = rest.strip_suffix(".1overf") {
                (d, "1overf")
            } else {
                (rest, "")
            };
            let entry = devices.entry(device.to_string()).or_insert(DeviceNoise {
                total: 0.0,
                thermal: None,
                flicker: None,
            });
            match part {
                "id" => entry.thermal = Some(v),
                "1overf" => entry.flicker = Some(v),
                _ => entry.total = v,
            }
        } else if let Some(device) = inner.strip_prefix("onoise_total_") {
            devices.insert(
                device.to_string(),
                DeviceNoise {
                    total: v,
                    thermal: None,
                    flicker: None,
                },
            );
        }
    }
    Ok(NoiseTotals {
        output,
        input,
        devices,
    })
}

#[cfg(test)]
#[path = "op_point_tests.rs"]
mod tests;
