// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A file's formulas (decisions/specs.md, "A bench or a spec binds formulas
//! at its top, ..."; bench_format.md, "Formulas"): each converted or
//! expanded once, in their order, which the checker types (check.rs) and the
//! runner evaluates at each condition (`Values`), so that a formula means
//! one thing wherever its file reads it: one environment, in one place.
//!
//! A formula of a value, `reference = condition().vdd / 2`, is a name of
//! what its expression gives, which a use reads at its own condition, as its
//! expression written in place would give it there: the same tree of the
//! same names, so the same doubles, and a number where it is one, as the
//! estimate's arithmetic tells them (`estimates`). It is evaluated once a
//! condition, when first read, and never expanded into the expressions that
//! read it, so that formulas that read each other in a chain cost their own
//! texts alone. A formula of conditions, a spec's, `pvt = corners() *
//! temperatures(-40, 27, 125)`, is its product's axes, each formula of
//! conditions that it names expanded into its own, which a test's
//! conditions read as their own axes; a sum of products,
//! `matching = corners("tt") * temperatures(-40, 27, 125) + corners("ff") *
//! temperatures(-40)`, is each product so expanded, which a product that
//! names it multiplies as one factor (`Expanded`).
//!
//! A formula reads the formulas bound above it, and neither itself nor one
//! below it, so that the file reads from the top down and no formula's value
//! waits on one that reads it.
//!
//! A formula of a dict by key, a spec's, `swings = {"outp": output_swing,
//! "clk": clock_swing}`, is no value of its own: an expectation's value
//! across a collection reads it at each of the collection's keys, its key's
//! entry's value, each converted as a formula's value is and evaluated where
//! read (`Values::keyed`), the dict's keys exactly the collection's.
//!
//! A formula bound to a literal, a number, `q("40 degC")` or `pi()`, or to
//! another such formula by its name alone, stands for that literal wherever
//! it is read (`in_place`): the evaluator reads a literal otherwise than a
//! name, as `-q("40 degC")` negates the value written where `-temp` of a
//! name of degC means nothing, and `x ** 2` reads its exponent exactly. A
//! literal is one node, so that standing in its place costs no more than its
//! name, however many aliases lead to it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use quantity::evaluator::{Expr, Node, Ratio, Value, check, evaluate};
use quantity_from_python::Location;

use crate::diagnostic::At;
use crate::estimates::number;
use crate::expression::{self, names};
use crate::model::{
    Axis, Bench, Conditions, Expression, Formula, Look, Place, Spec, axis, formula,
};
use crate::read::MOST_OPERATORS;

/// The most axes that a product of conditions expands to, each formula of
/// conditions that it names in place of its name: as many as one product
/// could write within `MOST_OPERATORS`, each axis a `*` and an opening
/// bracket, so that formulas that name each other twice over can't make a
/// test's axes exponentially many.
pub const MOST_AXES: usize = MOST_OPERATORS / 2;

/// The words of a product of conditions' axes, each before `(`: the
/// condition's own, and `sweep` and `points`, axes of the block's own.
pub const AXES: &[&str] = &[
    "corners",
    "passive_corners",
    "temperatures",
    "supplies",
    "sweep",
    "points",
];

/// Conditions expanded, each formula of conditions that they name in its
/// place: a sum of products, in their order, each product's factors in
/// theirs, an axis, or the sum of a formula that adds products, which
/// conditions.py multiplies as it joins, each condition of a factor with
/// each of those after it, so that `x * matching` is, for each of x's
/// values, matching's conditions in their order. A formula of one product
/// stands as its factors, in place of its name. No conditions are one
/// product of no factors, the nominal condition.
#[derive(Clone, Debug, PartialEq)]
pub struct Expanded {
    pub products: Vec<Vec<Factor>>,
}

/// A factor of a product of conditions, expanded (`Expanded`).
#[derive(Clone, Debug, PartialEq)]
pub enum Factor {
    Axis(Axis),
    Sum(Expanded),
}

impl Expanded {
    /// One product of `axes`, each an axis that names no formula.
    pub fn product(axes: &[Axis]) -> Expanded {
        Expanded {
            products: vec![axes.iter().cloned().map(Factor::Axis).collect()],
        }
    }

    /// Every axis that it holds, its factors' sums' too, in their order.
    pub fn axes(&self) -> Vec<&Axis> {
        let mut found = Vec::new();
        for product in &self.products {
            for factor in product {
                match factor {
                    Factor::Axis(axis) => found.push(axis),
                    Factor::Sum(sum) => found.extend(sum.axes()),
                }
            }
        }
        found
    }
}

