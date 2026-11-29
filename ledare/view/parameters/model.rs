// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Builds the JSON-serializable [`PageModel`] from [`ParametersViewData`].
//!
//! All user-facing typography (`µm`, `µm²`, `°C`, `°`, `−`, SI prefixes via
//! `view_common::display`), derived MOSFET metrics (`W_finger`, `W_eff`,
//! `W_eff / L`, relative bar percentages), EdgePin SVG coordinates, Lifetime
//! supply voltages, inline detail drawers, base-vs-variant diffs, and
//! highlighted `.txtpb` documents are precomputed here so HTML templates and
//! Alpine expressions contain zero formatting logic or string concatenation.

use parameters_view_rust_proto::ledare::view::parameters::{
    ChildBlockValue, EdgePinsValue, FieldView, LifetimeValue, MessageView, MosfetSizeValue,
    NoMatchedEnclosuresListValue, OriginKind, ParametersViewData, Polarity, QuantityValue,
    RawTextproto, SingleCutsListValue, field_view,
};
use serde::Serialize;
use view_common::display;

/// Top-level JSON model consumed by the Alpine live view.
#[derive(Clone, Debug, Serialize)]
pub struct PageModel {
    /// Canonical block or variant label, e.g. `"//blocks/strongarm:strongarm_four_tracks"`.
    pub block: String,
    /// Short block or variant name, e.g. `"strongarm_four_tracks"`.
    pub name: String,
    /// Process name, e.g. `"sky130A"`.
    pub pdk: String,
    /// Top-bar badge text, e.g. `"strongarm_four_tracks · sky130A"`.
    pub badge: String,
    /// Accessible label for the root view container.
    pub label: String,
    /// Cross-probing group (`"<block>@<pdk>"`).
    pub probe_group: String,
    /// Short variant readout shown beside the badge, e.g. `"variant of strongarm"`.
    pub variant_readout: String,
    /// Base block label when viewing a `ledare_variant`, else empty.
    pub variant_of: String,
    /// Base block short name when viewing a `ledare_variant`, else empty.
    pub variant_of_name: String,
    /// Mode tabs shown in the top segmented control.
    pub tabs: Vec<TabModel>,
    /// Parameters message view (always present).
    pub parameters: MessageSectionModel,
    /// Requirements message view (present when the block has a spec).
    pub requirements: Option<MessageSectionModel>,
    /// All changed fields (parameters + requirements) for the Diff tab.
    pub diffs: Vec<DiffRowModel>,
    /// Subtitle summarizing changed parameter and requirement counts.
    pub diff_summary: String,
    /// Syntax-highlighted canonical `.txtpb` sources for the `.txtpb` tab
    /// (rendered server-side into HTML; skipped from inline JSON).
    #[serde(skip)]
    pub raw_files: Vec<RawFileModel>,
}

/// One top-bar mode tab (`"overview"`, `"diff"`, `"raw"`).
#[derive(Clone, Debug, Serialize)]
pub struct TabModel {
    /// Stable tab id (`"overview"`, `"diff"`, `"raw"`).
    pub id: String,
    /// Visible tab button label.
    pub label: String,
    /// True when the tab carries the amber delta dot indicator.
    pub has_dot: bool,
}

/// Structured sections for one protobuf message (parameters, requirements, or
/// child block).
#[derive(Clone, Debug, Serialize)]
pub struct MessageSectionModel {
    /// Section heading (`"Parameters"` or `"Requirements"`).
    pub heading: String,
    /// Subtle explanatory hint rendered beside the section heading.
    pub heading_hint: String,
    /// Short proto message name, e.g. `"StrongArmParameters"`.
    pub short_name: String,
    /// Full proto message name.
    pub full_name: String,
    /// Source `.proto` path.
    pub proto_file: String,
    /// Message-level `.proto` docstring, if any.
    pub doc: String,
    /// True when the message declares zero fields (`NoParameters` / `NoRequirements`).
    pub is_empty_message: bool,
    /// Compact message shown when `is_empty_message` is true.
    pub empty_note: String,
    /// `ledare.MosfetSize` rows (rendered as the transistor sizing matrix).
    pub mosfets: Vec<MosfetRowModel>,
    /// Subtitle for the MOSFET matrix header.
    pub mosfet_sub: String,
    /// True when any MOSFET row carries known `N`/`P` polarity (controls legend).
    pub has_mosfet_polarity: bool,
    /// `ledare.Lifetime` strip (if present).
    pub lifetime: Option<LifetimeModel>,
    /// 2-column `ledare.Quantity` grid (used on Requirements, or when a message
    /// has multiple quantities).
    pub quantities: Vec<QuantityCellModel>,
    /// Subtitle for the Quantities panel header.
    pub quantities_sub: String,
    /// Key-value fields (lengths, ratios, scalars, enums, match levels, nested
    /// messages, and single parameter quantities such as `ota.bias_current`).
    pub options: Vec<KvRowModel>,
    /// Title for the options panel (e.g. `"Ratios & options"`, `"Dimensions & options"`).
    pub options_title: String,
    /// Type pill for the options panel header (e.g. `"Ratio · enum"`).
    pub options_type_pill: String,
    /// Subtitle for the options panel header.
    pub options_sub: String,
    /// `repeated ledare.EdgePin` fields (each rendered as a miniature axis ruler).
    pub edge_pins: Vec<EdgePinsModel>,
    /// `repeated ledare.SingleCuts` and `repeated ledare.NoMatchedEnclosures` waivers.
    pub waivers: Vec<WaiverGroupModel>,
    /// Title for the pins/waivers companion panel.
    pub layout_state_title: String,
    /// Type pill for the pins/waivers panel.
    pub layout_state_pill: String,
    /// Subtitle for the pins/waivers panel.
    pub layout_state_sub: String,
    /// Recursive child block parameter cards (`BufferParameters.{first, second}`).
    pub children: Vec<ChildCardModel>,
    /// Unset optional fields shown inside a closed disclosure at section bottom.
    pub unset_optional: Vec<UnsetFieldModel>,
}

/// One clickable cross-probe chip emitted inside a field's inline detail drawer.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ProbeTargetModel {
    /// Target kind for `ledare:select`: `"part"` for devices or `"net"` for ports.
    pub kind: String,
    /// Part or net name in the target module's schematic.
    pub name: String,
    /// Cross-probing group of the owning module (`"<block>@<pdk>"`).
    pub group: String,
}

/// Detail drawer payload shared by every clickable row/item (inline `.dbox`).
#[derive(Clone, Debug, Serialize)]
pub struct DetailModel {
    /// Field name (shown in header for 2-col grid cells where the drawer spans both).
    pub name: String,
    /// Proto type badge (`"ledare.MosfetSize"`, `"ledare.Quantity"`, etc.).
    pub type_name: String,
    /// Short metadata pills (`"required"`, `"dim: s"`, `"default: 1"`, `"variant API"`, `"#2"`).
    pub flags: Vec<String>,
    /// Full provenance location (`"parameters/sky130A.txtpb"`, `"variant BUILD.bazel"`).
    pub location: String,
    /// True when this field differs from the variant's base target.
    pub changed: bool,
    /// Precomputed diff banner heading (e.g. `"Changed from strongarm:"`).
    pub diff_heading: String,
    /// Base value summary when `changed` is true.
    pub diff_old: String,
    /// Current value summary when `changed` is true.
    pub diff_new: String,
    /// Base single-field textproto snippet for collection/message/cleared diffs.
    pub diff_old_raw: String,
    /// Cleaned `.proto` field docstring (empty when undocumented).
    pub doc: String,
    /// Derived supplementary metrics (e.g. `"W_finger = 2 µm · W_eff = 16 µm · W_eff/L = 53.3"`).
    pub derived: String,
    /// Canonical single-field textproto snippet.
    pub raw_text: String,
    /// Optional schematic parts or port nets referenced by this field
    /// (clickable cross-probe chips carrying their own kind and module group).
    pub probe_targets: Vec<ProbeTargetModel>,
}

