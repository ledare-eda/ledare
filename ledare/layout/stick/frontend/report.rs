//! A diagram checked in every declared variant of its block: what
//! `stick_check` prints and the framework's tests hold
//! (proposals/done/stick.md, step 4).

use buffa_descriptor::reflect::DynamicMessage;
use formulas::{Diagnostic, Pdk};

use crate::document::Document;
use crate::evaluate::{evaluate, switches};
use crate::facts::Facts;
use crate::resolve::resolve;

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
                // The block's own layout's points, and each subcell's.
                let points = resolved
                    .unpaired
                    .iter()
                    .chain(resolved.subcells.iter().flat_map(|s| &s.variant.unpaired));
                for point in points {
                    let lines: Vec<String> = point
                        .statements
                        .iter()
                        .map(|range| line(text, range.start).to_string())
                        .collect();
                    let s = if lines.len() == 1 { "" } else { "s" };
                    unpaired.push(
                        Diagnostic::new(
                            point.range,
                            format!(
                                "{} has no image under the symmetry statement{s} at line{s} {} \
                                 that compare{} it",
                                point.point,
                                lines.join(", "),
                                if lines.len() == 1 { "s" } else { "" }
                            ),
                        )
                        .in_variant(&variant.name),
                    );
                }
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

/// The line, from 1, of the byte `at` of `text`.
fn line(text: &str, at: u32) -> usize {
    let at = (at as usize).min(text.len());
    text[..at].matches('\n').count() + 1
}
