// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a script's calls stated, as the words record it during the run,
//! and the outputs that it becomes after the checks.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{
    AuthoredInterface, AxisHeight, CellPinPairs, Expanded, FillExclusion, FrameFill, FrameIndex,
    Meeting, Origin, PassedPin, RowPair, UnpairedPin,
};
use lowering_rust_proto::ledare::lowering::BoundLine;
use parameters_rust_proto::ledare::EdgePin;
use placed_rust_proto::ledare::rows::Rows;
use placed_rust_proto::ledare::rows::contact;
use placed_rust_proto::ledare::rows::object::Role;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_host::Place;
use rows::declarations::{Pins, RowImage};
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

/// A line-up of two sets of pins of rows of cells as `line_up` stated it,
/// which `place_rows` takes with every other stated before it.
#[derive(Clone, Debug)]
pub(crate) struct LineUpStated {
    /// Its sets, `a` of the row that stands and `b` of the row, or the
    /// half, that moves.
    pub a: Pins,
    pub b: Pins,
    /// The call of `line_up`.
    pub place: Place,
}

/// The rows of cells and passive rows whose fill exclusions merge, as
/// `exclude_fill` stated them, which `place_rows` takes with every other
/// stated before it.
#[derive(Clone, Debug)]
pub(crate) struct FillStated {
    /// The rows' names, as given.
    pub rows: Vec<String>,
    /// The instances of its rows of cells, row by row, left to right, each
    /// once.
    pub members: Vec<String>,
    /// The names of its passive rows, in the order written, each once.
    pub passive_rows: Vec<String>,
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

impl Placed {
    /// The rows' heads, each by its gate terminal's pin, which a statement of
    /// single cuts names it by (`at`), with its net.
    pub fn heads(&self) -> BTreeMap<&str, &str> {
        (self.rows.rows.iter())
            .flat_map(|row| &row.contacts)
            .filter(|c| c.kind.as_known() == Some(contact::Kind::GATE))
            .map(|c| {
                let net = c.shape.as_option().map_or("", |s| s.net.as_str());
                (c.name.as_str(), net)
            })
            .collect()
    }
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
    /// The `no_end_pads` calls whose `at` lists vias, in their order.
    pub at_vias: Vec<AtVias>,
    /// The statements by paths stated before `place_rows`, in their order.
    pub paths: Vec<PathsStated>,
    /// The meets between rows of cells, in the order of their calls.
    pub meets: Vec<MeetStated>,
    /// The line-ups of rows of cells, in the order of their calls.
    pub line_ups: Vec<LineUpStated>,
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
    /// The call of `top_to_bottom`, where the script of one frame asks for its
    /// fill to be mirrored across the drawn box's middle row as well as across
    /// its axis (`Expanded.top_to_bottom`); a frame among several asks it of
    /// its own strip (`FrameStated::top_to_bottom`).
    pub top_to_bottom: Option<Place>,
    /// What `top_to_bottom(axis = ...)` names, the source of the height about
    /// which the script of one frame is its own image top to bottom
    /// ([`Recorder::own_axis`]); None where it names none.
    pub top_to_bottom_axis: Option<String>,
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
    /// The cells' pins that a `correspondence` or an `image` pairs as mirror
    /// images, in the order of the calls (`Expanded.cell_pin_pairs`).
    pub cell_pin_pairs: Vec<CellPinPairs>,
    /// The frames that `frame` declared, in the order of its calls.
    pub frames: Vec<FrameStated>,
    /// The pairs of rows of a single-frame `place_rows(..., images = ...)`
    /// call, each `(upper, lower, across)` as indices into `rows` plus
    /// whether the pair is a `half_turn` (`across == true`) rather than a
    /// horizontal reflection `mirror_y` (`across == false`), recorded before
    /// `Mode::Plan` returns so `plan::cut_of` grants top-to-bottom credit
    /// only for `mirror_y` evidence and [`Recorder::top_to_bottom_axes`]
    /// populates `AxisHeight.images` only from `mirror_y` pairs.
    pub images: Vec<(usize, usize, bool)>,
    /// Tracked single-use interface declarations (`port`, `abut`, `connect`,
    /// `line_at`) constructed during execution.
    pub interface_decls: Vec<crate::interface::TrackedDecl>,
    /// Constructed `interface(...)` records, referenced by `InterfaceValue.id`.
    pub interfaces: Vec<crate::interface::RecordedInterface>,
    /// Local `statement(line_at(...))` calls `(decl_id, statement_place)`.
    pub local_line_statements: Vec<(usize, Place)>,
    /// `InterfaceValue.id` returned from `layout()`, if any.
    pub returned_interface: Option<usize>,
    /// Resolved authored interface emitted by `interface::finalize`.
    pub authored_interface: Option<AuthoredInterface>,
    /// Lowering `BoundLine` constraints emitted by `interface::finalize`.
    pub bound_lines: Vec<BoundLine>,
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
    /// The pairs of its rows of a capacitor or of capacitor units stated as
    /// each other's images (`images`), by their places in `rows`.
    pub images: Vec<RowImage>,
    /// Where it states `top_to_bottom = True`, asking for its strip's fill
    /// mirrored top to bottom, what establishes its axis height
    /// (`FrameFill.top_to_bottom`); None where it doesn't.
    pub top_to_bottom: Option<FrameAxis>,
    /// The call of `frame`.
    pub place: Place,
    /// Whether `place_rows` took it.
    pub taken: bool,
}

/// What a frame that states `top_to_bottom = True` takes its axis height
/// from (proposals/done/frame_fill.md, "A frame's axis height"): a rail of the
/// frame that `axis` names; a correspondence that `axis` names, a
/// `mirror_y`, which the checks after the run hold the script to, as the
/// routing makes it after the frame; a row of cells that `axis` names,
/// alone in it a subcell that is its own image top to bottom, whose cell
/// records its axis height (step 7); or, without `axis`, the frame's
/// `images`, each pair's midpoint. A script of one frame's
/// `top_to_bottom(axis = ...)` names a rail, a correspondence or a row of
/// cells alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrameAxis {
    Rail(String),
    Correspondence(String),
    Cells(String),
    Images,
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
            at_vias: Vec::new(),
            paths: Vec::new(),
            meets: Vec::new(),
            line_ups: Vec::new(),
            fills: Vec::new(),
            passed: Vec::new(),
            passed_at: BTreeMap::new(),
            exported: BTreeSet::new(),
            top_to_bottom: None,
            top_to_bottom_axis: None,
            exports: Vec::new(),
            pins_at_calls: Vec::new(),
            waivers: Vec::new(),
            same_metals: Vec::new(),
            planned: None,
            unpaired: Vec::new(),
            cell_pin_pairs: Vec::new(),
            frames: Vec::new(),
            images: Vec::new(),
            interface_decls: Vec::new(),
            interfaces: Vec::new(),
            local_line_statements: Vec::new(),
            returned_interface: None,
            authored_interface: None,
            bound_lines: Vec::new(),
        }
    }

    /// The row named `name`, if a word declared one.
    pub fn row(&self, name: &str) -> Option<&Declared> {
        self.rows.iter().find(|row| row.name == name)
    }

    /// Of a script of one frame of rows whose `top_to_bottom(axis = ...)`
    /// names a source, what it names among the rows that `place_rows` took,
    /// as a frame's `axis` names it (frames.rs's `axis_row`), or why it
    /// names none; None where nothing names one, or the rows stand in
    /// several frames.
    pub(crate) fn own_axis(&self) -> Option<Result<FrameAxis, String>> {
        let axis = self.top_to_bottom_axis.as_ref()?;
        let placed = self.placed.as_ref()?;
        if placed.declarations.frames.len() > 1 {
            return None;
        }
        let row = (self.rows.iter()).find(|row| row.taken && row.name == *axis);
        Some(crate::frames::axis_row(axis, row))
    }

    /// Of a script of one frame of rows that states `top_to_bottom`, the
    /// statement with what establishes its axis height
    /// (`Expanded.top_to_bottom_axes`): what its `axis` names (a rail, a
    /// correspondence, or a row of cells), together with any single-frame
    /// `images` pairs so the drawing checks every source against the passive
    /// row midpoints and refuses disagreement before writing the height; or
    /// nothing where neither is given, which gives no height. None of frames
    /// side by side, and where the script states no `top_to_bottom`.
    fn top_to_bottom_axes(&self) -> Vec<AxisHeight> {
        let (Some(place), Some(placed)) = (&self.top_to_bottom, &self.placed) else {
            return Vec::new();
        };
        if placed.declarations.frames.len() > 1 {
            return Vec::new();
        }
        let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let mut height = AxisHeight {
            statement: "`top_to_bottom`".to_string(),
            start: bound(place.call.start),
            end: bound(place.call.end),
            ..Default::default()
        };
        match self.own_axis() {
            Some(Ok(FrameAxis::Rail(rail))) => height.rails = vec![rail],
            Some(Ok(FrameAxis::Correspondence(named))) => height.correspondence = named,
            Some(Ok(FrameAxis::Cells(row))) => height.cells = vec![row],
            _ => {}
        }
        height.images = self
            .images
            .iter()
            .filter(|&&(_, _, across)| !across)
            .map(|&(upper, lower, _)| RowPair {
                upper: self.rows[upper].name.clone(),
                lower: self.rows[lower].name.clone(),
                ..Default::default()
            })
            .collect();
        vec![height]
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

    /// Of frames side by side, what each asks of its fill
    /// (`Expanded.frame_fills`), in the order that `place_rows` places them:
    /// of a frame that states `top_to_bottom = True`, its axis height's
    /// source, the rail or the correspondence that `axis` names, or else its
    /// `images`, each pair's rows by name. A script states no symmetry of a
    /// frame left to right: the rows' pairs alone ask for that. None of one
    /// frame of rows.
    fn frame_fills(&self) -> Vec<FrameFill> {
        let Some(placed) = &self.placed else {
            return Vec::new();
        };
        if placed.declarations.frames.len() < 2 {
            return Vec::new();
        }
        let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        (placed.declarations.frames.iter())
            .map(|declared| {
                let stated = self.frames.iter().find(|f| f.name == declared.name);
                let axis = stated.and_then(|frame| {
                    let axis = frame.top_to_bottom.as_ref()?;
                    let name = |at: usize| self.rows[frame.rows[at]].name.clone();
                    let mut height = AxisHeight {
                        statement: format!("the frame `{}`'s `top_to_bottom`", frame.name),
                        start: bound(frame.place.call.start),
                        end: bound(frame.place.call.end),
                        ..Default::default()
                    };
                    match axis {
                        FrameAxis::Rail(rail) => height.rails = vec![rail.clone()],
                        FrameAxis::Correspondence(named) => height.correspondence = named.clone(),
                        FrameAxis::Cells(row) => height.cells = vec![row.clone()],
                        FrameAxis::Images => {}
                    }
                    height.images = (frame.images.iter())
                        .map(|image| RowPair {
                            upper: name(image.a),
                            lower: name(image.b),
                            ..Default::default()
                        })
                        .collect();
                    Some(height)
                });
                FrameFill {
                    frame: declared.name.clone(),
                    top_to_bottom: axis.into_iter().collect(),
                    ..Default::default()
                }
            })
            .collect()
    }

    /// The outputs of the statements, the rows and the routing recorded,
    /// after a run that placed the rows and whose checks pass: the rows'
    /// statements, the parameters' first; and the `Expanded`, its graph in
    /// the order of the calls with each name's provenance, and the layout's
    /// statements in the order of their calls, then one of two cuts for
    /// each axis, at its vias in the order of their calls, then each
    /// `alike`'s, in the order of their calls, whether the layout asks for
    /// fill mirrored across the middle row, and of rows of cells the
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
        let frame_fills = self.frame_fills();
        let top_to_bottom_axes = self.top_to_bottom_axes();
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
                rows: fill.passive_rows,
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
                top_to_bottom: self.top_to_bottom.is_some(),
                frame_fills,
                top_to_bottom_axes,
                passed: self.passed,
                meets: placed.meetings,
                fill_exclusions,
                frames: placed.frames,
                unpaired: self.unpaired,
                cell_pin_pairs: self.cell_pin_pairs,
                authored_interface: self
                    .authored_interface
                    .map_or_else(MessageField::none, MessageField::some),
                bound_lines: self.bound_lines,
                ..Default::default()
            },
        }
    }
}
