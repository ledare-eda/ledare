// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A query of the bias point, `keep_bias_point = True` (proposals/done/looks.md,
//! step 6; "The operating point that every simulation keeps"): of each
//! simulation of each call, the operating point that it keeps after its
//! analyses, its capture, in place of its analyses' plots.
//!
//! - **A plot of one row with no axis**, `plots/<n>.arrow`, of the query's
//!   columns, a row of `plots.arrow` of role `capture` and of no analysis:
//!   one for each simulation and seed, so that a call of several
//!   simulations has several. A computed column is evaluated over its one
//!   row (columns.rs; proposals/done/looks.md, step 13), which holds no complex
//!   value.
//! - **A term is found as the pool binds it**, by the stage's index's
//!   bindings of the schematic's nets (`Bindings.nets`, `part_nets` and
//!   `sources`, through `sim_capture::Join`): a net of the testbench's own,
//!   a net inside the block under test, before layout every one but those
//!   whose path is too long for ngspice, after layout the schematic's nets
//!   that resolve to a node, and a voltage source's current. A term that
//!   the capture doesn't hold is refused by its name, whether no binding
//!   names it or the capture's plot lacks the vector that one names. A
//!   probe's binding is read where no net's names it, as the capture holds
//!   each probed net too. A voltage at a device's terminal or an instance's
//!   port, `v(term("DUT/M1.g"))`, it refuses: the capture holds
//!   the block's nets, each at its named node, and no unit's or pin's
//!   (proposals/done/names_and_terminals.md, "In a look"). Of an activity's
//!   query (proposals/done/looks.md, step 7), a term inside the block is found
//!   by what its stored entry publishes of its path, a net of its metered
//!   testbench, a terminal's or a pin's net, or a terminal's meter, through
//!   the same bindings, and a net on the testbench's ground is 0 V; its
//!   metered testbench places the block's devices flat, so its devices are
//!   named by their cards, `METERED0`.
//! - **`devices.arrow`**, a row for each quantity of each device that the
//!   capture's listing lists (`result.proto`'s `Devices`): the device by the
//!   schematic's path inside the block under test, `DUT/M1` or
//!   `DUT/X1/MN`, where the bindings join its card to one
//!   (`Join::device_of`), after layout as the layout's annotation places
//!   it, and by its card otherwise, as the listing names it, `VA` or
//!   `DUT.X9`; its card and its piece, as several cards may be of one
//!   schematic device; its class; and the quantity's value and its unit,
//!   which `sim_capture::LISTED` states, none of a quantity that it lacks.
//! - **Where the capture's operating point wasn't found**, which its
//!   listing says and which fails no session, its row of `plots.arrow` says
//!   so, `solved` 0, where a found one's is 1, so that a reader tells a
//!   capture that holds no value from one whose solver gave NaN, with
//!   columns or without; its plot's row is there and holds no value, NaN in
//!   each column, a computed one's too, a placeholder, as a plot's table
//!   holds no null; and the listing lists no device. Its terms are still
//!   found by the bindings.
//! - **A capture that follows an aborted analysis in its reading of the
//!   circuit**, which its session records as failed after it, is read as
//!   stored, NaN in each column where ngspice stored none of it, and its row
//!   of `plots.arrow` says what became of it, `failed after`
//!   (proposals/done/looks.md, step 11); a session records it from step 12.

use std::collections::BTreeMap;

use quantity::evaluator::rows::Series;
use result_rust_proto::ledare::sim::Devices;
use sim_capture::Join;
use spec_format::{CURRENT, VOLTAGE};
use spec_runner::results::Opened;
use spec_runner::stages::{Labels, Outcome, Session};
use waveforms_read::Waveforms;
use waveforms_write::{Plot, Vector};

use super::{Files, PlotRow, Reading, grounded, real};
use crate::activities::{Published, published, unpublished};
use crate::columns::{COMPUTED_KIND, given};
use crate::terms::Term;

/// The role of a capture's row in `plots.arrow`.
pub(super) const CAPTURE: &str = "capture";

/// A row of `devices.arrow`.
#[derive(Debug)]
pub(super) struct DeviceRow {
    pub(super) query: String,
    pub(super) call: String,
    pub(super) stage: u32,
    pub(super) simulation: usize,
    pub(super) seed: Option<u32>,
    pub(super) device: String,
    pub(super) card: String,
    pub(super) piece: Option<String>,
    pub(super) class: String,
    pub(super) quantity: String,
    pub(super) value: Option<f64>,
    pub(super) unit: Option<&'static str>,
}