/// Every product of axes that `spec` writes, each of its formulas' of
/// conditions and each of its tests' conditions, and each product that a
/// sum of them adds.
pub(crate) fn products(spec: &Spec) -> Vec<&[Axis]> {
    let mut found: Vec<&[Axis]> = Vec::new();
    for bound in &spec.formulas {
        if let Some(formula::Value::Conditions(conditions)) = &bound.value {
            found.push(&conditions.axes);
            found.extend(conditions.added.iter().map(|added| added.axes.as_slice()));
        }
    }
    for test in &spec.tests {
        found.push(&test.conditions);
        found.extend(test.added.iter().map(|added| added.axes.as_slice()));
        if let Some(after) = test.after_layout.as_option()
            && !after.conditions.is_empty()
        {
            found.push(&after.conditions);
            found.extend(after.added.iter().map(|added| added.axes.as_slice()));
        }
    }
    found
}

/// A file's formulas, each converted or expanded, in their order.
pub struct Formulas {
    entries: Vec<Entry>,
}

struct Entry {
    name: String,
    place: Place,
    held: Held,
    /// The literal that it is bound to, itself or through the formula that
    /// it names alone: a number or a quantity, as its file writes it.
    literal: Option<Expr<Location>>,
    /// Of a table or a dict by key, the ratio that a checker types a read
    /// of it as, what its cases or entries say together, which each read
    /// takes whatever case or entry it reads (`with_ratios`); none of one
    /// that no checker typed, whose read says its own case's or entry's.
    ratio: Option<Ratio>,
}

enum Held {
    /// A value: its expression's tree where it converts, each literal
    /// formula above it in its place, and the other formulas that it reads,
    /// each above it, by their indices.
    Value {
        tree: Option<Expr<Location>>,
        reads: Vec<usize>,
    },
    /// A table of cases: its key's tree, each case's key and its value's
    /// tree, each where it converts, and the formulas that they read, as a
    /// value's.
    Table {
        key: Option<Expr<Location>>,
        cases: Vec<(f64, Option<Expr<Location>>)>,
        reads: Vec<usize>,
    },
    /// A dict by key: each entry's key and its value's tree, where it
    /// converts, in their written order, and the formulas that they read,
    /// as a value's.
    Keyed {
        entries: Vec<(String, Option<Expr<Location>>)>,
        reads: Vec<usize>,
    },
    /// Conditions, a sum of products, expanded where they expand, and how
    /// many axes they expand to.
    Conditions(Option<(Expanded, usize)>),
    /// A list of axes' names, which a reduction over conditions' `over` and
    /// `per` read.
    Axes(Vec<String>),
    /// Nothing, as a model may leave a formula, which its structure refuses.
    Unset,
}

/// Why a product of conditions doesn't expand, at its place; none where an
/// earlier diagnostic says it.
pub type Unexpanded = Option<(Option<At>, String)>;

/// `message` at `location` of `file`, where the model was read from one: as
/// an error of the runner's names its place.
pub fn placed(file: &str, location: &Location, message: &str) -> String {
    if location.line == 0 {
        format!("{file}: {message}")
    } else {
        format!("{file}:{}:{}: {message}", location.line, location.column)
    }
}

/// What a formula's name read where `this`, a formula, is bound, if it
/// can't be read there: itself, or one bound below it.
fn below(name: &str, this: &str) -> String {
    if name == this {
        format!("{this} reads itself: a formula reads the formulas bound above it")
    } else {
        format!("{name} is bound below {this}: a formula reads the formulas bound above it")
    }
}

