// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a script's calls stated, as the words record it during the run,
//! and the outputs that it becomes after the checks.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::OpenLayers;
use expansion_rust_proto::ledare::stick::{
    Expanded, FillExclusion, FrameIndex, Meeting, Origin, PassedPin, UnpairedPin,
};
use parameters_rust_proto::ledare::EdgePin;
use placed_rust_proto::ledare::rows::Rows;
use placed_rust_proto::ledare::rows::object::Role;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_host::Place;
use rows::declarations::Pins;
use rows::native::{Native, StatedGap};
use statements::Stated;
use statements_rust_proto::ledare::{Statement, Statements, TwoCuts, statement, two_cuts};

use crate::calls::Called;
use crate::host::Outputs;
use crate::stating::two_cuts;
use crate::things::{Axis, Routing, origin};

/// A row as its word declared it, which states nothing until `place_rows`
/// takes it.
#[derive(Clone, Debug)]
pub(crate) struct Declared {
    /// Its name, the word's first argument.
    pub name: String,
    /// Its declaration, made and checked by the rows' crate.
    pub row: Native,
    /// Of a rail, the name of the top rail of the guard ring whose bottom
    /// it is (`ring`).
    pub ring: Option<String>,
    /// The call of its word.
    pub place: Place,
    /// Whether `place_rows` took it.
    pub taken: bool,
    /// Of a row of cells, the calls of the subcells among its cells
    /// (`Called`), left to right, each of which its declaration places as
    /// an instance of its cut's name, its function's with its arguments:
    /// none of a row of the schematic's instances alone.
    pub subcells: Vec<Called>,
}

/// A gap between two rows as its word stated it, which states nothing
/// until `place_rows` takes it.
#[derive(Clone, Debug)]
pub(crate) struct GapStated {
    /// Its word, `least_gap` or `exact_gap`.
    pub word: &'static str,
    /// The rows' names, as given.
    pub a: String,
    pub b: String,
    /// The gap, None for none in the variant.
    pub gap: Option<StatedGap>,
    /// The call of its word.
    pub place: Place,
    /// Whether `place_rows` took it.
    pub taken: bool,
}

/// A meet between two sets of pins of rows of cells as `meet` stated it,
/// which `place_rows` takes with every other stated before it.
#[derive(Clone, Debug)]
pub(crate) struct MeetStated {
    /// Its sets, `a` of the row above and `b` of the row below.
    pub a: Pins,
    pub b: Pins,
    /// Its text as the script writes it, which names it.
    pub text: String,
    /// The call of `meet`.
    pub place: Place,
}

/// The rows of cells and passive rows whose fill exclusions merge, as
/// `exclude_fill` stated them, which `place_rows` takes with every other
/// stated before it.
#[derive(Clone, Debug)]
pub(crate) struct FillStated {
    /// The rows' names, as given.
    pub rows: Vec<String>,
    /// Their members, row by row: a row of cells' instances, left to right,
    /// and a passive row's devices, each once, a capacitor whose units
    /// several of the rows hold among them, as `Layout.exclude_fill` takes
    /// each member once.
    pub members: Vec<String>,
    /// Its reason.
    pub why: String,
    /// The call of `exclude_fill`.
    pub place: Place,
}

/// The rows as `place_rows` placed them.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    /// The call of `place_rows`.
    pub place: Place,
    /// The declarations that it placed.
    pub declarations: Declarations,
    /// The rows placed.
    pub rows: Rows,
    /// The rows as the statements' check reads them, each one's name, its
    /// frame's and its kind.
    pub checked: Vec<statements::Row>,
    /// Each meet with the rows' contacts of its two sets, as placed, which
    /// the drawing checks on the drawn cell (`Expanded.meets`).
    pub meetings: Vec<Meeting>,
    /// Of frames side by side, each one's name and the place of its
    /// `frame`, left to right, which a report of a lowering places its
    /// offset by (`$frame.<name>`, diagram.py's `variables`): the frames'
    /// index (`Expanded.frames`) without its tracks and columns, a
    /// diagram's alone; none of the rows' one frame, which has no name.
    pub frames: Vec<FrameIndex>,
}

