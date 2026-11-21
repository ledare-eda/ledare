//! A diagram checked in every declared variant of its block: what
//! `stick_check` prints and the framework's tests hold
//! (proposals/done/stick.md, step 4).

use buffa_descriptor::reflect::DynamicMessage;
use formulas::{Diagnostic, Pdk};

use crate::document::Document;
use crate::evaluate::{evaluate, switches};
use crate::facts::Facts;
use crate::read_resolved;
use crate::resolve::{Scope, resolve};
use crate::variant::{Listed, Variant};

/// A declared variant of a block on one of its PDKs.
pub struct VariantFacts<'a> {
    /// What diagnostics call it: `"<variant> on <pdk>"`.
    pub name: String,
    /// Its parameters.
    pub parameters: &'a DynamicMessage,
    /// Its PDK.
    pub pdk: Pdk,
    /// What the checks read of it.
    pub facts: &'a Facts,
}

/// What checking a diagram in its variants gives.
#[derive(Debug, Default)]
pub struct Report {
    /// Each diagnostic, merged across the variants that it holds in, in the
    /// order of the text.
    pub diagnostics: Vec<Diagnostic>,
    /// Each point that the symmetry statements that compare it give no image,
    /// the block's own layout's and each subcell's, as a diagnostic at its
    /// place, merged across the variants that it is listed in, in the order
    /// of the text. These aren't failures.
    pub unpaired: Vec<Diagnostic>,
    /// The variants that pass every check.
    pub passed: Vec<String>,
}

/// Checks `document`, read from `text`, in each of `variants`: evaluates its
/// formulas there and resolves it.
pub fn check_variants(text: &str, document: &Document, variants: &[VariantFacts]) -> Report {
    let mut report = Report::default();
    let mut diagnostics = Vec::new();
    let mut unpaired = Vec::new();
    for variant in variants {
        let values = match evaluate(document, variant.parameters, variant.pdk.clone()) {
            Ok(values) => values,
            Err(failed) => {
                diagnostics.extend(failed.into_iter().map(|d| d.in_variant(&variant.name)));
                continue;
            }
        };
        let switches = switches(document, variant.parameters, variant.pdk.clone());
        match resolve(document, &switches, &values, variant.facts) {
            Ok(resolved) => {
                report.passed.push(variant.name.clone());
                unpaired.extend(unpaired_points(text, &resolved, &variant.name));
            }
            Err(failed) => {
                diagnostics.extend(failed.into_iter().map(|d| d.in_variant(&variant.name)));
            }
        }
    }
    report.diagnostics = Diagnostic::merge(diagnostics);
    report.unpaired = Diagnostic::merge(unpaired);
    report
}

/// Checks `text`, a derived source of the scope `scope` that
/// `stick_declarations` wrote in `variant` (stick_format.md, "Subcells"),
/// in that variant, as [`check_variants`] checks a whole file in each:
/// read by [`crate::read_derived`] and resolved by
/// [`crate::resolve_derived`], at its places in `text`.
pub fn check_derived(
    text: &str,
    schema: &formulas::Schema,
    variant: &VariantFacts,
    scope: Scope,
) -> Report {
    let mut report = Report::default();
    match read_resolved(
        text,
        schema,
        variant.parameters,
        variant.pdk.clone(),
        variant.facts,
        Some(scope),
    ) {
        Ok(resolved) => {
            report.passed.push(variant.name.clone());
            report.unpaired = unpaired_points(text, &resolved, &variant.name);
        }
        Err(failed) => {
            report.diagnostics = failed
                .into_iter()
                .map(|d| d.in_variant(&variant.name))
                .collect();
        }
    }
    report
}

/// The points of `resolved`, resolved from `text` in the variant `name`,
/// that the symmetry statements that compare them give no image, and its
/// free ends that they pair but none places, the block's own layout's and
/// each subcell's, each a diagnostic at its place.
fn unpaired_points(text: &str, resolved: &Variant, name: &str) -> Vec<Diagnostic> {
    resolved
        .unpaired
        .iter()
        .chain(resolved.subcells.iter().flat_map(|s| &s.variant.unpaired))
        .map(|point| {
            let lines: Vec<String> = point
                .statements
                .iter()
                .map(|range| line(text, range.start).to_string())
                .collect();
            let s = if lines.len() == 1 { "" } else { "s" };
            let verb = if lines.len() == 1 { "s" } else { "" };
            let said = match point.kind {
                Listed::Unplaced => format!(
                    "{} is placed by no symmetry statement: the statement{s} at line{s} {} \
                     pair{verb} it with free ends alone, which places neither, so its length is \
                     the lowering's: the current lowering draws it toward its image, out as far as \
                     the rules allow where the image lies ahead of it, back to its last join where \
                     the image lies behind it",
                    point.point,
                    lines.join(", "),
                ),
                Listed::NoImage => format!(
                    "{} has no image under the symmetry statement{s} at line{s} {} that \
                     compare{verb} it",
                    point.point,
                    lines.join(", "),
                ),
                Listed::PairsNone(compares) => format!(
                    "this {} pairs none of the {compares} point{} that it compares, so it holds \
                     nothing: none has an image, a point of the partner net at its mirror \
                     place, on the same layers, with metal leaving it in the mirrored \
                     directions{}",
                    point.point,
                    if compares == 1 { "" } else { "s" },
                    if point.point == "mirror_x" {
                        String::new()
                    } else {
                        format!(
                            " (a {} turns up into down: metal that leaves a point downward \
                             leaves its image upward)",
                            point.point
                        )
                    }
                ),
            };
            Diagnostic::new(point.range, said).in_variant(name)
        })
        .collect()
}

/// The line, from 1, of the byte `at` of `text`.
fn line(text: &str, at: u32) -> usize {
    let at = (at as usize).min(text.len());
    text[..at].matches('\n').count() + 1
}