impl Formulas {
    /// `formulas`, a file's, each converted or expanded in their order; and
    /// every fault of their names that no structure shows, each at its
    /// place: a formula that reads itself or one below it, a product of
    /// conditions that names what is no formula of conditions above it or
    /// expands to more than `MOST_AXES`. An expression that doesn't convert
    /// is left without its tree, which the checker refuses as it checks it.
    pub fn new(formulas: &[Formula]) -> (Formulas, Vec<(Option<At>, String)>) {
        let mut found = Formulas {
            entries: Vec::new(),
        };
        let mut faults = Vec::new();
        // Every name first, so that a formula that reads one below it is
        // told so.
        let bound: Vec<&str> = formulas.iter().map(|f| f.name.as_str()).collect();
        let index = |name: &str| bound.iter().position(|found| *found == name);
        for (at, formula) in formulas.iter().enumerate() {
            let mut literal = None;
            // An expression of the formula's, its tree, each literal above
            // it in its place, which makes an alias of one a literal too;
            // the formulas that it reads, each above it.
            let convert = |expression: &Expression,
                           reads: &mut Vec<usize>,
                           faults: &mut Vec<(Option<At>, String)>,
                           found: &Formulas| {
                let mut tree = expression::tree(expression, false).ok().map(|c| c.tree);
                if let Some(tree) = &mut tree {
                    found.in_place(tree, &|_| true);
                    for (path, location) in names(tree) {
                        let Some(read) = index(&path[0]) else {
                            continue;
                        };
                        if read >= at {
                            faults.push((
                                expression::at(expression, location),
                                below(&path[0], &formula.name),
                            ));
                        } else if !reads.contains(&read) {
                            reads.push(read);
                        }
                    }
                }
                tree
            };
            let held = match &formula.value {
                Some(formula::Value::Expression(expression)) => {
                    let mut reads = Vec::new();
                    let tree = convert(expression, &mut reads, &mut faults, &found);
                    if let Some(tree) = &tree
                        && matches!(tree.node, Node::Number(_) | Node::Quantity { .. })
                    {
                        literal = Some(tree.clone());
                    }
                    Held::Value { tree, reads }
                }
                Some(formula::Value::Table(table)) => {
                    let mut reads = Vec::new();
                    let key = convert(&table.key, &mut reads, &mut faults, &found);
                    let cases = table
                        .cases
                        .iter()
                        .map(|case| {
                            (
                                case.key,
                                convert(&case.value, &mut reads, &mut faults, &found),
                            )
                        })
                        .collect();
                    Held::Table { key, cases, reads }
                }
                Some(formula::Value::Keyed(keyed)) => {
                    let mut reads = Vec::new();
                    let entries = keyed
                        .entries
                        .iter()
                        .map(|entry| {
                            (
                                entry.name.clone(),
                                convert(&entry.value, &mut reads, &mut faults, &found),
                            )
                        })
                        .collect();
                    Held::Keyed { entries, reads }
                }
                Some(formula::Value::Conditions(conditions)) => {
                    let expanded =
                        found.expand(&conditions.axes, &conditions.added, &formula.name, &index);
                    match expanded {
                        Ok((_, count)) if count > MOST_AXES => {
                            faults.push((At::of(&formula.place), too_many(count)));
                            Held::Conditions(None)
                        }
                        Ok(expanded) => Held::Conditions(Some(expanded)),
                        Err(fault) => {
                            faults.extend(fault);
                            Held::Conditions(None)
                        }
                    }
                }
                Some(formula::Value::Axes(axes)) => {
                    Held::Axes(axes.names.iter().map(|name| name.name.clone()).collect())
                }
                None => Held::Unset,
            };
            found.entries.push(Entry {
                name: formula.name.clone(),
                place: (*formula.place).clone(),
                held,
                literal,
                ratio: None,
            });
        }
        (found, faults)
    }

    /// `formulas`, a file's, as the runner reads them, of a file that
    /// checked, `file` as an error names it; or why they don't convert or
    /// expand.
    pub fn of(formulas: &[Formula], file: &str) -> Result<Formulas, String> {
        let (found, faults) = Formulas::new(formulas);
        for formula in formulas {
            // Each expression of it that doesn't convert, the first's
            // errors.
            let expressions: Vec<&Expression> = match &formula.value {
                Some(formula::Value::Expression(e)) => vec![e],
                Some(formula::Value::Table(table)) => std::iter::once(&*table.key)
                    .chain(table.cases.iter().map(|case| &*case.value))
                    .collect(),
                Some(formula::Value::Keyed(keyed)) => {
                    keyed.entries.iter().map(|entry| &*entry.value).collect()
                }
                _ => Vec::new(),
            };
            if let Some(Err(errors)) = expressions
                .iter()
                .map(|e| expression::tree(e, false))
                .find(Result::is_err)
            {
                let why: Vec<String> = errors
                    .into_iter()
                    .map(|(at, message)| match at {
                        Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
                        None => format!("{file}: {message}"),
                    })
                    .collect();
                return Err(why.join("\n"));
            }
        }
        match faults.into_iter().next() {
            None => Ok(found),
            Some((Some(at), message)) => {
                Err(format!("{file}:{}:{}: {message}", at.line, at.column))
            }
            Some((None, message)) => Err(format!("{file}: {message}")),
        }
    }

    /// These formulas with the ratio that a checker types a read of each
    /// of their tables and dicts by key as, `ratios`, by its name, which
    /// each read of one then says, whatever case a condition or entry a key
    /// chooses, as the checker says it once of all of them
    /// (`check::TypedRatios`; decisions/specs.md, "A value in dB carries the
    /// ratio that its word says it is of, ...").
    #[must_use]
    pub fn with_ratios(mut self, ratios: &BTreeMap<String, Ratio>) -> Formulas {
        for entry in &mut self.entries {
            if matches!(entry.held, Held::Table { .. } | Held::Keyed { .. }) {
                entry.ratio = ratios.get(&entry.name).copied();
            }
        }
        self
    }