/// Where a statement goes among the outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Goes {
    /// Among the statements that the rows draw by: the parameters', and
    /// each `least_spaces` of the rows' poly or diffusion figures.
    Rows,
    /// Among the layout's statements, which the `Expanded` holds.
    Layout,
    /// A via's two cuts, `cuts`, which the `Expanded` holds in one
    /// statement of each axis.
    Cuts { via: String, along: Axis },
    /// Gaps between rows held alike (`alike`), which the `Expanded` holds
    /// after the vias' cuts, as Stick's expansion writes the gaps that a
    /// diagram's symmetry statements keep each other's images.
    Alike,
}

/// Where a statement was stated: the call of its word, or the parameters'
/// field that states it, and where it goes.
#[derive(Clone, Debug)]
pub(crate) struct Stating {
    /// The call of its word; None for the parameters'.
    pub place: Option<Place>,
    /// The parameters' field that states it.
    pub field: Option<String>,
    pub goes: Goes,
}

/// A `no_end_pads` whose `at` lists vias, which is stated once the script
/// has run, of the nets that its vias are joined to
/// (`stating::state_at_vias`).
#[derive(Clone, Debug)]
pub(crate) struct AtVias {
    /// The vias' names, sorted, each once.
    pub vias: Vec<String>,
    pub layers: Vec<String>,
    pub why: String,
    /// The call of its word.
    pub place: Place,
    /// How many statements were stated before it, where it goes among them.
    pub position: usize,
}

/// A statement of the same metal or a waiver of a matched group's keep-off
/// that names a placed block's group by its members' paths, stated before
/// `place_rows`, whose blocks the host holds to those that the rows of
/// cells place once the script has run (`stating::unplaced`).
#[derive(Clone, Debug)]
pub(crate) struct PathsStated {
    /// Its word, `same_metal` or `allow_unrelated_conductors`.
    pub word: &'static str,
    /// The blocks whose group it names, each by its instance in the
    /// layout's own cell, sorted, each once.
    pub blocks: Vec<String>,
    /// The call of its word.
    pub place: Place,
}

/// The provenance of each object of the placed rows `rows` that the
/// lowering may name, whatever names it: a row's bound, a tap row's rail, a
/// row's metal and a pin's support, each found by its row and its role
/// (`Object.row`, `Object.role`), never by its name's spelling, at the call
/// of its row's word among `declared`, with its row (`Origin.row`), in the
/// placed rows' order, as Stick's expansion traces a diagram's at its
/// band's definition (expansion/expand.rs, `row_objects`): so that a
/// report of a lowering places every object that it names, as its
/// completion names objects that no order of the script's does, and each
/// row's offset (`$row.<row>`, diagram.py's `variables`). An object of a
/// row that no word declared has none, as Stick's of a row that no band
/// names.
fn row_objects(rows: &Rows, declared: &[Declared]) -> Vec<Origin> {
    let mut found = Vec::new();
    for object in &rows.objects {
        let Some(row) = declared.iter().find(|d| d.name == object.row) else {
            continue;
        };
        let (name, net) = (&object.row, &object.net);
        let what = match object.role.as_known() {
            Some(Role::BOUND) => format!("the bound of the row `{name}`, as the rows place it"),
            Some(Role::RAIL) => format!("the rail of the row `{name}`, as the rows place it"),
            Some(Role::METAL) if matches!(row.row, Native::Instances(_)) => format!(
                "the metal on {net:?} of the row `{name}`'s cells on a layer that they leave \
                 open, as the rows place it"
            ),
            Some(Role::METAL) => {
                format!("the metal on {net:?} of the row `{name}`, as the rows place it")
            }
            Some(Role::SUPPORT) => format!(
                "the support of the rows' pin `{}`, as the rows place it",
                object.name.strip_prefix("native.").unwrap_or(&object.name)
            ),
            _ => continue,
        };
        let mut traced = origin(&object.name, &row.place, &what);
        traced.row = object.row.clone();
        found.push(traced);
    }
    found
}

