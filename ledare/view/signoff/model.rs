// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Page view-model built directly from a decoded `SignoffTable` protobuf.
//!
//! Computes both table order and attention-first order in Rust (so JS switches
//! between two precomputed index orders), parses backtick spans once into
//! [`RichText`] runs for both the static fallback and live DOM, formats every
//! ratio in the single share direction (past 1 falling short) via Rust's
//! correctly rounded decimal formatting ([`format_ratio`]), emits strip marks
//! for `Bound::RATIO` bounds at `Item.at_most` unconverted, links accepted
//! items strictly through `Item.acceptance` sentence indices,
//! folds quiet guideline-deck OK lines identified by `CheckedBy.deck_guideline`,
//! and collects `LeftOut` sentences of passing (`OK`) checks for the
//! "Left out of checks that pass" section.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde::Serialize;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, Bound, CheckedBy, HeldEstimate, Inherited, Item, LeftOut,
    Line, Part, Place, ProcessTable, Purpose, Rating, Resting, SignoffTable, held_estimate,
    left_out, resting, sentence,
};
use view_common::display;

/// One run inside backtick-formatted prose (`code: true` renders as `<code>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextRun {
    /// Text content of this run.
    pub text: String,
    /// Whether this run was enclosed in backticks and renders as `<code>`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub code: bool,
}

/// Backtick-parsed text rendered identically by static HTML (`html.rs`) and
/// live DOM (`component.mjs`) without duplicating backtick parsing in JS.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(transparent)]
pub struct RichText(pub Vec<TextRun>);

impl RichText {
    /// Splits `input` into alternating plain and backtick-quoted code runs.
    /// An unmatched trailing backtick stays literal text.
    #[must_use]
    pub fn parse(input: &str) -> Self {
        let mut runs = Vec::new();
        let mut rest = input;
        while let Some(open) = rest.find('`') {
            let before = &rest[..open];
            let after_open = &rest[open + 1..];
            let Some(close) = after_open.find('`') else {
                // Unmatched backtick: emit remaining text literally.
                if !rest.is_empty() {
                    runs.push(TextRun {
                        text: rest.to_owned(),
                        code: false,
                    });
                }
                return Self(runs);
            };
            if !before.is_empty() {
                runs.push(TextRun {
                    text: before.to_owned(),
                    code: false,
                });
            }
            let code = &after_open[..close];
            if !code.is_empty() {
                runs.push(TextRun {
                    text: code.to_owned(),
                    code: true,
                });
            }
            rest = &after_open[close + 1..];
        }
        if !rest.is_empty() {
            runs.push(TextRun {
                text: rest.to_owned(),
                code: false,
            });
        }
        Self(runs)
    }

    /// Creates a plain-text [`RichText`] without backtick parsing.
    #[must_use]
    pub fn plain_only(input: impl Into<String>) -> Self {
        let text = input.into();
        if text.is_empty() {
            Self(Vec::new())
        } else {
            Self(vec![TextRun { text, code: false }])
        }
    }

    /// Returns whether this text has no runs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the concatenated plain text without backticks (for tooltips).
    #[must_use]
    pub fn plain(&self) -> String {
        let mut out = String::new();
        for run in &self.0 {
            out.push_str(&run.text);
        }
        out
    }
}

/// Human-readable display label for C1 `Item.accepted_by` / `Acceptance.statement`
/// tags. Unknown words pass through as-is.
///
/// A matched group's rule, an `Item.quantity` of the matching and symmetry
/// lines, is its intent word, `end_dummies`; `display_quantity` gives its
/// prose label beside the item.
#[must_use]
pub fn display_statement(statement: &str) -> &str {
    match statement {
        "known_violation" => "known violation",
        "guideline_decline" => "declined",
        "redundant_cuts" => "stated single cuts",
        "no_matched_enclosures" => "stated matched cuts",
        "no_widening" => "stated least width",
        "least_end_caps" => "stated least end cap",
        "least_enclosures" => "stated least enclosure",
        "allow_min_space" => "stated least space",
        "no_end_pads" => "stated no end pads",
        "no_notch_fill" => "stated no notch fill",
        "waiver" => "waiver",
        "forward_bias" => "stated forward bias",
        "transient_figure" => "block's transient figure",
        "outcome" => "recorded outcome",
        "pad_blocker" => "pad blocker",
        "inherited" => "inherited",
        other => other,
    }
}

/// Formats an `Inherited` sentence cleanly from its structured fields (without
/// markdown link syntax, since `RichText` renders plain text and backtick spans).
fn display_inherited(inh: &Inherited) -> String {
    let placements = match inh.instances.len() {
        0 => String::new(),
        1..=3 => format!(" ({})", inh.instances.join(", ")),
        n => format!(" ({n} placements)"),
    };
    let pronoun = if inh.count == 1 { "it" } else { "them" };
    let findings = if inh.count == 1 {
        "finding"
    } else {
        "findings"
    };
    format!(
        "Inherits from `{}`{placements}, as its own sign-off judges {pronoun}: {} {findings}",
        inh.target, inh.count
    )
}

/// Human-readable display label for C1 `Item.quantity`: a matched group's
/// rule, its intent word, `end_dummies`, by its prose label, "end dummies"
/// (the crate `match_properties`); else as `display_statement` labels it.
#[must_use]
pub fn display_quantity(quantity: &str) -> &str {
    match_properties::label_of(quantity).unwrap_or_else(|| display_statement(quantity))
}

/// Human-readable display label for C1 `Item.role` tags. Unknown words pass
/// through as-is.
#[must_use]
pub fn display_role(role: &str) -> &str {
    match role {
        "rule" => "rule",
        "antenna" => "antenna",
        "finding" => "finding",
        "statement" => "statement",
        "gap" => "gap",
        "group" => "group",
        "crossing" => "crossing",
        "mirror comparison" => "mirror comparison",
        "mismatch" => "mismatch",
        "comparison" => "comparison",
        "coupling placement" => "coupling placement",
        "worst" => "layer worst",
        "over" => "also over",
        "state" => "DC state",
        "peak" => "activity peak",
        "V_DS" => "V_DS",
        "bidirectional" => "bidirectional",
        "aging-critical" => "aging-critical",
        "above" => "above threshold",
        "within" => "within threshold",
        other => other,
    }
}

/// Human-readable display label for `LeftOut.whose`.
#[must_use]
pub fn display_whose(whose: left_out::Whose) -> &'static str {
    match whose {
        left_out::Whose::PDK => "PDK",
        left_out::Whose::REPORT => "from check",
        left_out::Whose::SPEC => "spec",
        left_out::Whose::BLOCK => "block",
        left_out::Whose::LEDARE => "Ledare",
        left_out::Whose::WHOSE_UNSPECIFIED => "",
    }
}

/// Page-wide linear domain for every strip on the sign-off view so the figure
/// limit (1) and every share align down the column.
pub const STRIP_DOMAIN: [f64; 2] = [0.0, 1.5];

/// Share limit on every sign-off strip: past 1 an item falls short.
pub const STRIP_LIMIT_HIGH: f64 = 1.0;

/// Plain-data strip limit specification matching `ledare/view/common/strip`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripLimits {
    /// Lower limit, unused on sign-off's single-direction share scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    /// Upper limit (`1.0`); values past it are hatched as falling short.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
}

/// Optional extra scale mark without a forbidden band (`marks` in `strip.mjs`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripMark {
    /// Position on the strip's scale.
    pub at: f64,
    /// Hover text on the mark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

/// One dot inside a [`StripDescription`], matching `ledare/view/common/strip`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripDot {
    /// Item index in `RowModel.items`, reported by `PICK_EVENT` on click.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<usize>,
    /// Finite share position on the scale (omitted when `beyond` is set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Plain-data edge placement (`"high"` / `"low"`) for infinite shares.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beyond: Option<&'static str>,
    /// Drawn in failing ink when the item falls short and nothing accepts it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub failing: bool,
    /// Emphasized as the line's largest share (stacked last).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub worst: bool,
    /// Hover text naming the item and its share as formatted on the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
}

/// Plain-data description consumed directly by `ledare/view/common/strip`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripDescription {
    /// Always `"scale"` for sign-off shares.
    pub mode: &'static str,
    /// Overall hover text on the strip (`data-tip`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    /// Page-wide explicit domain (`[0.0, 1.5]`).
    pub domain: [f64; 2],
    /// Limit at `1.0` with its forbidden side hatched past it.
    pub limits: StripLimits,
    /// Extra scale marks without a forbidden band (accepted `Bound::RATIO` bounds).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<StripMark>,
    /// Held items' dots in visual stacking order (shortfalls after ok, worst last).
    pub dots: Vec<StripDot>,
}

/// One strip-mark legend entry drawn by the shared strip widget in the live
/// legend disclosure panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LegendStripModel {
    /// Stable entry key for Alpine `x-for`.
    pub id: String,
    /// Short heading for this strip feature.
    pub label: String,
    /// Concise explanation of what the mark means on this page.
    pub description: String,
    /// Tiny plain-data strip description rendered by `view_strip`.
    pub strip: StripDescription,
}

/// One top-level tab in the view bar (`Lines`, and `On the layout` when a
/// layout view fragment is embedded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TabModel {
    /// Stable tab identifier (`"lines"`, `"layout"`).
    pub id: String,
    /// Human-readable tab label.
    pub label: String,
}

/// Cell-local boxes for `root._layoutView.focus({ cellBoxes: [...] })`:
/// coordinates in `cell`'s own nm frame, transformed to every placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CellBoxSpec {
    /// Cell name (from `Place.frame`).
    pub cell: String,
    /// Bounding boxes `[x0, y0, x1, y1]` in `cell`'s own nm coordinates.
    pub boxes: Vec<[i64; 4]>,
}

/// Focus specification passed verbatim to `root._layoutView.focus(spec)`,
/// mapped purely by unit and shape from `Item.places` with no check-family
/// rules.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FocusSpec {
    /// Top-level device names or instance paths (`Place.devices` and
    /// `Place.cell` instance paths).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<String>,
    /// Net names (`Place.nets`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nets: Vec<String>,
    /// Optional Ledare layer filter (`Place.layer`), present when all non-empty
    /// place layers on the item agree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// Top-cell points `[x, y]` in nm (`Place.x_um * 1000`, `Place.y_um * 1000`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// Top-cell boxes `[x0, y0, x1, y1]` in nm (`Place.box_nm` with empty `frame`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<[i64; 4]>,
    /// Cell-local boxes grouped by `Place.frame`.
    #[serde(rename = "cellBoxes", skip_serializing_if = "Vec::is_empty")]
    pub cell_boxes: Vec<CellBoxSpec>,
    /// Always `true` so picking a finding frames its target in the layout view.
    pub reveal: bool,
}

/// One distinct place row inside an openable folded layout entry in "The rest",
/// carrying its representative item index (largest share at this place),
/// disambiguating place tag, and — when two or more members share this place —
/// their flat item indices, count badge, and tip without copying `ItemModel`'s
/// fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutFoldMemberRef {
    /// Index of this place's representative item inside `RowModel.items`.
    pub item_index: usize,
    /// Compact place location distinguishing this place from the fold's other
    /// places.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place_tag: String,
    /// Flat indices inside `RowModel.items` (in share-descending order,
    /// starting with `item_index`) when two or more members share this place.
    /// Empty when this place holds a single member.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<usize>,
    /// Count badge (`"× 2"`) when two or more members share this place.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub count_text: String,
    /// Count hover tip when two or more members share this place.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub count_tip: String,
}

/// Pointer to one placed entry inside `PageModel.parts[part_index].rows[row_index].items`,
/// carrying only what the "On the layout" list itself adds (order, per-group
/// disambiguating tags, and in "The rest" folding of entries that read alike)
/// without copying `ItemModel`'s fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutEntryRef {
    /// Index of this item inside `RowModel.items` (for a folded entry, the
    /// representative item with the largest share).
    pub item_index: usize,
    /// Place's own layer shown beside the name when entries of one group would
    /// otherwise read alike (omitted if empty or equal to item or quantity).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer_tag: String,
    /// Compact place location shown when entries of one group still read alike
    /// after name, quantity, layer, share, acceptance, and context while their
    /// places differ. Always empty on a folded entry (whose opened place rows
    /// carry their own `place_tag`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place_tag: String,
    /// Distinct place rows when two or more entries in "The rest" read alike
    /// and occupy two or more distinct places, in first-appearance order
    /// (largest share per place descending). Empty for single entries,
    /// one-place folds, and always empty in `shortfalls`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<LayoutFoldMemberRef>,
    /// Flat indices inside `RowModel.items` (in share-descending order,
    /// starting with `item_index`) when two or more entries in "The rest" read
    /// alike and all share one place (non-openable fold: no per-member rows, no
    /// open/close labels, and no redundant `union_focus`). Empty for single
    /// entries and openable multi-place folds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<usize>,
    /// Fold count badge (`"× 12"`), present on any folded entry (openable or
    /// one-place).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub count_text: String,
    /// Fold count hover tip, present on any folded entry.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub count_tip: String,
    /// Fold open-control label (`"show 14 entries"` when each member has its
    /// own place, `"show 5 places"` when members share places), present only
    /// when `items` is non-empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub open_label: String,
    /// Fold close-control label (`"hide"`), present only when `items` is
    /// non-empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub close_label: String,
    /// Union `FocusSpec` across all folded members' `Place`s, built by
    /// [`focus_from_places`]. Present only on openable multi-place folds (a
    /// one-place fold shares its representative's `focus` verbatim).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub union_focus: Option<FocusSpec>,
}

/// Number of top-level entries shown in a layout tab group before its
/// `"all N"` truncation control.
pub const INITIAL_LAYOUT_GROUP_SHOWN: usize = 8;

/// One line's group of placed items inside a section of the "On the layout"
/// tab, ordered in the Lines tab's attention order (Rules before Guidelines)
/// and pointing into `PageModel.parts` rather than copying row or item fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutGroupModel {
    /// Index of the owning part inside `PageModel.parts`.
    pub part_index: usize,
    /// Index of the owning row inside `PageModel.parts[part_index].rows`.
    pub row_index: usize,
    /// Total placed items represented by this group (summing folded members,
    /// never rows).
    pub item_count: usize,
    /// Number of listed items in this group that fall short (`over == true`).
    #[serde(skip_serializing)]
    pub over_count: usize,
    /// Number of listed shortfall items accepted by the block (`over && !accepted_by.is_empty()`).
    #[serde(skip_serializing)]
    pub over_accepted_count: usize,
    /// Number of listed shortfall items not accepted by the block.
    #[serde(skip_serializing)]
    pub over_unaccepted_count: usize,
    /// Shortfall count (with acceptance wording via
    /// [`format_layout_group_shortfalls`]) over the line's placed items when
    /// this group holds shortfalls (`"1 of 64 falls short"` when every placed
    /// shortfall on the page shares the same acceptance status; `"1 of 64 falls
    /// short (accepted)"`, `"3 of 12 fall short (1 accepted)"`, `"2 of 2 fall
    /// short (none accepted)"` on a mixed page; or `""` when `over_count == 0`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shortfall_text: String,
    /// Tone class for `shortfall_text` (`"bad"`, `"warn"`, or `""`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shortfall_class: String,
    /// Quiet item-and-row count shown in the header of a "The rest" group where
    /// like entries folded (`"3,971 items in 77 rows"`), or `""` when unfolded.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary_text: String,
    /// Group expansion toggle label when closed (`"all 77 rows"` when folded,
    /// `"all 9"` when unfolded; empty when `items.len() <= INITIAL_LAYOUT_GROUP_SHOWN`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub more_label: String,
    /// Group expansion toggle label when open (`"first 8 rows"` when folded,
    /// `"first 8"` when unfolded; empty when `items.len() <= INITIAL_LAYOUT_GROUP_SHOWN`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub less_label: String,
    /// Placed entries (single or folded in "The rest") in this section for this
    /// line: in `shortfalls`, unaccepted before accepted; within each bucket by
    /// share descending (for a fold, its largest share), unheld last, ties in
    /// data order.
    pub items: Vec<LayoutEntryRef>,
}

/// The two filtered sections of placed items on the "On the layout" tab:
/// placed items that fall short (`over == true`, shown open first) and the
/// rest of the placed items (`over == false`, closed behind "The rest").
/// Each section groups its items by line in attention order (Rules before
/// Guidelines) and omits empty groups; a line with both kinds appears in both
/// sections.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct LayoutGroupsModel {
    /// Precomputed top-line summary for the list header (e.g.
    /// `"237 items · 2 fall short (all accepted)"`, `"3 items"`, `"0 items"`),
    /// composed by [`format_shortfalls`] over the placed items shown in the list.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub count_text: String,
    /// Formatted total count of placed items in "The rest" (e.g. `"4,547"`),
    /// for its disclosure badge.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub within_count_text: String,
    /// Placed items that fall short (`Item.over == true`), grouped by line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shortfalls: Vec<LayoutGroupModel>,
    /// Remaining placed items (`Item.over == false`, "The rest"), grouped by line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub within: Vec<LayoutGroupModel>,
}

impl LayoutGroupsModel {
    /// Total placed items across both sections.
    #[must_use]
    pub fn total_items(&self) -> usize {
        self.shortfall_count() + self.within_count()
    }

    /// Number of placed shortfall items (`over == true`).
    #[must_use]
    pub fn shortfall_count(&self) -> usize {
        self.shortfalls.iter().map(|g| g.item_count).sum()
    }