    /// The formulas' names, in their order.
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.name.as_str()).collect()
    }

    /// The index of the formula named `name`, where the file binds one.
    pub fn index(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.name == name)
    }

    /// The keys of the dict by key named `name`, in their written order,
    /// where the file binds one (`Held::Keyed`).
    pub fn keys(&self, name: &str) -> Option<Vec<String>> {
        match &self.entries[self.index(name)?].held {
            Held::Keyed { entries, .. } => {
                Some(entries.iter().map(|(key, _)| key.clone()).collect())
            }
            _ => None,
        }
    }

    /// The axes' names of the formula of a list of them named `name`, in
    /// their written order, where the file binds one (`Held::Axes`).
    pub fn axes(&self, name: &str) -> Option<Vec<String>> {
        match &self.entries[self.index(name)?].held {
            Held::Axes(names) => Some(names.clone()),
            _ => None,
        }
    }

    /// What the formula named `name` reads of the condition, itself or
    /// through the formulas that it reads, each read as `axes::read` names
    /// it, an axis of the condition's own or a name that a block's axis
    /// assigns (`axes::Read`), where a test's conditions reach it: a read in
    /// a table's case stands where the table's axis is the case's key, as
    /// the runner reads a case there alone, and a case that no condition
    /// reaches, under the cases that it stands in, each its table's axis
    /// and its key in `1`, as `reaches` says, reads nothing (decisions/
    /// specs.md, "A table of cases chosen by an axis of the block's own is
    /// a formula, ..."); none where the file binds no formula of a value, a
    /// table or a dict by key of that name.
    pub fn condition_reads(
        &self,
        name: &str,
        reaches: &dyn Fn(&[Guard]) -> bool,
    ) -> BTreeSet<crate::axes::Read> {
        let mut found = BTreeSet::new();
        let Some(at) = self.index(name) else {
            return found;
        };
        // Each formula reached, with the cases that it stands in.
        let mut seen: Vec<(usize, Vec<Guard>)> = Vec::new();
        let mut stack = vec![(at, Vec::new())];
        while let Some((next, guards)) = stack.pop() {
            if seen.iter().any(|(at, held)| *at == next && *held == guards) {
                continue;
            }
            seen.push((next, guards.clone()));
            let trees: Vec<(&Expr<Location>, Vec<Guard>)> = match &self.entries[next].held {
                Held::Value { tree, .. } => {
                    tree.iter().map(|tree| (tree, guards.clone())).collect()
                }
                Held::Table { key, cases, .. } => {
                    let axis = key.as_ref().and_then(table_axis);
                    let mut trees: Vec<_> = key.iter().map(|tree| (tree, guards.clone())).collect();
                    for (case, tree) in cases {
                        let Some(tree) = tree else {
                            continue;
                        };
                        let mut within = guards.clone();
                        if let Some(axis) = &axis {
                            match within.iter().find(|(held, _)| held == axis) {
                                Some((_, key)) if key != case => continue,
                                Some(_) => {}
                                None => within.push((axis.clone(), *case)),
                            }
                            if !reaches(&within) {
                                continue;
                            }
                        }
                        trees.push((tree, within));
                    }
                    trees
                }
                Held::Keyed { entries, .. } => entries
                    .iter()
                    .filter_map(|(_, tree)| tree.as_ref())
                    .map(|tree| (tree, guards.clone()))
                    .collect(),
                Held::Conditions(_) | Held::Axes(_) | Held::Unset => Vec::new(),
            };
            let above = self.reads(next);
            for (tree, within) in trees {
                for (path, _) in names(tree) {
                    if let Some(read) = crate::axes::read(path) {
                        found.insert(read);
                    } else if let Some(index) = path
                        .first()
                        .and_then(|root| self.index(root))
                        .filter(|index| above.contains(index))
                    {
                        stack.push((index, within.clone()));
                    }
                }
            }
        }
        found
    }

    /// Whether the formula of index `at` stands for a literal.
    pub fn is_literal(&self, at: usize) -> bool {
        self.entries
            .get(at)
            .is_some_and(|entry| entry.literal.is_some())
    }

    /// `tree`, each name of a literal formula alone that `visible` lets it
    /// read in that literal's place, at the name's location: as the
    /// expression written in place reads it, of one node, however many
    /// aliases lead to it. Without recursing along the tree.
    pub fn in_place(&self, tree: &mut Expr<Location>, visible: &dyn Fn(&str) -> bool) {
        let mut stack = vec![tree];
        while let Some(expr) = stack.pop() {
            if let Node::Name(path) = &expr.node
                && let [name] = path.as_slice()
                && visible(name)
                && let Some(literal) = self
                    .entries
                    .iter()
                    .find(|entry| &entry.name == name)
                    .and_then(|entry| entry.literal.as_ref())
            {
                expr.node = literal.node.clone();
                continue;
            }
            match &mut expr.node {
                Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
                Node::Binary(_, left, right) => {
                    stack.push(left);
                    stack.push(right);
                }
                Node::Call(_, args) => stack.extend(args.iter_mut()),
                Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
            }
        }
    }

    /// A test's conditions, its product `axes` and the products that a sum
    /// of them adds, `added`, each formula of conditions that they name
    /// expanded (`Expanded`); or why they don't expand, at its place.
    pub fn conditions(&self, axes: &[Axis], added: &[Conditions]) -> Result<Expanded, Unexpanded> {
        let names = self.names();
        let index = |name: &str| names.iter().position(|found| *found == name);
        let (expanded, count) = self.expand(axes, added, "", &index)?;
        if count > MOST_AXES {
            let at = axes.first().and_then(|first| At::of(&first.place));
            return Err(Some((at, too_many(count))));
        }
        Ok(expanded)
    }

    /// A test's conditions expanded (`conditions`), as the runner reads
    /// them, of a spec that checked, `file` as an error names it.
    pub fn expanded(
        &self,
        axes: &[Axis],
        added: &[Conditions],
        file: &str,
    ) -> Result<Expanded, String> {
        self.conditions(axes, added).map_err(|fault| match fault {
            Some((Some(at), message)) => format!("{file}:{}:{}: {message}", at.line, at.column),
            Some((None, message)) => format!("{file}: {message}"),
            None => format!("{file}: a test's conditions name a formula that doesn't expand"),
        })
    }

    /// The conditions of the formula `this`, or of a test where it is
    /// empty, the product `axes` and those that a sum adds, `added`, each
    /// formula of conditions that they name, by `index` of all the file's,
    /// expanded (`Expanded`), of `self`'s, which are those above it; and
    /// how many axes they are, of which it holds no more than `MOST_AXES`.
    fn expand(
        &self,
        axes: &[Axis],
        added: &[Conditions],
        this: &str,
        index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<(Expanded, usize), Unexpanded> {
        let mut products = Vec::new();
        let mut count = 0;
        let sum = std::iter::once(axes).chain(added.iter().map(|found| found.axes.as_slice()));
        for product in sum {
            let factors = self.product(product, this, index, &mut count)?;
            products.push(factors);
        }
        Ok((Expanded { products }, count))
    }

    /// The factors of the product `axes`, each formula of conditions that
    /// it names expanded, as `expand` gives them, its axes added to
    /// `count`.
    fn product(
        &self,
        axes: &[Axis],
        this: &str,
        index: &dyn Fn(&str) -> Option<usize>,
        count: &mut usize,
    ) -> Result<Vec<Factor>, Unexpanded> {
        let mut expanded = Vec::new();
        for found in axes {
            let Some(axis::Kind::Formula(named)) = &found.kind else {
                *count += 1;
                if *count <= MOST_AXES {
                    expanded.push(Factor::Axis(found.clone()));
                }
                continue;
            };
            let name = named.name.as_str();
            let at = At::of(&named.place);
            let Some(read) = index(name) else {
                return Err(Some((
                    at,
                    format!(
                        "nothing is named {name} here: conditions are a product of {}, and of the formulas of conditions bound above",
                        crate::diagnostic::listed(
                            &AXES.iter().map(|w| format!("{w}(...)")).collect::<Vec<_>>()
                        )
                    ),
                )));
            };
            let Some(entry) = self.entries.get(read) else {
                return Err(Some((at, below(name, this))));
            };
            match &entry.held {
                Held::Conditions(Some((sum, axes))) => {
                    // Each formula's are at most `MOST_AXES`, so that the
                    // count is of the file's length.
                    *count += axes;
                    if *count <= MOST_AXES {
                        match sum.products.as_slice() {
                            [one] => expanded.extend(one.iter().cloned()),
                            _ => expanded.push(Factor::Sum(sum.clone())),
                        }
                    }
                }
                Held::Conditions(None) | Held::Unset => return Err(None),
                Held::Keyed { .. } => {
                    return Err(Some((
                        at,
                        format!(
                            "{name} is a formula of a dict by key, not of conditions: a product of conditions reads formulas of conditions, as pvt = corners() * temperatures(-40, 27, 125)"
                        ),
                    )));
                }
                Held::Axes(_) => {
                    return Err(Some((
                        at,
                        format!(
                            "{name} is a formula of a list of axes' names, not of conditions: a product of conditions reads formulas of conditions, as pvt = corners() * temperatures(-40, 27, 125)"
                        ),
                    )));
                }
                Held::Value { .. } | Held::Table { .. } => {
                    return Err(Some((
                        at,
                        format!(
                            "{name} is a formula of a value, not of conditions: a product of conditions reads formulas of conditions, as pvt = corners() * temperatures(-40, 27, 125)"
                        ),
                    )));
                }
            }
        }
        Ok(expanded)
    }

    /// The formulas that the formula of index `at` reads, each above it.
    fn reads(&self, at: usize) -> &[usize] {
        match &self.entries[at].held {
            Held::Value { reads, .. } | Held::Table { reads, .. } | Held::Keyed { reads, .. } => {
                reads
            }
            _ => &[],
        }
    }
}

