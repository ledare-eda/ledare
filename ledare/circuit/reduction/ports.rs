// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A lumped small-signal model for a capacitor array. Each port drives
//! one internal plate through a series resistor. Mutual capacitors join
//! plates and shunts go to a common reference. This replaces *all* cards,
//! including the physical capacitors, at a single operating point.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::{Card, Ideal, card::Element};

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;

// Relative to a plate's own measurement. A nearly absent mutual,
// shunt or series resistor cannot supply its own relative scale.
const ROUNDOFF: f64 = 1e-12;

/// Construct a candidate from the low-frequency response of a linear
/// capacitive block. The caller supplies validated port names, excluding
/// the reference, in measurement order. With other ports at AC ground,
/// measure one column at a time by driving port j with 1 V.
///
/// * `capacitance[i][j]` is the current into port i, imaginary part
///   divided by angular frequency, with the wire resistances shorted.
///   Entries are in F. A mutual capacitor contributes negatively off
///   diagonal and positively to both diagonals.
/// * `driving_ohms[j]` is the real part of the driving-point impedance
///   at j in the full extraction, in Ω. Check it at nearby frequencies.
///   At very low frequency cancellation in a voltage-driven solve can
///   hide the small in-phase current.
///
/// Use only for arrays with negligible leakage over the intended
/// time scale. The model omits leakage, internal probes, mismatch
/// and voltage dependence.
/// Fitting the diagonal losses does not fit every transfer impedance.
///
/// # Errors
///
/// Refuses inconsistent measurements, a singular or non-passive fit,
/// a name collision, or values the deck cannot represent.
pub fn model(
    ports: &[String],
    reference: &str,
    capacitance: &[Vec<f64>],
    driving_ohms: &[f64],
) -> Result<Cards, String> {
    let n = ports.len();
    if n == 0
        || capacitance.len() != n
        || driving_ohms.len() != n
        || capacitance.iter().any(|row| row.len() != n)
    {
        return Err("expected a square capacitance matrix and one impedance per port".into());
    }
    let mut names = BTreeSet::from([reference.to_ascii_lowercase()]);
    for port in ports {
        if !names.insert(port.to_ascii_lowercase()) {
            return Err(format!("repeated port or reference {port}"));
        }
    }

    let mut c = capacitance.to_vec();
    let mut shunts = Vec::new();
    for (i, row) in capacitance.iter().enumerate() {
        if !row.iter().all(|v| v.is_finite())
            || row[i] <= 0.0
            || !driving_ohms[i].is_finite()
            || driving_ohms[i] < 0.0
        {
            return Err(format!("invalid driving-point measurement at {}", ports[i]));
        }
        // Allow roundoff between reciprocal measurements. Use the same
        // mutual in the equations and in the two-terminal realization.
        for j in 0..i {
            let (a, b) = (row[j], capacitance[j][i]);
            // Use the smaller diagonal so a large plate cannot hide
            // significant coupling to a small one.
            let noise = ROUNDOFF * row[i].min(capacitance[j][j]);
            let magnitude = a.abs().max(b.abs());
            if magnitude <= noise {
                c[i][j] = 0.0;
                c[j][i] = 0.0;
                continue;
            }
            if a > 0.0 || b > 0.0 || (a - b).abs() > noise.max(1e-10 * magnitude) {
                return Err(format!(
                    "invalid mutual between {} and {}",
                    ports[i], ports[j]
                ));
            }
            c[i][j] = f64::midpoint(a, b);
            c[j][i] = c[i][j];
        }
    }
    for (i, row) in c.iter_mut().enumerate() {
        let mutual: f64 = row[..i].iter().chain(&row[i + 1..]).map(|v| -v).sum();
        let shunt = row[i] - mutual;
        let noise = ROUNDOFF * row[i];
        if shunt < -noise {
            return Err(format!("negative shunt at {}", ports[i]));
        }
        if shunt.abs() <= noise {
            // Fit the exact diagonal that the surviving capacitors
            // realize. A residual shunt can mask a singular system.
            row[i] = mutual;
            shunts.push(0.0);
        } else {
            shunts.push(shunt);
        }
    }

    let resistances = series(&c, driving_ohms)?;
    let mut plates = ports.to_vec();
    let mut cards = Cards::default();
    for (i, &ohms) in resistances.iter().enumerate() {
        // A lossless plate can still have a nonzero driving resistance
        // through its neighbours. Allow cancellation in that equation,
        // without dropping a representable wire or borrowing the scale
        // of an unrelated plate.
        if ohms.abs() < magic_netlist::LEAST_OHMS && ohms.abs() <= ROUNDOFF * driving_ohms[i] {
            continue;
        }
        if !ohms.is_finite() || ohms < magic_netlist::LEAST_OHMS {
            return Err(format!(
                "cannot realize {ohms} Ω in series with {}",
                ports[i]
            ));
        }
        let plate = format!("{}.rc", ports[i]);
        if !names.insert(plate.to_ascii_lowercase()) {
            return Err(format!("port name collides with internal node {plate}"));
        }
        add(&mut cards, 'R', &ports[i], &plate, ohms)?;
        plates[i] = plate;
    }
    for (i, plate) in plates.iter().enumerate() {
        add(&mut cards, 'C', plate, reference, shunts[i])?;
        for (j, other) in plates[..i].iter().enumerate() {
            add(&mut cards, 'C', plate, other, -c[i][j])?;
        }
    }
    Ok(cards)
}