    /// Number of placed items in "The rest" (`over == false`).
    #[must_use]
    pub fn within_count(&self) -> usize {
        self.within.iter().map(|g| g.item_count).sum()
    }
}

/// One line's count of findings (`Item.over`) that have no layout place in the data,
/// pointing into `PageModel.parts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnplacedLineModel {
    /// Index of the owning part inside `PageModel.parts`.
    pub part_index: usize,
    /// Index of the owning row inside `PageModel.parts[part_index].rows`.
    pub row_index: usize,
    /// Number of `Item.over` items on this line with no layout place.
    pub count: usize,
}

/// Single quiet summary of findings (`Item.over`) that have no layout place in
/// the data, absent when every finding has a place or `has_layout` is false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnplacedSummaryModel {
    /// Total unplaced findings across all lines.
    #[serde(skip_serializing)]
    pub total: usize,
    /// Summary lead text (`"1 finding has no place in the data"`,
    /// `"{total} findings have no place in the data"`, or prefixed with
    /// `"No placed item falls short; "` when no placed item falls short and
    /// at least one placed item exists in "The rest").
    pub heading: String,
    /// Per-line counts in attention order (Rules before Guidelines).
    pub lines: Vec<UnplacedLineModel>,
}

/// Complete page payload serialized into `<script type="application/json">`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageModel {
    /// Short block name for badges and headings (e.g. `"miller_ota"`).
    #[serde(skip_serializing)]
    pub block: String,
    /// Canonical Bazel block label from `SignoffTable.block`.
    #[serde(skip_serializing)]
    pub block_label: String,
    /// Selected PDK name (e.g. `"sky130A"`).
    #[serde(skip_serializing)]
    pub pdk: String,
    /// Top-bar pill (`"<block> · <pdk>"`).
    pub badge: String,
    /// Accessible label for the root container.
    pub label: String,
    /// Cross-probing group identifier (`"<block_label>@<pdk>"`).
    #[serde(skip_serializing)]
    pub probe_group: String,
    /// Whether the page embeds the block's layout view fragment (`On the layout` tab).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_layout: bool,
    /// Whether any line on the page carries the estimate / own-figure mark
    /// (`≈`), derived from the same line flags that draw the mark.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_estimates: bool,
    /// Whether any line on the page holds transients to the block's own figure
    /// (`Line.own_transients`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_own_transients: bool,
    /// Whether any line on the page is an ungraded observation (`Rating::NOTE`).
    /// Read in Rust by `html.rs` to render the Note legend item conditionally so
    /// pages without notes stay byte-identical to pages before `Rating::NOTE`.
    #[serde(skip)]
    pub has_notes: bool,
    /// Whether any line on the page carries an inherited-shortfalls sentence
    /// (`Sentence.inherited`). Read in Rust by `html.rs` to render the
    /// Inherited legend item conditionally.
    #[serde(skip)]
    pub has_inherited: bool,
    /// Whether any line on the page rests on a post-layout subset
    /// (`resting::Kind::POSTLAYOUT_SUBSET`). Read in Rust by `html.rs` to render
    /// the collapsed-row subset clause and widen the rating column conditionally
    /// so pages without subsets stay byte-identical.
    #[serde(skip)]
    pub has_subsets: bool,
    /// Strip legend entries drawn by the shared strip widget inside the live
    /// legend disclosure panel.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub legend_strips: Vec<LegendStripModel>,
    /// Available view tabs; the tab switcher renders only when `tabs.len() > 1`.
    pub tabs: Vec<TabModel>,
    /// Rules and Guidelines parts in table order.
    pub parts: Vec<PartModel>,
    /// Omissions (`LeftOut` sentences) carried by lines rated `OK`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out_ok: Vec<LeftOutOkModel>,
    /// Checks that the PDK lists as unimplemented (`ProcessTable.unimplemented`),
    /// shown only in the closed bottom disclosure panel.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unimplemented: Vec<UnimplementedModel>,
    /// Placed items split into shortfalls (`over == true`) and the rest
    /// (`over == false`), each grouped by line in attention order (Rules
    /// before Guidelines) for the "On the layout" tab (`None` when
    /// `has_layout` is false).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_groups: Option<LayoutGroupsModel>,
    /// Summary of findings (`Item.over`) that have no layout place in the data
    /// (`None` when zero findings lack a place or `has_layout` is false).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_unplaced: Option<UnplacedSummaryModel>,
}

/// One part (`Rules` or `Guidelines`) with both precomputed row orders.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartModel {
    /// `"rule"` or `"guideline"`.
    pub basis: String,
    /// `"Rules"` or `"Guidelines"`.
    pub title: String,
    /// Part summary counts from `Part.summary`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// Rows in table order (with quiet guideline-deck OK lines folded when >= 2).
    pub rows: Vec<RowModel>,
    /// Indices into `rows` for table order.
    pub table_order: Vec<usize>,
    /// Indices into `rows` for attention-first order.
    pub attention_order: Vec<usize>,
}

/// Share summary of a line's held items, together with the plain-data strip
/// description rendered by `ledare/view/common/strip`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareSummary {
    /// Largest finite `Item.ratio` among `held: true` items, or `None` when infinite.
    #[serde(skip_serializing)]
    pub max_share: Option<f64>,
    /// Whether any `held: true` item has an infinite ratio.
    #[serde(skip_serializing)]
    pub infinite: bool,
    /// Formatted worst share to two significant figures (e.g. `"0.89"`, `"1.2"`, `"∞"`).
    #[serde(skip_serializing)]
    pub max_share_text: String,
    /// Number of items with `held: true`.
    #[serde(skip_serializing)]
    pub held_count: usize,
    /// Formatted item count (`"1 item"`, `"64 items"`, or `"26 held of 45"`).
    #[serde(skip_serializing)]
    pub items_text: String,
    /// Number of items with `over: true` across the whole line.
    #[serde(skip_serializing)]
    pub over_count: usize,
    /// Number of `over: true` items accepted by the block (`!accepted_by.is_empty()`).
    #[serde(skip_serializing)]
    pub over_accepted_count: usize,
    /// Number of `over: true` items NOT accepted by the block.
    #[serde(skip_serializing)]
    pub over_unaccepted_count: usize,
    /// Formatted shortfall + acceptance summary (`""`, `"1 falls short (accepted)"`,
    /// `"2 fall short (all accepted)"`, `"3 fall short (1 accepted)"`, etc.).
    #[serde(skip_serializing)]
    pub over_text: String,
    /// Explanation of held items past 1 that do not fall short (held to the
    /// block's own figure or within analysis tolerance), or `""`.
    #[serde(skip_serializing)]
    pub past_one_text: String,
    /// Combined caption rendered under the strip (`over_text` and/or
    /// `past_one_text`), or `""` when no held item sits past 1.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub caption_text: String,
    /// Tone class for `caption_text` (`"bad"`, `"warn"`, `"dim"`, or `""`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub caption_class: String,
    /// Number of items accepted by the block (`!accepted_by.is_empty()`).
    #[serde(skip_serializing)]
    pub accepted_count: usize,
    /// Total items on the line (`Line.items.len()`).
    #[serde(skip_serializing)]
    pub item_count: usize,
    /// Plain-data description for the shared strip widget in the Share column.
    pub strip: StripDescription,
}

/// Worst held item summary for the "Worst" column, derived from held items in
/// the single share direction (`Item.ratio`, past 1 falling short), with
/// additional-item count `"+N"` taken from the line's `Worst` sentence
/// (`Worst.items` minus the shown item).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorstModel {
    /// Worst held item share formatted by [`format_ratio`].
    pub ratio_words: String,
    /// First item attaining the worst share (the marked `.w` dot's item).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub first_item: String,
    /// Number of other items named by the line's `Worst` sentence when it
    /// includes `first_item` (`0` when the line has no `Worst` sentence or
    /// `first_item` is not among `Worst.items`).
    #[serde(skip_serializing_if = "is_zero")]
    pub more_count: usize,
    /// Formatted additional-item count (`""` or `"+N"`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub more_text: String,
    /// Hover tooltip on `"+N"` stating the count, `Worst.ratio_words`, and
    /// other named items in the table's terms.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub more_tip: String,
    /// `first_item` followed by any other items named in `Worst.items`.
    #[serde(skip_serializing)]
    pub items: Vec<String>,
}

/// One clause of what a line's rating rests on (`Resting`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestingModel {
    /// Clause wording (`Resting.words`).
    pub words: RichText,
    /// Structured kind label.
    #[serde(skip_serializing)]
    pub kind: String,
    /// Subset of the line that it holds (`Resting.holds`).
    #[serde(skip_serializing)]
    pub holds: String,
    /// Estimate identifier when applicable (`Resting.estimate`).
    #[serde(skip_serializing)]
    pub estimate: String,
}

/// One acceptance block (`Acceptance`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AcceptanceModel {
    /// Display label for `Acceptance.statement`.
    #[serde(skip_serializing)]
    pub statement: String,
    /// Full composed sentence wording (`Sentence.words`), rendered directly for
    /// counted acceptances (`outcome`, `pad_blocker`, etc.) that name no items.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub words: RichText,
    /// Block's stated reason (`Acceptance.why`).
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub why: RichText,
    /// Count covered where no items are named (`Acceptance.count`).
    #[serde(skip_serializing)]
    pub count: i64,
    /// True when the acceptance counts items rather than naming them (`items.is_empty()`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub counted: bool,
    /// Accepted items with their bounds and details.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<AcceptedItemModel>,
}

/// One accepted item (`AcceptedItem`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AcceptedItemModel {
    /// Accepted item name.
    pub item: String,
    /// Human-readable bound (`AcceptedItem.bound_words`).
    #[serde(skip_serializing)]
    pub bound_words: String,
    /// Extra detail (`AcceptedItem.detail`).
    #[serde(skip_serializing)]
    pub detail: String,
    /// Single-cut count where present (`AcceptedItem.cuts`).
    #[serde(skip_serializing)]
    pub cuts: i64,
    /// Placed block path where present (`AcceptedItem.path`).
    #[serde(skip_serializing)]
    pub path: String,
    /// Per-item reason when distinct from `Acceptance.why`.
    #[serde(skip_serializing)]
    pub why: String,
    /// Precomputed secondary annotation text shown after `item`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note_text: String,
}

/// One `LeftOut` sentence on a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOutModel {
    /// Composed sentence wording (`Sentence.words`).
    pub words: RichText,
    /// Named omitted items/quantities (`LeftOut.what`).
    #[serde(skip_serializing)]
    pub what: Vec<String>,
    /// Omission reason (`LeftOut.why`).
    #[serde(skip_serializing)]
    pub why: String,
    /// Human-readable source of the omission (`"PDK"`, `"from check"`, `"spec"`, `"block"`, `"Ledare"`, or `""`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub whose: String,
}

/// Whether a count is zero, for leaving it out of the page's data.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// Whether `ItemModel.share_text` carries no held share (empty or the unheld
/// em-dash placeholder, which no live script or template reads).
fn is_unheld_share_text(text: &str) -> bool {
    text.is_empty() || text == "\u{2014}"
}

/// Whether `CheckedByModel` carries no field read by the live page.
fn is_checked_by_empty(cb: &Option<CheckedByModel>) -> bool {
    cb.as_ref().is_none_or(|c| {
        c.kind.is_empty() && c.purposes.is_empty() && c.chips.is_empty() && c.estimates.is_empty()
    })
}

/// Number of places shown in an item's readout box before folding the rest
/// behind `"and N more"`.
pub const INITIAL_PLACES_SHOWN: usize = 3;

/// Minimum number of places that folding must hide: an item with 4 places
/// shows all 4 rather than spending a row on `"and 1 more"`; folding starts
/// at `INITIAL_PLACES_SHOWN + MIN_PLACES_HIDDEN` (5 places: 3 shown, 2 hidden).
pub const MIN_PLACES_HIDDEN: usize = 2;

/// One item in a line's detail table (`Item`), sorted worst-first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemModel {
    /// Item identifier (`Item.item`).
    pub item: String,
    /// Measured quantity or figure (`Item.quantity`).
    #[serde(skip_serializing)]
    pub quantity: String,
    /// Display-table label for `Item.quantity` (shown in the picked readout).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub quantity_label: String,
    /// Raw item role (`Item.role`).
    #[serde(skip_serializing)]
    pub role: String,
    /// Display-table label for `Item.role` (shown as `kind` in the picked readout).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role_label: String,
    /// Plainly formatted layout/circuit locations (`Item.places`), kept whole
    /// in Rust for model tests and composing `places_first`/`places_rest` (not
    /// serialized to live JSON, which reads `places_first` and `places_rest`).
    #[serde(skip_serializing)]
    pub places: Vec<String>,
    /// Readout prefix for `places` (`""`, `"place: "`, or `"places: "`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_label: String,
    /// First up to [`INITIAL_PLACES_SHOWN`] formatted places joined by `"; "`
    /// (or all places when fewer than [`MIN_PLACES_HIDDEN`] would be hidden).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_first: String,
    /// Remaining formatted places past [`INITIAL_PLACES_SHOWN`] joined by `"; "`
    /// (rendered in its own block below the toggle control), or `""` when fewer
    /// than [`MIN_PLACES_HIDDEN`] places would be hidden.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_rest: String,
    /// Number of places hidden behind the toggle (`0` when `places.len() < INITIAL_PLACES_SHOWN + MIN_PLACES_HIDDEN`).
    #[serde(skip_serializing_if = "is_zero")]
    pub places_more_count: usize,
    /// Toggle button label when closed (`"and N more"`, or `""` when `places_more_count == 0`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_more_label: String,
    /// Toggle button label when open (`"the first 3"`, or `""` when `places_more_count == 0`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_less_label: String,
    /// Readout note shown when `Item.places_in_all` exceeds `Item.places.len()`
    /// (`"the data carries only the first 100 of 1,234 places"`), or `""` when
    /// all places are carried.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_cap_text: String,
    /// Compact note shown on the layout tab's entry when `Item.places_in_all`
    /// exceeds `Item.places.len()` (`"lights the first 100 of 1,234 places"`),
    /// or `""` when all places are carried.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_cap_short: String,
    /// Readout sentence shown when one or more carried places name a cell's
    /// variant (`Place.variant_cell` and `Place.variant`), explaining that
    /// each such box is at one placement of a variant and that its marker is
    /// at every placement of the variant, which may be placed elsewhere too
    /// (the data knows that a marker holds at every placement of its variant,
    /// and not whether the variant has another), or `""` when none does.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_variant_text: String,
    /// Compact note shown on the layout tab's entry when one or more carried
    /// places name a cell's variant (e.g. `"its box is at one placement of a
    /// cell's variant"`), or `""` when none does.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub places_variant_short: String,
    /// Layout focus spec built from `Item.places` alone when the page embeds a
    /// layout fragment (`None` when the item has no highlightable place or the
    /// block has no layout).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<FocusSpec>,
    /// Whether a figure holds this item (`Item.held`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// Whether this item falls short (`Item.over`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub over: bool,
    /// Whether the figure is a minimum (`Item.least`).
    #[serde(skip_serializing)]
    pub least: bool,
    /// Finite share (`Item.ratio`) when `held` and finite.
    #[serde(skip_serializing)]
    pub share: Option<f64>,
    /// Whether `held` and `Item.ratio` is infinite.
    #[serde(skip_serializing)]
    pub infinite: bool,
    /// Raw non-NaN share (including `±∞`) kept internally for strip construction.
    #[serde(skip_serializing)]
    pub(crate) raw_ratio: Option<f64>,
    /// Original index in `Line.items` kept internally for data-order tie-breaking.
    #[serde(skip_serializing)]
    pub(crate) data_index: usize,
    /// Agreed non-empty `Place.layer` across `Item.places` (if all non-empty
    /// layers agree), kept internally for group entry disambiguation.
    #[serde(skip_serializing)]
    pub(crate) place_layer: String,
    /// Compact coordinate/box/cell location from `Item.places`, kept internally
    /// for disambiguating otherwise identical entries within one layout group.
    #[serde(skip_serializing)]
    pub(crate) place_coord: String,
    /// Raw proto `Place`s kept internally when `has_layout` is true so folded
    /// entries in "The rest" can build their union `FocusSpec` through
    /// [`focus_from_places`].
    #[serde(skip_serializing)]
    pub(crate) raw_places: Vec<Place>,
    /// Formatted share text (`"0.89"`, `"∞"`, or `"—"` when unheld).
    #[serde(skip_serializing_if = "is_unheld_share_text")]
    pub share_text: String,
    /// Single-dot strip description on the shared `[0, 1.5]` scale for held items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strip: Option<StripDescription>,
    /// Numeric value vs limit with display unit for `held: true` items ONLY;
    /// always empty for unheld items so prose never enters a numeric column.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value_limit_text: String,
    /// Exact integer value with display unit from `Item.whole` for `held: false`
    /// items (e.g. a gap's exact width in nm, never rounded through `f64`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub whole_text: String,
    /// Unchecked reason (`"unchecked: ..."`) when `Item.unchecked` is set, shown
    /// in full in the picked readout even when `detail` is also present.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub unchecked_text: RichText,
    /// Wrapping prose (`unchecked: ...`, exact `whole` + `detail`, or `detail`)
    /// for `held: false` items; empty for held items (which show `detail` in
    /// the picked readout).
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub note_text: RichText,
    /// Plain-text form of `note_text` for hover tooltips on clamped unheld cells.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note_plain: String,
    /// Formatted context where worst (statement cell, state, condition, time).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub where_text: String,
    /// Additional item detail words (`Item.detail`) shown in the item readout.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub detail: RichText,
    /// Whether accepted by the block (`!accepted_by.is_empty()` per C1 contract).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accepted_flag: bool,
    /// Raw statement word (`Item.accepted_by`).
    #[serde(skip_serializing)]
    pub accepted_by: String,
    /// Human-readable acceptance label via [`display_statement`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accepted_label: String,
    /// Name by which the acceptance lists this item when distinct from `item`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accepted_as: String,
    /// Acceptance reason linked via `Item.acceptance` sentence index, falling
    /// back to `Item.accepted` when no acceptance sentence exists.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub accepted_reason: RichText,
    /// Plain tooltip text for the accepted chip.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accepted_tip: String,
    /// What `at_most` bounds (`"ratio"`, `"count"`, `"unread"`, or `""` when unset).
    #[serde(skip_serializing)]
    pub bound: String,
    /// Finite accepted bound (`Item.at_most`) when set.
    #[serde(skip_serializing)]
    pub at_most: Option<f64>,
    /// Bound in its acceptance's own words, as the item carries them
    /// (`Item.bound_words`), or `""` when none is stated.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bound_words: String,
    /// What a `Bound::COUNT` bound counts (`Item.counts`), or `""` else.
    #[serde(skip_serializing)]
    pub counts: String,
    /// Estimate name holding this item, if any.
    #[serde(skip_serializing)]
    pub estimate: String,
    /// Formatted estimate line (`""` or `"Estimate: <name>"`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub estimate_line: String,
}

