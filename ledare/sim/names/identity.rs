// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Plot roles, vector kinds and units, complex parts, standard quantities, and
//! vector identities (proposals/done/pdk_packages.md, "Ledare's names").

use std::fmt;

use crate::label::{field_name, label};

/// Why a vector identity, quantity, card set or cell-device path is invalid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameError(pub String);

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NameError {}

/// The role of a plot in a simulation result, which becomes the plot's name
/// (`ledare.waveforms.plot`) in its Arrow file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Op,
    Dc,
    Ac,
    Tran,
    Noise,
    Capture,
    NoiseTotals,
}

impl Role {
    /// Every plot role, in canonical order.
    pub const ALL: [Role; 7] = [
        Role::Op,
        Role::Dc,
        Role::Ac,
        Role::Tran,
        Role::Noise,
        Role::Capture,
        Role::NoiseTotals,
    ];

    /// The role's name as written in Arrow metadata and ngspice requests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Role::Op => "op",
            Role::Dc => "dc",
            Role::Ac => "ac",
            Role::Tran => "tran",
            Role::Noise => "noise",
            Role::Capture => "capture",
            Role::NoiseTotals => "noise_totals",
        }
    }

    /// Parses a role name.
    #[must_use]
    pub fn parse(word: &str) -> Option<Role> {
        match word {
            "op" => Some(Role::Op),
            "dc" => Some(Role::Dc),
            "ac" => Some(Role::Ac),
            "tran" => Some(Role::Tran),
            "noise" => Some(Role::Noise),
            "capture" => Some(Role::Capture),
            "noise_totals" => Some(Role::NoiseTotals),
            _ => None,
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The physical kind of a vector's values and its single unit in Ledare's unit
/// registry (`ledare/quantity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Time,
    Frequency,
    Voltage,
    Current,
    VoltageDensity,
    None,
}

impl Kind {
    /// Every vector kind, in canonical order.
    pub const ALL: [Kind; 6] = [
        Kind::Time,
        Kind::Frequency,
        Kind::Voltage,
        Kind::Current,
        Kind::VoltageDensity,
        Kind::None,
    ];

    /// The kind's word as written in `ledare.sim.Vector.kind` and Arrow
    /// field metadata (`ledare.waveforms.kind`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::Time => "time",
            Kind::Frequency => "frequency",
            Kind::Voltage => "voltage",
            Kind::Current => "current",
            Kind::VoltageDensity => "voltage_density",
            Kind::None => "none",
        }
    }

    /// The kind's unit in Ledare's unit registry (`ledare/quantity`).
    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Kind::Time => "s",
            Kind::Frequency => "Hz",
            Kind::Voltage => "V",
            Kind::Current => "A",
            Kind::VoltageDensity => "V/Hz^(1/2)",
            Kind::None => "1",
        }
    }

    /// Parses a kind word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Kind> {
        match word {
            "time" => Some(Kind::Time),
            "frequency" => Some(Kind::Frequency),
            "voltage" => Some(Kind::Voltage),
            "current" => Some(Kind::Current),
            "voltage_density" => Some(Kind::VoltageDensity),
            "none" => Some(Kind::None),
            _ => None,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The part of a complex vector that an Arrow column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Real,
    Imaginary,
}

impl Part {
    /// The part's word in Arrow field metadata (`ledare.waveforms.part`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Part::Real => "real",
            Part::Imaginary => "imaginary",
        }
    }

    /// Parses a part word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Part> {
        match word {
            "real" => Some(Part::Real),
            "imaginary" => Some(Part::Imaginary),
            _ => None,
        }
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Standard quantity names of Ledare's vectors (proposals/done/pdk_packages.md,
/// "Ledare's names").
pub mod quantities {
    pub const TIME: &str = "time";
    pub const FREQUENCY: &str = "frequency";
    pub const SWEEP: &str = "sweep";
    pub const VOLTAGE: &str = "voltage";
    pub const CURRENT: &str = "current";
    pub const CHANNEL_CURRENT: &str = "channel_current";
    pub const SAVED_PREFIX: &str = "saved_";
    pub const OUTPUT_NOISE_SPECTRUM: &str = "output_noise_spectrum";
    pub const INPUT_NOISE_SPECTRUM: &str = "input_noise_spectrum";
    pub const OUTPUT_NOISE_TOTAL: &str = "output_noise_total";
    pub const INPUT_NOISE_TOTAL: &str = "input_noise_total";
    pub const NOISE_TOTAL: &str = "noise_total";
    pub const THERMAL_NOISE_TOTAL: &str = "thermal_noise_total";
    pub const FLICKER_NOISE_TOTAL: &str = "flicker_noise_total";
    pub const NO_OPERATING_POINT: &str = "no_operating_point";
}

