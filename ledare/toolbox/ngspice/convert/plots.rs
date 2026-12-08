// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Renaming ngspice binary raw plot vectors by the request's role [`Table`]
//! (`proposals/done/pdk_packages.md`, "The request's table, and the renaming").

use std::collections::{BTreeMap, BTreeSet};

use request_rust_proto::ledare::toolbox::ngspice::{Output, Table, output};
use sim_label::{Identity, Kind, Role, kind_of_quantity, quantities};

use crate::ConvertError;

/// The vector of a capture's mark of no operating point, as ngspice writes
/// the deck's `write $ledare_point no_operating_point`, which the capture's
/// plot holds alone where the operating point fails.
const NO_POINT: &str = "no_operating_point";

/// One renamed vector of a plot: its canonical escaped Ledare label
/// (`sim_label::label`), its Ledare kind, and its unit from Ledare's unit
/// registry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenamedVector {
    pub label: String,
    pub kind: String,
    pub unit: String,
}

/// A plot whose name and vectors have been renamed into Ledare's vocabulary,
/// ready to write as an Arrow IPC file.
///
/// The plot keeps the exact order and multiplicity of ngspice's raw vectors:
/// a vector that ngspice writes twice appears twice here with its single
/// [`RenamedVector`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamedPlot {
    pub role: Role,
    pub complex: bool,
    pub vectors: Vec<RenamedVector>,
}

impl RenamedPlot {
    /// The plot's name written to Arrow schema metadata
    /// (`ledare.waveforms.plot`): the role word (`op`, `dc`, `ac`, `tran`,
    /// `noise`, `capture`, or `noise_totals`).
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.role.as_str()
    }
}

/// A validated lookup table for one plot [`Role`], enforcing a strict
/// bijection between lower-case ngspice vector names and Ledare vector
/// identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledTable {
    role: Role,
    by_ngspice: BTreeMap<String, RenamedVector>,
}

impl CompiledTable {
    /// Validates `table` for `role_name` and builds a lookup map from
    /// lower-case ngspice vector name to [`RenamedVector`].
    ///
    /// # Errors
    ///
    /// Returns [`ConvertError`] if `role_name` is unknown, any entry lacks a
    /// vector, has an empty or non-lower-case ngspice name, has an invalid
    /// quantity/path/kind/unit, or repeats either an ngspice name or a Ledare
    /// vector identity.
    pub fn from_proto(role_name: &str, table: &Table) -> Result<Self, ConvertError> {
        let role = Role::parse(role_name)
            .ok_or_else(|| ConvertError(format!("unknown plot role {role_name:?}")))?;
        let mut by_ngspice = BTreeMap::new();
        let mut seen_labels = BTreeSet::new();
        for (index, named) in table.vectors.iter().enumerate() {
            if named.ngspice.is_empty() {
                return Err(ConvertError(format!(
                    "table for role {role}: entry {index} has an empty ngspice vector name"
                )));
            }
            if named.ngspice.to_ascii_lowercase() != named.ngspice {
                return Err(ConvertError(format!(
                    "table for role {role}: ngspice vector name {:?} must be lower case",
                    named.ngspice
                )));
            }
            let vector = named.vector.as_option().ok_or_else(|| {
                ConvertError(format!(
                    "table for role {role}: entry {:?} has no vector",
                    named.ngspice
                ))
            })?;
            let identity = Identity::new(role, &vector.quantity, vector.path.iter().cloned())
                .map_err(|err| {
                    ConvertError(format!(
                        "table for role {role}: entry {:?}: {err}",
                        named.ngspice
                    ))
                })?;
            let kind = Kind::parse(&vector.kind).ok_or_else(|| {
                ConvertError(format!(
                    "table for role {role}: entry {:?}: unknown vector kind {:?}",
                    named.ngspice, vector.kind
                ))
            })?;
            if let Some(expected_kind) = kind_of_quantity(&vector.quantity) {
                if kind != expected_kind {
                    return Err(ConvertError(format!(
                        "table for role {role}: entry {:?}: quantity {:?} has kind {:?}, expected {:?}",
                        named.ngspice,
                        vector.quantity,
                        kind.as_str(),
                        expected_kind.as_str()
                    )));
                }
            } else if vector.quantity == quantities::SWEEP {
                if !matches!(kind, Kind::Voltage | Kind::Current) {
                    return Err(ConvertError(format!(
                        "table for role {role}: entry {:?}: sweep vector has kind {:?}, expected \"voltage\" or \"current\"",
                        named.ngspice,
                        kind.as_str()
                    )));
                }
            } else {
                return Err(ConvertError(format!(
                    "table for role {role}: entry {:?}: unsupported vector quantity {:?}",
                    named.ngspice, vector.quantity
                )));
            }
            if vector.unit != kind.unit() {
                return Err(ConvertError(format!(
                    "table for role {role}: entry {:?}: kind {:?} has unit {:?}, expected {:?}",
                    named.ngspice,
                    kind.as_str(),
                    vector.unit,
                    kind.unit()
                )));
            }
            let vec_label = identity.label().map_err(|err| {
                ConvertError(format!(
                    "table for role {role}: entry {:?}: {err}",
                    named.ngspice
                ))
            })?;
            if !seen_labels.insert(vec_label.clone()) {
                return Err(ConvertError(format!(
                    "table for role {role}: duplicate vector identity {vec_label:?} (ngspice name {:?})",
                    named.ngspice
                )));
            }
            let renamed = RenamedVector {
                label: vec_label,
                kind: kind.as_str().to_string(),
                unit: kind.unit().to_string(),
            };
            if by_ngspice.insert(named.ngspice.clone(), renamed).is_some() {
                return Err(ConvertError(format!(
                    "table for role {role}: duplicate ngspice vector name {:?}",
                    named.ngspice
                )));
            }
        }
        Ok(Self { role, by_ngspice })
    }