/// Guideline purpose (`Purpose`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PurposeModel {
    /// Purpose text (`Purpose.words`).
    #[serde(skip_serializing)]
    pub words: String,
    /// Whether attributed to the DRC package's reading.
    #[serde(skip_serializing)]
    pub package_reading: bool,
    /// Precomputed chip text (`"for <words>"` plus attribution when present).
    pub label: String,
}

/// Structured held-estimate entry (`HeldEstimate`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstimateModel {
    /// Estimate identifier.
    pub estimate: String,
    /// Subset held by this estimate.
    #[serde(skip_serializing)]
    pub holds: String,
    /// How the block took the estimate (`"held as Ledare's estimate"`, `"declined by block"`, `"overridden by block"`, `""`).
    #[serde(skip_serializing)]
    pub taken: String,
    /// Firmness words.
    #[serde(skip_serializing)]
    pub firmness: String,
    /// Basis words.
    #[serde(skip_serializing)]
    pub basis: String,
    /// Source words.
    #[serde(skip_serializing)]
    pub source: String,
    /// What the PDK omits.
    #[serde(skip_serializing)]
    pub missing: String,
    /// Block's reason for declining or overriding.
    #[serde(skip_serializing)]
    pub why: String,
    /// Formatted comparison of Ledare's vs block's figures, when present.
    #[serde(skip_serializing)]
    pub figures_text: String,
    /// Precomputed summary line following the estimate name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary_text: String,
}

/// Structured "What checked it" details (`CheckedBy`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckedByModel {
    /// Kind of figures (`CheckedBy.kind`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// Guideline purposes (`CheckedBy.purposes`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub purposes: Vec<PurposeModel>,
    /// Fallback metadata chips shown ONLY when `Line.by` is empty (so chips
    /// never repeat what `by` already states, while lines with empty `by` —
    /// such as an opted-out, unsupported, or inactive `Drops` line carrying
    /// `CheckedBy.groups` — keep their structured metadata).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chips: Vec<String>,
    /// Held estimates (`CheckedBy.estimates`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub estimates: Vec<EstimateModel>,
    /// Circuit inventory summary (`CheckedBy.inventory`).
    #[serde(skip_serializing)]
    pub inventory: String,
}

/// One guideline-deck line folded into "The guideline deck's other outputs".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoldedDeckLine {
    /// Unique stable key inside the folded list.
    pub key: String,
    /// Check title (`Line.check`).
    pub check: String,
    /// Published deck guideline ID (`CheckedBy.deck_guideline`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub deck_guideline: String,
    /// "What checked it" text (`Line.by`).
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub by: RichText,
    /// Note sentences carried by the line (e.g. `"No findings"`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<RichText>,
    /// Full composed `Line.result` for the static no-JS fallback (not serialized to live JSON).
    #[serde(skip_serializing)]
    pub result_rich: RichText,
}

/// One displayed row in a part table (either a single `Line` or a folded deck row).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowModel {
    /// Unique stable row key within the page.
    pub id: String,
    /// True for the folded row summarizing quiet OK guideline-deck lines.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
    /// Check name shown in the Check column.
    pub check: String,
    /// `"rule"` or `"guideline"`.
    pub basis: String,
    /// Rating words (`"OK"`, `"Not OK"`, `"Not followed"`, `"Unchecked"`, `"Unsupported"`, or `"{n} OK"`).
    pub rating: String,
    /// CSS modifier class (`"ok"`, `"notok"`, `"notf"`, `"unch"`, `"unsup"`).
    #[serde(skip_serializing)]
    pub rating_class: String,
    /// Precomputed class attribute for the rating span (`"rate ok"`, `"rate notok"`, ...).
    pub rate_class: String,
    /// Post-layout subset clause (`resting::Kind::POSTLAYOUT_SUBSET`) shown beside
    /// the collapsed row's rating so reduced post-layout coverage is visible without
    /// expanding the row.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub subset_clause: RichText,
    /// Whether the row carries the estimate / own-figure mark (`≈`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub estimate_mark: bool,
    /// Hover tooltip for the estimate / own-figure mark.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub estimate_title: String,
    /// "Held to" cell text (`"≤ 6 µm"`, `"≥ 3 %"`, or `""`) from `Sentence.of::Worst`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub held_to: String,
    /// Held-item share summary (present when at least one item has `held: true`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<ShareSummary>,
    /// Shortfall + acceptance text when `share` is `None` and `over_count > 0`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary_over_text: String,
    /// Count of `over: true` items when `share` is `None`.
    #[serde(skip_serializing_if = "is_zero")]
    pub summary_over_count: usize,
    /// Count of unaccepted `over: true` items when `share` is `None`.
    #[serde(skip_serializing_if = "is_zero")]
    pub summary_unaccepted_count: usize,
    /// Structural summary text for the Share cell when `share` is `None`.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub summary_words: RichText,
    /// Plain summary text (backticks stripped) for tooltips when `share` is `None`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary_plain: String,
    /// Worst held item summary for the Worst column (single share direction).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst: Option<WorstModel>,
    /// Composed resting string (`Line.resting`).
    #[serde(skip_serializing)]
    pub resting: String,
    /// Parsed `Line.resting` for the static no-JS fallback (not serialized to live JSON).
    #[serde(skip_serializing)]
    pub resting_rich: RichText,
    /// Full composed `Line.result` for the static no-JS fallback (not serialized to live JSON).
    #[serde(skip_serializing)]
    pub result_rich: RichText,
    /// Inline resting clause (`", <resting>"`) when `rests_on.len() <= 1`, else `""`.
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub resting_inline: RichText,
    /// Structured resting clauses (`Line.rests_on`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rests_on: Vec<RestingModel>,
    /// Raw `Line.result` when `Line.joined` is false (e.g. opted-out checks).
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub unjoined_result: RichText,
    /// Problems from `Failure` sentences.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<RichText>,
    /// Sentence texts from `Unfinishing` sentences.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unfinishing: Vec<RichText>,
    /// Sentence texts from `Note`, `EstimateNote`, and tolerance-within `Worst` sentences.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<RichText>,
    /// Structured acceptances (`Acceptance` sentences).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub acceptances: Vec<AcceptanceModel>,
    /// Structured omissions (`LeftOut` sentences).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOutModel>,
    /// All items on the line, sorted worst-first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemModel>,
    /// Whether any item on the line has `held: true` (selects held vs unheld-only table columns).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_held_items: bool,
    /// Precomputed items section heading (`"Items (N)"` or `"Items (N; M held)"`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub items_heading: String,
    /// Composed "What checked it" text (`Line.by`).
    #[serde(skip_serializing_if = "RichText::is_empty")]
    pub by: RichText,
    /// Structured `CheckedBy` metadata, if present.
    #[serde(skip_serializing_if = "is_checked_by_empty")]
    pub checked_by: Option<CheckedByModel>,
    /// Member lines when `folded` is true.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deck_lines: Vec<FoldedDeckLine>,
}

/// Entry in the "Left out of checks that pass" list at the end of the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOutOkModel {
    /// Passing check's title (`Line.check`).
    pub check: String,
    /// Row id of that line in the table.
    pub row_id: String,
    /// Omission sentences carried by that passing line.
    pub entries: Vec<LeftOutModel>,
}

/// One check that the PDK lists as unimplemented (`ProcessTable.unimplemented`),
/// shown in the closed bottom disclosure panel under "Unchecked by the PDK".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnimplementedModel {
    /// Stable key from `UnimplementedEntry.key` for Alpine `x-bind:key`.
    pub key: String,
    /// Human-readable check title.
    pub check: String,
    /// Pre-parsed reason runs for `mountRich`.
    pub reason: RichText,
}

/// Selects `pdk`'s `ProcessTable` from `table`.
///
/// # Errors
///
/// Returns an error naming the available processes if `pdk` is not present.
pub fn select_process<'a>(table: &'a SignoffTable, pdk: &str) -> Result<&'a ProcessTable, String> {
    table
        .processes
        .iter()
        .find(|process| process.pdk == pdk)
        .ok_or_else(|| {
            let available: Vec<&str> = table.processes.iter().map(|p| p.pdk.as_str()).collect();
            format!(
                "process {pdk:?} not found in sign-off table for {} (available: {})",
                table.block,
                available.join(", ")
            )
        })
}

/// Short block name extracted from a canonical Bazel label (e.g.
/// `"//blocks/miller_ota:miller_ota"` -> `"miller_ota"`).
#[must_use]
pub fn short_block_name(label: &str) -> &str {
    label.rsplit_once(':').map_or(label, |(_, name)| name)
}

/// Human-readable rating words matching `signoff_table::heading::rating_words`.
///
/// # Errors
///
/// Returns an error if `rating` is unspecified or unknown.
pub fn rating_words(rating: Rating) -> Result<&'static str, String> {
    match rating {
        Rating::OK => Ok("OK"),
        Rating::NOT_OK => Ok("Not OK"),
        Rating::NOT_FOLLOWED => Ok("Not followed"),
        Rating::UNCHECKED => Ok("Unchecked"),
        Rating::UNSUPPORTED => Ok("Unsupported"),
        Rating::NOTE => Ok("Note"),
        Rating::RATING_UNSPECIFIED => Err("a line with unspecified rating".into()),
    }
}

/// CSS class for a `Rating`.
#[must_use]
pub fn rating_class(rating: Rating) -> &'static str {
    match rating {
        Rating::OK => "ok",
        Rating::NOT_OK => "notok",
        Rating::NOT_FOLLOWED => "notf",
        Rating::UNCHECKED => "unch",
        Rating::UNSUPPORTED => "unsup",
        Rating::NOTE => "quiet",
        Rating::RATING_UNSPECIFIED => "unch",
    }
}

/// Attention-first rating precedence: Not OK, Not followed, Unchecked,
/// Unsupported, OK, Note.
#[must_use]
pub fn rating_rank(rating: Rating) -> u8 {
    match rating {
        Rating::NOT_OK => 0,
        Rating::NOT_FOLLOWED => 1,
        Rating::UNCHECKED => 2,
        Rating::UNSUPPORTED => 3,
        Rating::OK => 4,
        Rating::NOTE => 5,
        Rating::RATING_UNSPECIFIED => 6,
    }
}

/// Builds the full [`PageModel`] for `process` of `table` without an embedded
/// layout tab (a block with no layout).
///
/// # Errors
///
/// Returns an error if any part has an unspecified basis or any line has an
/// unspecified or unknown rating.
pub fn build(
    table: &SignoffTable,
    process: &ProcessTable,
    probe_group_override: Option<&str>,
) -> Result<PageModel, String> {
    build_with_layout(table, process, probe_group_override, false)
}

/// Builds the full [`PageModel`] for `process` of `table`. When `has_layout`
/// is true, appends the `"On the layout"` tab, populates each item's
/// [`FocusSpec`] from `Item.places`, and builds `layout_groups` (two filtered
/// sections — placed shortfalls first, then "The rest" —
/// each grouped by line in attention order, Rules before Guidelines, omitting
/// empty groups) and `layout_unplaced` (the quiet summary of findings that
/// have no place in the data).
///
/// # Errors
///
/// Returns an error if any part has an unspecified basis or any line has an
/// unspecified or unknown rating.
pub fn build_with_layout(
    table: &SignoffTable,
    process: &ProcessTable,
    probe_group_override: Option<&str>,
    has_layout: bool,
) -> Result<PageModel, String> {
    let block = short_block_name(&table.block).to_owned();
    let pdk = process.pdk.clone();
    let badge = view_common::html::badge(&block, &pdk);
    let label = format!("{block} on {pdk}: sign-off");
    let probe_group = probe_group_override
        .map(str::to_owned)
        .unwrap_or_else(|| view_common::html::probe_group(&table.block, &pdk));

    let mut parts = Vec::with_capacity(process.parts.len());
    let mut left_out_ok = Vec::new();
    for part in &process.parts {
        let built = build_part(part, &mut left_out_ok, has_layout)?;
        parts.push(built);
    }

    let has_estimates = parts
        .iter()
        .any(|part| part.rows.iter().any(|row| row.estimate_mark));
    let has_own_transients = process
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .any(|line| line.own_transients);
    let has_notes = process
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .any(|line| line.rating.as_known() == Some(Rating::NOTE));
    let has_inherited = process
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .any(|line| {
            line.sentences
                .iter()
                .any(|s| matches!(s.of, Some(sentence::Of::Inherited(_))))
        });
    let has_subsets = parts
        .iter()
        .any(|part| part.rows.iter().any(|row| !row.subset_clause.is_empty()));

    let mut tabs = vec![TabModel {
        id: "lines".to_owned(),
        label: "Lines".to_owned(),
    }];
    let (layout_groups, layout_unplaced) = if has_layout {
        tabs.push(TabModel {
            id: "layout".to_owned(),
            label: "On the layout".to_owned(),
        });
        let (groups, unplaced) = build_layout_tab(&parts);
        (Some(groups), unplaced)
    } else {
        (None, None)
    };

    let unimplemented: Vec<UnimplementedModel> = process
        .unimplemented
        .iter()
        .map(|entry| UnimplementedModel {
            key: entry.key.clone(),
            check: entry.check.clone(),
            reason: RichText::parse(&entry.reason),
        })
        .collect();

    Ok(PageModel {
        block,
        block_label: table.block.clone(),
        pdk,
        badge,
        label,
        probe_group,
        has_layout,
        has_estimates,
        has_own_transients,
        has_notes,
        has_inherited,
        has_subsets,
        legend_strips: build_legend_strips(),
        tabs,
        parts,
        left_out_ok,
        unimplemented,
        layout_groups,
        layout_unplaced,
    })
}

/// Formats a non-negative integer count with thousands commas (`0` -> `"0"`,
/// `999` -> `"999"`, `1234` -> `"1,234"`, `3971` -> `"3,971"`).
#[must_use]
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    if digits.len() <= 3 {
        return digits;
    }
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    if first > 0 {
        out.push_str(&digits[..first]);
    }
    for (idx, chunk) in digits.as_bytes()[first..].chunks(3).enumerate() {
        if first > 0 || idx > 0 {
            out.push(',');
        }
        out.push_str(std::str::from_utf8(chunk).expect("ASCII digits"));
    }
    out
}

fn layout_item_bucket(it: &ItemModel) -> u8 {
    if !it.over {
        2
    } else if !it.accepted_flag {
        0
    } else {
        1
    }
}

/// Canonical order- and duplicate-independent key for a [`FocusSpec`], used to
/// group members of a fold in "The rest" by the layout place they highlight.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FocusKey {
    devices: Vec<String>,
    nets: Vec<String>,
    layer: Option<String>,
    points: Vec<[u64; 2]>,
    boxes: Vec<[i64; 4]>,
    cell_boxes: Vec<(String, Vec<[i64; 4]>)>,
}

fn focus_key(spec: &FocusSpec) -> FocusKey {
    let mut devices = spec.devices.clone();
    devices.sort();
    devices.dedup();
    let mut nets = spec.nets.clone();
    nets.sort();
    nets.dedup();
    let mut points: Vec<[u64; 2]> = spec
        .points
        .iter()
        .map(|&[x, y]| [normalize_zero(x).to_bits(), normalize_zero(y).to_bits()])
        .collect();
    points.sort_unstable();
    points.dedup();
    let mut boxes = spec.boxes.clone();
    boxes.sort_unstable();
    boxes.dedup();
    let mut cell_boxes: Vec<(String, Vec<[i64; 4]>)> = spec
        .cell_boxes
        .iter()
        .map(|cb| {
            let mut bs = cb.boxes.clone();
            bs.sort_unstable();
            bs.dedup();
            (cb.cell.clone(), bs)
        })
        .collect();
    cell_boxes.sort_by(|a, b| a.0.cmp(&b.0));
    FocusKey {
        devices,
        nets,
        layer: spec.layer.clone(),
        points,
        boxes,
        cell_boxes,
    }
}

