// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Guards the sign-off view's hand-written Legend and "Not listed" prose in
//! `ledare/view/signoff/html.rs` (and `model.rs::build_legend_strips`) against
//! silent drift from `SignoffTable.introduction` (`ledare/signoff/table/render.rs`).
//!
//! If any of `INTRO`, `ESTIMATES_INTRO`, or `OWN_TRANSIENTS_INTRO` changes in
//! `signoff_table::render`, this test fails so the author re-reads the view's
//! legend and "Not listed" copy against the new wording and updates both
//! together. Test-only target: `signoff_view_library` and `signoff_view` link
//! no judging crate.

use signoff_table::render::{
    ESTIMATES_INTRO, INHERITED_INTRO, INTRO, NOTE_INTRO, OWN_TRANSIENTS_INTRO,
};

const EXPECTED_INTRO: &str = "A line per check that a foundry's sign-off asks of the block, per process, \
Rules and Guidelines separately:\n\n\
- **OK**: no issue found.\n\
- **Not OK**: a rule's check found one, even one that the block accepts.\n\
- **Not followed**: a guideline's check found one; also a guideline that the block declines, and \
cuts that it states remain single.\n\
- **Unchecked**: the block leaves it out, or lacks its layout, spec or a spec limit.\n\
- **Unsupported**: Ledare can't check it yet (`docs/layout_coverage.md`).\n\n\
A ratio is the worst value's to its figure: above 1 exceeds a maximum, below 1 misses a minimum; \
the row says where a tolerance or the block's own figure still holds it. Not listed: the chip's \
checks, as pads, ESD and the seal ring, and what the PDK can't support in the block. More in `docs/writing_a_block.md`, \"Sign-off tables\".";

const EXPECTED_ESTIMATES_INTRO: &str = "A line against the PDK package's estimate, rough or not, is \
held to a figure that the PDK package records where the PDK publishes none, and is not the \
foundry's sign-off; one against the block's own figure, to the figure that its exceptions file \
gives in the estimate's place.";

const EXPECTED_OWN_TRANSIENTS_INTRO: &str = "A line with transients against the block's own figure \
holds its devices' transients past their DC voltage figures to a peak and a time past them per \
period given by a `transient_figure` entry in its exceptions file, with why: the block's judgment, not the foundry's or the PDK's figure.";

const EXPECTED_NOTE_INTRO: &str = "A line marked **Note** records an ungraded observation (not a pass \
or failure) and is left out of the heading's counts.";

const EXPECTED_INHERITED_INTRO: &str = "A line that inherits shortfalls from a placed child rests on \
that child's own sign-off; run the block's `_signoff_tree` test to sign off the whole hierarchy.";

const DRIFT_HINT: &str = "SignoffTable's introduction changed in ledare/signoff/table/render.rs; \
re-read the sign-off view's Legend and Not listed prose in ledare/view/signoff/html.rs (and \
model.rs::build_legend_strips) against the new wording, then update this guard.";

#[test]
fn signoff_table_introduction_matches_legend_guard() {
    assert_eq!(INTRO, EXPECTED_INTRO, "{DRIFT_HINT}");
    assert_eq!(ESTIMATES_INTRO, EXPECTED_ESTIMATES_INTRO, "{DRIFT_HINT}");
    assert_eq!(
        OWN_TRANSIENTS_INTRO, EXPECTED_OWN_TRANSIENTS_INTRO,
        "{DRIFT_HINT}"
    );
    assert_eq!(NOTE_INTRO, EXPECTED_NOTE_INTRO, "{DRIFT_HINT}");
    assert_eq!(INHERITED_INTRO, EXPECTED_INHERITED_INTRO, "{DRIFT_HINT}");
}
