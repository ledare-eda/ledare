// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a script declares of its interface, as the words' values hold it and the
//! recorder keeps it until the script has run: access expressions, line
//! expressions, the tracked single-use declarations and the `interface(...)`
//! itself.

use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use procedural_host::Place;
use rows::declarations::Pins;
use starlark::starlark_simple_value;
use starlark::values::{
    NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, starlark_value,
};

use super::placed::PlacedSiteValue;
use crate::things::Thing;

/// Access leaf recorded by `expose(...)`, `run(...)`, or `union(...)`.
#[derive(Clone, Debug)]
pub(crate) enum ScriptAccessLeaf {
    Segment {
        thing: Arc<Thing>,
        expand_whole_run: bool,
        place: Place,
    },
    Rail {
        row: String,
        place: Place,
    },
    ChildSite {
        site: Box<PlacedSiteValue>,
        place: Place,
    },
    PinSet {
        set: Pins,
        place: Place,
    },
    PinNode {
        thing: Arc<Thing>,
        place: Place,
    },
}

/// Starlark value returned by `run(piece)`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct RunAccessValue {
    pub thing: Arc<Thing>,
    pub place: Place,
}

starlark_simple_value!(RunAccessValue);

impl fmt::Display for RunAccessValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "run({})", self.thing.name)
    }
}

#[starlark_value(type = "run_access")]
impl<'v> StarlarkValue<'v> for RunAccessValue {}

/// Starlark value returned by `union(a, b, *more)`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct UnionAccessValue {
    pub leaves: Vec<ScriptAccessLeaf>,
}

starlark_simple_value!(UnionAccessValue);

impl fmt::Display for UnionAccessValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<union of {} leaves>", self.leaves.len())
    }
}

#[starlark_value(type = "union_access")]
impl<'v> StarlarkValue<'v> for UnionAccessValue {}

/// One source of `midline(...)` in a script.
#[derive(Clone, Debug)]
pub(crate) enum ScriptMidlineSource {
    Segment {
        thing: Arc<Thing>,
        expand_whole_run: bool,
    },
    Rail {
        row: String,
    },
    ChildSite {
        site: Box<PlacedSiteValue>,
    },
    PinSet {
        set: Pins,
    },
}

/// Target of `landmark_of(target, name)` in a script.
#[derive(Clone, Debug)]
pub(crate) enum ScriptLandmarkTarget {
    Instance(String),
    Subcell(String),
}

/// Line expression value (shareable across multiple consumers).
#[derive(Clone, Debug)]
pub(crate) enum ScriptLine {
    Axis {
        correspondence: String,
        place: Place,
    },
    Midline {
        first: Box<ScriptMidlineSource>,
        second: Option<Box<ScriptMidlineSource>>,
        place: Place,
    },
    Landmark {
        name: String,
        place: Place,
    },
    LandmarkOf {
        target: ScriptLandmarkTarget,
        name: String,
        place: Place,
    },
}

/// Starlark value representing a shareable line expression.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct LineValue(pub ScriptLine);

starlark_simple_value!(LineValue);

impl fmt::Display for LineValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ScriptLine::Axis { correspondence, .. } => write!(f, "axis({correspondence:?})"),
            ScriptLine::Midline { second: None, .. } => write!(f, "midline(...)"),
            ScriptLine::Midline {
                second: Some(_), ..
            } => write!(f, "midline(..., ...)"),
            ScriptLine::Landmark { name, .. } => write!(f, "landmark({name:?})"),
            ScriptLine::LandmarkOf { target, name, .. } => match target {
                ScriptLandmarkTarget::Instance(i) => {
                    write!(f, "landmark_of(part({i:?}), {name:?})")
                }
                ScriptLandmarkTarget::Subcell(s) => write!(f, "landmark_of({s}, {name:?})"),
            },
        }
    }
}

#[starlark_value(type = "line")]
impl<'v> StarlarkValue<'v> for LineValue {}

/// Coordinate choice of `line_at(line, x = ... | y = ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptLineCoord {
    X,
    Y,
}

impl ScriptLineCoord {
    pub fn word(self) -> &'static str {
        match self {
            ScriptLineCoord::X => "x",
            ScriptLineCoord::Y => "y",
        }
    }
}