/// Returns true when the given held items show more than one distinct
/// `share_text`. Unheld items show no share and always return `false`.
fn shares_differ(placed: &[(usize, &ItemModel)], indices: &[usize]) -> bool {
    let Some(&first) = indices.first() else {
        return false;
    };
    let first_it = placed[first].1;
    if !first_it.held {
        return false;
    }
    let first_share = first_it.share_text.as_str();
    indices[1..]
        .iter()
        .any(|&j| placed[j].1.share_text.as_str() != first_share)
}

/// Hover tip for a count badge whose members all light one layout place.
fn one_place_count_tip(count: usize, shares_differ: bool) -> String {
    let count_s = format_count(count as u64);
    if shares_differ {
        format!("{count_s} entries at one place, largest share shown")
    } else {
        format!("{count_s} entries that read alike, at one place")
    }
}

/// Computes per-index disambiguating place tags for a bucket of colliding
/// entries: empty when all share identical formatted `places`; otherwise compact
/// coordinates when distinct and non-empty for every pair with distinct places,
/// falling back to the full formatted `places` joined by `"; "`.
fn disambiguate_bucket_places(placed: &[(usize, &ItemModel)], indices: &[usize]) -> Vec<String> {
    let mut tags = vec![String::new(); indices.len()];
    if indices.len() < 2 {
        return tags;
    }
    let first_places = &placed[indices[0]].1.places;
    if indices.iter().all(|&j| &placed[j].1.places == first_places) {
        return tags;
    }
    let mut coord_to_places: HashMap<&str, &[String]> = HashMap::new();
    let mut compact_ok = true;
    for &j in indices {
        let coord = placed[j].1.place_coord.as_str();
        if coord.is_empty() {
            compact_ok = false;
            break;
        }
        let pl = placed[j].1.places.as_slice();
        if let Some(&prev_pl) = coord_to_places.get(coord) {
            if prev_pl != pl {
                compact_ok = false;
                break;
            }
        } else {
            coord_to_places.insert(coord, pl);
        }
    }
    for (pos, &j) in indices.iter().enumerate() {
        tags[pos] = if compact_ok {
            placed[j].1.place_coord.clone()
        } else {
            placed[j].1.places.join("; ")
        };
    }
    tags
}

fn build_layout_group(
    part_index: usize,
    row_index: usize,
    mut placed: Vec<(usize, &ItemModel)>,
    fold_alike: bool,
) -> LayoutGroupModel {
    placed.sort_by(|(_, a), (_, b)| {
        layout_item_bucket(a)
            .cmp(&layout_item_bucket(b))
            .then_with(|| compare_optional_share_desc(a.raw_ratio, b.raw_ratio))
            .then_with(|| a.data_index.cmp(&b.data_index))
    });

    let item_count = placed.len();
    let mut over_count = 0usize;
    let mut over_accepted_count = 0usize;
    let mut over_unaccepted_count = 0usize;
    for (_, it) in &placed {
        if it.over {
            over_count += 1;
            if it.accepted_flag {
                over_accepted_count += 1;
            } else {
                over_unaccepted_count += 1;
            }
        }
    }

    let items: Vec<LayoutEntryRef> = if fold_alike {
        // Within "The rest", entries that read alike fold into one entry
        // showing their count and largest share. A fold opens only to its
        // distinct places (never to entries that light the same thing): one
        // place stays a single row with no open control; two or more places
        // open to one row per place with its place tag (and count + largest
        // share where several entries share that place). "Alike" is by the key
        // below.
        // What an entry shows but its share and its place tag: its name, its
        // quantity, its context line, whether it is held to a figure (an
        // entry held to one shows a share, another none), its acceptance
        // where it shows one, and the words of its capped and variant places.
        // The fold goes by an entry's words and knows no check, so the
        // variant's words are in the key though no table reaches the fold
        // with them today: only a failing deck rule's or a guideline deck
        // finding's item has such a place, and those fall short, which the
        // first section, that doesn't fold, lists.
        fn fold_base_key(it: &ItemModel) -> [&str; 7] {
            [
                it.item.as_str(),
                it.quantity_label.as_str(),
                it.where_text.as_str(),
                if it.held { "held" } else { "" },
                if it.over && it.accepted_flag {
                    it.accepted_label.as_str()
                } else {
                    ""
                },
                it.places_cap_short.as_str(),
                it.places_variant_short.as_str(),
            ]
        }
        let mut base_counts: HashMap<[&str; 7], usize> = HashMap::new();
        for (_, it) in &placed {
            *base_counts.entry(fold_base_key(it)).or_insert(0) += 1;
        }
        let mut layer_tags = vec![String::new(); placed.len()];
        for (i, (_, it)) in placed.iter().enumerate() {
            if base_counts[&fold_base_key(it)] > 1
                && !it.place_layer.is_empty()
                && it.place_layer != it.item
                && it.place_layer != it.quantity_label
            {
                layer_tags[i] = it.place_layer.clone();
            }
        }
        let mut bucket_order: Vec<[String; 8]> = Vec::new();
        let mut buckets: HashMap<[String; 8], Vec<usize>> = HashMap::new();
        for (i, (_, it)) in placed.iter().enumerate() {
            let bk = fold_base_key(it);
            let key = [
                bk[0].to_owned(),
                bk[1].to_owned(),
                bk[2].to_owned(),
                bk[3].to_owned(),
                bk[4].to_owned(),
                bk[5].to_owned(),
                bk[6].to_owned(),
                layer_tags[i].clone(),
            ];
            let entry = buckets.entry(key.clone()).or_insert_with(|| {
                bucket_order.push(key);
                Vec::new()
            });
            entry.push(i);
        }
        let mut out = Vec::with_capacity(bucket_order.len());
        for key in bucket_order {
            let indices = &buckets[&key];
            if indices.len() == 1 {
                let i = indices[0];
                out.push(LayoutEntryRef {
                    item_index: placed[i].0,
                    layer_tag: layer_tags[i].clone(),
                    place_tag: String::new(),
                    items: Vec::new(),
                    members: Vec::new(),
                    count_text: String::new(),
                    count_tip: String::new(),
                    open_label: String::new(),
                    close_label: String::new(),
                    union_focus: None,
                });
            } else {
                // Group members of this fold by the layout place they light
                // (`FocusKey`), in first-appearance (largest-share) order. A
                // fold opens only to distinct places, never to entries that
                // light the same thing.
                let mut place_order: Vec<FocusKey> = Vec::new();
                let mut place_buckets: HashMap<FocusKey, Vec<usize>> = HashMap::new();
                for &j in indices {
                    let spec = placed[j]
                        .1
                        .focus
                        .as_ref()
                        .expect("placed item carries a focus spec");
                    let fk = focus_key(spec);
                    let group = place_buckets.entry(fk.clone()).or_insert_with(|| {
                        place_order.push(fk);
                        Vec::new()
                    });
                    group.push(j);
                }
                let rep_i = indices[0];
                let count_s = format_count(indices.len() as u64);
                if place_order.len() == 1 {
                    let member_indices: Vec<usize> = indices.iter().map(|&j| placed[j].0).collect();
                    out.push(LayoutEntryRef {
                        item_index: placed[rep_i].0,
                        layer_tag: layer_tags[rep_i].clone(),
                        place_tag: String::new(),
                        items: Vec::new(),
                        members: member_indices,
                        count_text: format!("\u{d7} {count_s}"),
                        count_tip: one_place_count_tip(
                            indices.len(),
                            shares_differ(&placed, indices),
                        ),
                        open_label: String::new(),
                        close_label: String::new(),
                        union_focus: None,
                    });
                } else {
                    let place_reps: Vec<usize> =
                        place_order.iter().map(|fk| place_buckets[fk][0]).collect();
                    let place_tags = disambiguate_bucket_places(&placed, &place_reps);
                    let place_rows: Vec<LayoutFoldMemberRef> = place_order
                        .iter()
                        .zip(place_tags)
                        .map(|(fk, place_tag)| {
                            let group = &place_buckets[fk];
                            let group_rep = group[0];
                            if group.len() == 1 {
                                LayoutFoldMemberRef {
                                    item_index: placed[group_rep].0,
                                    place_tag,
                                    members: Vec::new(),
                                    count_text: String::new(),
                                    count_tip: String::new(),
                                }
                            } else {
                                let g_count_s = format_count(group.len() as u64);
                                LayoutFoldMemberRef {
                                    item_index: placed[group_rep].0,
                                    place_tag,
                                    members: group.iter().map(|&j| placed[j].0).collect(),
                                    count_text: format!("\u{d7} {g_count_s}"),
                                    count_tip: one_place_count_tip(
                                        group.len(),
                                        shares_differ(&placed, group),
                                    ),
                                }
                            }
                        })
                        .collect();
                    let all_places: Vec<Place> = indices
                        .iter()
                        .flat_map(|&j| placed[j].1.raw_places.iter().cloned())
                        .collect();
                    let union_focus = focus_from_places(&all_places);
                    let open_label = if place_rows.len() == indices.len() {
                        format!("show {count_s} entries")
                    } else {
                        format!("show {} places", format_count(place_rows.len() as u64))
                    };
                    out.push(LayoutEntryRef {
                        item_index: placed[rep_i].0,
                        layer_tag: layer_tags[rep_i].clone(),
                        place_tag: String::new(),
                        items: place_rows,
                        members: Vec::new(),
                        count_text: format!("\u{d7} {count_s}"),
                        count_tip: format!("{count_s} entries that read alike"),
                        open_label,
                        close_label: "hide".to_owned(),
                        union_focus,
                    });
                }
            }
        }
        out
    } else {
        // Two-pass per-group disambiguation for shortfalls (no folding):
        // 1. Where entries in the group still share the same visible text
        //    after `item`, `quantity_label`, `where_text`, share, and
        //    acceptance chip, show each entry's place layer beside the name
        //    (when distinct from `item` and `quantity_label`, whole-field).
        // 2. Where entries STILL read identically while their `places`
        //    differ, append a compact place location (falling back to full
        //    formatted places if compact coords still collide).
        fn base_key(it: &ItemModel) -> [&str; 5] {
            [
                it.item.as_str(),
                it.quantity_label.as_str(),
                it.where_text.as_str(),
                if it.held { it.share_text.as_str() } else { "" },
                if it.over && it.accepted_flag {
                    it.accepted_label.as_str()
                } else {
                    ""
                },
            ]
        }
        let mut base_counts: HashMap<[&str; 5], usize> = HashMap::new();
        for (_, it) in &placed {
            *base_counts.entry(base_key(it)).or_insert(0) += 1;
        }
        let mut layer_tags = vec![String::new(); placed.len()];
        for (i, (_, it)) in placed.iter().enumerate() {
            if base_counts[&base_key(it)] > 1
                && !it.place_layer.is_empty()
                && it.place_layer != it.item
                && it.place_layer != it.quantity_label
            {
                layer_tags[i] = it.place_layer.clone();
            }
        }
        let mut ext_buckets: HashMap<[&str; 6], Vec<usize>> = HashMap::new();
        for (i, (_, it)) in placed.iter().enumerate() {
            let bk = base_key(it);
            ext_buckets
                .entry([bk[0], bk[1], bk[2], bk[3], bk[4], layer_tags[i].as_str()])
                .or_default()
                .push(i);
        }
        let mut place_tags = vec![String::new(); placed.len()];
        for indices in ext_buckets.values() {
            let tags = disambiguate_bucket_places(&placed, indices);
            for (&j, tag) in indices.iter().zip(tags) {
                place_tags[j] = tag;
            }
        }
        placed
            .into_iter()
            .enumerate()
            .map(|(i, (item_index, _))| LayoutEntryRef {
                item_index,
                layer_tag: std::mem::take(&mut layer_tags[i]),
                place_tag: std::mem::take(&mut place_tags[i]),
                items: Vec::new(),
                members: Vec::new(),
                count_text: String::new(),
                count_tip: String::new(),
                open_label: String::new(),
                close_label: String::new(),
                union_focus: None,
            })
            .collect()
    };

    let row_count = items.len();
    let has_folds = item_count > row_count;
    let summary_text = if has_folds {
        let rows_word = if row_count == 1 { "row" } else { "rows" };
        format!(
            "{} items in {} {rows_word}",
            format_count(item_count as u64),
            format_count(row_count as u64),
        )
    } else {
        String::new()
    };
    let (more_label, less_label) = if row_count > INITIAL_LAYOUT_GROUP_SHOWN {
        let rows_s = format_count(row_count as u64);
        if has_folds {
            (
                format!("all {rows_s} rows"),
                format!("first {INITIAL_LAYOUT_GROUP_SHOWN} rows"),
            )
        } else {
            (
                format!("all {rows_s}"),
                format!("first {INITIAL_LAYOUT_GROUP_SHOWN}"),
            )
        }
    } else {
        (String::new(), String::new())
    };

    let shortfall_class = if over_unaccepted_count > 0 {
        "bad".to_owned()
    } else if over_count > 0 {
        "warn".to_owned()
    } else {
        String::new()
    };
    LayoutGroupModel {
        part_index,
        row_index,
        item_count,
        over_count,
        over_accepted_count,
        over_unaccepted_count,
        // Populated in `build_layout_tab` once page-wide shortfall counts are
        // known so uniform pages state acceptance once on the top line.
        shortfall_text: String::new(),
        shortfall_class,
        summary_text,
        more_label,
        less_label,
        items,
    }
}

fn build_layout_tab(parts: &[PartModel]) -> (LayoutGroupsModel, Option<UnplacedSummaryModel>) {
    let mut shortfalls: Vec<(LayoutGroupModel, usize)> = Vec::new();
    let mut within = Vec::new();
    let mut unplaced_lines = Vec::new();
    let mut unplaced_total = 0usize;
    let mut total_placed_all = 0usize;
    let mut total_over_all = 0usize;
    let mut total_over_accepted_all = 0usize;
    let mut total_placed_accepted_all = 0usize;

    // Order parts with Rules before Guidelines, and lines within each part in
    // the Lines tab's precomputed attention order.
    let ordered_parts = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.basis == "rule")
        .chain(parts.iter().enumerate().filter(|(_, p)| p.basis != "rule"));

    for (part_index, part) in ordered_parts {
        for &row_index in &part.attention_order {
            let Some(row) = part.rows.get(row_index) else {
                continue;
            };
            if row.folded {
                continue;
            }
            let mut placed_over: Vec<(usize, &ItemModel)> = Vec::new();
            let mut placed_within: Vec<(usize, &ItemModel)> = Vec::new();
            let mut unplaced_over = 0usize;
            for (idx, it) in row.items.iter().enumerate() {
                if it.focus.is_some() {
                    if it.over {
                        placed_over.push((idx, it));
                    } else {
                        placed_within.push((idx, it));
                    }
                } else if it.over {
                    unplaced_over += 1;
                }
            }
            if unplaced_over > 0 {
                unplaced_total += unplaced_over;
                unplaced_lines.push(UnplacedLineModel {
                    part_index,
                    row_index,
                    count: unplaced_over,
                });
            }
            let total_placed = placed_over.len() + placed_within.len();
            let line_placed_accepted = placed_over
                .iter()
                .chain(placed_within.iter())
                .filter(|(_, it)| it.accepted_flag)
                .count();
            total_placed_all += total_placed;
            total_placed_accepted_all += line_placed_accepted;
            if !placed_over.is_empty() {
                let grp = build_layout_group(part_index, row_index, placed_over, false);
                total_over_all += grp.over_count;
                total_over_accepted_all += grp.over_accepted_count;
                shortfalls.push((grp, total_placed));
            }
            if !placed_within.is_empty() {
                within.push(build_layout_group(
                    part_index,
                    row_index,
                    placed_within,
                    true,
                ));
            }
        }
    }

    let shortfalls: Vec<LayoutGroupModel> = shortfalls
        .into_iter()
        .map(|(mut grp, group_total_placed)| {
            grp.shortfall_text = format_layout_group_shortfalls(
                grp.over_count,
                grp.over_accepted_count,
                group_total_placed,
                total_over_all,
                total_over_accepted_all,
                total_placed_accepted_all,
            );
            grp
        })
        .collect();

    let items_label = if total_placed_all == 1 {
        "1 item".to_owned()
    } else {
        format!("{} items", format_count(total_placed_all as u64))
    };
    let short_label = format_shortfalls(
        total_over_all,
        total_over_accepted_all,
        total_placed_accepted_all,
        None,
    );
    let count_text = if short_label.is_empty() {
        items_label
    } else {
        format!("{items_label} \u{b7} {short_label}")
    };
    let within_total: usize = within.iter().map(|g| g.item_count).sum();
    let within_count_text = if within_total > 0 {
        format_count(within_total as u64)
    } else {
        String::new()
    };

    let unplaced = if unplaced_total > 0 {
        let base = if unplaced_total == 1 {
            "1 finding has no place in the data".to_owned()
        } else {
            format!(
                "{} findings have no place in the data",
                format_count(unplaced_total as u64),
            )
        };
        let heading = if shortfalls.is_empty() && !within.is_empty() {
            format!("No placed item falls short; {base}")
        } else {
            base
        };
        Some(UnplacedSummaryModel {
            total: unplaced_total,
            heading,
            lines: unplaced_lines,
        })
    } else {
        None
    };

    (
        LayoutGroupsModel {
            count_text,
            within_count_text,
            shortfalls,
            within,
        },
        unplaced,
    )
}

