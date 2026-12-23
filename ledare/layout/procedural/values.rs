// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The values that the layout's host gives a script, of its own types
//! beside the parameters' that every host gives (`procedural_host`): a
//! row's, a gap's and a frame's, which `place_rows` takes; a subcell's
//! call, which `cells` takes; a half of a row of cells and a set of its
//! pins, which `meet` takes; and the PDK's rules, whose
//! methods are `rules.rs`' (proposals/done/procedural_layouts.md, "The
//! interpreter"). Each holds Rust data, which a word reads back by
//! downcasting the value that it is given, and lives on the module's heap.
//! The placed rows, a pin, an enclosure and a pair of matched nets are
//! structs of the crate's own, which hold values alone.

use std::fmt;
use std::hash::Hash;

use allocative::Allocative;
use reference_kinds::Kind as Circuit;
use rows::declarations::{Half, PinFilter};
use starlark::collections::StarlarkHasher;
use starlark::starlark_simple_value;
use starlark::values::starlark_value;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
};

use crate::calls::Called;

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

/// The attributes and the identity of a row's or a frame's value: its
/// `name`, and one value of each declaration, so that it keys a dict.
macro_rules! declared_value {
    ($type:ident) => {
        fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
            (attribute == "name").then(|| heap.alloc(self.name.as_str()))
        }

        fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
            attribute == "name"
        }

        fn dir_attr(&self) -> Vec<String> {
            vec!["name".to_string()]
        }

        fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
            Ok($type::from_value(other).is_some_and(|other| other.index == self.index))
        }

        fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
            self.index.hash(hasher);
            Ok(())
        }
    };
}

#[starlark_value(type = "row")]
impl<'v> StarlarkValue<'v> for RowValue {
    declared_value!(RowValue);
}

/// A gap between two rows or two frames, as its word gives it: it states
/// nothing until `place_rows` takes it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct GapValue {
    /// Its word, `least_gap` or `exact_gap`.
    pub word: &'static str,
    /// The names of the two rows or frames.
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

/// A frame of rows, as `frame` gives it: it states nothing until
/// `place_rows` takes it with the frames beside it.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct FrameValue {
    /// Its name.
    pub name: String,
    /// Its index in the frames that `frame` declared (`Recorder::frames`).
    pub index: usize,
}

starlark_simple_value!(FrameValue);

impl fmt::Display for FrameValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<frame {}>", self.name)
    }
}

#[starlark_value(type = "frame")]
impl<'v> StarlarkValue<'v> for FrameValue {
    declared_value!(FrameValue);
}

/// A subcell's call, as `subcell(fn, ...)` gives it, which a row of cells
/// places (`cells`): its function bound to its arguments, a cut of its own,
/// whose name, `slice(1)`, is its `name`, by which `mirrored` and `turned`
/// name its cell.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct SubcellValue(pub Called);

starlark_simple_value!(SubcellValue);

impl fmt::Display for SubcellValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<subcell {}>", self.0.name)
    }
}

#[starlark_value(type = "subcell")]
impl<'v> StarlarkValue<'v> for SubcellValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        (attribute == "name").then(|| heap.alloc(self.0.name.as_str()))
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        attribute == "name"
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["name".to_string()]
    }
}

/// A half of a mirrored row, as `left(row)` and `right(row)` give it, which
/// `contact_set` takes in place of a whole row (Stick's halves).
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct HalfValue {
    /// The row's name.
    pub row: String,
    /// `Left` or `Right`.
    pub half: Half,
}

starlark_simple_value!(HalfValue);

impl fmt::Display for HalfValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", half_text(&self.row, self.half))
    }
}

#[starlark_value(type = "half")]
impl<'v> StarlarkValue<'v> for HalfValue {}

/// The pins of a row of cells, or of a half of a mirrored one, on one of
/// the layout's nets, as `contact_set(row, net)` gives them, optionally
/// narrowed by `only` or `without`, which `meet` and `line_up` take
/// (declarations.proto's `PinSet`).
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct PinSetValue {
    /// The row's name.
    pub row: String,
    pub half: Half,
    pub net: String,
    pub filter: Option<PinFilter>,
}

starlark_simple_value!(PinSetValue);

impl PinSetValue {
    /// The set as a script writes it, `contact_set(left(arrays),
    /// net("topp"))` or `contact_set(cells, net("fb"), only = [pin("X3.y")])`, which a meet's name and
    /// refusals say.
    pub fn text(&self) -> String {
        pin_set_text(&self.row, self.half, &self.net, self.filter.as_ref())
    }
}

/// A set of pins as a script writes it: `contact_set(left(arrays), net("topp"))`
/// or `contact_set(cells, net("fb"), only = [pin("X3.y")])`.
pub(crate) fn pin_set_text(row: &str, half: Half, net: &str, filter: Option<&PinFilter>) -> String {
    let suffix = match filter {
        None => String::new(),
        Some(filter) => {
            format!(
                ", {} = [{}]",
                filter.keyword(),
                filter.code_items().join(", ")
            )
        }
    };
    format!(
        "contact_set({}, {}{suffix})",
        half_text(row, half),
        Circuit::Net.written(net)
    )
}

impl fmt::Display for PinSetValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

#[starlark_value(type = "contact_set")]
impl<'v> StarlarkValue<'v> for PinSetValue {}

/// `row`, or its `half`, as a script that binds the row to its
/// name writes it: `arrays`, `left(arrays)`.
pub(crate) fn half_text(row: &str, half: Half) -> String {
    match half {
        Half::Whole => row.to_string(),
        Half::Left => format!("left({row})"),
        Half::Right => format!("right({row})"),
    }
}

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

/// A direct schematic instance, as `instance(name)` gives it: usable at top
/// level and before `place_rows`, exposing its `.name` and `.port_group(group)`.
#[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct InstanceValue {
    /// The direct instance's name in the block's schematic, e.g. `"XP"`.
    pub name: String,
}

starlark_simple_value!(InstanceValue);

impl fmt::Display for InstanceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<instance {}>", self.name)
    }
}

#[starlark_value(type = "instance")]
impl<'v> StarlarkValue<'v> for InstanceValue {
    fn get_methods() -> Option<&'static starlark::environment::Methods> {
        Some(crate::words::INSTANCE_METHODS.methods())
    }
}
