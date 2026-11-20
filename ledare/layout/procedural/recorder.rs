//! What a script's calls stated, as the words record it during the run,
//! and the outputs that it becomes after the checks.

use buffa::MessageField;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::Graph;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_host::Place;
use rows::native::{Native, StatedGap};
use statements::Stated;
use statements_rust_proto::ledare::Statements;

use crate::host::Outputs;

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
    /// How many of `statements` were stated before the rows were placed:
    /// those that the rows draw by.
    pub before_rows: usize,
    /// The rows placed; None until `place_rows` is called.
    pub placed: Option<Placed>,
}

impl Recorder {
    /// A recorder of nothing stated yet but `stated`, the statements stated
    /// before the script runs, the parameters'.
    pub fn new(stated: Vec<Stated>) -> Recorder {
        Recorder {
            rows: Vec::new(),
            gaps: Vec::new(),
            before_rows: stated.len(),
            statements: stated,
            placed: None,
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

    /// The outputs of the statements and the rows recorded, after a run
    /// that placed the rows and whose checks pass.
    pub fn into_outputs(self) -> Outputs {
        let placed = self.placed.unwrap_or_else(|| Placed {
            place: Place::end(""),
            declarations: Declarations::default(),
            rows: Rows::default(),
        });
        Outputs {
            declarations: placed.declarations,
            statements: Statements {
                statements: self.statements[..self.before_rows]
                    .iter()
                    .map(statements::to_message)
                    .collect(),
                ..Default::default()
            },
            rows: placed.rows,
            expanded: Expanded {
                graph: MessageField::some(Graph::default()),
                ..Default::default()
            },
        }
    }
}