fn strip_limits() -> StripLimits {
    StripLimits {
        low: None,
        high: Some(STRIP_LIMIT_HIGH),
    }
}

fn build_legend_strips() -> Vec<LegendStripModel> {
    let make_dot = |value: f64, failing: bool, worst: bool| StripDot {
        id: None,
        value: Some(value),
        beyond: None,
        failing,
        worst,
        tip: None,
    };
    let make_strip = |marks: Vec<StripMark>, dots: Vec<StripDot>| StripDescription {
        mode: "scale",
        tip: None,
        domain: STRIP_DOMAIN,
        limits: strip_limits(),
        marks,
        dots,
    };
    vec![
        LegendStripModel {
            id: "limit".to_owned(),
            label: "Limit (1)".to_owned(),
            description: "the check's figure at 1; the hatched band to the right is past it."
                .to_owned(),
            strip: make_strip(Vec::new(), Vec::new()),
        },
        LegendStripModel {
            id: "bound".to_owned(),
            label: "Accepted bound".to_owned(),
            description: "how far past its figure the block accepts an item.".to_owned(),
            strip: make_strip(
                vec![StripMark {
                    at: 1.35,
                    tip: None,
                }],
                Vec::new(),
            ),
        },
        LegendStripModel {
            id: "item".to_owned(),
            label: "Item".to_owned(),
            description: "one held item on the shared 0 to 1.5 scale (past 1 when accepted, held to the block's own figure, or within tolerance); click a dot to inspect it."
                .to_owned(),
            strip: make_strip(Vec::new(), vec![make_dot(0.45, false, false)]),
        },
        LegendStripModel {
            id: "worst".to_owned(),
            label: "Worst item".to_owned(),
            description: "the line's worst share (largest shortfall, else largest share), emphasized on top of the other dots."
                .to_owned(),
            strip: make_strip(
                Vec::new(),
                vec![
                    make_dot(0.25, false, false),
                    make_dot(0.72, false, true),
                ],
            ),
        },
        LegendStripModel {
            id: "failing".to_owned(),
            label: "Falls short".to_owned(),
            description: "falls short of the figure and nothing accepts it.".to_owned(),
            strip: make_strip(Vec::new(), vec![make_dot(1.28, true, true)]),
        },
        LegendStripModel {
            id: "beyond".to_owned(),
            label: "Beyond 1.5".to_owned(),
            description: "items past 1.5 (or at \u{221e}) draw past the // break as arrowheads with their count."
                .to_owned(),
            strip: make_strip(
                Vec::new(),
                vec![
                    make_dot(2.0, false, false),
                    make_dot(3.0, false, true),
                ],
            ),
        },
    ]
}

fn basis_info(basis: Basis) -> Result<(&'static str, &'static str), String> {
    match basis {
        Basis::RULE => Ok(("rule", "Rules")),
        Basis::GUIDELINE => Ok(("guideline", "Guidelines")),
        Basis::BASIS_UNSPECIFIED => Err("a part with unspecified basis".into()),
    }
}

/// Returns whether a line is a quiet OK guideline-deck output eligible for
/// folding into "The guideline deck's other outputs". Identified strictly by
/// proto fields (`CheckedBy.deck_guideline`, `Rating::OK`, no items, no
/// resting clauses or estimate flags, and only `Note` sentences).
fn is_foldable_deck_line(line: &Line) -> bool {
    let has_deck_guideline = line
        .checked_by
        .as_option()
        .is_some_and(|cb| !cb.deck_guideline.is_empty());
    if !has_deck_guideline {
        return false;
    }
    if line.rating.as_known() != Some(Rating::OK) {
        return false;
    }
    if !line.items.is_empty()
        || !line.rests_on.is_empty()
        || line.against_estimate
        || line.rests_on_figure
        || line.own_transients
        || !line.joined
    {
        return false;
    }
    line.sentences
        .iter()
        .all(|s| matches!(s.of, Some(sentence::Of::Note(_))))
}

/// Largest `Item.ratio` among items with `held == true` and `!ratio.is_nan()`.
/// Positive infinity sorts first. Returns `None` when no such item exists.
/// Used for attention-first ordering, which ranks by all held items regardless
/// of `over`.
#[must_use]
pub fn max_held_ratio(line: &Line) -> Option<f64> {
    let mut best: Option<f64> = None;
    for item in &line.items {
        if !item.held || item.ratio.is_nan() {
            continue;
        }
        let ratio = normalize_zero(item.ratio);
        best = Some(match best {
            Some(current) if ratio.total_cmp(&current) == Ordering::Greater => ratio,
            Some(current) => current,
            None => ratio,
        });
    }
    best
}

fn normalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

struct SortKey {
    rank: u8,
    max_share: Option<f64>,
    table_index: usize,
}

fn build_purposes(purposes: &[Purpose]) -> Vec<PurposeModel> {
    purposes
        .iter()
        .map(|p| {
            let label = if p.package_reading {
                format!("for {} (DRC package's reading)", p.words)
            } else {
                format!("for {}", p.words)
            };
            PurposeModel {
                words: p.words.clone(),
                package_reading: p.package_reading,
                label,
            }
        })
        .collect()
}

fn build_part(
    part: &Part,
    left_out_ok: &mut Vec<LeftOutOkModel>,
    has_layout: bool,
) -> Result<PartModel, String> {
    let basis_enum = part
        .basis
        .as_known()
        .ok_or_else(|| "a part with unknown basis".to_owned())?;
    let (basis, title) = basis_info(basis_enum)?;

    let foldable_indices: Vec<usize> = part
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| is_foldable_deck_line(line))
        .map(|(idx, _)| idx)
        .collect();
    let fold_deck = foldable_indices.len() >= 2;
    let first_fold_idx = foldable_indices.first().copied();

    let mut rows = Vec::new();
    let mut sort_keys = Vec::new();
    let mut seen_ids = HashSet::new();

    for (line_idx, line) in part.lines.iter().enumerate() {
        if fold_deck && is_foldable_deck_line(line) {
            if Some(line_idx) == first_fold_idx {
                let deck_lines: Vec<FoldedDeckLine> = foldable_indices
                    .iter()
                    .enumerate()
                    .map(|(di, &idx)| {
                        let member = &part.lines[idx];
                        let code = member
                            .checked_by
                            .as_option()
                            .map_or_else(String::new, |cb| cb.deck_guideline.clone());
                        let notes = member
                            .sentences
                            .iter()
                            .filter(|s| !s.words.is_empty())
                            .map(|s| RichText::parse(&s.words))
                            .collect();
                        FoldedDeckLine {
                            key: format!("{di}:{code}"),
                            check: member.check.clone(),
                            deck_guideline: code,
                            by: RichText::parse(&member.by),
                            notes,
                            result_rich: RichText::parse(&member.result),
                        }
                    })
                    .collect();
                let count = deck_lines.len();
                let codes: Vec<&str> = deck_lines
                    .iter()
                    .map(|d| d.deck_guideline.as_str())
                    .collect();
                let summary_str = format!("{count} with no findings: {}", codes.join(", "));
                let row_id = unique_id(format!("{basis}:__deck"), &mut seen_ids);
                let table_index = rows.len();
                rows.push(RowModel {
                    id: row_id,
                    folded: true,
                    check: "The guideline deck's other outputs".to_owned(),
                    basis: basis.to_owned(),
                    rating: format!("{count} OK"),
                    rating_class: "ok".to_owned(),
                    rate_class: "rate ok".to_owned(),
                    subset_clause: RichText::default(),
                    estimate_mark: false,
                    estimate_title: String::new(),
                    held_to: String::new(),
                    share: None,
                    summary_over_text: String::new(),
                    summary_over_count: 0,
                    summary_unaccepted_count: 0,
                    summary_plain: summary_str.clone(),
                    summary_words: RichText::plain_only(summary_str),
                    worst: None,
                    resting: String::new(),
                    resting_rich: RichText::default(),
                    result_rich: RichText::default(),
                    resting_inline: RichText::default(),
                    rests_on: Vec::new(),
                    unjoined_result: RichText::default(),
                    failures: Vec::new(),
                    unfinishing: Vec::new(),
                    notes: Vec::new(),
                    acceptances: Vec::new(),
                    left_out: Vec::new(),
                    items: Vec::new(),
                    has_held_items: false,
                    items_heading: String::new(),
                    by: RichText::default(),
                    checked_by: None,
                    deck_lines,
                });
                // Folded row sorts in attention order by the stated rule like
                // any other OK line with no held item.
                sort_keys.push(SortKey {
                    rank: rating_rank(Rating::OK),
                    max_share: None,
                    table_index,
                });
            }
            continue;
        }

        let rating = line
            .rating
            .as_known()
            .ok_or_else(|| format!("{}'s rating is unknown", line.check))?;
        let base_id = if line.part.is_empty() {
            format!("{basis}:{}", line.key)
        } else {
            format!("{basis}:{}:{}", line.key, line.part)
        };
        let row_id = unique_id(base_id, &mut seen_ids);
        let row = build_row(line, basis, rating, row_id.clone(), has_layout)?;

        if rating == Rating::OK && !row.left_out.is_empty() {
            left_out_ok.push(LeftOutOkModel {
                check: row.check.clone(),
                row_id: row.id.clone(),
                entries: row.left_out.clone(),
            });
        }

        let table_index = rows.len();
        rows.push(row);
        sort_keys.push(SortKey {
            rank: rating_rank(rating),
            max_share: max_held_ratio(line),
            table_index,
        });
    }

    let table_order: Vec<usize> = (0..rows.len()).collect();
    let mut attention_order: Vec<usize> = (0..rows.len()).collect();
    attention_order.sort_by(|&a, &b| {
        let ka = &sort_keys[a];
        let kb = &sort_keys[b];
        ka.rank
            .cmp(&kb.rank)
            .then_with(|| compare_optional_share_desc(ka.max_share, kb.max_share))
            .then_with(|| ka.table_index.cmp(&kb.table_index))
    });

    Ok(PartModel {
        basis: basis.to_owned(),
        title: title.to_owned(),
        summary: part.summary.clone(),
        rows,
        table_order,
        attention_order,
    })
}

fn compare_optional_share_desc(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(sa), Some(sb)) => sb.total_cmp(&sa),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn unique_id(base: String, seen: &mut HashSet<String>) -> String {
    if seen.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}#{n}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// Formats the count lead of a shortfall phrase without an acceptance
/// qualifier (`"1 falls short"`, `"1 of 64 falls short"`, `"3 fall short"`,
/// `"3 of 12 fall short"`).
fn format_shortfall_lead(over_count: usize, of_total: Option<usize>) -> String {
    match (over_count, of_total) {
        (0, _) => String::new(),
        (1, Some(total)) => format!("1 of {} falls short", format_count(total as u64)),
        (1, None) => "1 falls short".to_owned(),
        (n, Some(total)) => format!(
            "{} of {} fall short",
            format_count(n as u64),
            format_count(total as u64),
        ),
        (n, None) => format!("{} fall short", format_count(n as u64)),
    }
}

fn format_shortfalls(
    over_count: usize,
    over_accepted_count: usize,
    accepted_count: usize,
    of_total: Option<usize>,
) -> String {
    if over_count == 0 {
        return String::new();
    }
    let lead = format_shortfall_lead(over_count, of_total);
    match over_count {
        1 => {
            if over_accepted_count >= 1 {
                format!("{lead} (accepted)")
            } else if accepted_count == 0 {
                lead
            } else {
                format!("{lead} (not accepted)")
            }
        }
        n => {
            if over_accepted_count >= n {
                format!("{lead} (all accepted)")
            } else if over_accepted_count == 0 {
                if accepted_count == 0 {
                    lead
                } else {
                    format!("{lead} (none accepted)")
                }
            } else {
                format!(
                    "{lead} ({} accepted)",
                    format_count(over_accepted_count as u64)
                )
            }
        }
    }
}

/// Formats one shortfall group's header on the "On the layout" tab, stating
/// acceptance only where the page's placed shortfalls are mixed
/// (`0 < page_over_accepted < page_over`), purely by counts:
///
/// - Uniform all-accepted page (`page_over_accepted == page_over`): the top
///   line already says `(accepted)` or `(all accepted)` for every shortfall
///   in the list, so each group header omits the qualifier (`"1 of 64 falls
///   short"`, `"2 of 2 fall short"`) while keeping its `"warn"` tone.
/// - Uniform none-accepted page (`page_over_accepted == 0`): the top line
///   already states that no shortfall is accepted (bare when no placed item
///   is accepted, or `(not accepted)` / `(none accepted)` when an accepted
///   non-shortfall item exists in "The rest"), so each group header omits the
///   qualifier while keeping its `"bad"` tone.
/// - Mixed page (`0 < page_over_accepted < page_over`): the top line says
///   `(K accepted)` and groups differ from the page as a whole, so every
///   group header states its own acceptance via [`format_shortfalls`] using
///   `page_placed_accepted` (`> 0`): `(accepted)` / `(all accepted)` when all
///   of the group's shortfalls are accepted (`"warn"`), `(A accepted)` when
///   some are (`"bad"`), and `(not accepted)` / `(none accepted)` when none
///   are (`"bad"`). Thus a bare header always means "same acceptance status
///   as the top line", and no header ever says less than is true.
fn format_layout_group_shortfalls(
    group_over: usize,
    group_over_accepted: usize,
    group_total_placed: usize,
    page_over: usize,
    page_over_accepted: usize,
    page_placed_accepted: usize,
) -> String {
    if group_over == 0 {
        return String::new();
    }
    let page_mixed = page_over_accepted > 0 && page_over_accepted < page_over;
    if page_mixed {
        format_shortfalls(
            group_over,
            group_over_accepted,
            page_placed_accepted,
            Some(group_total_placed),
        )
    } else {
        format_shortfall_lead(group_over, Some(group_total_placed))
    }
}