    /// The [`Role`] of plots renamed by this table.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }

    /// Looks up one ngspice vector name (folded to ASCII lower case).
    #[must_use]
    pub fn get(&self, ngspice_name: &str) -> Option<&RenamedVector> {
        let lower = ngspice_name.to_ascii_lowercase();
        self.by_ngspice.get(&lower)
    }

    /// Renames every vector of a raw plot in order, preserving duplicates,
    /// the plot's vectors being the table's exactly, in both directions:
    /// each of the plot's is the table's, and each of the table's is the
    /// plot's, once or more. A capture's plot is the table's but its mark of
    /// no operating point, or that mark alone, which the deck writes where
    /// the operating point fails (`no_operating_point`).
    ///
    /// # Errors
    ///
    /// Returns [`ConvertError`] naming the vector and the plot if any vector
    /// of `ngspice_names` is absent from the table, or a vector of the table
    /// from the plot.
    pub fn rename_plot<S: AsRef<str>>(
        &self,
        plot_name: &str,
        complex: bool,
        ngspice_names: impl IntoIterator<Item = S>,
    ) -> Result<RenamedPlot, ConvertError> {
        let mut vectors = Vec::new();
        let mut written: BTreeSet<String> = BTreeSet::new();
        for name in ngspice_names {
            let raw = name.as_ref();
            let lower = raw.to_ascii_lowercase();
            let renamed = self.by_ngspice.get(&lower).ok_or_else(|| {
                ConvertError(format!(
                    "plot {plot_name:?} ({}): vector {raw:?} is not in the request's table",
                    self.role
                ))
            })?;
            vectors.push(renamed.clone());
            written.insert(lower);
        }
        let mark = NO_POINT;
        let expected: BTreeSet<&str> = if self.role == Role::Capture && written.contains(mark) {
            BTreeSet::from([mark])
        } else {
            self.by_ngspice
                .keys()
                .map(String::as_str)
                .filter(|name| self.role != Role::Capture || *name != mark)
                .collect()
        };
        if let Some(missing) = expected.iter().find(|name| !written.contains(**name)) {
            return Err(ConvertError(format!(
                "plot {plot_name:?} ({}): the request's table's vector {missing:?} is not in the plot",
                self.role
            )));
        }
        if let Some(extra) = written
            .iter()
            .find(|name| !expected.contains(name.as_str()))
        {
            return Err(ConvertError(format!(
                "plot {plot_name:?} ({}): vector {extra:?} is not in the plot that the table names",
                self.role
            )));
        }
        Ok(RenamedPlot {
            role: self.role,
            complex,
            vectors,
        })
    }
}

/// Renames a plot described by one [`Output`] of a `SessionRequest` using its
/// indexed [`Table`] in `tables`.
///
/// # Errors
///
/// Returns [`ConvertError`] if `output` is not a `PLOT` output, its table
/// index is out of bounds, its table is invalid, or any raw vector name is
/// absent from the table.
pub fn rename_output_plot<S: AsRef<str>>(
    tables: &[Table],
    output: &Output,
    plot_name: &str,
    complex: bool,
    ngspice_names: impl IntoIterator<Item = S>,
) -> Result<RenamedPlot, ConvertError> {
    if output.kind.as_known() != Some(output::Kind::PLOT) {
        return Err(ConvertError(format!(
            "output {:?} is not a plot output",
            output.name
        )));
    }
    let table_index = output.table as usize;
    let table = tables.get(table_index).ok_or_else(|| {
        ConvertError(format!(
            "output {:?}: table index {table_index} is out of bounds (have {} table(s))",
            output.name,
            tables.len()
        ))
    })?;
    let compiled = CompiledTable::from_proto(&output.role, table)?;
    compiled.rename_plot(plot_name, complex, ngspice_names)
}