/// A case of a table that a read in it stands in: the table's axis, by its
/// name, and the case's key in `1` (`Formulas::condition_reads`).
pub type Guard = (String, f64);

/// The axis of the block's own that a table's key, `key`, reads, its
/// name, `condition()["output_case"]`'s `output_case`.
fn table_axis(key: &Expr<Location>) -> Option<String> {
    names(key)
        .into_iter()
        .find_map(|(path, _)| match crate::axes::read(path)? {
            crate::axes::Read::Assigned(name) => Some(name),
            crate::axes::Read::Own(_) => None,
        })
}

/// Why a product of conditions of `count` axes, expanded, is refused.
fn too_many(count: usize) -> String {
    format!(
        "a product of conditions expands to at most {MOST_AXES} axes, its formulas' axes in place of their names, and this to {count}: name fewer"
    )
}

/// A file's formulas' values at one condition, each evaluated once, when
/// first read, of the names that it reads beside formulas as a resolver
/// gives them there: the block's parameters and requirements, the condition
/// and the framework's figures, never a fixture's parameter or a measure.
pub struct Values<'f> {
    formulas: &'f Formulas,
    /// The file, as an error names it.
    file: &'f str,
    /// Each formula's, by its index, once evaluated.
    found: RefCell<Vec<Option<Found>>>,
}

