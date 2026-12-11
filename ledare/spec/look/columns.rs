// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A query's columns over one plot's rows (proposals/done/looks.md, step 13;
//! "Columns"): what the query computes, the column formulas that its
//! columns read and then its columns, in the format's order
//! (`spec_format::columns`), each checked and evaluated by the evaluator's
//! row walk (`quantity::evaluator::rows`) over the plot's vectors, each a
//! term's rows, real or, of an AC plot, complex.
//!
//! - **A name of a column's** is a vector of the plot, a column formula or
//!   a column before it, each its rows, or a formula of values or a word's
//!   field, each its one value at the condition that the plot was simulated
//!   at, which every row reads alike.
//! - **A column is typed again over each plot**, as its vectors are real or
//!   complex there: a column that the format's check typed of real vectors
//!   and that refuses a complex value, `max(v("out"), v("inp"))`, is refused
//!   of an AC plot, by the query's name, with the fix of narrowing the
//!   query, usually with `measure`. The check holds it where it plans the
//!   first round (round.rs), and the tables always.
//! - **A bare term's column is its vector's rows**, named by its term, and a
//!   computed one's by its label, in the unit that its operators give.

use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Pdk;
use quantity::evaluator::rows::{Given, Names, Series, evaluate_rows};
use quantity::evaluator::{Expr, Node, Value, check};
use quantity_from_python::Location;
use spec_fixtures::conditions::Condition;
use spec_fixtures::load::Loaded;
use spec_fixtures::scope::Scope;
use spec_format::columns::{computed, table_name};
use spec_format::model::{Look, Query};
use spec_format::{Formulas, Values, look_tree, names, placed, vector_of, vector_unit};

use crate::terms::Term;

/// One step of what a query computes: a column formula or a column, its
/// tree, which a reader's error places in the look's file.
struct Step {
    /// The name that later steps read it by.
    name: String,
    tree: Expr<Location>,
    /// Of a column, its name in a plot's table; none of a formula.
    exported: Option<String>,
    /// Of a bare term's column, its term.
    term: Option<Term>,
}

/// What a column reads by a name that is no vector and no column, a
/// formula of values or a word's field, at one condition.
pub trait Scalars {
    /// `tree` with each literal formula in its literal's place, as the
    /// checker typed it.
    fn in_place(&self, tree: &mut Expr<Location>);
    /// The value of `path`; or why it has none.
    fn value(&self, path: &[String]) -> Result<Value, String>;
}

/// A call's scope, as the runner reads one, with its formulas.
struct Read<'a, 'b> {
    scope: &'a Scope<'b>,
    formulas: &'a Values<'b>,
}

impl Scalars for Read<'_, '_> {
    fn in_place(&self, tree: &mut Expr<Location>) {
        self.formulas.in_place(tree);
    }

    fn value(&self, path: &[String]) -> Result<Value, String> {
        self.scope.value(path)
    }
}

/// How the tables evaluate a query's columns of a call's plot: at the
/// condition that the call simulated at, as `Context` does.
pub trait Evaluate {
    /// `columns` of a plot of `rows` rows, of `vectors`, each term's rows
    /// by its column's name (`Term::column`), at `condition`; or why one
    /// doesn't check.
    fn evaluate(
        &self,
        columns: &Columns,
        vectors: &BTreeMap<String, Given>,
        rows: usize,
        condition: &Condition,
    ) -> Result<Vec<Computed>, String>;

    /// What `columns` read alike at every row at `condition` (`Columns::
    /// scalars`); or why one has no value there, as of an axis of the
    /// block's own that the call's condition doesn't sweep.
    fn scalars(&self, columns: &Columns, condition: &Condition) -> Result<Scalar, String>;
}

/// The values that a query's columns read alike at every row of a call's
/// plot, a formula's of values or a word's field, each by its name, in
/// their order: two calls' columns of one stored plot are one table where
/// these are the same, as their rows are then the same.
pub type Scalar = Vec<(Vec<String>, Value)>;

/// What a query's columns read beside a plot's vectors: the block's
/// messages, the PDK, which gives a condition's supply, and the look's
/// formulas of values, of its file.
pub struct Context<'c> {
    pub loaded: &'c Loaded,
    pub formulas: &'c Formulas,
    pub look_file: &'c str,
    pub pdk: &'c Pdk,
}

impl Context<'_> {
    /// What `with` gives of the scope of `condition`, as a call reads it.
    fn at<T>(
        &self,
        condition: &Condition,
        with: impl FnOnce(&Read) -> Result<T, String>,
    ) -> Result<T, String> {
        let values = Values::new(self.formulas, self.look_file);
        let none = BTreeMap::new();
        let scope = Scope {
            messages: &self.loaded.messages,
            condition,
            vdd: condition.vdd(self.pdk)?,
            local: &none,
            formulas: &values,
            block: None,
        };
        with(&Read {
            scope: &scope,
            formulas: &values,
        })
    }
}

impl Evaluate for Context<'_> {
    fn evaluate(
        &self,
        columns: &Columns,
        vectors: &BTreeMap<String, Given>,
        rows: usize,
        condition: &Condition,
    ) -> Result<Vec<Computed>, String> {
        self.at(condition, |read| {
            columns.evaluate(vectors, rows, read, self.look_file)
        })
    }

    fn scalars(&self, columns: &Columns, condition: &Condition) -> Result<Scalar, String> {
        self.at(condition, |read| columns.scalars(read, self.look_file))
    }
}

/// What a query computes over each plot, and the terms that it reads.
pub struct Columns {
    steps: Vec<Step>,
    /// Every vector that its columns read, themselves or through column
    /// formulas, each once, in their order.
    pub terms: Vec<Term>,
}