/// Whether `name` is a valid vector quantity name: non-empty lower-case ASCII
/// letters, digits and `_`.
///
/// No character that path escaping treats as special (`\`, `.`, `(`, `)`, `[`,
/// `]`) is allowed in a quantity name, guaranteeing injectivity of [`label`].
#[must_use]
pub fn is_quantity(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Constructs `saved_<word>` for an additional device current saved by a
/// simulator option such as `.options savecurrents_bsim4`.
///
/// # Errors
///
/// Returns [`NameError`] if `word` is not a valid lower-case quantity word.
pub fn saved_quantity(word: &str) -> Result<String, NameError> {
    if !is_quantity(word) {
        return Err(NameError(format!(
            "saved quantity word {word:?} must be non-empty lower-case ASCII letters, digits and `_`"
        )));
    }
    Ok(format!("{}{word}", quantities::SAVED_PREFIX))
}

/// The fixed [`Kind`] of a standard quantity, or `None` for `"sweep"` (which
/// takes its swept source's kind, `Kind::Voltage` or `Kind::Current`) or any
/// unknown quantity.
#[must_use]
pub fn kind_of_quantity(quantity: &str) -> Option<Kind> {
    match quantity {
        quantities::TIME => Some(Kind::Time),
        quantities::FREQUENCY => Some(Kind::Frequency),
        quantities::VOLTAGE
        | quantities::OUTPUT_NOISE_TOTAL
        | quantities::INPUT_NOISE_TOTAL
        | quantities::NOISE_TOTAL
        | quantities::THERMAL_NOISE_TOTAL
        | quantities::FLICKER_NOISE_TOTAL => Some(Kind::Voltage),
        quantities::CURRENT | quantities::CHANNEL_CURRENT => Some(Kind::Current),
        quantities::OUTPUT_NOISE_SPECTRUM | quantities::INPUT_NOISE_SPECTRUM => {
            Some(Kind::VoltageDensity)
        }
        quantities::NO_OPERATING_POINT => Some(Kind::None),
        quantities::SWEEP => None,
        other => other
            .strip_prefix(quantities::SAVED_PREFIX)
            .filter(|rest| is_quantity(rest))
            .map(|_| Kind::Current),
    }
}

/// The identity of a vector in a deck: its plot's [`Role`], its `quantity`,
/// and its `path` of components (empty for a quantity of a whole analysis).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identity {
    pub role: Role,
    pub quantity: String,
    pub path: Vec<String>,
}

impl Identity {
    /// Builds and validates a vector identity.
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if `quantity` fails [`is_quantity`], any
    /// component in `path` is empty, or `quantity` is `"voltage"` or
    /// `"current"` with an empty `path`.
    pub fn new<S: Into<String>>(
        role: Role,
        quantity: impl Into<String>,
        path: impl IntoIterator<Item = S>,
    ) -> Result<Self, NameError> {
        let identity = Self {
            role,
            quantity: quantity.into(),
            path: path.into_iter().map(Into::into).collect(),
        };
        identity.validate()?;
        Ok(identity)
    }

    /// Builds a whole-analysis vector identity (empty path), e.g. `time`,
    /// `frequency`, `sweep`, `output_noise_total`, `no_operating_point`.
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if `quantity` fails [`is_quantity`] or requires a
    /// path (`"voltage"` or `"current"`).
    pub fn whole(role: Role, quantity: impl Into<String>) -> Result<Self, NameError> {
        Self::new(role, quantity, std::iter::empty::<String>())
    }

    /// Builds a net/node voltage identity (`quantity = "voltage"`).
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if `path` is empty or contains an empty
    /// component.
    pub fn voltage<S: Into<String>>(
        role: Role,
        path: impl IntoIterator<Item = S>,
    ) -> Result<Self, NameError> {
        Self::new(role, quantities::VOLTAGE, path)
    }

    /// Builds a source current identity (`quantity = "current"`).
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if `path` is empty or contains an empty
    /// component.
    pub fn current<S: Into<String>>(
        role: Role,
        path: impl IntoIterator<Item = S>,
    ) -> Result<Self, NameError> {
        Self::new(role, quantities::CURRENT, path)
    }

    /// Checks that `quantity` satisfies [`is_quantity`], every component in
    /// `path` is non-empty, and `"voltage"` / `"current"` carry a non-empty
    /// `path`.
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] on an invalid quantity, an empty path component,
    /// or a `"voltage"` or `"current"` vector without a path.
    pub fn validate(&self) -> Result<(), NameError> {
        if !is_quantity(&self.quantity) {
            return Err(NameError(format!(
                "quantity {:?} must be non-empty lower-case ASCII letters, digits and `_`",
                self.quantity
            )));
        }
        if let Some(index) = self.path.iter().position(String::is_empty) {
            return Err(NameError(format!("vector path component {index} is empty")));
        }
        if self.path.is_empty()
            && matches!(
                self.quantity.as_str(),
                quantities::VOLTAGE | quantities::CURRENT
            )
        {
            return Err(NameError(format!(
                "a {} vector's path must have at least one component",
                self.quantity
            )));
        }
        Ok(())
    }

    /// The vector's escaped label within its plot ([`label`]).
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if the identity fails [`Identity::validate`].
    pub fn label(&self) -> Result<String, NameError> {
        self.validate()?;
        label(&self.quantity, &self.path)
    }

    /// The Arrow column field name for this vector and optional complex
    /// [`Part`].
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if the identity fails [`Identity::validate`].
    pub fn field_name(&self, part: Option<Part>) -> Result<String, NameError> {
        Ok(field_name(&self.label()?, part))
    }
}