// With diagonal series R and plate capacitance C, I = s C (V - R I).
// Hence Y = s C - s² C R C + O(s³). The leading real term of 1/Yii
// is (C R C)ii / Cii², including the losses on the *other* plates.
// Solve this small, dimensionless system by elimination with pivoting.
fn series(c: &[Vec<f64>], driving: &[f64]) -> Result<Vec<f64>, String> {
    let a: Vec<Vec<f64>> = c
        .iter()
        .enumerate()
        .map(|(i, row)| row.iter().map(|v| (v / row[i]).powi(2)).collect())
        .collect();
    solve(a, driving.to_vec())
        .ok_or_else(|| "series resistances are not independently determined".into())
}

/// Solve a small row-scaled square system with partial pivoting.
pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Option<Vec<f64>> {
    for k in 0..a.len() {
        let pivot = (k..a.len())
            .max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))
            .unwrap();
        if a[pivot][k].abs() < 1e-12 {
            return None;
        }
        a.swap(pivot, k);
        rhs.swap(pivot, k);
        let (previous, remaining) = a.split_at_mut(k + 1);
        let row = &previous[k];
        for (i, other) in remaining.iter_mut().enumerate() {
            let factor = other[k] / row[k];
            for j in k + 1..row.len() {
                other[j] -= factor * row[j];
            }
            rhs[k + 1 + i] -= factor * rhs[k];
        }
    }
    for i in (0..a.len()).rev() {
        let rest: f64 = a[i][i + 1..]
            .iter()
            .zip(&rhs[i + 1..])
            .map(|(x, y)| x * y)
            .sum();
        rhs[i] = (rhs[i] - rest) / a[i][i];
    }
    rhs.iter().all(|x| x.is_finite()).then_some(rhs)
}

fn add(cards: &mut Cards, kind: char, a: &str, b: &str, value: f64) -> Result<(), String> {
    if value == 0.0 {
        return Ok(());
    }
    let value = ledare_literals::float(value);
    circuit_cards::number(&value, 0).map_err(|e| e.to_string())?;
    let ideal = Box::new(Ideal {
        nets: vec![a.to_owned(), b.to_owned()],
        value,
        ..Default::default()
    });
    cards.cards.push(Card {
        name: format!("{kind}{}", cards.cards.len()),
        element: Some(if kind == 'R' {
            Element::Resistor(ideal)
        } else {
            Element::Capacitor(ideal)
        }),
        ..Default::default()
    });
    Ok(())
}