fn build_row(
    line: &Line,
    basis: &str,
    rating: Rating,
    id: String,
    has_layout: bool,
) -> Result<RowModel, String> {
    let rating_label = rating_words(rating)?.to_owned();
    let rate_mod = rating_class(rating);
    let estimate_mark = line.against_estimate || line.rests_on_figure || line.own_transients;
    let estimate_title = if estimate_mark {
        let mut kind_notes: Vec<&'static str> = Vec::new();
        if line.against_estimate {
            kind_notes.push(
                "a figure that the PDK doesn't publish, which the PDK package's author chose",
            );
        }
        if line.own_transients {
            kind_notes.push("the block's own figure for transients");
        }
        if kind_notes.is_empty() && line.rests_on_figure {
            kind_notes.push("a figure that the PDK doesn't publish");
        }
        let joined_notes = kind_notes.join("; ");
        if line.resting.is_empty() {
            joined_notes
        } else if joined_notes.is_empty() {
            line.resting.clone()
        } else {
            format!("{}: {joined_notes}", line.resting)
        }
    } else {
        String::new()
    };

    let findings = collect_findings(&line.items);
    let finding_count = findings.len();
    let over_count = findings.iter().filter(|(_, i, _)| i.over).count();
    let over_accepted_count = findings
        .iter()
        .filter(|(_, i, _)| i.over && is_item_accepted(i))
        .count();
    let over_unaccepted_count = over_count.saturating_sub(over_accepted_count);

    let mut held_to = String::new();
    let mut saw_worst = false;
    let mut within_items: HashSet<&str> = HashSet::new();
    let mut failures: Vec<RichText> = Vec::new();
    let mut unfinishing: Vec<RichText> = Vec::new();
    let mut notes: Vec<RichText> = Vec::new();
    let mut acceptances: Vec<AcceptanceModel> = Vec::new();
    let mut left_out: Vec<LeftOutModel> = Vec::new();

    for sentence in &line.sentences {
        match &sentence.of {
            Some(sentence::Of::Failure(f)) => {
                if f.problems.is_empty() && !sentence.words.is_empty() {
                    failures.push(RichText::parse(&sentence.words));
                } else {
                    failures.extend(f.problems.iter().map(|p| RichText::parse(p)));
                }
            }
            Some(sentence::Of::Worst(w)) => {
                for name in &w.within {
                    within_items.insert(name.as_str());
                }
                if !saw_worst {
                    saw_worst = true;
                    if !w.figure_words.is_empty() {
                        let op = if w.least { "\u{2265}" } else { "\u{2264}" };
                        held_to = format!("{op} {}", w.figure_words);
                    }
                    // Where items above the figure meet it within analysis
                    // tolerance (`Worst.within`), preserve that sentence in
                    // detail notes so the reader sees why the row is OK.
                    if !w.within.is_empty() && !sentence.words.is_empty() {
                        notes.push(RichText::parse(&sentence.words));
                    }
                } else if !sentence.words.is_empty() {
                    notes.push(RichText::parse(&sentence.words));
                }
            }
            Some(sentence::Of::Acceptance(a)) => {
                acceptances.push(build_acceptance(&sentence.words, a));
            }
            Some(sentence::Of::Unfinishing(_)) => {
                if !sentence.words.is_empty() {
                    unfinishing.push(RichText::parse(&sentence.words));
                }
            }
            Some(sentence::Of::LeftOut(lo)) => {
                left_out.push(build_left_out(&sentence.words, lo));
            }
            Some(sentence::Of::Estimate(_) | sentence::Of::Note(_)) | None => {
                if !sentence.words.is_empty() {
                    notes.push(RichText::parse(&sentence.words));
                }
            }
            Some(sentence::Of::Inherited(inh)) => {
                notes.push(RichText::parse(&display_inherited(inh)));
            }
        }
    }

    let mut items = build_items(line, &findings, has_layout);
    let held_count = findings.iter().filter(|(_, i, _)| i.held).count();
    let accepted_count = findings
        .iter()
        .filter(|(_, i, _)| is_item_accepted(i))
        .count();
    let has_held_items = held_count > 0;

    // Find the line's worst held item following the markdown table's rule
    // (`signoff_table::worst::worst`: largest share among `over` held items
    // when any held item falls short, else largest share among all held items),
    // and populate each held item's single-dot strip on the shared `[0, 1.5]`
    // domain.
    let worst_item_idx = find_worst_held_index(&items);
    populate_item_strips(&mut items, worst_item_idx);

    // The Worst column, marked `.w` dot, and Share summary all use this same
    // table-matching worst item (while attention order keeps all-held max).
    let worst = build_worst_from_items(&items, worst_item_idx, &line.sentences);

    let share = if held_count > 0 {
        let (max_finite, infinite, max_share_text) = worst_item_idx
            .and_then(|idx| items.get(idx))
            .map_or((None, false, String::new()), |it| {
                (it.share, it.infinite, it.share_text.clone())
            });
        let items_text = if held_count == finding_count {
            if held_count == 1 {
                "1 item".to_owned()
            } else {
                format!("{held_count} items")
            }
        } else {
            format!("{held_count} held of {finding_count}")
        };
        let over_text = format_shortfalls(over_count, over_accepted_count, accepted_count, None);
        let past_one_text = build_past_one_caption(&items, &within_items);
        let caption_text = match (over_text.is_empty(), past_one_text.is_empty()) {
            (true, true) => String::new(),
            (false, true) => over_text.clone(),
            (true, false) => past_one_text.clone(),
            (false, false) => format!("{over_text} \u{b7} {past_one_text}"),
        };
        let caption_class = if over_unaccepted_count > 0 {
            "bad".to_owned()
        } else if over_count > 0 {
            "warn".to_owned()
        } else if !past_one_text.is_empty() {
            "dim".to_owned()
        } else {
            String::new()
        };
        let strip_tip = if caption_text.is_empty() {
            if max_share_text.is_empty() {
                items_text.clone()
            } else {
                format!("worst {max_share_text} \u{b7} {items_text}")
            }
        } else if max_share_text.is_empty() {
            format!("{caption_text} \u{b7} {items_text}")
        } else {
            format!("{caption_text} \u{b7} worst {max_share_text} \u{b7} {items_text}")
        };
        let strip = build_row_strip(&items, worst_item_idx, strip_tip);
        Some(ShareSummary {
            max_share: max_finite,
            infinite,
            max_share_text,
            held_count,
            items_text,
            over_count,
            over_accepted_count,
            over_unaccepted_count,
            over_text,
            past_one_text,
            caption_text,
            caption_class,
            accepted_count,
            item_count: finding_count,
            strip,
        })
    } else {
        None
    };

    let (
        summary_over_text,
        summary_over_count,
        summary_unaccepted_count,
        summary_words,
        summary_plain,
    ) = if share.is_some() {
        (String::new(), 0, 0, RichText::default(), String::new())
    } else {
        let over_text = format_shortfalls(over_count, over_accepted_count, accepted_count, None);
        let words = build_non_held_summary(line);
        let plain = if over_text.is_empty() {
            words.plain()
        } else if words.is_empty() {
            over_text.clone()
        } else {
            format!("{over_text} \u{b7} {}", words.plain())
        };
        (over_text, over_count, over_unaccepted_count, words, plain)
    };

    let rests_on: Vec<RestingModel> = line.rests_on.iter().map(build_resting).collect();
    let subset_clause = {
        let clauses: Vec<&str> = line
            .rests_on
            .iter()
            .filter(|r| r.kind.as_known() == Some(resting::Kind::POSTLAYOUT_SUBSET))
            .map(|r| r.words.as_str())
            .filter(|w| !w.is_empty())
            .collect();
        if clauses.is_empty() {
            RichText::default()
        } else {
            RichText::parse(&clauses.join("; "))
        }
    };
    let resting_inline = if !line.resting.is_empty() && rests_on.len() <= 1 {
        RichText::parse(&format!(", {}", line.resting))
    } else {
        RichText::default()
    };
    let unjoined_result = if line.joined {
        RichText::default()
    } else {
        RichText::parse(&line.result)
    };
    let by_is_empty = line.by.is_empty();
    let checked_by = line
        .checked_by
        .as_option()
        .map(|cb| build_checked_by(cb, by_is_empty));
    let items_heading = if items.is_empty() {
        String::new()
    } else if held_count > 0 && held_count < items.len() {
        format!("Items ({}; {held_count} held)", items.len())
    } else {
        format!("Items ({})", items.len())
    };

    Ok(RowModel {
        id,
        folded: false,
        check: line.check.clone(),
        basis: basis.to_owned(),
        rating: rating_label,
        rating_class: rate_mod.to_owned(),
        rate_class: format!("rate {rate_mod}"),
        subset_clause,
        estimate_mark,
        estimate_title,
        held_to,
        share,
        summary_over_text,
        summary_over_count,
        summary_unaccepted_count,
        summary_words,
        summary_plain,
        worst,
        resting: line.resting.clone(),
        resting_rich: RichText::parse(&line.resting),
        result_rich: RichText::parse(&line.result),
        resting_inline,
        rests_on,
        unjoined_result,
        failures,
        unfinishing,
        notes,
        acceptances,
        left_out,
        items,
        has_held_items,
        items_heading,
        by: RichText::parse(&line.by),
        checked_by,
        deck_lines: Vec::new(),
    })
}

/// Finds the index in `items` of the line's worst held item, following the
/// markdown table's rule (`signoff_table::worst::worst`): when any held item
/// falls short (`over == true`), the worst is the largest share among held
/// items that fall short; otherwise the largest share among all held items.
/// Ties break toward unaccepted failing items, then earliest index.
fn find_worst_held_index(items: &[ItemModel]) -> Option<usize> {
    let any_over = items.iter().any(|it| it.raw_ratio.is_some() && it.over);
    let mut best: Option<(usize, f64, bool)> = None;
    for (idx, it) in items.iter().enumerate() {
        let Some(r) = it.raw_ratio else {
            continue;
        };
        if any_over && !it.over {
            continue;
        }
        let failing = it.over && !it.accepted_flag;
        let better = match best {
            None => true,
            Some((_, br, bf)) => match r.total_cmp(&br) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => failing && !bf,
            },
        };
        if better {
            best = Some((idx, r, failing));
        }
    }
    best.map(|(idx, _, _)| idx)
}

fn dot_tip(it: &ItemModel) -> String {
    if it.item.is_empty() {
        it.share_text.clone()
    } else if it.share_text.is_empty() {
        it.item.clone()
    } else {
        format!("{} \u{b7} {}", it.item, it.share_text)
    }
}

fn dot_placement(raw_ratio: f64) -> (Option<f64>, Option<&'static str>) {
    if raw_ratio.is_infinite() {
        (
            None,
            Some(if raw_ratio.is_sign_negative() {
                "low"
            } else {
                "high"
            }),
        )
    } else {
        (Some(raw_ratio), None)
    }
}

const MAX_MARK_TIP_ITEMS: usize = 4;

fn bound_kind(bound: Option<Bound>) -> &'static str {
    match bound {
        Some(Bound::RATIO) => "ratio",
        Some(Bound::COUNT) => "count",
        Some(Bound::UNREAD) => "unread",
        Some(Bound::BOUND_UNSPECIFIED) | None => "",
    }
}

fn ratio_bound(it: &ItemModel) -> Option<f64> {
    (it.bound == "ratio").then_some(it.at_most).flatten()
}

/// Formats a strip mark's hover tooltip from the distinct item names and
/// stated bound words sharing one `Bound::RATIO` `at_most` position.
/// Uses the items' own `bound_words` verbatim and composes none when
/// absent.
fn format_mark_tip(names: &[&str], words: &[&str]) -> Option<String> {
    let listed = if names.is_empty() {
        String::new()
    } else {
        let count = names.len();
        let shown = &names[..count.min(MAX_MARK_TIP_ITEMS)];
        let rest = count.saturating_sub(shown.len());
        if rest > 0 {
            format!("{}, and {rest} more", shown.join(", "))
        } else {
            shown.join(", ")
        }
    };
    let bound_text = words.join("; ");
    match (listed.is_empty(), bound_text.is_empty()) {
        (true, true) => None,
        (false, true) => Some(listed),
        (true, false) => Some(bound_text),
        (false, false) => Some(format!("{listed}: {bound_text}")),
    }
}

fn item_strip_mark(it: &ItemModel) -> Option<StripMark> {
    let at = ratio_bound(it)?;
    let names: Vec<&str> = (!it.item.is_empty())
        .then_some(it.item.as_str())
        .into_iter()
        .collect();
    let words: Vec<&str> = (!it.bound_words.is_empty())
        .then_some(it.bound_words.as_str())
        .into_iter()
        .collect();
    Some(StripMark {
        at,
        tip: format_mark_tip(&names, &words),
    })
}

/// Builds one strip mark per distinct finite `at_most` among `items` whose
/// `bound` is `Bound::RATIO`, unconverted (also on a line whose figure is a
/// least), sorted ascending by position. Marks outside the page's `[0, 1.5]`
/// domain are kept in the description for the strip widget to omit cleanly.
fn build_row_marks(items: &[ItemModel]) -> Vec<StripMark> {
    let mut groups: Vec<(f64, Vec<&str>, Vec<&str>)> = Vec::new();
    let mut by_bits: HashMap<u64, usize> = HashMap::new();
    for it in items {
        let Some(at) = ratio_bound(it) else {
            continue;
        };
        let bits = at.to_bits();
        let idx = match by_bits.get(&bits).copied() {
            Some(idx) => idx,
            None => {
                let idx = groups.len();
                by_bits.insert(bits, idx);
                groups.push((at, Vec::new(), Vec::new()));
                idx
            }
        };
        let (_, names, words) = &mut groups[idx];
        if !it.item.is_empty() && !names.contains(&it.item.as_str()) {
            names.push(it.item.as_str());
        }
        if !it.bound_words.is_empty() && !words.contains(&it.bound_words.as_str()) {
            words.push(it.bound_words.as_str());
        }
    }
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    groups
        .into_iter()
        .map(|(at, names, words)| StripMark {
            at,
            tip: format_mark_tip(&names, &words),
        })
        .collect()
}

/// Populates each held item's single-dot strip on the page-wide `[0, 1.5]`
/// domain and limit `1.0`, marking its own `Bound::RATIO` bound when present.
fn populate_item_strips(items: &mut [ItemModel], worst_idx: Option<usize>) {
    for (idx, it) in items.iter_mut().enumerate() {
        let Some(r) = it.raw_ratio else {
            continue;
        };
        let (value, beyond) = dot_placement(r);
        let tip = dot_tip(it);
        let dot = StripDot {
            id: None,
            value,
            beyond,
            failing: it.over && !it.accepted_flag,
            worst: worst_idx == Some(idx),
            tip: Some(tip.clone()),
        };
        let marks = item_strip_mark(it).into_iter().collect();
        it.strip = Some(StripDescription {
            mode: "scale",
            tip: Some(tip),
            domain: STRIP_DOMAIN,
            limits: strip_limits(),
            marks,
            dots: vec![dot],
        });
    }
}

/// Builds the line-level strip description for `items` in visual stacking
/// order: items that do not fall short first, then items that fall short
/// (accepted before unaccepted failing), and the line's worst item last, with
/// one mark per distinct `Bound::RATIO` `at_most`.
fn build_row_strip(items: &[ItemModel], worst_idx: Option<usize>, tip: String) -> StripDescription {
    let mut entries: Vec<(usize, &ItemModel, f64)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, it)| it.raw_ratio.map(|r| (idx, it, r)))
        .collect();
    entries.sort_by(|&(ia, a, ra), &(ib, b, rb)| {
        let wa = worst_idx == Some(ia);
        let wb = worst_idx == Some(ib);
        let fa = a.over && !a.accepted_flag;
        let fb = b.over && !b.accepted_flag;
        wa.cmp(&wb)
            .then_with(|| a.over.cmp(&b.over))
            .then_with(|| fa.cmp(&fb))
            .then_with(|| ra.total_cmp(&rb))
            .then_with(|| ia.cmp(&ib))
    });
    let dots = entries
        .into_iter()
        .map(|(idx, it, r)| {
            let (value, beyond) = dot_placement(r);
            StripDot {
                id: Some(idx),
                value,
                beyond,
                failing: it.over && !it.accepted_flag,
                worst: worst_idx == Some(idx),
                tip: Some(dot_tip(it)),
            }
        })
        .collect();
    StripDescription {
        mode: "scale",
        tip: Some(tip),
        domain: STRIP_DOMAIN,
        limits: strip_limits(),
        marks: build_row_marks(items),
        dots,
    }
}

/// Explains held items placed past 1 in the hatched band that do not fall short
/// (`ratio > 1.0 && !over`), purely from item and line structure: grouped by
/// `Item.accepted_by` where present (via [`display_statement`]), captioned
/// `"within tolerance"` ONLY for items named in `Worst.within`, and plainly
/// `"N past 1"` for any other unaccepted `!over` item past 1.
fn build_past_one_caption(items: &[ItemModel], within_items: &HashSet<&str>) -> String {
    let mut by_statement: Vec<(&str, usize)> = Vec::new();
    let mut within_count = 0usize;
    let mut unexplained_count = 0usize;
    for it in items {
        let past_one = it.raw_ratio.is_some_and(|r| r > STRIP_LIMIT_HIGH);
        if !past_one || it.over {
            continue;
        }
        if !it.accepted_by.is_empty() {
            if let Some((_, count)) = by_statement
                .iter_mut()
                .find(|(st, _)| *st == it.accepted_by.as_str())
            {
                *count += 1;
            } else {
                by_statement.push((it.accepted_by.as_str(), 1));
            }
        } else if within_items.contains(it.item.as_str()) {
            within_count += 1;
        } else {
            unexplained_count += 1;
        }
    }
    let mut parts = Vec::new();
    for (st, count) in by_statement {
        parts.push(format!("{count} past 1 ({})", display_statement(st)));
    }
    if within_count > 0 {
        parts.push(format!("{within_count} past 1 (within tolerance)"));
    }
    if unexplained_count > 0 {
        parts.push(format!("{unexplained_count} past 1"));
    }
    parts.join(" \u{b7} ")
}

/// Builds the Worst column from the line's worst held item
/// ([`find_worst_held_index`]) and, when the line carries a `Worst` sentence
/// whose `Worst.items` names that item, takes `"+N"` and its hover tooltip from
/// that sentence (`Worst.items` minus the shown item, quoting
/// `Worst.ratio_words`). Lines with no `Worst` sentence, or whose `Worst.items`
/// does not include the shown item, show the single worst item and no `"+N"`.
fn build_worst_from_items(
    items: &[ItemModel],
    worst_item_idx: Option<usize>,
    sentences: &[signoff_table_rust_proto::ledare::signoff::table::Sentence],
) -> Option<WorstModel> {
    let first = worst_item_idx.and_then(|idx| items.get(idx))?;
    if !first.held || first.share_text.is_empty() {
        return None;
    }
    let ratio_words = first.share_text.clone();
    let first_item = first.item.clone();
    let matching_worst = (!first_item.is_empty())
        .then(|| {
            sentences.iter().find_map(|s| match &s.of {
                Some(sentence::Of::Worst(w)) if w.items.iter().any(|n| n == &first_item) => {
                    Some(w.as_ref())
                }
                _ => None,
            })
        })
        .flatten();

    let mut names = Vec::new();
    let mut seen = HashSet::new();
    if !first_item.is_empty() && seen.insert(first_item.as_str()) {
        names.push(first_item.clone());
    }
    let mut other_items: Vec<&str> = Vec::new();
    if let Some(w) = matching_worst {
        for name in &w.items {
            if !name.is_empty() && seen.insert(name.as_str()) {
                names.push(name.clone());
                other_items.push(name.as_str());
            }
        }
    }
    let more_count = other_items.len();
    let more_text = if more_count > 0 {
        format!("+{more_count}")
    } else {
        String::new()
    };
    let more_tip = match matching_worst {
        Some(w) if more_count > 0 => build_worst_more_tip(w, &other_items),
        _ => String::new(),
    };
    Some(WorstModel {
        ratio_words,
        first_item,
        more_count,
        more_text,
        more_tip,
        items: names,
    })
}

/// Formats the hover tooltip for `"+N"` in the Worst column in the markdown
/// table's own terms: the count of other items named by `Worst.items`, the
/// table's worst ratio (`Worst.ratio_words` verbatim), and up to five named
/// items with any remainder counted.
fn build_worst_more_tip(
    w: &signoff_table_rust_proto::ledare::signoff::table::Worst,
    other_items: &[&str],
) -> String {
    const MAX_TIP_ITEMS: usize = 5;
    let count = other_items.len();
    if count == 0 {
        return String::new();
    }
    let shown = &other_items[..count.min(MAX_TIP_ITEMS)];
    let rest = count.saturating_sub(shown.len());
    let listed = if rest > 0 {
        format!("{}, and {rest} more", shown.join(", "))
    } else {
        shown.join(", ")
    };
    let noun = if count == 1 {
        "other item"
    } else {
        "other items"
    };
    if w.ratio_words.is_empty() {
        format!("{count} {noun} in table worst: {listed}")
    } else {
        format!("{count} {noun} at table worst {}: {listed}", w.ratio_words)
    }
}