/// What the script's calls stated, in their order.
#[derive(Debug)]
pub(crate) struct Recorder {
    /// The rows that the rows' words declared, in the order of their calls.
    pub rows: Vec<Declared>,
    /// The gaps that the gaps' words stated, in the order of their calls.
    pub gaps: Vec<GapStated>,
    /// The statements stated, in their order: the parameters' first, then
    /// the script's.
    pub statements: Vec<Stated>,
    /// Where each of `statements` was stated, and where it goes.
    pub origins: Vec<Stating>,
    /// The rows placed; None until `place_rows` is called.
    pub placed: Option<Placed>,
    /// The routing's things and the graph that they wrote.
    pub routing: Routing,
    /// The edges on which the cell abuts its neighbours (`abut`).
    pub abut: Vec<String>,
    /// Where the ports' pins stand along their edges (`pins_at`).
    pub pins_at: Vec<EdgePin>,
    /// The layers that the cell leaves open, each call's with its reason
    /// (`leave_open`), and the call's place, which a later call that names
    /// one of them again is refused by.
    pub open_layers: Vec<(OpenLayers, Place)>,
    /// The `no_end_pads` calls whose `at` lists vias, in their order.
    pub at_vias: Vec<AtVias>,
    /// The statements by paths stated before `place_rows`, in their order.
    pub paths: Vec<PathsStated>,
    /// The meets between rows of cells, in the order of their calls.
    pub meets: Vec<MeetStated>,
    /// The rows of cells whose fill exclusions merge, in the order of their
    /// calls.
    pub fills: Vec<FillStated>,
    /// The cells' pins that `export` passes as the block's pins, one entry
    /// for each port, in the order of its first export, its contacts in the
    /// order of their exports (`Expanded.passed`).
    pub passed: Vec<PassedPin>,
    /// The place of the export of each contact of `passed`, by its name,
    /// which a second export of it is refused by.
    pub passed_at: BTreeMap<String, Place>,
    /// The terminals that `export` passed through, by their index among
    /// the routing's things, which the checks after the run take as met.
    pub exported: BTreeSet<usize>,
    /// The call of `top_to_bottom`, where the script states that its
    /// drawing is its own image top to bottom (`Expanded.top_to_bottom`).
    pub top_to_bottom: Option<Place>,
    /// The net of each `export`, of a segment or of a cell's pin, at its
    /// call, in their order: a subcell's pins, which its cut's check holds
    /// to its ports (plan.rs).
    pub exports: Vec<(String, Place)>,
    /// The call of each `pins_at`, in their order, which a subcell's cut's
    /// check refuses.
    pub pins_at_calls: Vec<Place>,
    /// Each waiver of a matched group, `allow_unrelated_conductors`, its
    /// members as written, at its call, in their order, which a subcell's
    /// cut's check holds to its own drawing.
    pub waivers: Vec<(Vec<String>, Place)>,
    /// Each statement of the same metal, `same_metal`, its members as
    /// written, whether its coverage is "none", at its call, in their order,
    /// which a subcell's cut's check holds to its own rows' devices.
    pub same_metals: Vec<(Vec<String>, bool, Place)>,
    /// Where a plan's `place_rows` stopped the function, having taken its
    /// rows (`Declared::taken`); None where it didn't.
    pub planned: Option<Place>,
    /// The cells' pins that a `correspondence` lists as having no image,
    /// in the order of the calls (`Expanded.unpaired`).
    pub unpaired: Vec<UnpairedPin>,
    /// The frames that `frame` declared, in the order of its calls.
    pub frames: Vec<FrameStated>,
}

/// A frame of rows as `frame` declared it, which states nothing until
/// `place_rows` takes it with the frames beside it.
#[derive(Clone, Debug)]
pub(crate) struct FrameStated {
    /// Its name, which the gaps between frames and `align`'s errors name.
    pub name: String,
    /// Its rows, from the top down, by their index among the rows that the
    /// words declared (`Recorder::rows`).
    pub rows: Vec<usize>,
    /// The gaps between its rows, by their index among the gaps that the
    /// words stated (`Recorder::gaps`).
    pub gaps: Vec<usize>,
    /// The call of `frame`.
    pub place: Place,
    /// Whether `place_rows` took it.
    pub taken: bool,
}

impl Recorder {
    /// A recorder of nothing stated yet but `stated`, the statements stated
    /// before the script runs, the parameters', each with the field that
    /// states it.
    pub fn new(stated: Vec<(Stated, String)>) -> Recorder {
        let (statements, origins) = stated
            .into_iter()
            .map(|(statement, field)| {
                (
                    statement,
                    Stating {
                        place: None,
                        field: Some(field),
                        goes: Goes::Rows,
                    },
                )
            })
            .unzip();
        Recorder {
            rows: Vec::new(),
            gaps: Vec::new(),
            statements,
            origins,
            placed: None,
            routing: Routing::default(),
            abut: Vec::new(),
            pins_at: Vec::new(),
            open_layers: Vec::new(),
            at_vias: Vec::new(),
            paths: Vec::new(),
            meets: Vec::new(),
            fills: Vec::new(),
            passed: Vec::new(),
            passed_at: BTreeMap::new(),
            exported: BTreeSet::new(),
            top_to_bottom: None,
            exports: Vec::new(),
            pins_at_calls: Vec::new(),
            waivers: Vec::new(),
            same_metals: Vec::new(),
            planned: None,
            unpaired: Vec::new(),
            frames: Vec::new(),
        }
    }