/// A formula's value and whether it is a number, or why it has none.
type Found = Result<(Value, bool), String>;

impl<'f> Values<'f> {
    /// The values of `formulas`, of the file `file`, none evaluated yet.
    pub fn new(formulas: &'f Formulas, file: &'f str) -> Values<'f> {
        Values {
            formulas,
            file,
            found: RefCell::new(vec![None; formulas.entries.len()]),
        }
    }

    /// Whether the file binds a formula named `name`.
    pub fn binds(&self, name: &str) -> bool {
        self.formulas.index(name).is_some()
    }

    /// The keys of the dict by key named `name`, in their written order,
    /// where the file binds one (`Formulas::keys`).
    pub fn keys(&self, name: &str) -> Option<Vec<String>> {
        self.formulas.keys(name)
    }

    /// `tree`, an expression's of the file, each literal formula that it
    /// reads in its place (`Formulas::in_place`), as the runner reads it.
    pub fn in_place(&self, tree: &mut Expr<Location>) {
        self.formulas.in_place(tree, &|_| true);
    }

    /// The value of the formula named `name`, and whether it is a number,
    /// where the file binds one: each formula that it reads evaluated
    /// first, once, in their order, and each other name that it reads given
    /// by `named`; or why it has none, at its place.
    pub fn get(&self, name: &str, named: &dyn Fn(&[String]) -> Found) -> Option<Found> {
        let at = self.formulas.index(name)?;
        // The formulas that it reads, and theirs, not yet evaluated, without
        // recursing along a chain of them.
        let mut needed = BTreeSet::new();
        let mut stack = vec![at];
        while let Some(next) = stack.pop() {
            if self.found.borrow()[next].is_some() || !needed.insert(next) {
                continue;
            }
            stack.extend(self.formulas.reads(next));
        }
        // Each reads only those above it, so in their order each finds
        // what it reads evaluated.
        for next in needed {
            let value = self.evaluated(next, named);
            self.found.borrow_mut()[next] = Some(value);
        }
        self.found.borrow()[at].clone()
    }

    /// The value of the formula of index `at`, each formula that it reads
    /// already evaluated.
    fn evaluated(&self, at: usize, named: &dyn Fn(&[String]) -> Found) -> Found {
        let file = self.file;
        let entry = &self.formulas.entries[at];
        let place = Location {
            line: entry.place.line,
            column: entry.place.column,
            start: entry.place.start,
            end: entry.place.end,
        };
        let tree = match &entry.held {
            Held::Value {
                tree: Some(tree), ..
            } => tree,
            // The case whose key is the key's value at the condition, in 1.
            Held::Table {
                key: Some(key),
                cases,
                ..
            } => {
                let (value, _) = self.value_of(at, key, named)?;
                let Ok(chosen) = quantity::convert(value.value, &value.unit, "1") else {
                    return Err(placed(
                        file,
                        &key.at,
                        &format!(
                            "{}'s key is in {}, and a table's key is an axis in 1",
                            entry.name, value.unit
                        ),
                    ));
                };
                match cases.iter().find(|(case, _)| *case == chosen) {
                    Some((_, Some(tree))) => return self.typed(at, self.value_of(at, tree, named)),
                    Some((_, None)) => {
                        return Err(placed(
                            file,
                            &place,
                            &format!("{} doesn't convert", entry.name),
                        ));
                    }
                    None => {
                        let keys: Vec<String> =
                            cases.iter().map(|(case, _)| case.to_string()).collect();
                        return Err(placed(
                            file,
                            &key.at,
                            &format!(
                                "{} has no case of {chosen}, its key's value here: its keys are {}",
                                entry.name,
                                keys.join(", ")
                            ),
                        ));
                    }
                }
            }
            Held::Keyed { .. } => {
                return Err(placed(file, &place, &crate::names::keyed_read(&entry.name)));
            }
            Held::Axes(_) => {
                return Err(placed(file, &place, &crate::names::axes_read(&entry.name)));
            }
            Held::Value { .. } | Held::Table { .. } | Held::Unset => {
                return Err(placed(
                    file,
                    &place,
                    &format!("{} doesn't convert", entry.name),
                ));
            }
            Held::Conditions(_) => {
                return Err(placed(
                    file,
                    &place,
                    &format!(
                        "{} is a formula of conditions, which an expression doesn't read",
                        entry.name
                    ),
                ));
            }
        };
        self.value_of(at, tree, named)
    }

    /// The value of the dict by key named `name` at `key`, its key's
    /// entry's, and whether it is a number, where the file binds one: as
    /// `get` evaluates a formula's value, each formula that it reads first,
    /// once; or why it has none, at its place, as of a key that it lacks.
    pub fn keyed(
        &self,
        name: &str,
        key: &str,
        named: &dyn Fn(&[String]) -> Found,
    ) -> Option<Found> {
        let at = self.formulas.index(name)?;
        let entry = &self.formulas.entries[at];
        let Held::Keyed { entries, reads } = &entry.held else {
            return None;
        };
        let place = Location {
            line: entry.place.line,
            column: entry.place.column,
            start: entry.place.start,
            end: entry.place.end,
        };
        let Some((_, tree)) = entries.iter().find(|(found, _)| found == key) else {
            let keys: Vec<&str> = entries.iter().map(|(found, _)| found.as_str()).collect();
            return Some(Err(placed(
                self.file,
                &place,
                &format!(
                    "{name} has no key {q_key}: its keys are {}",
                    keys.join(", "),
                    q_key = crate::print::quote(key)
                ),
            )));
        };
        let Some(tree) = tree else {
            return Some(Err(placed(
                self.file,
                &place,
                &format!("{name} doesn't convert"),
            )));
        };
        // The formulas that it reads, each evaluated first, as `get` does.
        for read in reads {
            let read_name = &self.formulas.entries[*read].name;
            if let Some(Err(why)) = self.get(read_name, named) {
                return Some(Err(why));
            }
        }
        Some(self.typed(at, self.value_of(at, tree, named)))
    }

    /// `found`, the value of the formula of index `at`, a table's case or a
    /// dict's entry, of the ratio that a checker typed a read of it as,
    /// where one did (`Formulas::with_ratios`); else its own.
    fn typed(&self, at: usize, found: Found) -> Found {
        let ratio = self.formulas.entries[at].ratio;
        found.map(|(value, number)| match ratio {
            Some(ratio) => (Value { ratio, ..value }, number),
            None => (value, number),
        })
    }

    /// The value of `tree`, an expression of the formula of index `at`,
    /// each formula that it reads already evaluated.
    fn value_of(
        &self,
        at: usize,
        tree: &Expr<Location>,
        named: &dyn Fn(&[String]) -> Found,
    ) -> Found {
        let file = self.file;
        let entry = &self.formulas.entries[at];
        let mut values: BTreeMap<Vec<String>, Value> = BTreeMap::new();
        let mut numbers = BTreeSet::new();
        for (path, location) in names(tree) {
            let read = match self.formulas.index(&path[0]) {
                Some(read) if read < at && path.len() == 1 => self.found.borrow()[read]
                    .clone()
                    .expect("a formula read is evaluated before what reads it"),
                Some(read) if read < at => Err(placed(
                    file,
                    location,
                    &format!("{} is a formula, which has no fields", path[0]),
                )),
                Some(_) => Err(placed(file, location, &below(&path[0], &entry.name))),
                None => named(path).map_err(|why| placed(file, location, &why)),
            };
            let (value, number) = read?;
            if number {
                numbers.insert(path.to_vec());
            }
            values.insert(path.to_vec(), value);
        }
        let checked = check(tree, &values).map_err(|errors| {
            errors
                .iter()
                .map(|error| placed(file, &error.at, &error.message))
                .collect::<Vec<_>>()
                .join("\n")
        })?;
        let value =
            evaluate(&checked, &values).map_err(|error| placed(file, &error.at, &error.message))?;
        Ok((value, number(tree, &numbers)))
    }
}

