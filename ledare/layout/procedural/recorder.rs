//! What a script's calls stated, as the words record it during the run,
//! and the outputs that it becomes after the checks.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::OpenLayers;
use expansion_rust_proto::ledare::stick::Expanded;
use parameters_rust_proto::ledare::EdgePin;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_host::Place;
use rows::native::{Native, StatedGap};
use statements::Stated;
use statements_rust_proto::ledare::{Statement, Statements, TwoCuts, statement, two_cuts};

use crate::host::Outputs;
use crate::stating::two_cuts;
use crate::things::{Axis, Routing};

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
    /// each axis, at its vias in the order of their calls, and the layers
    /// left open, an entry for each call of `leave_open`, in their order.
    pub fn into_outputs(self) -> Outputs {
        let rows_statements = self.going(&Goes::Rows);
        let mut layout_statements = self.going(&Goes::Layout);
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
        let provenance = self.routing.provenance();
        let placed = self.placed.unwrap_or_else(|| Placed {
            place: Place::end(""),
            declarations: Declarations::default(),
            rows: Rows::default(),
            checked: Vec::new(),
        });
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
                ..Default::default()
            },
        }
    }
}