fn build_resting(r: &Resting) -> RestingModel {
    let kind = match r.kind.as_known() {
        Some(resting::Kind::AGAINST_ESTIMATE) => "estimate",
        Some(resting::Kind::AGAINST_OWN_FIGURE) => "own_figure",
        Some(resting::Kind::OWN_TRANSIENTS) => "own_transients",
        Some(resting::Kind::UNITS) => "units",
        Some(resting::Kind::MISMATCH) => "mismatch",
        Some(resting::Kind::NETLIST) => "netlist",
        Some(resting::Kind::POSTLAYOUT_SUBSET) => "postlayout_subset",
        _ => "",
    };
    RestingModel {
        words: RichText::parse(&r.words),
        kind: kind.to_owned(),
        holds: r.holds.clone(),
        estimate: r.estimate.clone(),
    }
}

fn build_acceptance(words: &str, a: &Acceptance) -> AcceptanceModel {
    let items: Vec<AcceptedItemModel> = a
        .items
        .iter()
        .map(|i: &AcceptedItem| {
            let mut note_parts = Vec::new();
            if !i.bound_words.is_empty() {
                note_parts.push(i.bound_words.clone());
            }
            if !i.detail.is_empty() {
                note_parts.push(format!("({})", i.detail));
            } else if i.cuts > 0 {
                let cut_s = if i.cuts == 1 { "" } else { "s" };
                if !i.devices.is_empty() {
                    let dev_s = if i.devices.len() == 1 { "" } else { "s" };
                    note_parts.push(format!(
                        "({} cut{cut_s} of {} device{dev_s})",
                        i.cuts,
                        i.devices.len()
                    ));
                } else if !i.at.is_empty() {
                    note_parts.push(format!("({} cut{cut_s}, at {})", i.cuts, i.at.join(", ")));
                } else {
                    note_parts.push(format!("({} cut{cut_s})", i.cuts));
                }
            }
            if !i.path.is_empty() && i.path != i.item {
                note_parts.push(format!("in {}", i.path));
            }
            if !i.why.is_empty() {
                note_parts.push(format!("\u{2014} {}", i.why));
            }
            AcceptedItemModel {
                item: i.item.clone(),
                bound_words: i.bound_words.clone(),
                detail: i.detail.clone(),
                cuts: i.cuts,
                path: i.path.clone(),
                why: i.why.clone(),
                note_text: if note_parts.is_empty() {
                    String::new()
                } else {
                    format!(" {}", note_parts.join(" "))
                },
            }
        })
        .collect();
    let counted = items.is_empty();
    let words_rich = if !words.is_empty() {
        RichText::parse(words)
    } else if counted {
        let label = display_statement(&a.statement);
        let fallback = if a.count > 0 && !a.why.is_empty() {
            format!("{label} ({}): {}", a.count, a.why)
        } else if a.count > 0 {
            format!("{label} ({})", a.count)
        } else if !a.why.is_empty() {
            format!("{label}: {}", a.why)
        } else {
            label.to_owned()
        };
        RichText::parse(&fallback)
    } else {
        RichText::default()
    };
    AcceptanceModel {
        statement: display_statement(&a.statement).to_owned(),
        words: words_rich,
        why: RichText::parse(&a.why),
        count: a.count,
        counted,
        items,
    }
}

fn build_left_out(words: &str, lo: &LeftOut) -> LeftOutModel {
    let whose = lo.whose.as_known().map_or("", display_whose);
    LeftOutModel {
        words: RichText::parse(words),
        what: lo.what.clone(),
        why: lo.why.clone(),
        whose: whose.to_owned(),
    }
}

/// Per the C1 items contract, `accepted_by` (not the reason `accepted`, which
/// may be blank) is set exactly where something accepts the item.
fn is_item_accepted(item: &Item) -> bool {
    !item.accepted_by.is_empty()
}

/// Returns whether `items[idx]` is a `role == "statement"` grouping header
/// immediately introducing following `role == "gap"` items (not a separate
/// finding to count alongside its gaps). Standalone `role == "statement"` items
/// not followed by `"gap"` items remain findings.
#[must_use]
pub fn is_statement_header(items: &[Item], idx: usize) -> bool {
    items.get(idx).is_some_and(|i| i.role == "statement")
        && items.get(idx + 1).is_some_and(|next| next.role == "gap")
}

/// Walks `items` in order, separating findings from `role == "statement"`
/// grouping headers that immediately precede `role == "gap"` items, and
/// attaching each grouping statement's name (`Item.item`) to its child `"gap"`
/// items.
fn collect_findings(items: &[Item]) -> Vec<(usize, &Item, Option<&str>)> {
    let mut out = Vec::with_capacity(items.len());
    let mut current_statement: Option<&str> = None;
    for (idx, item) in items.iter().enumerate() {
        if item.role == "statement" {
            if is_statement_header(items, idx) {
                current_statement = Some(item.item.as_str());
                continue;
            }
            current_statement = None;
            out.push((idx, item, None));
        } else if item.role == "gap" {
            out.push((idx, item, current_statement));
        } else {
            current_statement = None;
            out.push((idx, item, None));
        }
    }
    out
}

fn build_items(
    line: &Line,
    findings: &[(usize, &Item, Option<&str>)],
    has_layout: bool,
) -> Vec<ItemModel> {
    let mut indexed: Vec<(usize, &Item, Option<&str>)> = findings.to_vec();
    indexed.sort_by(|(ia, a, _), (ib, b, _)| {
        b.over
            .cmp(&a.over)
            .then_with(|| b.held.cmp(&a.held))
            .then_with(|| compare_item_ratio_desc(a, b))
            .then_with(|| ia.cmp(ib))
    });
    indexed
        .into_iter()
        .map(|(data_index, item, parent_statement)| {
            build_item(line, item, parent_statement, has_layout, data_index)
        })
        .collect()
}

fn compare_item_ratio_desc(a: &Item, b: &Item) -> Ordering {
    let ra = (a.held && !a.ratio.is_nan()).then(|| normalize_zero(a.ratio));
    let rb = (b.held && !b.ratio.is_nan()).then(|| normalize_zero(b.ratio));
    compare_optional_share_desc(ra, rb)
}

fn build_item(
    line: &Line,
    item: &Item,
    parent_statement: Option<&str>,
    has_layout: bool,
    data_index: usize,
) -> ItemModel {
    let (share, infinite, raw_ratio, share_text) = if item.held {
        if item.ratio.is_infinite() {
            (None, true, Some(item.ratio), "\u{221e}".to_owned())
        } else if item.ratio.is_nan() {
            (None, false, None, String::new())
        } else {
            let r = normalize_zero(item.ratio);
            (Some(r), false, Some(r), format_ratio(r, item.over))
        }
    } else {
        (None, false, None, "\u{2014}".to_owned())
    };

    let unchecked_text = if item.unchecked.is_empty() {
        RichText::default()
    } else {
        RichText::parse(&format!("unchecked: {}", item.unchecked))
    };

    // Numeric value-of-limit goes in `value_limit_text` ONLY for held items,
    // formatted through `view_common::display::figure` (using exact `Item.whole`
    // when present rather than the nearest `f64`). Unheld items keep
    // `value_limit_text` empty, placing exact `Item.whole`, `unchecked`,
    // `detail`, or unheld value+unit in `note_text` (and `whole_text` for the
    // readout head).
    let (value_limit_text, whole_text, note_text) = if item.held {
        let val_sig = item
            .whole
            .map(|w| w.to_string())
            .unwrap_or_else(|| display::significant(normalize_zero(item.value)));
        let lim_sig = display::significant(normalize_zero(item.limit));
        let lim_fig = display::figure(&lim_sig, &item.unit);
        let least_prefix = if item.least { "at least " } else { "" };
        let text = if display::unit(&item.unit) == "°" {
            let val_fig = display::figure(&val_sig, &item.unit);
            format!("{val_fig} of {least_prefix}{lim_fig}")
        } else {
            let val_num = display::number(&val_sig);
            format!("{val_num} of {least_prefix}{lim_fig}")
        };
        (text, String::new(), RichText::default())
    } else if let Some(whole) = item.whole {
        let whole_fig = display::figure(&whole.to_string(), &item.unit);
        let note = if !item.unchecked.is_empty() {
            RichText::parse(&format!("{whole_fig} \u{b7} unchecked: {}", item.unchecked))
        } else if !item.detail.is_empty() {
            RichText::parse(&format!("{whole_fig} \u{2014} {}", item.detail))
        } else {
            RichText::plain_only(whole_fig.clone())
        };
        (String::new(), whole_fig, note)
    } else if !item.unchecked.is_empty() {
        (String::new(), String::new(), unchecked_text.clone())
    } else if !item.detail.is_empty() {
        (String::new(), String::new(), RichText::parse(&item.detail))
    } else if !item.unit.is_empty() && item.value.is_finite() {
        let val_fig = display::figure(
            &display::significant(normalize_zero(item.value)),
            &item.unit,
        );
        (String::new(), String::new(), RichText::plain_only(val_fig))
    } else {
        (String::new(), String::new(), RichText::default())
    };

    let mut where_parts: Vec<String> = Vec::new();
    if let Some(stmt) = parent_statement
        && !stmt.is_empty()
    {
        where_parts.push(stmt.to_owned());
    }
    if !item.state.is_empty() {
        where_parts.push(item.state.clone());
    }
    if !item.condition.is_empty() {
        where_parts.push(item.condition.clone());
    }
    if let Some(time_s) = item.time_s
        && time_s.is_finite()
    {
        where_parts.push(display::text(&display::engineering(time_s, "s")));
    }

    let quantity_label = if item.quantity.is_empty()
        || item.quantity == item.item
        || (!item.accepted_by.is_empty() && item.quantity == item.accepted_by)
    {
        String::new()
    } else {
        display_quantity(&item.quantity).to_owned()
    };

    let role_label = if item.role.is_empty() {
        String::new()
    } else {
        display_role(&item.role).to_owned()
    };

    let places: Vec<String> = item
        .places
        .iter()
        .map(format_place)
        .filter(|s| !s.is_empty())
        .collect();
    let variant_places = item.places.iter().filter(|p| is_variant_place(p)).count();
    let places_readout = compose_places_readout(
        &places,
        item.places.len(),
        item.places_in_all,
        variant_places,
    );
    let (focus, place_layer, place_coord, raw_places) = if has_layout {
        (
            focus_from_places(&item.places),
            single_place_layer(&item.places),
            compact_places_coord(&item.places),
            item.places.clone(),
        )
    } else {
        (None, String::new(), String::new(), Vec::new())
    };

    // Per the C1 contract, find an item's acceptance strictly by its
    // `Item.acceptance` sentence index, never by matching names.
    let accepted_flag = is_item_accepted(item);
    let accepted_label = if accepted_flag {
        display_statement(&item.accepted_by).to_owned()
    } else {
        String::new()
    };
    let linked_acceptance: Option<(String, Option<&Acceptance>)> = if accepted_flag {
        item.acceptance
            .and_then(|idx| line.sentences.get(idx as usize))
            .and_then(|s| match &s.of {
                Some(sentence::Of::Acceptance(a)) => Some((s.words.clone(), Some(a.as_ref()))),
                Some(sentence::Of::Inherited(inh)) => Some((display_inherited(inh), None)),
                _ => None,
            })
    } else {
        None
    };

    let accepted_reason_str = if !accepted_flag {
        String::new()
    } else if !item.accepted.is_empty() {
        item.accepted.clone()
    } else if let Some((words, acc)) = linked_acceptance {
        if let Some(acc) = acc
            && !acc.why.is_empty()
        {
            acc.why.clone()
        } else {
            words
        }
    } else {
        String::new()
    };
    let accepted_reason = RichText::parse(&accepted_reason_str);

    let bound = bound_kind(item.bound.as_known()).to_owned();
    let at_most = item.at_most.filter(|v| v.is_finite()).map(normalize_zero);
    // The item's own words for its bound, which the data gives on the item
    // (`Item.bound_words`, held by the table's gate to its acceptance's
    // entry): no entry of the acceptance is looked up for them.
    let bound_words = item.bound_words.clone();
    let counts = item.counts.clone();

    let accepted_as =
        if accepted_flag && !item.accepted_as.is_empty() && item.accepted_as != item.item {
            item.accepted_as.clone()
        } else {
            String::new()
        };

    let accepted_tip = if !accepted_flag {
        String::new()
    } else {
        let mut tip_parts = Vec::new();
        if !accepted_as.is_empty() {
            tip_parts.push(format!("via {accepted_as}"));
        }
        if !bound_words.is_empty() {
            tip_parts.push(bound_words.clone());
        }
        let reason_plain = accepted_reason.plain();
        if !reason_plain.is_empty() {
            tip_parts.push(reason_plain);
        }
        if tip_parts.is_empty() {
            accepted_label.clone()
        } else {
            tip_parts.join(" \u{2014} ")
        }
    };

    let estimate_line = if item.estimate.is_empty() {
        String::new()
    } else {
        format!("Estimate: {}", item.estimate)
    };

    ItemModel {
        item: item.item.clone(),
        quantity: item.quantity.clone(),
        quantity_label,
        role: item.role.clone(),
        role_label,
        places,
        places_label: places_readout.label,
        places_first: places_readout.first,
        places_rest: places_readout.rest,
        places_more_count: places_readout.more_count,
        places_more_label: places_readout.more_label,
        places_less_label: places_readout.less_label,
        places_cap_text: places_readout.cap_text,
        places_cap_short: places_readout.cap_short,
        places_variant_text: places_readout.variant_text,
        places_variant_short: places_readout.variant_short,
        focus,
        held: item.held,
        over: item.over,
        least: item.least,
        share,
        infinite,
        raw_ratio,
        data_index,
        place_layer,
        place_coord,
        raw_places,
        share_text,
        strip: None,
        value_limit_text,
        whole_text,
        unchecked_text,
        note_plain: note_text.plain(),
        note_text,
        where_text: where_parts.join(" \u{b7} "),
        detail: RichText::parse(&item.detail),
        accepted_flag,
        accepted_by: item.accepted_by.clone(),
        accepted_label,
        accepted_as,
        accepted_reason,
        accepted_tip,
        bound,
        at_most,
        bound_words,
        counts,
        estimate: item.estimate.clone(),
        estimate_line,
    }
}

fn build_checked_by(cb: &CheckedBy, include_fallback_chips: bool) -> CheckedByModel {
    let purposes = build_purposes(&cb.purposes);
    // Avoid repeating `sources`, `states`, `activities`, `conditions`,
    // `deck_guideline`, and `groups` when `Line.by` already presents them;
    // keep them when `Line.by` is empty (whole-field check, no prose parsing).
    let mut chips = Vec::new();
    if include_fallback_chips {
        for src in &cb.sources {
            if !src.words.is_empty() {
                if src.guideline {
                    chips.push(format!("{} (guideline)", src.words));
                } else {
                    chips.push(src.words.clone());
                }
            }
        }
        for s in &cb.states {
            chips.push(format!("DC state: {s}"));
        }
        for a in &cb.activities {
            chips.push(format!("activity: {a}"));
        }
        if !cb.conditions.is_empty() {
            chips.push(format!("conditions: {}", cb.conditions));
        }
        if !cb.deck_guideline.is_empty() {
            chips.push(format!("deck rule: {}", cb.deck_guideline));
        }
        for g in &cb.groups {
            if g.level.is_empty() {
                chips.push(g.name.clone());
            } else {
                chips.push(format!("{} ({})", g.name, g.level));
            }
        }
    }
    let estimates = cb.estimates.iter().map(build_estimate).collect();
    CheckedByModel {
        kind: cb.kind.clone(),
        purposes,
        chips,
        estimates,
        inventory: cb.inventory.clone(),
    }
}

