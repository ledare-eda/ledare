//! The values that the layout's host gives a script, of its own types
//! beside the parameters' that every host gives (`procedural_host`): a
//! row's and a gap's, which `place_rows` takes, and the PDK's rules, whose
//! methods are `rules.rs`' (proposals/done/procedural_layouts.md, "The
//! interpreter"). Each holds Rust data, which a word reads back by
//! downcasting the value that it is given, and lives on the module's heap.
//! The placed rows, a pin, an enclosure and a pair of matched nets are
//! structs of the crate's own, which hold values alone.

use std::fmt;

use allocative::Allocative;
use starlark::starlark_simple_value;
use starlark::values::starlark_value;
use starlark::values::{NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue};

/// A row, as its word gives it: it states nothing until `place_rows`
/// takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct RowValue {
    /// Its word, `row`.
    pub word: &'static str,
    /// Its name.
    pub name: String,
    /// Its index in the rows that the words declared (`Recorder::rows`).
    pub index: usize,
}

starlark_simple_value!(RowValue);

impl fmt::Display for RowValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} {}>", self.word, self.name)
    }
}

#[starlark_value(type = "row")]
impl<'v> StarlarkValue<'v> for RowValue {}

/// A gap between two rows, as its word gives it: it states nothing until
/// `place_rows` takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct GapValue {
    /// Its word, `least_gap` or `exact_gap`.
    pub word: &'static str,
    /// The rows' names.
    pub a: String,
    pub b: String,
    /// Its index in the gaps that the words stated (`Recorder::gaps`).
    pub index: usize,
}

starlark_simple_value!(GapValue);

impl fmt::Display for GapValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} {} {}>", self.word, self.a, self.b)
    }
}

#[starlark_value(type = "gap")]
impl<'v> StarlarkValue<'v> for GapValue {}

/// The PDK's rules, as `rules()` gives them: `grid`, the grid in nm, and
/// the methods of the rows' Rust `tech::Tech` (rules.rs).
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct RulesValue {
    /// The PDK's name.
    pub pdk: String,
    /// The grid, in nm.
    pub grid: i64,
}

starlark_simple_value!(RulesValue);

impl fmt::Display for RulesValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<rules of {}>", self.pdk)
    }
}

#[starlark_value(type = "rules")]
impl<'v> StarlarkValue<'v> for RulesValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(crate::rules::RULES_METHODS.methods())
    }
}