/// The bare names that `texts`, expressions' texts, read, each the root of
/// a path, which the checker holds each formula to being among: as the file
/// writes them, whatever they resolve to, so that a formula read where
/// nothing else checks, as by a parameter that its type lacks, counts.
fn read_in(texts: Vec<String>) -> BTreeSet<String> {
    let mut read = BTreeSet::new();
    for text in texts {
        let expression = Expression {
            text,
            ..Default::default()
        };
        if let Ok(converted) = expression::tree(&expression, true) {
            read.extend(
                converted
                    .names()
                    .into_iter()
                    .map(|(path, _)| path[0].clone()),
            );
        }
    }
    read
}

/// The bare names that `look`'s expressions read, its formulas' among them,
/// its columns' in the look's mode (`expression::look_tree`), and the
/// formulas of conditions that its products of conditions name, its
/// queries' `where` and `conditions` and its formulas' (proposals/done/looks.md,
/// step 3).
pub(crate) fn read_in_look(look: &Look) -> BTreeSet<String> {
    let mut read = BTreeSet::new();
    crate::walk::look(&mut look.clone(), &mut |e| {
        let converted = expression::tree(e, true).or_else(|_| expression::look_tree(e));
        if let Ok(converted) = converted {
            read.extend(
                converted
                    .names()
                    .into_iter()
                    .map(|(path, _)| path[0].clone()),
            );
        }
    });
    let mut products: Vec<&[Axis]> = Vec::new();
    for bound in &look.formulas {
        if let Some(formula::Value::Conditions(conditions)) = &bound.value {
            products.push(&conditions.axes);
            products.extend(conditions.added.iter().map(|added| added.axes.as_slice()));
        }
    }
    for asked in &look.queries {
        for conditions in [asked.r#where.as_option(), asked.conditions.as_option()]
            .into_iter()
            .flatten()
        {
            products.push(&conditions.axes);
            products.extend(conditions.added.iter().map(|added| added.axes.as_slice()));
        }
    }
    for axes in products {
        for found in axes {
            if let Some(axis::Kind::Formula(name)) = &found.kind {
                read.insert(name.name.clone());
            }
        }
    }
    read
}

/// The bare names that `bench`'s expressions read, its formulas' among them.
pub(crate) fn read_in_bench(bench: &Bench) -> BTreeSet<String> {
    let mut texts = Vec::new();
    crate::walk::bench(&mut bench.clone(), &mut |e| {
        texts.push(std::mem::take(&mut e.text))
    });
    read_in(texts)
}

/// The bare names that `spec`'s expressions read, its formulas' among them,
/// and the formulas of conditions that its products of conditions name.
pub(crate) fn read_in_spec(spec: &Spec) -> BTreeSet<String> {
    let mut texts = Vec::new();
    crate::walk::spec(&mut spec.clone(), &mut |e| {
        texts.push(std::mem::take(&mut e.text))
    });
    let mut read = read_in(texts);
    for axes in products(spec) {
        for found in axes {
            if let Some(axis::Kind::Formula(name)) = &found.kind {
                read.insert(name.name.clone());
            }
        }
    }
    // The formulas of lists of axes' names that reductions over conditions
    // name as their `over` or `per`.
    for test in &spec.tests {
        let named = test
            .derived
            .iter()
            .flat_map(|entry| [&entry.over, &entry.per])
            .chain(
                test.expectations
                    .iter()
                    .flat_map(|expectation| [&expectation.over, &expectation.per]),
            );
        for axes in named {
            if let Some(formula) = axes.as_option().and_then(|axes| axes.formula.as_option()) {
                read.insert(formula.name.clone());
            }
        }
    }
    read
}