/// Tracked declaration payload stored in `Recorder.interface_decls`.
#[derive(Clone, Debug)]
pub(crate) enum TrackedDeclKind {
    Port {
        name: String,
        named_sites: bool,
        sites: Vec<(String, Vec<ScriptAccessLeaf>, Place)>,
        optional_sites: Vec<String>,
    },
    Forward {
        instance: String,
        child_port: String,
    },
    ForwardGroup {
        instance: String,
        group: String,
        without: Vec<String>,
    },
    Abut {
        edges: Vec<String>,
    },
    Connect {
        port: String,
        kind: ScriptConnectKind,
    },
    LineAt {
        line: Box<ScriptLine>,
        coord: ScriptLineCoord,
        /// `None` when the script passed `x = None` / `y = None` (consumed once, emits no constraint).
        value: Option<i64>,
    },
    Continuable {
        port: String,
        site: Option<String>,
        along: Option<ScriptAccessLeaf>,
        to: Option<String>,
    },
    Reaches {
        port: String,
        to: Vec<String>,
        site: Option<String>,
        along: Option<ScriptAccessLeaf>,
    },
    ReachesGroup {
        group: String,
        to: Vec<String>,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum ScriptConnectKind {
    AllOf(Vec<String>),
    AnyOf(Vec<String>),
    AllSites,
}

impl ScriptConnectKind {
    pub fn display_call(&self, port: &str) -> String {
        match self {
            ScriptConnectKind::AllOf(keys) => {
                let items: Vec<String> = keys.iter().map(|s| format!("{s:?}")).collect();
                format!("connect(port({port:?}), all_of = [{}])", items.join(", "))
            }
            ScriptConnectKind::AnyOf(keys) => {
                let items: Vec<String> = keys.iter().map(|s| format!("{s:?}")).collect();
                format!("connect(port({port:?}), any_of = [{}])", items.join(", "))
            }
            ScriptConnectKind::AllSites => format!("connect(port({port:?}), all_sites = True)"),
        }
    }
}

/// One tracked single-use declaration constructed during script execution.
#[derive(Clone, Debug)]
pub(crate) struct TrackedDecl {
    pub kind: TrackedDeclKind,
    pub place: Place,
    pub consumers: Vec<Place>,
}

impl TrackedDecl {
    pub fn word(&self) -> &'static str {
        match &self.kind {
            TrackedDeclKind::Port { .. } => "expose",
            TrackedDeclKind::Forward { .. } => "forward",
            TrackedDeclKind::ForwardGroup { .. } => "forward_group",
            TrackedDeclKind::Abut { .. } => "abut",
            TrackedDeclKind::Connect { .. } => "connect",
            TrackedDeclKind::LineAt { .. } => "line_at",
            TrackedDeclKind::Continuable { .. } => "continuable",
            TrackedDeclKind::Reaches { .. } | TrackedDeclKind::ReachesGroup { .. } => "reaches",
        }
    }
}

/// Starlark value representing a tracked single-use declaration (`expose`,
/// `abut`, `connect`, or `line_at`).
#[derive(Clone, Copy, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct DeclValue {
    pub id: usize,
    pub word: &'static str,
}

starlark_simple_value!(DeclValue);

impl fmt::Display for DeclValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} declaration #{}>", self.word, self.id)
    }
}

#[starlark_value(type = "declaration")]
impl<'v> StarlarkValue<'v> for DeclValue {}

/// One constructed `interface(...)` recorded in `Recorder.interfaces`.
#[derive(Clone, Debug)]
pub(crate) struct RecordedInterface {
    pub ports: Vec<usize>,
    pub landmarks: Vec<(String, ScriptLine, Place)>,
    pub guarantees: Vec<usize>,
    pub requires_from_parent: Vec<usize>,
    pub place: Place,
}

/// Starlark value returned by `interface(...)`, intended to be returned from
/// `layout()` or a private subcell drawing function.
#[derive(Clone, Copy, Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
#[allocative(skip)]
pub(crate) struct InterfaceValue {
    pub id: usize,
}

starlark_simple_value!(InterfaceValue);

impl fmt::Display for InterfaceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<interface #{}>", self.id)
    }
}

#[starlark_value(type = "interface")]
impl<'v> StarlarkValue<'v> for InterfaceValue {}