    /// The row named `name`, if a word declared one.
    pub fn row(&self, name: &str) -> Option<&Declared> {
        self.rows.iter().find(|row| row.name == name)
    }

    /// The statements stated so far, the parameters' first, of which
    /// `rules()`' `drawn_space` reads the rows' figures kept at the least,
    /// as `Tech.least_rows` holds them.
    pub fn stated(&self) -> &[Stated] {
        &self.statements
    }

    /// The statements that go as `goes` says, as messages, in their order.
    fn going(&self, goes: &Goes) -> Vec<Statement> {
        self.statements
            .iter()
            .zip(&self.origins)
            .filter(|(_, stating)| &stating.goes == goes)
            .map(|(statement, _)| statements::to_message(statement))
            .collect()
    }

    /// The outputs of the statements, the rows and the routing recorded,
    /// after a run that placed the rows and whose checks pass: the rows'
    /// statements, the parameters' first; and the `Expanded`, its graph in
    /// the order of the calls with each name's provenance, and the layout's
    /// statements in the order of their calls, then one of two cuts for
    /// each axis, at its vias in the order of their calls, then each
    /// `alike`'s, in the order of their calls, the layers left open, an
    /// entry for each call of `leave_open`, in their order, whether the
    /// drawing is its own image top to bottom, and of rows of cells the
    /// cells' pins that `export` passes, each meet's sets as placed and each
    /// `exclude_fill`'s instances, in the order of their calls, as Stick's
    /// expansion writes a diagram's.
    pub fn into_outputs(self) -> Outputs {
        let rows_statements = self.going(&Goes::Rows);
        let mut layout_statements = self.going(&Goes::Layout);
        let alike = self.going(&Goes::Alike);
        for (axis, vias) in two_cuts(&self.origins) {
            layout_statements.push(Statement {
                kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                    at: vias,
                    along: EnumValue::from(match axis {
                        Axis::X => two_cuts::Axis::X,
                        Axis::Y => two_cuts::Axis::Y,
                    }),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        layout_statements.extend(alike);
        let mut provenance = self.routing.provenance();
        if let Some(placed) = &self.placed {
            provenance.extend(row_objects(&placed.rows, &self.rows));
            // Of frames side by side, each frame's offset at its `frame`'s
            // call, with its callers, which a report of a lowering places
            // the offset by (`$frame.<name>`, diagram.py's `located`), as
            // the frames' index places a diagram's.
            if placed.declarations.frames.len() > 1 {
                for frame in self.frames.iter().filter(|f| f.taken) {
                    let what = format!(
                        "the offset of the frame `{}`, as the rows place it",
                        frame.name
                    );
                    provenance.push(origin(
                        &format!("$frame.{}", frame.name),
                        &frame.place,
                        &what,
                    ));
                }
            }
        }
        let placed = self.placed.unwrap_or_else(|| Placed {
            place: Place::end(""),
            declarations: Declarations::default(),
            rows: Rows::default(),
            checked: Vec::new(),
            meetings: Vec::new(),
            frames: Vec::new(),
        });
        let fill_exclusions = self
            .fills
            .into_iter()
            .map(|fill| FillExclusion {
                members: fill.members,
                why: fill.why,
                ..Default::default()
            })
            .collect();
        Outputs {
            declarations: placed.declarations,
            statements: Statements {
                statements: rows_statements,
                ..Default::default()
            },
            rows: placed.rows,
            expanded: Expanded {
                graph: MessageField::some(self.routing.graph),
                provenance,
                statements: layout_statements,
                abut: self.abut,
                pins_at: self.pins_at,
                open_layers: self
                    .open_layers
                    .into_iter()
                    .map(|(opened, _)| opened)
                    .collect(),
                top_to_bottom: self.top_to_bottom.is_some(),
                passed: self.passed,
                meets: placed.meetings,
                fill_exclusions,
                frames: placed.frames,
                unpaired: self.unpaired,
                ..Default::default()
            },
        }
    }
}