/// The kind and the unit of `term`'s vector, as a plot names them, where
/// its capture holds no value of it.
fn kind_of(term: &Term) -> (&'static str, &'static str) {
    if term.word == CURRENT {
        ("current", "A")
    } else {
        ("voltage", "V")
    }
}

impl Reading<'_> {
    /// The labels of `term`'s vectors in the simulation's capture, each with its
    /// weight in their sum, one of weight 1 but of an extraction's units, of its
    /// bindings, `join` and `labels`: of a term inside the block of an
    /// activity's call, that of what its stored entry publishes of its
    /// path, a net of its metered testbench or a terminal's meter, none of
    /// a net on the testbench's ground, which no vector holds and which is
    /// 0 V; or why the capture doesn't hold it. `holds` says whether the
    /// stored capture holds a vector of a label, by which a refusal names a
    /// nested path to write only where the capture reads it.
    fn captured<'j>(
        &self,
        term: &Term,
        join: &'j Join,
        labels: &'j Labels,
        holds: &dyn Fn(&str) -> bool,
    ) -> Result<Option<Vec<(&'j str, f64)>>, String> {
        if let Some(entry) = self.entry
            && term.inside()
        {
            let unbound = || {
                format!(
                    "{}'s capture holds no {}: its bindings name no net or voltage source that its stored entry publishes of it",
                    self.named(),
                    term.column()
                )
            };
            let found = match published(entry, term) {
                // The units' of an extraction: each current, or each voltage
                // but the ground's.
                Some(Published::Sources(sources)) => {
                    let each = sources.iter().map(|source| {
                        let label = join.source_label(source).ok_or_else(unbound)?;
                        Ok((label, 1.0))
                    });
                    return each.collect::<Result<Vec<_>, _>>().map(Some);
                }
                Some(Published::Mean(terms)) => {
                    let each = terms
                        .iter()
                        .filter(|read| !grounded(self.simulated, &read.net))
                        .map(|read| {
                            let net = std::slice::from_ref(&read.net);
                            let label = join.net_label(net).ok_or_else(unbound)?;
                            Ok((label, read.weight))
                        });
                    let found = each.collect::<Result<Vec<_>, String>>()?;
                    return Ok((!found.is_empty()).then_some(found));
                }
                Some(Published::Net(net)) if grounded(self.simulated, net) => return Ok(None),
                Some(Published::Net(net)) => join.net_label(&[net.to_string()]),
                Some(Published::Source(source)) => join.source_label(source),
                None => {
                    return Err(format!(
                        "{}'s capture holds no {}: {}",
                        self.named(),
                        term.column(),
                        unpublished(entry, term)
                    ));
                }
            };
            return found
                .map(|label| Some(vec![(label, 1.0)]))
                .ok_or_else(unbound);
        }
        let found = match (term.word, term.inside()) {
            (VOLTAGE, false) => join.net_label(std::slice::from_ref(&term.name)),
            // The look's check refuses it first
            // (proposals/done/names_and_terminals.md, "In a look").
            (VOLTAGE, true) if term.kind.is_connection() => {
                return Err(format!(
                    "{}'s capture holds no {}, the voltage at a device's terminal or an instance's port: it holds the block's nets, each at its named node, and no unit's or port's",
                    self.named(),
                    term.column()
                ));
            }
            (VOLTAGE, true) => {
                let name: Vec<String> = term.name.split('/').map(str::to_string).collect();
                // Of a net's binding, or of a probe's or a look's save's of
                // the path.
                let found = join
                    .net_label(&name)
                    .or_else(|| labels.inside(&term.name).ok());
                // An extracted block's flat node, `DUT/XX1.mid`, that no
                // binding names, of the nested path that the capture holds
                // a vector of, a net's that the schematic names no terminal
                // or pin by, which a query of the bias point reads: that
                // path named; else no path.
                if found.is_none()
                    && let Some(nested) =
                        crate::nested_spellings(&term.name)
                            .into_iter()
                            .find(|nested| {
                                !(self.pins)(&nested.join("/"))
                                    && join.net_label(nested).is_some_and(holds)
                            })
                {
                    return Err(format!(
                        "{}'s capture holds no {}: {}",
                        self.named(),
                        term.column(),
                        crate::capture_hint(&nested)
                    ));
                }
                found
            }
            (CURRENT, false) => join.source_label(&term.name),
            _ => {
                return Err(format!(
                    "{}'s capture holds no {}, the current into a device's terminal, which no test's pool saves",
                    self.named(),
                    term.column()
                ));
            }
        };
        found.map(|label| Some(vec![(label, 1.0)])).ok_or_else(|| {
            format!(
                "{}'s capture holds no {}: its bindings name no such net or voltage source of what the capture keeps",
                self.named(),
                term.column()
            )
        })
    }

    /// The row of `plots.arrow` of the simulation's capture, of its query,
    /// `query`, its file written into `files` where the query has columns,
    /// each stored capture once, by `named`; and the rows of
    /// `devices.arrow` of its listing, its devices named inside `dut`, the
    /// fixture's element of the block under test; or why it can't be read.
    pub(super) fn capture(
        &self,
        stored: &crate::pool::Stored,
        files: &mut Files,
        named: &mut super::Shared,
        query: &str,
        dut: &str,
    ) -> Result<(PlotRow, Vec<DeviceRow>), String> {
        let simulated = self.simulated;
        let outputs = simulated.located.outputs.as_option();
        let (Some(capture), Some(listing)) = (
            outputs
                .map(|found| found.capture.as_str())
                .filter(|file| !file.is_empty()),
            outputs.map(|found| found.devices.as_str()),
        ) else {
            return Err(format!(
                "{}: its simulator captured no operating point",
                self.named()
            ));
        };
        let session = stored
            .stages
            .session(simulated.member, false)
            .map_err(|why| format!("{}: {why}", self.named()))?;
        let join =
            Join::of(simulated.bindings, dut).map_err(|why| format!("{}: {why}", self.named()))?;
        let labels = Labels::of(simulated).map_err(|why| format!("{}: {why}", self.named()))?;
        let devices: &Devices = session.devices(listing).ok_or_else(|| {
            format!(
                "{}: {} has no listing {listing}",
                self.named(),
                session.name()
            )
        })?;
        let seed = (simulated.located.seed > 0).then_some(simulated.located.seed);
        // A capture that followed an abort in its reading of the circuit is
        // read as stored, its row saying so (proposals/done/looks.md, "A failed
        // simulation is its call's status").
        let cut = session.cut_short(capture);
        // The stored capture, of an operating point that was found, which
        // the columns read; none of one that wasn't, whose values are NaN.
        let plot = if devices.solved && !self.columns.is_empty() {
            self.opened_capture(&session, capture, cut.is_some())?
        } else {
            None
        };
        // Whether the stored capture holds a vector of a label; of no plot,
        // by its binding alone.
        let holds = |label: &str| plot.as_ref().is_none_or(|plot| plot.last(label).is_some());
        let mut found_labels = Vec::with_capacity(self.columns.terms.len());
        for term in &self.columns.terms {
            found_labels.push(self.captured(term, &join, &labels, &holds)?);
        }
        let outcome = super::outcome_of(match cut {
            Some(failed) => Outcome::Failed(failed),
            None => Outcome::Completed,
        });
        let file = if self.columns.is_empty() {
            None
        } else {
            let key = (session.directory().join(capture), 0, 1, self.scalar_key()?);
            Some(match named.get(&key) {
                Some(found) => found.clone(),
                None => {
                    let written = self.write_capture(
                        plot.as_ref(),
                        devices.solved,
                        cut.is_some(),
                        &found_labels,
                        files,
                    )?;
                    named.insert(key, written.clone());
                    written
                }
            })
        };
        let row = PlotRow {
            query: query.to_string(),
            call: self.call.to_string(),
            stage: self.stage,
            simulation: self.place,
            name: simulated.name.map(str::to_string),
            analysis: None,
            role: CAPTURE,
            seed,
            session: session.name().to_string(),
            rows: 1,
            outcome,
            file,
            solved: Some(devices.solved),
        };
        let mut rows = Vec::new();
        for device in &devices.devices {
            let card = device.card.join(".");
            let named_device = join
                .device_of(&device.card)
                .map_or_else(|| card.clone(), |path| format!("{dut}/{path}"));
            for value in &device.values {
                rows.push(DeviceRow {
                    query: query.to_string(),
                    call: self.call.to_string(),
                    stage: self.stage,
                    simulation: self.place,
                    seed,
                    device: named_device.clone(),
                    card: card.clone(),
                    piece: Some(device.piece.clone()).filter(|piece| !piece.is_empty()),
                    class: device.device_class.clone(),
                    quantity: value.quantity.clone(),
                    value: value.value,
                    unit: sim_capture::unit(&value.quantity),
                });
            }
        }
        Ok((row, rows))
    }

    /// Writes the query's columns of `plot`, the stored capture, the
    /// vectors of their terms labelled `labels`, none of the testbench's
    /// ground, into a new file of `files`: one row, each column of its
    /// terms' one value, the ground's 0 V, NaN of each where there is no
    /// plot, of an operating point that wasn't found, as `solved` says, or
    /// of a capture `cut` short where ngspice stored none of it; the file's
    /// path within the tables; or why the capture lacks a vector, or a
    /// column doesn't check.
    fn write_capture(
        &self,
        plot: Option<&Waveforms>,
        solved: bool,
        cut: bool,
        labels: &[Option<Vec<(&str, f64)>>],
        files: &mut Files,
    ) -> Result<String, String> {
        // Each term's one value and its vector's kind, by its column's name.
        let mut read = BTreeMap::new();
        let mut kinds: BTreeMap<String, String> = BTreeMap::new();
        for (term, label) in self.columns.terms.iter().zip(labels) {
            let (kind, unit) = kind_of(term);
            let (Some(plot), Some(label)) = (plot, label) else {
                // The testbench's ground, 0 V, or a placeholder where the
                // capture holds no value.
                let value = if plot.is_some() { 0.0 } else { f64::NAN };
                kinds.insert(term.column(), kind.to_string());
                read.insert(term.column(), given(Series::Real(vec![value]), unit));
                continue;
            };
            let mut summed: Option<(f64, usize)> = None;
            for (label, weight) in label {
                let index = plot.last(label).ok_or_else(|| {
                    format!(
                        "{}'s capture holds no {}: its plot has no vector {label}",
                        self.named(),
                        term.column()
                    )
                })?;
                let series = real(plot, index).map_err(|why| format!("{}: {why}", self.named()))?;
                let value = match (series.first(), cut) {
                    (Some(&value), _) => value,
                    (None, true) => f64::NAN,
                    (None, false) => {
                        return Err(format!(
                            "{}: its capture's plot stored no row",
                            self.named()
                        ));
                    }
                };
                summed = Some(match summed {
                    None => (weight * value, index),
                    Some((sum, first)) => (sum + weight * value, first),
                });
            }
            let (value, index) = summed
                .ok_or_else(|| format!("{}'s capture holds no {}", self.named(), term.column()))?;
            let stored = &plot.vectors()[index];
            kinds.insert(term.column(), stored.kind.clone());
            read.insert(
                term.column(),
                given(Series::Real(vec![value]), &stored.unit),
            );
        }
        let computed = self
            .context
            .evaluate(self.columns, &read, 1, self.condition)
            .map_err(|why| format!("{}'s capture: {why}", self.named()))?;
        let mut vectors = Vec::with_capacity(computed.len());
        let mut values = Vec::with_capacity(computed.len());
        for column in computed {
            let kind = column
                .term
                .as_ref()
                .and_then(|term| kinds.get(&term.column()))
                .cloned()
                .unwrap_or_else(|| COMPUTED_KIND.to_string());
            let value = match &column.series {
                // A placeholder of each column where the capture holds no
                // value, a computed one's too.
                Series::Real(found) if solved => found.first().copied().unwrap_or(f64::NAN),
                _ => f64::NAN,
            };
            vectors.push(Vector {
                name: column.name,
                kind,
                unit: column.unit,
            });
            values.push(value);
        }
        let table = Plot {
            name: "op".to_string(),
            complex: false,
            vectors,
        };
        let columns: Vec<[f64; 1]> = values.iter().map(|value| [*value]).collect();
        let slices: Vec<&[f64]> = columns.iter().map(|column| column.as_slice()).collect();
        // A capture that is cut short followed an abort in its reading.
        let mark = cut.then(|| {
            plot.and_then(Waveforms::failed)
                .unwrap_or(waveforms_write::FAILED_AFTER)
        });
        files.write(&table, mark, &slices)
    }

    /// The capture's plot in `session`'s file `file`, as stored where it is
    /// `cut` short, none where ngspice stored none of it; or why there is
    /// none.
    fn opened_capture(
        &self,
        session: &Session,
        file: &str,
        cut: bool,
    ) -> Result<Option<Waveforms>, String> {
        match (session.plot_as_stored(file), cut) {
            (Ok(Some(Opened::Plot(plot))), _) => Ok(Some(plot)),
            (Ok(Some(Opened::Empty) | None), true) => Ok(None),
            (Ok(Some(Opened::Empty)), false) => Err(format!(
                "{}: its capture {file} is of no bytes",
                self.named()
            )),
            (Ok(None), false) => Err(format!(
                "{}: {} has no capture {file}",
                self.named(),
                session.name()
            )),
            (Err(why), _) => Err(format!("{}: {why}", self.named())),
        }
    }
}