/// A column of a plot's table: its name, its unit and its rows, and of a
/// bare term's column, its term, whose vector's kind it keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    pub name: String,
    pub unit: String,
    pub series: Series,
    pub term: Option<Term>,
}

/// The kind that a plot's table gives a computed column, where a bare
/// term's keeps its vector's, `voltage` or `current`.
pub const COMPUTED_KIND: &str = "computed";

impl Columns {
    /// What `query`, of `look`, computes. A column that doesn't convert,
    /// which the format's check refuses, is left out.
    pub fn of(look: &Look, query: &Query) -> Columns {
        let mut steps = Vec::new();
        let mut terms: Vec<Term> = Vec::new();
        for step in computed(look, query) {
            let Ok(converted) = look_tree(step.value) else {
                continue;
            };
            for (path, _) in names(&converted.tree) {
                if let Some((word, name)) = vector_of(path) {
                    let term = Term {
                        word,
                        name: name.to_string(),
                    };
                    if !terms.contains(&term) {
                        terms.push(term);
                    }
                }
            }
            let exported = step
                .column
                .and_then(|place| table_name(&query.columns[place]));
            let term = match (&exported, &converted.tree.node) {
                (Some(_), Node::Name(path)) => vector_of(path).map(|(word, name)| Term {
                    word,
                    name: name.to_string(),
                }),
                _ => None,
            };
            steps.push(Step {
                name: step.name,
                tree: converted.tree,
                exported,
                term,
            });
        }
        Columns { steps, terms }
    }

    /// Whether the query exports no column.
    pub fn is_empty(&self) -> bool {
        self.steps.iter().all(|step| step.exported.is_none())
    }

    /// The values that the columns read alike at every row, each name that
    /// is no vector and no step's, as `scalars` gives it, once, in their
    /// order; or why one has none, placed in the look's file, `look_file`.
    pub fn scalars(&self, scalars: &dyn Scalars, look_file: &str) -> Result<Scalar, String> {
        let steps: Vec<&str> = self.steps.iter().map(|step| step.name.as_str()).collect();
        let mut found: Scalar = Vec::new();
        for step in &self.steps {
            let mut tree = step.tree.clone();
            scalars.in_place(&mut tree);
            for (path, location) in names(&tree) {
                let computed = matches!(path, [name] if steps.contains(&name.as_str()));
                if computed
                    || vector_of(path).is_some()
                    || found.iter().any(|(read, _)| read == path)
                {
                    continue;
                }
                let value = scalars
                    .value(path)
                    .map_err(|why| placed(look_file, location, &why))?;
                found.push((path.to_vec(), value));
            }
        }
        Ok(found)
    }

    /// The columns of a plot of `rows` rows, of `vectors`, each term's rows
    /// by its column's name (`Term::column`), real, or complex of an AC
    /// plot, each other name read of `scalars`; or why one doesn't check,
    /// placed in the look's file, `look_file`. Of no rows, a column is
    /// typed alone.
    pub fn evaluate(
        &self,
        vectors: &BTreeMap<String, Given>,
        rows: usize,
        scalars: &dyn Scalars,
        look_file: &str,
    ) -> Result<Vec<Computed>, String> {
        let mut computed: BTreeMap<String, Given> = BTreeMap::new();
        let mut exported = Vec::new();
        for step in &self.steps {
            let mut tree = step.tree.clone();
            // A literal formula reads as its literal, as the checker typed
            // it.
            scalars.in_place(&mut tree);
            let mut given: Names = BTreeMap::new();
            for (path, location) in names(&tree) {
                let found = match vector_of(path) {
                    Some((word, name)) => vectors
                        .get(&format!("{word}({name})"))
                        .cloned()
                        .ok_or_else(|| format!("no vector {word}({name}) of the plot"))?,
                    None => match path {
                        [name] if computed.contains_key(name) => computed[name].clone(),
                        _ => Given::Value(
                            scalars
                                .value(path)
                                .map_err(|why| placed(look_file, location, &why))?,
                        ),
                    },
                };
                given.insert(path.to_vec(), found);
            }
            let checked = check(&tree, &given).map_err(|errors| {
                errors
                    .iter()
                    .map(|error| placed(look_file, &error.at, &error.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
            let series = evaluate_rows(&checked, &given, rows)
                .map_err(|error| placed(look_file, &error.at, &error.message))?;
            let unit = checked.unit().to_string();
            if let Some(name) = &step.exported {
                exported.push(Computed {
                    name: name.clone(),
                    unit: unit.clone(),
                    series: series.clone(),
                    term: step.term.clone(),
                });
            }
            computed.insert(step.name.clone(), Given::Rows { series, unit });
        }
        Ok(exported)
    }
}

/// The rows of `term`'s vector, as a plot's vector gives them: real, or of
/// an AC plot complex, in `unit`, the plot's.
pub fn given(series: Series, unit: &str) -> Given {
    Given::Rows {
        series,
        unit: unit.to_string(),
    }
}

/// A term's rows of none, of an AC plot complex, in its kind's unit, by
/// which a column is typed alone where a call runs such a plot.
pub fn typed_alone(terms: &[Term], complex: bool) -> BTreeMap<String, Given> {
    terms
        .iter()
        .map(|term| {
            let series = if complex {
                Series::Complex {
                    real: Vec::new(),
                    imaginary: Vec::new(),
                }
            } else {
                Series::Real(Vec::new())
            };
            (term.column(), given(series, vector_unit(term.word)))
        })
        .collect()
}