fn build_estimate(e: &HeldEstimate) -> EstimateModel {
    let taken = match e.taken.as_known() {
        Some(held_estimate::Taken::AS_LEDARES) => "held as the PDK package's estimate",
        Some(held_estimate::Taken::DECLINED) => "declined by block",
        Some(held_estimate::Taken::OVERRIDDEN) => "overridden by block",
        _ => "",
    };
    let fmt_figs = |figs: &[signoff_table_rust_proto::ledare::signoff::table::Figure]| -> String {
        figs.iter()
            .map(|f| {
                let val = display::figure(&display::significant(normalize_zero(f.value)), &e.unit);
                if f.name.is_empty() {
                    val
                } else {
                    format!("{} = {val}", f.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = Vec::new();
    if !e.ledares.is_empty() {
        parts.push(format!("PDK package's: {}", fmt_figs(&e.ledares)));
    }
    if !e.blocks.is_empty() {
        parts.push(format!("Block's: {}", fmt_figs(&e.blocks)));
    }
    let figures_text = parts.join("; ");
    let mut summary_parts = Vec::new();
    if !taken.is_empty() {
        summary_parts.push(format!(" ({taken})"));
    }
    if !figures_text.is_empty() {
        summary_parts.push(format!(" \u{2014} {figures_text}"));
    }
    if !e.why.is_empty() {
        summary_parts.push(format!(": {}", e.why));
    }
    EstimateModel {
        estimate: e.estimate.clone(),
        holds: e.holds.clone(),
        taken: taken.to_owned(),
        firmness: e.firmness.clone(),
        basis: e.basis.clone(),
        source: e.source.clone(),
        missing: e.missing.clone(),
        why: e.why.clone(),
        figures_text,
        summary_text: summary_parts.concat(),
    }
}

struct PlacesReadout {
    label: String,
    first: String,
    rest: String,
    more_count: usize,
    more_label: String,
    less_label: String,
    cap_text: String,
    cap_short: String,
    variant_text: String,
    variant_short: String,
}

/// Returns whether `place` names one placement of a cell's variant (both
/// `variant_cell` and `variant` non-empty, as the table's gate requires).
fn is_variant_place(place: &Place) -> bool {
    !place.variant_cell.is_empty() && !place.variant.is_empty()
}

/// Composes the item readout box's places text, fold labels, capped-places
/// wording (from `Item.places.len()` and `Item.places_in_all` alone, never
/// from violation counts in prose), and variant-placement wording (from how
/// many carried places carry `variant_cell` and `variant`) so the page's
/// script only displays and toggles them without counting or wording. Folds
/// only when at least [`MIN_PLACES_HIDDEN`] places would be hidden (5+
/// places); an item with 4 places shows all 4 with no control.
fn compose_places_readout(
    places: &[String],
    carried_places: usize,
    places_in_all: u64,
    variant_places: usize,
) -> PlacesReadout {
    let carried = u64::try_from(carried_places).unwrap_or(u64::MAX);
    let (cap_text, cap_short) = if carried > 0 && places_in_all > carried {
        let shown_s = format_count(carried);
        let total_s = format_count(places_in_all);
        (
            format!("the data carries only the first {shown_s} of {total_s} places"),
            format!("lights the first {shown_s} of {total_s} places"),
        )
    } else {
        (String::new(), String::new())
    };
    let (variant_text, variant_short) = if variant_places == 0 || places.is_empty() {
        (String::new(), String::new())
    } else {
        let total = places.len();
        let total_s = format_count(total as u64);
        let variant_s = format_count(variant_places as u64);
        match (variant_places, total) {
            (1, 1) => (
                "this box is at one placement of a cell's variant; the marker is at every placement of the variant, which may be placed elsewhere too".to_owned(),
                "its box is at one placement of a cell's variant".to_owned(),
            ),
            (1, _) => (
                format!(
                    "1 of these {total_s} boxes is at one placement of a cell's variant; its marker is at every placement of the variant, which may be placed elsewhere too"
                ),
                format!("1 of {total_s} boxes is at one placement of a cell's variant"),
            ),
            (v, n) if v >= n => (
                format!(
                    "each of these {total_s} boxes is at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too"
                ),
                format!("{total_s} boxes are each at one placement of a cell's variant"),
            ),
            _ => (
                format!(
                    "{variant_s} of these {total_s} boxes are each at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too"
                ),
                format!("{variant_s} of {total_s} boxes are each at one placement of a cell's variant"),
            ),
        }
    };
    if places.is_empty() {
        return PlacesReadout {
            label: String::new(),
            first: String::new(),
            rest: String::new(),
            more_count: 0,
            more_label: String::new(),
            less_label: String::new(),
            cap_text,
            cap_short,
            variant_text,
            variant_short,
        };
    }
    let label = if places.len() == 1 {
        "place: ".to_owned()
    } else {
        "places: ".to_owned()
    };
    if places.len() >= INITIAL_PLACES_SHOWN + MIN_PLACES_HIDDEN {
        let first = places[..INITIAL_PLACES_SHOWN].join("; ");
        let more_count = places.len() - INITIAL_PLACES_SHOWN;
        PlacesReadout {
            label,
            first,
            rest: places[INITIAL_PLACES_SHOWN..].join("; "),
            more_count,
            more_label: format!("and {} more", format_count(more_count as u64)),
            less_label: format!("the first {INITIAL_PLACES_SHOWN}"),
            cap_text,
            cap_short,
            variant_text,
            variant_short,
        }
    } else {
        PlacesReadout {
            label,
            first: places.join("; "),
            rest: String::new(),
            more_count: 0,
            more_label: String::new(),
            less_label: String::new(),
            cap_text,
            cap_short,
            variant_text,
            variant_short,
        }
    }
}

/// Plainly formats a `Place` from its proto fields alone (no family knowledge).
fn format_place(place: &Place) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !place.devices.is_empty() {
        let label = if place.devices.len() == 1 {
            "device"
        } else {
            "devices"
        };
        parts.push(format!("{label} {}", place.devices.join(", ")));
    }
    if !place.nets.is_empty() {
        let label = if place.nets.len() == 1 { "net" } else { "nets" };
        parts.push(format!("{label} {}", place.nets.join(", ")));
    }
    if !place.layer.is_empty() {
        parts.push(format!("layer {}", place.layer));
    }
    if !place.cell.is_empty() {
        if !place.child.is_empty() {
            parts.push(format!("cell {} ({})", place.cell, place.child));
        } else {
            parts.push(format!("cell {}", place.cell));
        }
    } else if !place.child.is_empty() {
        parts.push(format!("child {}", place.child));
    }
    if !place.frame.is_empty() {
        parts.push(format!("frame {}", place.frame));
    }
    if !place.drawing.is_empty() {
        parts.push(format!("drawing {}", place.drawing));
    }
    let fmt_coord = |v: f64| display::number(&format!("{}", normalize_zero(v)));
    match (
        place.x_um.filter(|v| v.is_finite()),
        place.y_um.filter(|v| v.is_finite()),
    ) {
        (Some(x), Some(y)) => {
            parts.push(format!("({}, {}) \u{b5}m", fmt_coord(x), fmt_coord(y)));
        }
        (Some(x), None) => parts.push(format!("x {} \u{b5}m", fmt_coord(x))),
        (None, Some(y)) => parts.push(format!("y {} \u{b5}m", fmt_coord(y))),
        (None, None) => {}
    }
    if let Some(b) = place.box_nm.as_option() {
        let n = |v: i64| display::number(&v.to_string());
        parts.push(format!(
            "({}, {}) to ({}, {}) nm",
            n(b.x0),
            n(b.y0),
            n(b.x1),
            n(b.y1)
        ));
    }
    if is_variant_place(place) {
        parts.push(format!(
            "at one placement of {}'s variant {}",
            place.variant_cell, place.variant
        ));
    }
    let body = parts.join(", ");
    if place.role.is_empty() {
        body
    } else if body.is_empty() {
        place.role.clone()
    } else {
        format!("{}: {body}", place.role)
    }
}

/// Converts a coordinate in micrometres to top-cell nanometres, stripping
/// binary floating-point representation noise (e.g. `0.29 * 1000.0` ->
/// `290.0`) while preserving exact sub-nanometre positions such as half-nm
/// centres (`-207.5`, `552.5`).
#[must_use]
pub fn um_to_nm(um: f64) -> f64 {
    let nm = normalize_zero(um * 1000.0);
    if nm.is_finite() && nm.abs() < 1e12 {
        normalize_zero((nm * 1000.0).round() / 1000.0)
    } else {
        nm
    }
}

/// Returns the single non-empty `Place.layer` shared by `places` (when at
/// least one place names a layer and all non-empty layers agree), else `""`.
fn single_place_layer(places: &[Place]) -> String {
    let mut agreed: Option<&str> = None;
    for p in places {
        if p.layer.is_empty() {
            continue;
        }
        match agreed {
            None => agreed = Some(p.layer.as_str()),
            Some(prev) if prev == p.layer.as_str() => {}
            Some(_) => return String::new(),
        }
    }
    agreed.unwrap_or("").to_owned()
}

/// Compact place location summary (box / point / cell / device / net without
/// repeating net+layer when coordinates exist), used only when entries within
/// one layout group still read identically after name, quantity, and layer.
fn compact_places_coord(places: &[Place]) -> String {
    let fmt_coord = |v: f64| display::number(&format!("{}", normalize_zero(v)));
    let fmt_int = |v: i64| display::number(&v.to_string());
    let mut parts: Vec<String> = Vec::new();
    for p in places {
        let piece = if let Some(b) = p.box_nm.as_option() {
            let box_s = format!(
                "({}, {}) to ({}, {}) nm",
                fmt_int(b.x0),
                fmt_int(b.y0),
                fmt_int(b.x1),
                fmt_int(b.y1)
            );
            if p.frame.is_empty() {
                box_s
            } else {
                format!("{}: {box_s}", p.frame)
            }
        } else if let (Some(x), Some(y)) = (
            p.x_um.filter(|v| v.is_finite()),
            p.y_um.filter(|v| v.is_finite()),
        ) {
            format!("({}, {}) \u{b5}m", fmt_coord(x), fmt_coord(y))
        } else if !p.cell.is_empty() {
            format!("cell {}", p.cell)
        } else if !p.devices.is_empty() {
            p.devices.join(", ")
        } else if !p.nets.is_empty() {
            p.nets.join(", ")
        } else {
            String::new()
        };
        if !piece.is_empty() && !parts.contains(&piece) {
            parts.push(piece);
        }
    }
    parts.join("; ")
}

/// Builds a `root._layoutView.focus(spec)` payload strictly from `Item.places`
/// by unit and shape mapping alone (no check-family rules):
/// - `Place.devices` -> `devices`, plus `Place.cell` (an instance path from
///   the top cell) ONLY when that place gives nothing else to show (no device,
///   net, point, or box);
/// - `Place.nets` -> `nets`;
/// - `Place.layer` -> `layer` ONLY when at least one place carries nets and
///   every place carrying nets names the same non-empty layer (otherwise
///   omitted so one place's layer never filters another place's nets);
/// - of a place in a cell's own frame (non-empty `Place.frame`), its box
///   alone: its nets and devices are that cell's names (a G13 finding's net is
///   `G13LineFinding.net`, its cell's own), and the layout view addresses the
///   top cell's, where the same name may be another net;
/// - finite `(Place.x_um, Place.y_um)` -> `points` in top-cell nm;
/// - `Place.box_nm` with empty `Place.frame` -> `boxes` in top-cell nm;
/// - `Place.box_nm` with non-empty `Place.frame` -> `cellBoxes` grouped by
///   cell name;
/// - `Place.child` (Bazel target label) and `Place.drawing` (`Shape.scope`)
///   are not layout focus targets and are omitted.
///
/// Returns `None` when none of the six focus fields is populated.
#[must_use]
pub fn focus_from_places(places: &[Place]) -> Option<FocusSpec> {
    let mut devices: Vec<String> = Vec::new();
    let mut seen_devices: HashSet<String> = HashSet::new();
    let mut nets: Vec<String> = Vec::new();
    let mut seen_nets: HashSet<String> = HashSet::new();
    let mut saw_net_place = false;
    let mut net_layer: Option<String> = None;
    let mut net_layer_ok = true;
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut seen_points: HashSet<[u64; 2]> = HashSet::new();
    let mut boxes: Vec<[i64; 4]> = Vec::new();
    let mut seen_boxes: HashSet<[i64; 4]> = HashSet::new();
    let mut cell_boxes: Vec<CellBoxSpec> = Vec::new();

    for place in places {
        // What a place in a cell's own frame names, it names in that cell.
        let framed = !place.frame.is_empty();
        let no_names: &[String] = &[];
        let place_devices = if framed { no_names } else { &place.devices };
        let place_nets = if framed { no_names } else { &place.nets };
        let has_device = place_devices.iter().any(|d| !d.is_empty());
        let has_net = place_nets.iter().any(|n| !n.is_empty());
        let has_point =
            place.x_um.is_some_and(f64::is_finite) && place.y_um.is_some_and(f64::is_finite);
        let has_box = place.box_nm.as_option().is_some();

        for dev in place_devices {
            if !dev.is_empty() && seen_devices.insert(dev.clone()) {
                devices.push(dev.clone());
            }
        }
        if !place.cell.is_empty()
            && !framed
            && !has_device
            && !has_net
            && !has_point
            && !has_box
            && seen_devices.insert(place.cell.clone())
        {
            devices.push(place.cell.clone());
        }
        for net in place_nets {
            if !net.is_empty() && seen_nets.insert(net.clone()) {
                nets.push(net.clone());
            }
        }
        if has_net {
            saw_net_place = true;
            if place.layer.is_empty() {
                net_layer_ok = false;
                net_layer = None;
            } else if net_layer_ok {
                match &net_layer {
                    None => net_layer = Some(place.layer.clone()),
                    Some(prev) if prev == &place.layer => {}
                    Some(_) => {
                        net_layer_ok = false;
                        net_layer = None;
                    }
                }
            }
        }
        if let (Some(x), Some(y)) = (
            place.x_um.filter(|v| v.is_finite()),
            place.y_um.filter(|v| v.is_finite()),
        ) {
            let pt = [um_to_nm(x), um_to_nm(y)];
            if seen_points.insert([pt[0].to_bits(), pt[1].to_bits()]) {
                points.push(pt);
            }
        }
        if let Some(b) = place.box_nm.as_option() {
            let coords = [b.x0, b.y0, b.x1, b.y1];
            if place.frame.is_empty() {
                if seen_boxes.insert(coords) {
                    boxes.push(coords);
                }
            } else if let Some(entry) = cell_boxes
                .iter_mut()
                .find(|entry| entry.cell == place.frame)
            {
                if !entry.boxes.contains(&coords) {
                    entry.boxes.push(coords);
                }
            } else {
                cell_boxes.push(CellBoxSpec {
                    cell: place.frame.clone(),
                    boxes: vec![coords],
                });
            }
        }
    }

    let layer = if saw_net_place && net_layer_ok {
        net_layer
    } else {
        None
    };

    if devices.is_empty()
        && nets.is_empty()
        && layer.is_none()
        && points.is_empty()
        && boxes.is_empty()
        && cell_boxes.is_empty()
    {
        return None;
    }

    Some(FocusSpec {
        devices,
        nets,
        layer,
        points,
        boxes,
        cell_boxes,
        reveal: true,
    })
}

/// Builds the non-held row summary: `Line.result` when `!Line.joined`, else
/// `Line.sentences[0].words` regardless of sentence kind (Note, LeftOut,
/// Acceptance, Failure, etc., clamped to two lines in the table with the full
/// text as tooltip), else `Line.result`.
fn build_non_held_summary(line: &Line) -> RichText {
    if !line.joined && !line.result.is_empty() {
        return RichText::parse(&line.result);
    }

    if let Some(first) = line.sentences.first()
        && !first.words.is_empty()
    {
        return RichText::parse(&first.words);
    }

    if !line.result.is_empty() {
        return RichText::parse(&line.result);
    }

    RichText::default()
}

/// Formats any share on the page (in the single share direction, where values
/// past 1 fall short) to two significant figures using Rust's correctly rounded
/// decimal float formatting (`format!("{:.1e}")`, zero floating-point
/// multiplication), matching `signoff_table::words::ratio` at every rounding
/// tie with two intentional page departures:
///
/// 1. Magnitudes outside `-4..=6` (`|v| < 1e-4` or `|v| >= 1e7`) use
///    two-significant-figure scientific notation (`2.7e−15`, `8.8e−5`) so tiny
///    shares stay compact in a narrow table column.
/// 2. When `over` is true, `value > 1.0`, and two-sig-fig rounding would equal
///    `"1.0"`, extra decimal digits are shown (up to 4 places via Rust's exact
///    decimal fixed formatting, else `"> 1.0"`) so a failing item past its
///    figure never reads `"1.0"`.
#[must_use]
pub fn format_ratio(value: f64, over: bool) -> String {
    if value.is_infinite() {
        return "\u{221e}".to_owned();
    }
    if value.is_nan() {
        return String::new();
    }
    let value = normalize_zero(value);
    if value == 0.0 {
        return "0".to_owned();
    }

    let negative = value.is_sign_negative();
    let sci = format!("{:.1e}", value.abs());
    let (mant, exp_str) = sci
        .split_once('e')
        .expect("scientific notation contains 'e'");
    let exp: i32 = exp_str.parse().expect("scientific exponent is an integer");

    if over && !negative && value > 1.0 && mant == "1.0" && exp == 0 {
        for places in 2..=4usize {
            let candidate = format!("{value:.places$}");
            let above_one = candidate
                .strip_prefix("1.")
                .is_none_or(|frac| frac.bytes().any(|b| b != b'0'));
            if above_one {
                return display::number(&candidate);
            }
        }
        return "> 1.0".to_owned();
    }

    let sign = if negative { "-" } else { "" };
    if !(-4..=6).contains(&exp) {
        return display::number(&format!("{sign}{sci}"));
    }

    let bytes = mant.as_bytes();
    let d0 = bytes[0] as char;
    let d1 = bytes[2] as char;
    let plain = if exp < 0 {
        let zeros = usize::try_from(-exp - 1).expect("negative exponent yields >= 0 zeros");
        format!("{sign}0.{}{d0}{d1}", "0".repeat(zeros))
    } else if exp == 0 {
        format!("{sign}{d0}.{d1}")
    } else {
        let zeros = usize::try_from(exp - 1).expect("exp >= 1 yields >= 0 zeros");
        format!("{sign}{d0}{d1}{}", "0".repeat(zeros))
    };
    display::number(&plain)
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