/// One row of the `ledare.MosfetSize` sizing matrix.
#[derive(Clone, Debug, Serialize)]
pub struct MosfetRowModel {
    /// Unique toggle id across the whole page.
    pub id: String,
    /// Proto field name, e.g. `"input"`.
    pub name: String,
    /// Polarity badge letter (`"N"`, `"P"`, or `""` when unknown).
    pub pol_letter: String,
    /// CSS polarity class (`"n"`, `"p"`, or `"u"`).
    pub pol_class: String,
    /// Bar fill class (`"nmos"`, `"pmos"`, or `"unknown"`).
    pub bar_class: String,
    /// Compact comma-joined part names (e.g. `"M1, M2"`), empty if unavailable.
    pub parts_text: String,
    /// Total single-instance width `W` (e.g. `"2 µm"`).
    pub w_text: String,
    /// Channel length `L` (e.g. `"0.3 µm"`).
    pub l_text: String,
    /// Number of fingers `nf`.
    pub nf: i32,
    /// True when `nf` is 1 (styled dimmer).
    pub nf_dim: bool,
    /// Parallel multiplier `m`.
    pub m: i32,
    /// True when `m` is 1 (styled dimmer).
    pub m_dim: bool,
    /// Effective total width `W_eff = m * W` (e.g. `"16 µm"`).
    pub w_eff_text: String,
    /// Aspect ratio `W_eff / L` (e.g. `"53.3"`).
    pub wl_text: String,
    /// Bar fill width percentage (`0.0..=100.0`), formatted as `"100%"` / `"50.0%"`.
    pub bar_pct: String,
    /// Origin badge text (`"file"`, `"BUILD"`, `"variant"`).
    pub origin_badge: String,
    /// CSS class for origin pill (`""`, `"shared"`, `"variant"`).
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// One key-value row in the options / lengths / ratios / nested panel.
#[derive(Clone, Debug, Serialize)]
pub struct KvRowModel {
    /// Unique toggle id across the whole page.
    pub id: String,
    /// Field name (or dotted sub-field name like `"dummy_switches.precharge"`).
    pub name: String,
    /// Display style tag: `"plain"`, `"ratio"`, `"match"`, `"bool"`, `"length"`.
    pub kind: String,
    /// Formatted value string (e.g. `"1 : 2"`, `"FOUR_TRACKS"`, `"2.52 µm"`, `"PRECISE"`).
    pub value_text: String,
    /// Secondary CSS class for semantic styling (e.g. `"match-precise"`, `"bool-true"`).
    pub value_class: String,
    /// Optional polarity letter (`"N"`/`"P"`) for `Length` fields sizing a MOSFET.
    pub pol_letter: String,
    /// CSS class (`"n"`/`"p"`/`""`).
    pub pol_class: String,
    /// Optional compact parts label (e.g. `"MN"` or `"MD7, MD8"`).
    pub parts_text: String,
    /// Struck-through prior value shown inline when changed (especially on child variants).
    pub old_value_text: String,
    /// Origin badge text (`"file"`, `"BUILD"`, `"variant"`, `"default"`).
    pub origin_badge: String,
    /// Origin pill CSS class.
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// One pin tick plotted on the `EdgePin` SVG ruler.
#[derive(Clone, Debug, Serialize)]
pub struct EdgePinTickModel {
    /// Port name, e.g. `"inp"`.
    pub port: String,
    /// Formatted signed coordinate, e.g. `"−650 nm"` or `"+650 nm"`.
    pub coord_text: String,
    /// Optional schematic edge (`"bottom"`, `"top"`, `"left"`, `"right"`).
    pub edge: String,
    /// SVG x coordinate in `0..=320`.
    pub x: f64,
    /// Combined label under tick (`"inp −650 nm"`).
    pub label: String,
}

/// One per-edge axis ruler inside an [`EdgePinsModel`].
#[derive(Clone, Debug, Serialize)]
pub struct EdgePinRulerModel {
    /// Edge label shown above this ruler when pins span multiple edges
    /// (e.g. `"bottom edge (x)"`, `"left edge (y)"`, `"unspecified edge"`),
    /// or empty when a single ruler inherits the strip header's `edge_label`.
    pub edge_label: String,
    /// Accessible aria-label describing the plotted pins on this edge.
    pub aria_label: String,
    /// SVG x position of the `0` origin dashed tick (typically `160.0`).
    pub zero_x: f64,
    /// Plotted pin ticks on this edge, scaled independently to this edge's range.
    pub ticks: Vec<EdgePinTickModel>,
}

/// Miniature axis ruler(s) for one `repeated ledare.EdgePin` field.
#[derive(Clone, Debug, Serialize)]
pub struct EdgePinsModel {
    /// Unique toggle id.
    pub id: String,
    /// Field name (usually `"pins"`).
    pub name: String,
    /// Common edge label if all pins share one known schematic edge (e.g. `"bottom edge"`).
    pub edge_label: String,
    /// Origin badge text.
    pub origin_badge: String,
    /// Origin pill CSS class.
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// Accessible aria-label summarizing all plotted pins and their edges.
    pub aria_label: String,
    /// Per-edge rulers (one per distinct edge so coordinates from different
    /// edges or axes never share an unlabeled scale).
    pub rulers: Vec<EdgePinRulerModel>,
    /// True when the field was explicitly cleared to empty in a variant.
    pub is_cleared: bool,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// One entry inside a `SingleCuts` or `NoMatchedEnclosures` waiver group.
#[derive(Clone, Debug, Serialize)]
pub struct WaiverEntryModel {
    /// Unique toggle id for expanding/collapsing this entry.
    pub id: String,
    /// Scope chips (net names for `SingleCuts`, device names for `NoMatchedEnclosures`).
    pub targets: Vec<String>,
    /// Fallback scope label when `targets` is empty (e.g. `"all matched devices"`).
    pub targets_fallback: String,
    /// Compact via/scope count pill (e.g. `"28 vias"`, `"all connections"`, `""`).
    pub scope_pill: String,
    /// Full justification text (`why`).
    pub why: String,
    /// Named `at` vias for `SingleCuts` (may be empty).
    pub at_vias: Vec<String>,
}

/// One waiver field (`single_cuts` or `no_matched_enclosures`).
#[derive(Clone, Debug, Serialize)]
pub struct WaiverGroupModel {
    /// Unique toggle id.
    pub id: String,
    /// Proto field name.
    pub name: String,
    /// Summary value shown right of the field name (`"all matched"`, `"2 entries"`, `"(cleared)"`).
    pub summary: String,
    /// Origin badge text.
    pub origin_badge: String,
    /// Origin pill CSS class.
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// Individual waiver entries.
    pub entries: Vec<WaiverEntryModel>,
    /// Clamped preview line shown when collapsed.
    pub preview_why: String,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// One supply scale chip on the `ledare.Lifetime` strip.
#[derive(Clone, Debug, Serialize)]
pub struct SupplyScaleChip {
    /// Multiplier label, e.g. `"0.9×"`, `"1.0×"`, `"1.083×"`.
    pub scale_text: String,
    /// Optional concrete voltage text when PDK nominal supply is known, e.g. `"1.62 V"`.
    pub voltage_text: String,
    /// True when `scale` is `1.0` (highlighted as nominal).
    pub is_nominal: bool,
}

/// Compact lifetime strip for `ledare.Lifetime`.
#[derive(Clone, Debug, Serialize)]
pub struct LifetimeModel {
    /// Unique toggle id.
    pub id: String,
    /// Proto field name (usually `"lifetime"`).
    pub name: String,
    /// Formatted junction temperature, e.g. `"90 °C"`, `"125 °C"`.
    pub temp_text: String,
    /// Supply scale chips.
    pub scales: Vec<SupplyScaleChip>,
    /// Optional tooltip/note naming the device class behind the voltages.
    pub supply_note: String,
    /// Origin badge text.
    pub origin_badge: String,
    /// Origin pill CSS class.
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// One cell in the 2-column `ledare.Quantity` grid with CSS ordering for inline
/// full-width drawers immediately beneath each desktop pair / mobile item.
#[derive(Clone, Debug, Serialize)]
pub struct QuantityCellModel {
    /// Unique toggle id.
    pub id: String,
    /// Field name, e.g. `"clock_period"`.
    pub name: String,
    /// Typographically formatted engineering value, e.g. `"3 ns"`, `"503.8 fJ"`.
    pub value_text: String,
    /// Struck-through prior value if changed from base variant.
    pub old_value_text: String,
    /// Origin badge text.
    pub origin_badge: String,
    /// Origin pill CSS class.
    pub origin_class: String,
    /// True when changed from base variant.
    pub changed: bool,
    /// True for the first row (indices 0 and 1, no top border on desktop).
    pub first_row: bool,
    /// True for odd indices (right column in 2-col desktop grid).
    pub is_right: bool,
    /// Inline CSS style for the cell (`order:<desk>;--mord:<mob>`).
    pub cell_style: String,
    /// Inline CSS style for its drawer (`order:<desk>;--mord:<mob>`).
    pub drawer_style: String,
    /// Inline fold drawer content.
    pub detail: DetailModel,
}

/// Recursive child block parameter card.
#[derive(Clone, Debug, Serialize)]
pub struct ChildCardModel {
    /// Unique toggle id for the child card's header disclosure (or info).
    pub id: String,
    /// Parent parameter field name, e.g. `"first"`, `"second"`, `"comparator"`.
    pub field_name: String,
    /// Child target label, e.g. `"//blocks/buffer:inverter_x3"`.
    pub target: String,
    /// Short child target name, e.g. `"inverter_x3"`.
    pub target_name: String,
    /// Variant badge text when child is a variant, e.g. `"variant of inverter · 3 changed"`.
    pub variant_badge: String,
    /// True when child is a variant with changes.
    pub is_variant: bool,
    /// Field docstring on the parent's message.
    pub doc: String,
    /// The child's own structured parameter sections.
    pub body: MessageSectionModel,
}

/// One unset optional field listed inside the closed bottom disclosure.
#[derive(Clone, Debug, Serialize)]
pub struct UnsetFieldModel {
    /// Field name.
    pub name: String,
    /// Proto type label.
    pub type_name: String,
    /// Field number label (`"#15"`).
    pub number_tag: String,
    /// True when `[(ledare.variant) = true]`.
    pub variant_api: bool,
    /// Cleaned `.proto` docstring.
    pub doc: String,
}

/// One row on the `Diff vs <base>` tab.
#[derive(Clone, Debug, Serialize)]
pub struct DiffRowModel {
    /// Stable unique id.
    pub id: String,
    /// Section tag (`"Parameters"` or `"Requirements"`).
    pub section: String,
    /// Field name (or dotted path).
    pub name: String,
    /// Base value summary.
    pub old_text: String,
    /// New value summary.
    pub new_text: String,
    /// Origin badge text (`"variant BUILD"`, `"variant file"`, etc.).
    pub origin_label: String,
    /// True when `[(ledare.variant) = true]`.
    pub variant_api: bool,
    /// Field docstring.
    pub doc: String,
    /// Optional raw snippet / why text for waivers or structured messages.
    pub note: String,
}

/// One syntax-highlighted canonical `.txtpb` file on the `.txtpb` tab.
#[derive(Clone, Debug, Serialize)]
pub struct RawFileModel {
    /// Stable id (`"parameters"` or `"requirements"`).
    pub id: String,
    /// Display file title.
    pub title: String,
    /// Short subtitle.
    pub subtitle: String,
    /// Line count.
    pub line_count: usize,
    /// Gutter width in digits (`1`, `2`, `3`, ...).
    pub digits: usize,
    /// Arborium syntax-highlighted HTML lines (`<a-...>...</a-...>`).
    pub highlighted_lines: Vec<String>,
}

/// Builds the complete [`PageModel`] from `data`.
#[must_use]
pub fn build(data: &ParametersViewData, probe_group_override: Option<&str>) -> PageModel {
    let probe_group = match probe_group_override {
        Some(g) => g.to_owned(),
        None => view_common::html::probe_group(&data.block, &data.pdk),
    };
    let badge = view_common::html::badge(&data.name, &data.pdk);
    let variant_readout = if data.variant_of_name.is_empty() {
        String::new()
    } else {
        format!("variant of {}", data.variant_of_name)
    };

    let nominal = data
        .nominal_supply_v
        .map(|v| (v, data.nominal_supply_class.as_str()));

    const PARAMS_HINT: &str = "for the block's schematics and layout";
    const REQS_HINT: &str = "used by the specification";

    let mut diffs = Vec::new();
    let params_msg = data.parameters.as_option();
    let parameters = match params_msg {
        Some(m) => build_message_section(
            m,
            "Parameters",
            PARAMS_HINT,
            "param",
            &data.variant_of_name,
            &data.pdk,
            &probe_group,
            nominal,
            false,
            &mut diffs,
        ),
        None => empty_section("Parameters", PARAMS_HINT),
    };
    let param_diff_count = diffs.len();

    let requirements = data.requirements.as_option().map(|m| {
        build_message_section(
            m,
            "Requirements",
            REQS_HINT,
            "req",
            &data.variant_of_name,
            &data.pdk,
            &probe_group,
            nominal,
            true,
            &mut diffs,
        )
    });
    let req_diff_count = diffs.len() - param_diff_count;

    let mut tabs = vec![TabModel {
        id: "overview".to_owned(),
        label: "Overview".to_owned(),
        has_dot: false,
    }];
    if !data.variant_of.is_empty() {
        let base_label = if data.variant_of_name.is_empty() {
            data.variant_of.as_str()
        } else {
            data.variant_of_name.as_str()
        };
        tabs.push(TabModel {
            id: "diff".to_owned(),
            label: format!("Diff vs {base_label} ({})", diffs.len()),
            has_dot: !diffs.is_empty(),
        });
    }
    let mut raw_files = Vec::new();
    if let Some(raw) = data.parameters_raw.as_option()
        && !raw.content.is_empty()
    {
        raw_files.push(build_raw_file("parameters", raw));
    }
    if let Some(raw) = data.requirements_raw.as_option()
        && !raw.content.is_empty()
    {
        raw_files.push(build_raw_file("requirements", raw));
    }
    if !raw_files.is_empty() {
        tabs.push(TabModel {
            id: "raw".to_owned(),
            label: ".txtpb".to_owned(),
            has_dot: false,
        });
    }

    let diff_summary = format!(
        "{param_diff_count} parameter {} \u{b7} {req_diff_count} requirement {}",
        plural(param_diff_count, "field", "fields"),
        plural(req_diff_count, "field", "fields"),
    );

    PageModel {
        block: data.block.clone(),
        name: data.name.clone(),
        pdk: data.pdk.clone(),
        badge,
        label: format!("{} on {} parameters and requirements", data.name, data.pdk),
        probe_group,
        variant_readout,
        variant_of: data.variant_of.clone(),
        variant_of_name: data.variant_of_name.clone(),
        tabs,
        parameters,
        requirements,
        diffs,
        diff_summary,
        raw_files,
    }
}

fn empty_section(heading: &str, heading_hint: &str) -> MessageSectionModel {
    MessageSectionModel {
        heading: heading.to_owned(),
        heading_hint: heading_hint.to_owned(),
        short_name: String::new(),
        full_name: String::new(),
        proto_file: String::new(),
        doc: String::new(),
        is_empty_message: true,
        empty_note: format!("No {} declared.", heading.to_ascii_lowercase()),
        mosfets: Vec::new(),
        mosfet_sub: String::new(),
        has_mosfet_polarity: false,
        lifetime: None,
        quantities: Vec::new(),
        quantities_sub: String::new(),
        options: Vec::new(),
        options_title: String::new(),
        options_type_pill: String::new(),
        options_sub: String::new(),
        edge_pins: Vec::new(),
        waivers: Vec::new(),
        layout_state_title: String::new(),
        layout_state_pill: String::new(),
        layout_state_sub: String::new(),
        children: Vec::new(),
        unset_optional: Vec::new(),
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

fn origin_badge_and_class(field: &FieldView) -> (String, String) {
    let Some(origin) = field.origin.as_option() else {
        return (String::new(), String::new());
    };
    let kind = origin
        .kind
        .as_known()
        .unwrap_or(OriginKind::ORIGIN_UNSPECIFIED);
    let badge = if origin.badge.is_empty() {
        match kind {
            OriginKind::ORIGIN_DEFAULT => "default".to_owned(),
            OriginKind::ORIGIN_FILE => "file".to_owned(),
            OriginKind::ORIGIN_BUILD => "BUILD".to_owned(),
            OriginKind::ORIGIN_VARIANT_FILE | OriginKind::ORIGIN_VARIANT_BUILD => {
                "variant".to_owned()
            }
            OriginKind::ORIGIN_CHILD => "child".to_owned(),
            OriginKind::ORIGIN_UNSET | OriginKind::ORIGIN_UNSPECIFIED => String::new(),
        }
    } else {
        origin.badge.clone()
    };
    let class = match kind {
        OriginKind::ORIGIN_BUILD => "shared".to_owned(),
        OriginKind::ORIGIN_VARIANT_FILE | OriginKind::ORIGIN_VARIANT_BUILD => "variant".to_owned(),
        _ => String::new(),
    };
    (badge, class)
}

fn origin_location(field: &FieldView) -> String {
    field
        .origin
        .as_option()
        .map(|o| o.location.clone())
        .unwrap_or_default()
}

/// Formats a `ledare.Length` in whole nm as clean typographic text (`µm` or `nm`).
#[must_use]
pub fn format_length_nm(nm: i64, given_in_nm: bool) -> String {
    display::length_nm(nm, given_in_nm)
}

/// Formats a signed coordinate with explicit `+` / `−` for `EdgePin` rulers.
fn format_signed_nm(nm: i64, given_in_nm: bool) -> String {
    if nm == 0 {
        return "0".to_owned();
    }
    let formatted = format_length_nm(nm, given_in_nm);
    if nm < 0 {
        formatted
    } else {
        format!("+{formatted}")
    }
}

fn format_non_finite(val: f64) -> &'static str {
    if val.is_nan() {
        "nan"
    } else if val.is_sign_positive() {
        "inf"
    } else {
        "\u{2212}inf"
    }
}

fn format_scalar_display(
    sv: &parameters_view_rust_proto::ledare::view::parameters::ScalarValue,
) -> String {
    use parameters_view_rust_proto::ledare::view::parameters::scalar_value::Kind;
    match sv.kind.as_known() {
        Some(Kind::SCALAR_INT | Kind::SCALAR_DOUBLE) => display::number(&sv.display),
        _ => sv.display.clone(),
    }
}

/// Formats a `ledare.Quantity` using `view_common::display::engineering` + `text`.
#[must_use]
pub fn format_quantity(q: &QuantityValue) -> String {
    if !q.value.is_finite() {
        let num = format_non_finite(q.value);
        return if q.unit.is_empty() {
            num.to_owned()
        } else {
            format!("{num} {}", display::text(&q.unit))
        };
    }
    if q.unit.is_empty() {
        return display::number(&display::significant(q.value));
    }
    let eng = display::engineering(q.value, &q.unit);
    display::text(&eng)
}

fn format_summary_for_field(field: &FieldView, summary: &str) -> String {
    use parameters_view_rust_proto::ledare::view::parameters::scalar_value::Kind;
    match &field.value {
        Some(
            field_view::Value::MosfetSize(_)
            | field_view::Value::Length(_)
            | field_view::Value::Lifetime(_)
            | field_view::Value::Ratio(_),
        ) => display::text(summary),
        Some(field_view::Value::Scalar(sv))
            if matches!(
                sv.kind.as_known(),
                Some(Kind::SCALAR_INT | Kind::SCALAR_DOUBLE)
            ) =>
        {
            display::number(summary)
        }
        None if matches!(
            field.type_name.as_str(),
            "int32" | "int64" | "uint32" | "uint64" | "sint32" | "sint64" | "float" | "double"
        ) =>
        {
            display::number(summary)
        }
        // Preserve literal strings, bytes, enums, bools, map entries, port
        // names, waivers, and textproto snippets verbatim so text like
        // `"payload -1 uA end"` is never rewritten.
        _ => summary.to_owned(),
    }
}

fn quantities_display_equivalent(old_q: &QuantityValue, new_q: &QuantityValue) -> bool {
    if !old_q.value.is_finite() || !new_q.value.is_finite() {
        return false;
    }
    let (old_shown, old_unit) = quantity::with_prefix(old_q.value, &old_q.unit);
    let (new_shown, new_unit) = quantity::with_prefix(new_q.value, &new_q.unit);
    let Ok(old_rounded) = display::significant(old_shown).parse::<f64>() else {
        return false;
    };
    let Ok(new_rounded) = display::significant(new_shown).parse::<f64>() else {
        return false;
    };
    let Ok(old_in_new) = quantity::convert(old_rounded, &old_unit, &new_unit) else {
        return false;
    };
    let tol = 1e-12 * old_in_new.abs().max(new_rounded.abs()).max(1.0);
    (old_in_new - new_rounded).abs() <= tol
}

fn format_diff_texts(field: &FieldView) -> Option<(String, String)> {
    let diff = field.diff.as_option()?;
    let old_q = diff.old_quantity.as_option().filter(|q| !q.unit.is_empty());
    let new_q = diff.new_quantity.as_option().filter(|q| !q.unit.is_empty());
    let qty_rounded_equiv = matches!(
        (old_q, new_q),
        (Some(oq), Some(nq)) if quantities_display_equivalent(oq, nq)
    );
    let mut old_text = match old_q {
        Some(q) if !qty_rounded_equiv => format_quantity(q),
        Some(_) => display::text(&diff.old_summary),
        None => format_summary_for_field(field, &diff.old_summary),
    };
    let mut new_text = match new_q {
        Some(q) if !qty_rounded_equiv => format_quantity(q),
        Some(_) => display::text(&diff.new_summary),
        None => format_summary_for_field(field, &diff.new_summary),
    };
    // If compact formatting hid a real numeric difference (e.g. across an
    // engineering-prefix boundary like `0.99999999 V -> 1.00000001 V` or within
    // one unit like `1.0000001 V -> 1.0000002 V`), fall back to the exact
    // round-trip summary or raw textproto snippets.
    if old_text == new_text {
        if diff.old_summary != diff.new_summary {
            old_text = if old_q.is_some() {
                display::text(&diff.old_summary)
            } else {
                format_summary_for_field(field, &diff.old_summary)
            };
            new_text = if new_q.is_some() {
                display::text(&diff.new_summary)
            } else {
                format_summary_for_field(field, &diff.new_summary)
            };
        }
        if old_text == new_text && diff.old_raw != field.raw_text {
            old_text = if diff.old_raw.is_empty() {
                "(unset)".to_owned()
            } else {
                diff.old_raw.clone()
            };
            new_text = if field.raw_text.is_empty() {
                "(unset)".to_owned()
            } else {
                field.raw_text.clone()
            };
        }
    }
    Some((old_text, new_text))
}

fn format_map_value_text(
    mv: &parameters_view_rust_proto::ledare::view::parameters::MapValue,
) -> String {
    if mv.entries.is_empty() {
        "(empty)".to_owned()
    } else if mv.entries.len() <= 3 && mv.entries.iter().all(|e| !e.message.is_set()) {
        let inline = mv
            .entries
            .iter()
            .map(|e| format!("{}: {}", e.key, e.value_display))
            .collect::<Vec<_>>()
            .join(", ");
        if inline.len() <= 40 {
            inline
        } else {
            format!(
                "{} {}",
                mv.entries.len(),
                plural(mv.entries.len(), "entry", "entries")
            )
        }
    } else {
        format!(
            "{} {}",
            mv.entries.len(),
            plural(mv.entries.len(), "entry", "entries")
        )
    }
}

fn has_descendant_diff(msg: &MessageView) -> bool {
    msg.fields.iter().any(|f| {
        f.diff.is_set()
            || matches!(
                &f.value,
                Some(field_view::Value::NestedMessage(n))
                    if n.message.as_option().is_some_and(has_descendant_diff)
            )
    })
}

fn collect_diff_rows(
    field: &FieldView,
    dotted_name: &str,
    fid: &str,
    heading: &str,
    inherited_origin: &str,
    inherited_doc: &str,
    diffs_out: &mut Vec<DiffRowModel>,
) {
    let own_origin = origin_location(field);
    let eff_origin = if !own_origin.is_empty() && own_origin != "not set" {
        own_origin
    } else {
        inherited_origin.to_owned()
    };
    let eff_doc = if !field.doc.is_empty() {
        field.doc.as_str()
    } else {
        inherited_doc
    };

    // For nested messages whose descendants have per-field diffs (e.g. a
    // nested extension or nested map changed inside `cfg`), emit one Diff row
    // per changed descendant so each keeps its own name, doc, origin, and
    // key-level diff summary instead of dumping the whole parent message.
    if let Some(field_view::Value::NestedMessage(nested)) = &field.value
        && let Some(sub) = nested.message.as_option()
        && has_descendant_diff(sub)
    {
        for child in &sub.fields {
            let child_name = format!("{dotted_name}.{}", child.name);
            let child_id = format!("{fid}.{}", child.name);
            collect_diff_rows(
                child,
                &child_name,
                &child_id,
                heading,
                &eff_origin,
                eff_doc,
                diffs_out,
            );
        }
        return;
    }

    if let Some((old_text, new_text)) = format_diff_texts(field) {
        let note = match &field.value {
            Some(field_view::Value::NoMatchedEnclosures(nme)) if !nme.entries.is_empty() => {
                format!("why: \"{}\"", nme.entries[0].why)
            }
            Some(field_view::Value::SingleCuts(sc)) if !sc.entries.is_empty() => {
                format!("why: \"{}\"", sc.entries[0].why)
            }
            _ => String::new(),
        };
        let origin_label = if eff_origin.is_empty() {
            "variant".to_owned()
        } else {
            eff_origin
        };
        diffs_out.push(DiffRowModel {
            id: format!("diff:{fid}"),
            section: heading.to_owned(),
            name: dotted_name.to_owned(),
            old_text,
            new_text,
            origin_label,
            variant_api: field.variant_api,
            doc: eff_doc.to_owned(),
            note,
        });
    }
}

fn make_probe_targets(names: &[String], kind: &str, group: &str) -> Vec<ProbeTargetModel> {
    names
        .iter()
        .map(|name| ProbeTargetModel {
            kind: kind.to_owned(),
            name: name.clone(),
            group: group.to_owned(),
        })
        .collect()
}

fn build_detail(
    field: &FieldView,
    diff_base: &str,
    derived: String,
    probe_targets: Vec<ProbeTargetModel>,
) -> DetailModel {
    let mut flags = Vec::new();
    if field.required {
        flags.push("required".to_owned());
    } else if !field.default_text.is_empty() {
        flags.push(format!("default: {}", field.default_text));
    } else {
        flags.push("optional".to_owned());
    }
    if !field.dimension.is_empty() {
        flags.push(format!("dim: {}", field.dimension));
    }
    if let Some(lo) = field.at_least {
        flags.push(format!(
            "\u{2265} {}",
            if lo.is_finite() {
                display::number(&display::significant(lo))
            } else {
                format_non_finite(lo).to_owned()
            }
        ));
    }
    if let Some(hi) = field.at_most {
        flags.push(format!(
            "\u{2264} {}",
            if hi.is_finite() {
                display::number(&display::significant(hi))
            } else {
                format_non_finite(hi).to_owned()
            }
        ));
    }
    if field.variant_api {
        flags.push("variant API".to_owned());
    }
    if field.number > 0 {
        flags.push(format!("#{}", field.number));
    }

    let (changed, diff_old, diff_new) = match format_diff_texts(field) {
        Some((old_t, new_t)) => (true, old_t, new_t),
        None => (false, String::new(), String::new()),
    };
    let show_old_raw = matches!(
        field.value,
        Some(
            field_view::Value::MapValue(_)
                | field_view::Value::RepeatedNested(_)
                | field_view::Value::RepeatedScalar(_)
                | field_view::Value::SingleCuts(_)
                | field_view::Value::NoMatchedEnclosures(_)
                | field_view::Value::NestedMessage(_)
        ) | None
    ) || (changed && diff_old == diff_new);
    let diff_old_raw = if show_old_raw {
        field
            .diff
            .as_option()
            .map(|d| d.old_raw.clone())
            .filter(|r| !r.is_empty() && r != &field.raw_text)
            .unwrap_or_default()
    } else {
        String::new()
    };

    let diff_heading = if diff_base.is_empty() {
        "Changed:".to_owned()
    } else {
        format!("Changed from {diff_base}:")
    };

    DetailModel {
        name: field.name.clone(),
        type_name: field.type_name.clone(),
        flags,
        location: origin_location(field),
        changed,
        diff_heading,
        diff_old,
        diff_new,
        diff_old_raw,
        doc: field.doc.clone(),
        derived,
        raw_text: field.raw_text.clone(),
        probe_targets,
    }
}

struct KvRowContext<'a> {
    id: String,
    name: String,
    badge: String,
    cls: String,
    fallback_doc: &'a str,
    diff_base: &'a str,
    section_probe_group: &'a str,
}

fn push_kv_row(
    field: &FieldView,
    ctx: KvRowContext<'_>,
    options: &mut Vec<KvRowModel>,
    option_kinds: &mut Vec<&'static str>,
) {
    let diff_texts = format_diff_texts(field);
    let old_value_text = diff_texts
        .as_ref()
        .map(|(old_t, _)| old_t.clone())
        .unwrap_or_default();
    let mut detail = build_detail(field, ctx.diff_base, String::new(), Vec::new());
    detail.name = ctx.name.clone();
    if detail.doc.is_empty() && !ctx.fallback_doc.is_empty() {
        detail.doc = ctx.fallback_doc.to_owned();
    }

    let mut kind = "plain";
    let mut value_class = "";
    let mut pol_letter = String::new();
    let mut pol_class = String::new();
    let mut parts_text = String::new();

    let (type_tag, value_text) = match &field.value {
        Some(field_view::Value::Quantity(q)) => (
            "Quantity",
            diff_texts
                .map(|(_, new_t)| new_t)
                .unwrap_or_else(|| format_quantity(q)),
        ),
        Some(field_view::Value::Length(len)) => {
            kind = "length";
            (pol_letter, pol_class) = polarity_display(len.polarity.as_known());
            parts_text = len.parts.join(", ");
            let (val_text, derived) = if !len.invalid_display.is_empty() {
                (
                    len.invalid_display.clone(),
                    "invalid ledare.Length".to_owned(),
                )
            } else {
                (
                    format_length_nm(len.nm, len.given_in_nm),
                    format!("{} nm exact", len.nm),
                )
            };
            detail.derived = derived;
            detail.probe_targets = make_probe_targets(&len.parts, "part", ctx.section_probe_group);
            ("Length", val_text)
        }
        Some(field_view::Value::Ratio(r)) => {
            kind = "ratio";
            parts_text = r.parts.join(", ");
            if r.denominator != 0 {
                detail.derived = format!(
                    "{} : {} ({}\u{d7})",
                    r.numerator,
                    r.denominator,
                    display::significant(r.numerator as f64 / r.denominator as f64)
                );
            }
            detail.probe_targets = make_probe_targets(&r.parts, "part", ctx.section_probe_group);
            ("Ratio", format!("{} : {}", r.numerator, r.denominator))
        }
        Some(field_view::Value::MatchLevel(ml)) => {
            kind = "match";
            value_class = match ml.level.as_str() {
                "PRECISE" => "match-precise",
                "MODERATE" => "match-moderate",
                "MINIMAL" => "match-minimal",
                _ => "match-other",
            };
            ("MatchGroup.Level", ml.level.clone())
        }
        Some(field_view::Value::Scalar(sv)) => {
            use parameters_view_rust_proto::ledare::view::parameters::scalar_value::Kind;
            let (scalar_kind, scalar_class, tag) = match sv.kind.as_known() {
                Some(Kind::SCALAR_BOOL) => (
                    "bool",
                    if sv.display == "true" {
                        "bool-true"
                    } else {
                        "bool-false"
                    },
                    "bool",
                ),
                Some(Kind::SCALAR_ENUM) => ("plain", "", "enum"),
                Some(Kind::SCALAR_INT) => ("plain", "", "int"),
                Some(Kind::SCALAR_DOUBLE) => ("plain", "", "double"),
                Some(Kind::SCALAR_BYTES) => ("plain", "", "bytes"),
                _ => ("plain", "", "scalar"),
            };
            kind = scalar_kind;
            value_class = scalar_class;
            (tag, format_scalar_display(sv))
        }
        Some(field_view::Value::RepeatedScalar(rs)) => {
            let joined = rs
                .items
                .iter()
                .map(format_scalar_display)
                .collect::<Vec<_>>()
                .join(", ");
            let text = if joined.is_empty() {
                "(empty)".to_owned()
            } else {
                format!("[{joined}]")
            };
            ("list", text)
        }
        Some(field_view::Value::MapValue(mv)) => ("map", format_map_value_text(mv)),
        Some(field_view::Value::RepeatedNested(rn)) => (
            "message",
            format!(
                "{} {}",
                rn.items.len(),
                plural(rn.items.len(), "entry", "entries")
            ),
        ),
        None => {
            value_class = "dim";
            ("cleared", "(cleared)".to_owned())
        }
        _ => ("nested", field.raw_text.clone()),
    };

    push_unique(option_kinds, type_tag);
    options.push(KvRowModel {
        id: ctx.id,
        name: ctx.name,
        kind: kind.to_owned(),
        value_text,
        value_class: value_class.to_owned(),
        pol_letter,
        pol_class,
        parts_text,
        old_value_text,
        origin_badge: ctx.badge,
        origin_class: ctx.cls,
        changed: field.diff.is_set(),
        detail,
    });
}

struct MosfetEntry<'a> {
    id: String,
    name: String,
    field: &'a FieldView,
    mos: &'a MosfetSizeValue,
    w_eff: i64,
    badge: String,
    cls: String,
    doc: String,
}

#[allow(clippy::too_many_arguments)]
fn build_message_section(
    msg: &MessageView,
    heading: &str,
    heading_hint: &str,
    id_prefix: &str,
    diff_base: &str,
    pdk: &str,
    section_probe_group: &str,
    nominal: Option<(f64, &str)>,
    is_requirements: bool,
    diffs_out: &mut Vec<DiffRowModel>,
) -> MessageSectionModel {
    let mut mosfet_entries: Vec<MosfetEntry<'_>> = Vec::new();
    let mut lifetime: Option<LifetimeModel> = None;
    let mut quantity_fields: Vec<(&FieldView, &QuantityValue)> = Vec::new();
    let mut options: Vec<KvRowModel> = Vec::new();
    let mut option_kinds: Vec<&'static str> = Vec::new();
    let mut edge_pins: Vec<EdgePinsModel> = Vec::new();
    let mut waivers: Vec<WaiverGroupModel> = Vec::new();
    let mut children: Vec<ChildCardModel> = Vec::new();
    let mut unset_optional: Vec<UnsetFieldModel> = Vec::new();

    // Count how many active Quantity fields this message has: requirements
    // always use the 2-column Quantities grid; parameters use the grid when
    // there are >= 2 quantities, otherwise inline into options (e.g. ota's
    // single `bias_current` sits cleanly alongside `tail_ratio` and matching).
    let active_qty_count = msg
        .fields
        .iter()
        .filter(|f| {
            (f.is_active || f.diff.is_set())
                && matches!(f.value, Some(field_view::Value::Quantity(_)))
        })
        .count();
    let use_qty_grid = is_requirements || active_qty_count >= 2;

    for field in &msg.fields {
        let fid = format!("{id_prefix}:{}", field.name);

        // Record diff rows for root-level Diff tab (not for child subtrees),
        // traversing nested messages so changed subfields keep their own
        // metadata and key-level summaries.
        if !id_prefix.contains(":child:") {
            collect_diff_rows(field, &field.name, &fid, heading, "", "", diffs_out);
        }

        // Unset optional field (with no diff) -> collect into bottom disclosure.
        if !field.is_active && !field.diff.is_set() {
            unset_optional.push(UnsetFieldModel {
                name: field.name.clone(),
                type_name: field.type_name.clone(),
                number_tag: format!("#{}", field.number),
                variant_api: field.variant_api,
                doc: field.doc.clone(),
            });
            continue;
        }

        match &field.value {
            Some(field_view::Value::MosfetSize(mos)) => {
                let w_eff = mos.w_nm.saturating_mul(i64::from(mos.multiplier.max(1)));
                let (badge, cls) = origin_badge_and_class(field);
                mosfet_entries.push(MosfetEntry {
                    id: fid,
                    name: field.name.clone(),
                    field,
                    mos,
                    w_eff,
                    badge,
                    cls,
                    doc: field.doc.clone(),
                });
            }
            Some(field_view::Value::Lifetime(lt)) => {
                lifetime = Some(build_lifetime(field, lt, &fid, diff_base, nominal));
            }
            Some(field_view::Value::Quantity(q)) if use_qty_grid => {
                quantity_fields.push((field, q));
            }
            Some(field_view::Value::NestedMessage(nested)) => {
                if let Some(sub) = nested.message.as_option() {
                    let (p_badge, p_cls) = origin_badge_and_class(field);
                    flatten_nested_into_options(
                        field,
                        &field.name,
                        &field.doc,
                        &p_badge,
                        &p_cls,
                        sub,
                        &fid,
                        diff_base,
                        section_probe_group,
                        &mut mosfet_entries,
                        &mut options,
                        &mut option_kinds,
                    );
                }
            }
            Some(field_view::Value::EdgePins(ep)) => {
                edge_pins.push(build_edge_pins(
                    field,
                    ep,
                    &fid,
                    diff_base,
                    section_probe_group,
                ));
            }
            Some(field_view::Value::SingleCuts(sc)) => {
                waivers.push(build_single_cuts(field, sc, &fid, diff_base));
            }
            Some(field_view::Value::NoMatchedEnclosures(nme)) => {
                waivers.push(build_no_matched_enclosures(field, nme, &fid, diff_base));
            }
            Some(field_view::Value::ChildBlock(child)) => {
                children.push(build_child_card(field, child, &fid, pdk, nominal));
            }
            _ => {
                let (badge, cls) = origin_badge_and_class(field);
                push_kv_row(
                    field,
                    KvRowContext {
                        id: fid,
                        name: field.name.clone(),
                        badge,
                        cls,
                        fallback_doc: "",
                        diff_base,
                        section_probe_group,
                    },
                    &mut options,
                    &mut option_kinds,
                );
            }
        }
    }

    // Build MOSFET rows with relative W_eff bar scaled to max(W_eff).
    let max_weff = mosfet_entries
        .iter()
        .map(|entry| entry.w_eff)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut has_mosfet_polarity = false;
    let mosfets: Vec<MosfetRowModel> = mosfet_entries
        .into_iter()
        .map(|entry| {
            let MosfetEntry {
                id,
                name,
                field,
                mos,
                w_eff,
                badge,
                cls,
                doc,
            } = entry;
            let (pol_letter, pol_class) = polarity_display(mos.polarity.as_known());
            if !pol_letter.is_empty() {
                has_mosfet_polarity = true;
            }
            let bar_class = match mos.polarity.as_known() {
                Some(Polarity::POLARITY_NMOS) => "nmos",
                Some(Polarity::POLARITY_PMOS) => "pmos",
                _ => "unknown",
            };
            let nf = mos.fingers.max(1);
            let m = mos.multiplier.max(1);
            let w_invalid = !mos.w_invalid_display.is_empty();
            let l_invalid = !mos.l_invalid_display.is_empty();
            let w_text = if w_invalid {
                mos.w_invalid_display.clone()
            } else {
                format_length_nm(mos.w_nm, mos.w_given_in_nm)
            };
            let l_text = if l_invalid {
                mos.l_invalid_display.clone()
            } else {
                format_length_nm(mos.l_nm, mos.l_given_in_nm)
            };
            let w_eff_text = if w_invalid {
                "\u{2014}".to_owned()
            } else {
                format_length_nm(w_eff, mos.w_given_in_nm && m == 1)
            };
            let wl_text = if !w_invalid && !l_invalid && mos.l_nm > 0 {
                display::significant(w_eff as f64 / mos.l_nm as f64)
            } else {
                "\u{2014}".to_owned()
            };
            let pct = if w_invalid {
                0.0
            } else {
                ((w_eff as f64 / max_weff as f64) * 100.0).clamp(2.0, 100.0)
            };
            let w_finger_text = if w_invalid {
                "\u{2014}".to_owned()
            } else if mos.w_nm % i64::from(nf) == 0 {
                format_length_nm(mos.w_nm / i64::from(nf), mos.w_given_in_nm)
            } else {
                format!(
                    "{} \u{b5}m",
                    display::significant((mos.w_nm as f64 / f64::from(nf)) / 1000.0)
                )
            };
            let mut derived_parts = vec![
                format!("W_finger = {w_finger_text}"),
                format!("W_eff = {w_eff_text}"),
                format!("W_eff/L = {wl_text}"),
            ];
            if mos.fingers_default {
                derived_parts.push("fingers: 1 (default)".to_owned());
            }
            if mos.multiplier_default {
                derived_parts.push("multiplier: 1 (default)".to_owned());
            }
            let mut detail = build_detail(
                field,
                diff_base,
                derived_parts.join(" \u{b7} "),
                make_probe_targets(&mos.parts, "part", section_probe_group),
            );
            detail.name = name.clone();
            if detail.doc.is_empty() {
                detail.doc = doc;
            }
            MosfetRowModel {
                id,
                name,
                pol_letter,
                pol_class,
                bar_class: bar_class.to_owned(),
                parts_text: mos.parts.join(", "),
                w_text,
                l_text,
                nf,
                nf_dim: nf == 1,
                m,
                m_dim: m == 1,
                w_eff_text,
                wl_text,
                bar_pct: format!("{pct:.1}%"),
                origin_badge: badge,
                origin_class: cls,
                changed: field.diff.is_set(),
                detail,
            }
        })
        .collect();

    // Build 2-column Quantities grid with CSS ordering for desktop pairs and
    // mobile single-column inline drawers.
    let quantities: Vec<QuantityCellModel> = quantity_fields
        .into_iter()
        .enumerate()
        .map(|(idx, (field, q))| {
            let pair = idx / 2;
            let is_right = idx % 2 == 1;
            let desk_cell = pair * 4 + usize::from(is_right);
            let desk_drawer = pair * 4 + if is_right { 3 } else { 2 };
            let mob_cell = idx * 2;
            let mob_drawer = idx * 2 + 1;
            let (badge, cls) = origin_badge_and_class(field);
            let (old_val, val_text) = match format_diff_texts(field) {
                Some((old_t, new_t)) => (old_t, new_t),
                None => (String::new(), format_quantity(q)),
            };
            QuantityCellModel {
                id: format!("{id_prefix}:{}", field.name),
                name: field.name.clone(),
                value_text: val_text,
                old_value_text: old_val,
                origin_badge: badge,
                origin_class: cls,
                changed: field.diff.is_set(),
                first_row: pair == 0,
                is_right,
                cell_style: format!("order:{desk_cell};--mord:{mob_cell}"),
                drawer_style: format!("order:{desk_drawer};--mord:{mob_drawer}"),
                detail: build_detail(field, diff_base, String::new(), Vec::new()),
            }
        })
        .collect();

    let mosfet_sub = format!(
        "{} {} \u{b7} click any row to unfold",
        mosfets.len(),
        plural(mosfets.len(), "field", "fields")
    );
    let quantities_sub = format!(
        "{} {} \u{b7} proto declaration order",
        quantities.len(),
        plural(quantities.len(), "field", "fields")
    );
    let options_title = choose_options_title(&option_kinds, is_requirements);
    let options_type_pill = option_kinds.join(" \u{b7} ");
    let options_sub = format!(
        "{} {}",
        options.len(),
        plural(options.len(), "field", "fields")
    );

    let ls_count = edge_pins.len() + waivers.len();
    let (layout_state_title, layout_state_pill) = match (!edge_pins.is_empty(), !waivers.is_empty())
    {
        (true, true) => (
            "Pins & layout state".to_owned(),
            "EdgePin \u{b7} Waivers".to_owned(),
        ),
        (true, false) => (
            "Stated pin positions".to_owned(),
            "ledare.EdgePin".to_owned(),
        ),
        (false, true) => {
            let has_sc = waivers
                .iter()
                .any(|w| w.detail.type_name.contains("SingleCuts"));
            let has_nm = waivers
                .iter()
                .any(|w| w.detail.type_name.contains("NoMatchedEnclosures"));
            let pill = match (has_sc, has_nm) {
                (true, false) => "ledare.SingleCuts",
                (false, true) => "ledare.NoMatchedEnclosures",
                _ => "SingleCuts \u{b7} Enclosures",
            };
            ("Layout waivers".to_owned(), pill.to_owned())
        }
        (false, false) => (String::new(), String::new()),
    };
    let layout_state_sub = format!("{ls_count} {}", plural(ls_count, "field", "fields"));

    let is_empty_message = msg.fields.is_empty();
    let empty_note = if is_empty_message {
        if msg.short_name == "NoRequirements" {
            "This spec states no requirement fields.".to_owned()
        } else if msg.short_name == "NoParameters" {
            "This block states no parameter fields.".to_owned()
        } else {
            format!("{} declares no fields.", msg.short_name)
        }
    } else {
        String::new()
    };

    MessageSectionModel {
        heading: heading.to_owned(),
        heading_hint: heading_hint.to_owned(),
        short_name: msg.short_name.clone(),
        full_name: msg.full_name.clone(),
        proto_file: msg.proto_file.clone(),
        doc: msg.doc.clone(),
        is_empty_message,
        empty_note,
        mosfets,
        mosfet_sub,
        has_mosfet_polarity,
        lifetime,
        quantities,
        quantities_sub,
        options,
        options_title,
        options_type_pill,
        options_sub,
        edge_pins,
        waivers,
        layout_state_title,
        layout_state_pill,
        layout_state_sub,
        children,
        unset_optional,
    }
}

fn push_unique(list: &mut Vec<&'static str>, item: &'static str) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn choose_options_title(kinds: &[&str], is_requirements: bool) -> String {
    if is_requirements {
        return "Other requirements".to_owned();
    }
    let has_length = kinds.contains(&"Length");
    let has_ratio = kinds.contains(&"Ratio");
    let has_match = kinds.contains(&"MatchGroup.Level");
    let has_qty = kinds.contains(&"Quantity");
    if has_length && !has_ratio && !has_match {
        "Dimensions & options".to_owned()
    } else if has_match && has_qty {
        "Bias & matching".to_owned()
    } else if has_match {
        "Matching & options".to_owned()
    } else if has_ratio {
        "Ratios & options".to_owned()
    } else {
        "Options & scalars".to_owned()
    }
}

fn polarity_display(pol: Option<Polarity>) -> (String, String) {
    match pol {
        Some(Polarity::POLARITY_NMOS) => ("N".to_owned(), "n".to_owned()),
        Some(Polarity::POLARITY_PMOS) => ("P".to_owned(), "p".to_owned()),
        _ => (String::new(), "u".to_owned()),
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_nested_into_options<'a>(
    parent_field: &'a FieldView,
    parent_name: &str,
    parent_doc: &str,
    parent_badge: &str,
    parent_cls: &str,
    sub: &'a MessageView,
    parent_id: &str,
    diff_base: &str,
    section_probe_group: &str,
    mosfet_entries: &mut Vec<MosfetEntry<'a>>,
    options: &mut Vec<KvRowModel>,
    option_kinds: &mut Vec<&'static str>,
) {
    let any_active = sub.fields.iter().any(|c| c.is_active || c.diff.is_set());
    let any_child_diff = has_descendant_diff(sub);
    // Keep a dedicated parent row when the nested message is empty (`{}`), or
    // when it has a presence-only diff (e.g. `empty_cfg {}` added with only
    // unchanged proto defaults beneath it) so the Overview shows the presence
    // diff without marking unchanged default descendants as changed.
    if !any_active || (parent_field.diff.is_set() && !any_child_diff) {
        push_unique(option_kinds, "nested");
        let old_val = format_diff_texts(parent_field)
            .map(|(o, _)| o)
            .unwrap_or_default();
        let mut detail = build_detail(parent_field, diff_base, String::new(), Vec::new());
        detail.name = parent_name.to_owned();
        if detail.doc.is_empty() {
            detail.doc = parent_doc.to_owned();
        }
        options.push(KvRowModel {
            id: parent_id.to_owned(),
            name: parent_name.to_owned(),
            kind: "plain".to_owned(),
            value_text: "{}".to_owned(),
            value_class: String::new(),
            pol_letter: String::new(),
            pol_class: String::new(),
            parts_text: String::new(),
            old_value_text: old_val,
            origin_badge: parent_badge.to_owned(),
            origin_class: parent_cls.to_owned(),
            changed: parent_field.diff.is_set(),
            detail,
        });
        if !any_active {
            return;
        }
    }

    for child in &sub.fields {
        if !child.is_active && !child.diff.is_set() {
            continue;
        }
        let dotted = format!("{parent_name}.{}", child.name);
        let fid = format!("{parent_id}.{}", child.name);
        let (badge, cls) = if child
            .origin
            .as_option()
            .is_some_and(|o| o.kind.as_known() != Some(OriginKind::ORIGIN_UNSET))
        {
            origin_badge_and_class(child)
        } else {
            (parent_badge.to_owned(), parent_cls.to_owned())
        };
        let eff_doc = if !child.doc.is_empty() {
            child.doc.as_str()
        } else {
            parent_doc
        };

        // Recurse through arbitrarily nested messages so deep fields and
        // nested extensions keep their own rows, docstrings, origins, and diffs.
        if let Some(field_view::Value::NestedMessage(nested)) = &child.value
            && let Some(grand) = nested.message.as_option()
        {
            flatten_nested_into_options(
                child,
                &dotted,
                eff_doc,
                &badge,
                &cls,
                grand,
                &fid,
                diff_base,
                section_probe_group,
                mosfet_entries,
                options,
                option_kinds,
            );
            continue;
        }

        // Reuse the top-level Transistor sizes matrix presentation (polarity,
        // parts, derived W_finger/W_eff/W_eff/L, and probe chips) for nested
        // `ledare.MosfetSize` fields.
        if let Some(field_view::Value::MosfetSize(mos)) = &child.value {
            let w_eff = mos.w_nm.saturating_mul(i64::from(mos.multiplier.max(1)));
            mosfet_entries.push(MosfetEntry {
                id: fid,
                name: dotted,
                field: child,
                mos,
                w_eff,
                badge,
                cls,
                doc: eff_doc.to_owned(),
            });
            continue;
        }

        push_kv_row(
            child,
            KvRowContext {
                id: fid,
                name: dotted,
                badge,
                cls,
                fallback_doc: eff_doc,
                diff_base,
                section_probe_group,
            },
            options,
            option_kinds,
        );
    }
}

fn build_lifetime(
    field: &FieldView,
    lt: &LifetimeValue,
    fid: &str,
    diff_base: &str,
    nominal: Option<(f64, &str)>,
) -> LifetimeModel {
    let temp_text = lt
        .temperature
        .as_option()
        .map(format_quantity)
        .unwrap_or_else(|| "\u{2014}".to_owned());
    let scales: Vec<SupplyScaleChip> = lt
        .supply_scales
        .iter()
        .map(|&s| {
            let scale_text = format!("{}\u{d7}", display::significant(s));
            let voltage_text = nominal
                .map(|(v_nom, _)| format!("{} V", display::significant(s * v_nom)))
                .unwrap_or_default();
            SupplyScaleChip {
                scale_text,
                voltage_text,
                is_nominal: (s - 1.0).abs() < 1e-9,
            }
        })
        .collect();
    let supply_note = match nominal {
        Some((v_nom, cls)) if !cls.is_empty() => {
            format!("Nominal {cls} supply: {} V", display::significant(v_nom))
        }
        Some((v_nom, _)) => format!("Nominal supply: {} V", display::significant(v_nom)),
        None => String::new(),
    };
    let (badge, cls) = origin_badge_and_class(field);
    LifetimeModel {
        id: fid.to_owned(),
        name: field.name.clone(),
        temp_text,
        scales,
        supply_note: supply_note.clone(),
        origin_badge: badge,
        origin_class: cls,
        changed: field.diff.is_set(),
        detail: build_detail(field, diff_base, supply_note, Vec::new()),
    }
}

fn edge_group_sort_key(edge: &str) -> (u8, &str) {
    match edge {
        "top" => (0, edge),
        "bottom" => (1, edge),
        "left" => (2, edge),
        "right" => (3, edge),
        "" => (5, edge),
        other => (4, other),
    }
}

fn format_edge_axis_label(edge: &str) -> String {
    match edge {
        "top" => "top edge (x)".to_owned(),
        "bottom" => "bottom edge (x)".to_owned(),
        "left" => "left edge (y)".to_owned(),
        "right" => "right edge (y)".to_owned(),
        "" => "unspecified edge".to_owned(),
        other => format!("{other} edge"),
    }
}

fn build_edge_pins(
    field: &FieldView,
    ep: &EdgePinsValue,
    fid: &str,
    diff_base: &str,
    section_probe_group: &str,
) -> EdgePinsModel {
    let (badge, cls) = origin_badge_and_class(field);
    // Map [-max_abs, +max_abs] onto [78, 242] around zero_x = 160 so pin labels
    // at both ends stay safely inside the 320-wide SVG viewBox.
    let zero_x = 160.0;
    let half_span = 82.0;

    // Group pins by schematic edge so coordinates from different edges or axes
    // (x along top/bottom vs y along left/right) never share one scale.
    let mut group_order: Vec<&str> = Vec::new();
    for pin in &ep.pins {
        let e = pin.edge.as_str();
        if !group_order.contains(&e) {
            group_order.push(e);
        }
    }
    group_order.sort_by_key(|&e| edge_group_sort_key(e));

    let multi_edge = group_order.len() > 1;
    let edge_label = if !multi_edge
        && let Some(&single_edge) = group_order.first()
        && !single_edge.is_empty()
    {
        format!("{single_edge} edge")
    } else {
        String::new()
    };

    let mut rulers: Vec<EdgePinRulerModel> = Vec::with_capacity(group_order.len());
    let mut probe_ports: Vec<String> = Vec::with_capacity(ep.pins.len());

    for edge in group_order {
        let group_pins: Vec<_> = ep.pins.iter().filter(|p| p.edge == edge).collect();
        let max_abs = group_pins
            .iter()
            .map(|p| p.at_nm.unsigned_abs())
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        let mut ticks: Vec<EdgePinTickModel> = group_pins
            .iter()
            .map(|p| {
                let (coord_text, x) = if !p.at_invalid_display.is_empty() {
                    (p.at_invalid_display.clone(), zero_x)
                } else {
                    (
                        format_signed_nm(p.at_nm, p.given_in_nm),
                        zero_x + (p.at_nm as f64 / max_abs) * half_span,
                    )
                };
                EdgePinTickModel {
                    port: p.port.clone(),
                    label: format!("{} {coord_text}", p.port),
                    coord_text,
                    edge: p.edge.clone(),
                    x,
                }
            })
            .collect();
        ticks.sort_by(|a, b| a.x.total_cmp(&b.x));
        for tk in &ticks {
            probe_ports.push(tk.port.clone());
        }
        let items: Vec<&str> = ticks.iter().map(|t| t.label.as_str()).collect();
        let ruler_edge_label = if multi_edge {
            format_edge_axis_label(edge)
        } else {
            String::new()
        };
        let ruler_aria = if multi_edge {
            format!("{}: {}", ruler_edge_label, items.join(", "))
        } else if !edge.is_empty() {
            format!(
                "Edge pins ({}): {}",
                format_edge_axis_label(edge),
                items.join(", ")
            )
        } else {
            format!("Edge pins: {}", items.join(", "))
        };
        rulers.push(EdgePinRulerModel {
            edge_label: ruler_edge_label,
            aria_label: ruler_aria,
            zero_x,
            ticks,
        });
    }

    let aria_label = if rulers.is_empty() {
        format!("{}: cleared", field.name)
    } else if rulers.len() == 1 {
        rulers[0].aria_label.clone()
    } else {
        let parts: Vec<&str> = rulers.iter().map(|r| r.aria_label.as_str()).collect();
        format!("Edge pins: {}", parts.join("; "))
    };

    EdgePinsModel {
        id: fid.to_owned(),
        name: field.name.clone(),
        edge_label,
        origin_badge: badge,
        origin_class: cls,
        changed: field.diff.is_set(),
        aria_label,
        is_cleared: rulers.is_empty(),
        rulers,
        detail: build_detail(
            field,
            diff_base,
            String::new(),
            make_probe_targets(&probe_ports, "net", section_probe_group),
        ),
    }
}

fn build_single_cuts(
    field: &FieldView,
    sc: &SingleCutsListValue,
    fid: &str,
    diff_base: &str,
) -> WaiverGroupModel {
    let (badge, cls) = origin_badge_and_class(field);
    let entries: Vec<WaiverEntryModel> = sc
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let scope_pill = if e.at.is_empty() {
                "all connections".to_owned()
            } else {
                format!("{} {}", e.at.len(), plural(e.at.len(), "via", "vias"))
            };
            WaiverEntryModel {
                id: format!("{fid}:e{i}"),
                targets: e.nets.clone(),
                targets_fallback: "all nets".to_owned(),
                scope_pill,
                why: e.why.clone(),
                at_vias: e.at.clone(),
            }
        })
        .collect();
    let summary = if entries.is_empty() {
        "(cleared)".to_owned()
    } else if entries.len() == 1 {
        let total_vias = entries[0].at_vias.len();
        if total_vias > 0 {
            format!("{total_vias} {}", plural(total_vias, "via", "vias"))
        } else {
            format!(
                "{} {}",
                entries[0].targets.len(),
                plural(entries[0].targets.len(), "net", "nets")
            )
        }
    } else {
        format!("{} entries", entries.len())
    };
    let preview_why = entries.first().map(|e| e.why.clone()).unwrap_or_default();
    WaiverGroupModel {
        id: fid.to_owned(),
        name: field.name.clone(),
        summary,
        origin_badge: badge,
        origin_class: cls,
        changed: field.diff.is_set(),
        entries,
        preview_why,
        detail: build_detail(field, diff_base, String::new(), Vec::new()),
    }
}

fn build_no_matched_enclosures(
    field: &FieldView,
    nme: &NoMatchedEnclosuresListValue,
    fid: &str,
    diff_base: &str,
) -> WaiverGroupModel {
    let (badge, cls) = origin_badge_and_class(field);
    let entries: Vec<WaiverEntryModel> = nme
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| WaiverEntryModel {
            id: format!("{fid}:e{i}"),
            targets: e.devices.clone(),
            targets_fallback: "all matched devices".to_owned(),
            scope_pill: String::new(),
            why: e.why.clone(),
            at_vias: Vec::new(),
        })
        .collect();
    let summary = if entries.is_empty() {
        "(cleared)".to_owned()
    } else if entries.len() == 1 && entries[0].targets.is_empty() {
        "all matched".to_owned()
    } else {
        format!(
            "{} {}",
            entries.len(),
            plural(entries.len(), "entry", "entries")
        )
    };
    let preview_why = entries.first().map(|e| e.why.clone()).unwrap_or_default();
    WaiverGroupModel {
        id: fid.to_owned(),
        name: field.name.clone(),
        summary,
        origin_badge: badge,
        origin_class: cls,
        changed: field.diff.is_set(),
        entries,
        preview_why,
        detail: build_detail(field, diff_base, String::new(), Vec::new()),
    }
}

fn build_child_card(
    field: &FieldView,
    child: &ChildBlockValue,
    fid: &str,
    pdk: &str,
    nominal: Option<(f64, &str)>,
) -> ChildCardModel {
    let mut ignored_diffs = Vec::new();
    let sub_prefix = format!("{fid}:child:{}", child.name);
    let probe_block = if child.probe_block.is_empty() {
        child.target.as_str()
    } else {
        child.probe_block.as_str()
    };
    let child_probe_group = view_common::html::probe_group(probe_block, pdk);
    let body = match child.message.as_option() {
        Some(m) => build_message_section(
            m,
            &child.name,
            "",
            &sub_prefix,
            &child.variant_of_name,
            pdk,
            &child_probe_group,
            nominal,
            false,
            &mut ignored_diffs,
        ),
        None => empty_section(&child.name, ""),
    };
    let is_variant = !child.variant_of.is_empty();
    let variant_badge = if is_variant {
        let base_short = if child.variant_of_name.is_empty() {
            child.variant_of.as_str()
        } else {
            child.variant_of_name.as_str()
        };
        if child.changed_count > 0 {
            format!(
                "variant of {base_short} \u{b7} {} changed",
                child.changed_count
            )
        } else {
            format!("variant of {base_short}")
        }
    } else {
        String::new()
    };
    ChildCardModel {
        id: fid.to_owned(),
        field_name: field.name.clone(),
        target: child.target.clone(),
        target_name: child.name.clone(),
        variant_badge,
        is_variant,
        doc: field.doc.clone(),
        body,
    }
}

fn build_raw_file(id: &str, raw: &RawTextproto) -> RawFileModel {
    let highlighted_lines = code_view::highlight::highlight_lines(&raw.content, Some("textproto"))
        .expect("built-in Arborium textproto grammar");
    let line_count = highlighted_lines.len();
    let digits = line_count.max(1).to_string().len();
    RawFileModel {
        id: id.to_owned(),
        title: raw.title.clone(),
        subtitle: raw.subtitle.clone(),
        line_count,
        digits,
        highlighted_lines,
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
