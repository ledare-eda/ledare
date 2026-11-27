//! Guards the sign-off view's hand-written Legend and "Not listed" prose in
//! `ledare/view/signoff/html.rs` (and `model.rs::build_legend_strips`) against
//! silent drift from `SignoffTable.introduction` (`ledare/signoff/table/render.rs`).
//!
//! If any of `INTRO`, `ESTIMATES_INTRO`, or `OWN_TRANSIENTS_INTRO` changes in
//! `signoff_table::render`, this test fails so the author re-reads the view's
//! legend and "Not listed" copy against the new wording and updates both
//! together. Test-only target: `signoff_view_library` and `signoff_view` link
//! no judging crate.

use signoff_table::render::{ESTIMATES_INTRO, INTRO, OWN_TRANSIENTS_INTRO};

const EXPECTED_INTRO: &str = "What a foundry's sign-off asks of the block, on each of its processes, \
in separate Rules and Guidelines parts, a line per check: what came of it and what checked it, \
from the checks' reports and the PDK's answers to what sign-off checks, with what the block \
accepts, and why. A check is OK where it identified no issue; Not OK where a rule's check \
identified one, also one that the block accepts in its exceptions file; Not followed where a \
guideline's check identified one, including cuts its parameters state remain single and declined \
guidelines, with their reason and exact finding pin in its exceptions file; Unchecked where the \
block leaves it unchecked, as its exceptions file lists, or as it has no layout or no spec, and a \
guideline that only a limit of its spec can hold where the spec states none; and Unsupported \
where Ledare can't check it yet in what the block has, as docs/layout_coverage.md lists. The \
checks that the PDK can't support in what the block has aren't listed, nor what is the chip's: \
pads, ESD, I/O latch-up, the seal ring, fill and density, and die corners, which no block's check \
settles. A check of part of what its line names is rated on that part, but Unchecked where the \
block's BUILD.bazel leaves the rest out, as the spec's tests that it doesn't simulate. Each part's \
heading counts the block's three ratings, then, after a semicolon, the Unsupported lines, each \
where a line is of it. A ratio is the worst value's to the figure that holds it, to two \
significant figures, and names every item at it: the most that the value may be, or, where it \
says at least, the least, below 1 where it falls short.";

const EXPECTED_ESTIMATES_INTRO: &str = "A line against Ledare's estimate, or Ledare's rough estimate, \
is held to a figure that the PDK doesn't publish, which Ledare chose \
(ledare/pdk/<pdk>_estimates.txtpb), and is not the foundry's sign-off; one against the block's \
own figure is held to the figure that its BUILD.bazel gives in the estimate's place; and a \
process's heading counts the lines against Ledare's estimates within OK, Not OK and Not followed.";

const EXPECTED_OWN_TRANSIENTS_INTRO: &str = "A line with transients against the block's own figure \
holds the items of a class of its devices that its activities put past the voltage figures that \
hold them at DC to a peak and a time past those figures in each period that its BUILD.bazel \
gives, with why, in their place: the block's judgment, not the foundry's or the PDK's figure; and \
a process's heading counts those lines within OK and Not OK.";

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
}
